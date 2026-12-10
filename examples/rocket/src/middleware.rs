use uniroute::{header::HeaderValue, HttpRequest, HttpResponse, Next, Payload, UnirouteError};

// -------- Logger

pub async fn logger(
    request: HttpRequest,
    payload: Payload,
    next: Next,
) -> Result<HttpResponse, UnirouteError> {
    println!("--> {} {}", request.method(), request.path());

    let response = next.call(request, payload).await?;

    println!("<-- {}", response.status());

    Ok(response)
}

// -------- API Key

pub async fn api_key(
    request: HttpRequest,
    payload: Payload,
    next: Next,
) -> Result<HttpResponse, UnirouteError> {
    let authorized = request
        .headers()
        .get("x-api-key")
        .and_then(|value| value.to_str().ok())
        == Some("secret");

    if !authorized {
        return Ok(HttpResponse::Unauthorized().body("Missing or invalid API key"));
    }

    next.call(request, payload).await
}

// -------- Response Header

pub async fn response_header(
    request: HttpRequest,
    payload: Payload,
    next: Next,
) -> Result<HttpResponse, UnirouteError> {
    let mut response = next.call(request, payload).await?;

    response
        .headers_mut()
        .insert("x-powered-by", HeaderValue::from_static("Uniroute"));

    Ok(response)
}
