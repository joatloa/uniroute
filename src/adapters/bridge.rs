use std::{
    collections::HashMap,
    io,
    rc::Rc,
    sync::{
        Arc,
        atomic::{AtomicUsize, Ordering},
    },
    thread,
};

use bytes::Bytes;
use futures_util::stream;
use http::request::Parts;
use http_body::Frame;
use http_body_util::{BodyExt, StreamBody};
use tokio::{
    runtime::Builder,
    sync::{mpsc, oneshot},
    task::JoinSet,
};

use crate::{
    Extensions, HttpRequest, HttpResponse, Router, error::UnirouteError, router::WorkerRouter,
    types::Payload,
};

// -------------------- Constants --------------------

pub(crate) const REQUEST_QUEUE_CAPACITY: usize = 32;
pub(crate) const BODY_CHANNEL_CAPACITY: usize = 8;

// -------------------- Types --------------------

pub(crate) type BodyFrame = Result<Frame<Bytes>, io::Error>;

pub(crate) struct RequestMessage {
    pub(crate) parts: Parts,
    pub(crate) body: mpsc::Receiver<BodyFrame>,
    pub(crate) response: oneshot::Sender<io::Result<ResponseMessage>>,
}

pub(crate) struct ResponseMessage {
    pub(crate) parts: http::response::Parts,
    pub(crate) body: mpsc::Receiver<BodyFrame>,
}

// -------------------- Execution Mode --------------------

pub(crate) enum ExecutionRouter {
    Worker(WorkerRouter),
    Direct(Router),
}

impl ExecutionRouter {
    async fn handle(
        &self,
        parts: Parts,
        payload: Payload,
    ) -> Result<Option<HttpResponse>, UnirouteError> {
        match self {
            Self::Worker(worker) => {
                let request = HttpRequest::new(
                    parts,
                    worker.shared_app_data(),
                    worker.app_data(),
                    HashMap::new(),
                );

                worker.handle(request, payload).await
            }
            Self::Direct(router) => {
                let request = HttpRequest::new(
                    parts,
                    Arc::clone(&router.inner.shared_app_data),
                    Rc::new(Extensions::new()),
                    HashMap::new(),
                );

                router.handle(request, payload).await
            }
        }
    }
}

// -------------------- Bridge --------------------

struct BridgeInner {
    senders: Vec<mpsc::Sender<RequestMessage>>,
    next_worker: AtomicUsize,
}

/// Shared communication interface between framework adapters and the
/// Uniroute execution threads.
#[derive(Clone)]
pub(crate) struct Bridge {
    inner: Arc<BridgeInner>,
}

impl Bridge {
    fn new(senders: Vec<mpsc::Sender<RequestMessage>>) -> Self {
        debug_assert!(!senders.is_empty());

        Self {
            inner: Arc::new(BridgeInner {
                senders,
                next_worker: AtomicUsize::new(0),
            }),
        }
    }

    /// Forwards a request to an execution thread using round-robin distribution.
    pub(crate) async fn send(
        &self,
        parts: Parts,
        body: mpsc::Receiver<BodyFrame>,
    ) -> io::Result<ResponseMessage> {
        let index =
            self.inner.next_worker.fetch_add(1, Ordering::Relaxed) % self.inner.senders.len();

        let (response_sender, response_receiver) = oneshot::channel();

        self.inner.senders[index]
            .send(RequestMessage {
                parts,
                body,
                response: response_sender,
            })
            .await
            .map_err(|_| io::Error::other("Uniroute execution thread is unavailable"))?;

        response_receiver
            .await
            .map_err(|_| io::Error::other("Uniroute execution thread dropped the response"))?
    }
}

// -------------------- Execution Pool --------------------

/// Owns the Uniroute execution threads and their communication channels.
///
/// Depending on the router configuration, these threads execute either
/// worker-local `WorkerRouter` instances or the `Router` directly.
pub(crate) struct WorkerPool {
    bridge: Bridge,
    shutdown_senders: Vec<oneshot::Sender<()>>,
    threads: Vec<thread::JoinHandle<()>>,
}

impl WorkerPool {
    /// Starts the Uniroute execution threads.
    ///
    /// When workers are enabled, each thread receives its own `WorkerRouter`.
    /// When workers are disabled, one thread executes the `Router` directly.
    pub(crate) fn new(router: Router, worker_count: usize) -> io::Result<Self> {
        if worker_count == 0 {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "Uniroute worker count must be greater than zero",
            ));
        }

        let direct = !router.inner.workers_enabled;

        if direct {
            return Err(io::Error::other(UnirouteError::WorkerExecutionDisabled));
        }

        let execution_count = if direct { 1 } else { worker_count };

        let router = Arc::new(router);

        // ----- Channels
        let mut senders = Vec::with_capacity(execution_count);
        let mut receivers = Vec::with_capacity(execution_count);

        for _ in 0..execution_count {
            let (sender, receiver) = mpsc::channel(REQUEST_QUEUE_CAPACITY);

            senders.push(sender);
            receivers.push(receiver);
        }

        // ----- Runtimes
        let mut runtimes = Vec::with_capacity(execution_count);

        for _ in 0..execution_count {
            let runtime = Builder::new_current_thread().enable_all().build()?;

            runtimes.push(runtime);
        }

        // ----- Execution Threads
        let mut shutdown_senders = Vec::with_capacity(execution_count);
        let mut threads = Vec::with_capacity(execution_count);

        for (index, (receiver, runtime)) in receivers.into_iter().zip(runtimes).enumerate() {
            let (shutdown_sender, shutdown_receiver) = oneshot::channel();
            let router = Arc::clone(&router);
            let direct = direct;

            let thread = thread::Builder::new()
                .name(format!("uniroute-execution-{index}"))
                .spawn(move || {
                    let execution = if direct {
                        ExecutionRouter::Direct((*router).clone())
                    } else {
                        ExecutionRouter::Worker(
                            router.worker().expect("worker configuration was validated"),
                        )
                    };

                    let execution = Rc::new(execution);
                    let local = tokio::task::LocalSet::new();

                    local.block_on(
                        &runtime,
                        worker_loop(execution, receiver, Some(shutdown_receiver)),
                    );
                });

            match thread {
                Ok(thread) => {
                    shutdown_senders.push(shutdown_sender);
                    threads.push(thread);
                }
                Err(error) => {
                    for sender in shutdown_senders.drain(..) {
                        let _ = sender.send(());
                    }

                    for thread in threads.drain(..) {
                        let _ = thread.join();
                    }

                    return Err(error);
                }
            }
        }

        Ok(Self {
            bridge: Bridge::new(senders),
            shutdown_senders,
            threads,
        })
    }

    pub(crate) fn bridge(&self) -> Bridge {
        self.bridge.clone()
    }

    /// Signals all execution threads to finish active requests and joins them.
    pub(crate) async fn shutdown(self) {
        let Self {
            bridge: _,
            shutdown_senders,
            threads,
        } = self;

        for sender in shutdown_senders {
            let _ = sender.send(());
        }

        let _ = tokio::task::spawn_blocking(move || {
            for thread in threads {
                let _ = thread.join();
            }
        })
        .await;
    }
}

// -------------------- Request Processing --------------------

async fn process_request(execution: Rc<ExecutionRouter>, request: RequestMessage) {
    let RequestMessage {
        parts,
        body,
        mut response,
    } = request;

    // ----- Request Body
    let body_stream = stream::unfold(body, |mut receiver| async move {
        receiver.recv().await.map(|frame| {
            let frame = frame.map_err(|error| UnirouteError::Body(Box::new(error)));
            (frame, receiver)
        })
    });

    let payload: Payload = Box::pin(StreamBody::new(body_stream));

    // ----- Execute Request
    let result = tokio::select! {
        result = execution.handle(parts, payload) => result,
        _ = response.closed() => return,
    };

    let uniroute_response = match result {
        Ok(Some(response)) => response,
        Ok(None) => HttpResponse::NotFound().finish(),
        Err(error) => {
            let _ = response.send(Err(io::Error::other(error)));
            return;
        }
    };

    // ----- Response Body
    let (parts, mut body) = uniroute_response.into_inner().into_parts();
    let (body_sender, body_receiver) = mpsc::channel(BODY_CHANNEL_CAPACITY);

    // ----- Send Response
    if response
        .send(Ok(ResponseMessage {
            parts,
            body: body_receiver,
        }))
        .is_err()
    {
        return;
    }

    // ----- Stream Response
    while let Some(frame) = body.frame().await {
        let frame = frame.map_err(io::Error::other);

        if body_sender.send(frame).await.is_err() {
            break;
        }
    }
}

// -------------------- Execution Loop --------------------

pub(crate) async fn worker_loop(
    execution: Rc<ExecutionRouter>,
    mut receiver: mpsc::Receiver<RequestMessage>,
    shutdown: Option<oneshot::Receiver<()>>,
) {
    let mut tasks = JoinSet::new();
    let mut shutdown = shutdown;

    loop {
        tokio::select! {
            _ = async {
                match shutdown.as_mut() {
                    Some(shutdown) => {
                        let _ = shutdown.await;
                    }
                    None => std::future::pending().await,
                }
            } => {
                receiver.close();

                while let Some(request) = receiver.recv().await {
                    tasks.spawn_local(
                        process_request(Rc::clone(&execution), request)
                    );
                }

                break;
            }

            Some(request) = receiver.recv() => {
                tasks.spawn_local(
                    process_request(Rc::clone(&execution), request)
                );
            }

            Some(_) = tasks.join_next(), if !tasks.is_empty() => {}

            else => break,
        }
    }

    while tasks.join_next().await.is_some() {}
}
