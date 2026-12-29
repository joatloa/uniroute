use std::sync::mpsc;

use actix_web::{App, HttpServer, dev::ServerHandle, rt::System, web};
use uniroute::{Router, adapters::actix_adapter};

// -------------------- Server --------------------

struct Server {
    port: u16,
    handle: ServerHandle,
}

impl Server {
    async fn stop(self) {
        self.handle.stop(false).await;
    }
}

/// Actix needs its own runtime, so the server gets a thread.
async fn start(router: Router) -> Server {
    let (sender, receiver) = mpsc::channel();

    std::thread::spawn(move || {
        System::new().block_on(async move {
            let router = web::Data::new(router);
            let server = HttpServer::new(move || {
                App::new()
                    .app_data(router.clone())
                    .default_service(web::to(actix_adapter::handler))
            })
            .workers(1)
            .disable_signals()
            .bind(("127.0.0.1", 0))
            .unwrap();
            let port = server.addrs()[0].port();
            let server = server.run();

            sender.send((port, server.handle())).unwrap();
            server.await.unwrap();
        });
    });

    let (port, handle) = receiver.recv().unwrap();
    Server { port, handle }
}

// -------------------- Tests --------------------

adapter_tests!(3_000_000);
