//! Helpers shared by the tests.

use uniroute::{Endpoint, HttpRequest, HttpResponse, Method, OnRequest, Router, StatusCode, test};

// -------------------- Endpoints --------------------

/// An endpoint that answers with its own method and pattern.
pub fn named(method: Method, path: &str) -> Endpoint {
    let name = format!("{method} {path}");
    Endpoint::path(path).method(method).handler(move || {
        let name = name.clone();
        async move { name }
    })
}

// -------------------- Requests --------------------

/// The handler that answers, or the status if none does.
pub async fn answer(router: &Router, method: Method, path: &str) -> String {
    let request = test::TestRequest::default()
        .method(method)
        .uri(path.to_owned());
    let response = test::call_service(router, request).await.unwrap();
    if response.status() != StatusCode::OK {
        return response.status().as_u16().to_string();
    }
    let body = test::read_body(response).await.unwrap();

    String::from_utf8(body.to_vec()).unwrap()
}

/// What `inspect` returns for the request, as the application sees it.
pub async fn inspect(
    request: test::TestRequest,
    inspect: impl Fn(HttpRequest) -> String + Send + Sync + 'static,
) -> String {
    let router = Router::new().on_request(move |request, _| {
        let answer = inspect(request);
        async move { OnRequest::response(answer) }
    });

    text(test::call_service(&router, request).await.unwrap()).await
}

// -------------------- Responses --------------------

/// The body as text.
pub async fn text(response: HttpResponse) -> String {
    let body = test::read_body(response).await.unwrap();

    String::from_utf8(body.to_vec()).unwrap()
}
