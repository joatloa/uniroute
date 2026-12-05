# Uniroute Refactoring Plan

## Goals

Establish a consistent, documented, backend-independent core for
Uniroute while preserving the ergonomic experience that makes Actix
pleasant to use.

The refactor should prioritize:

1.  Actix-inspired request and response ergonomics.
2.  A small framework-independent core with thin Actix, Axum, and Rocket
    adapters.
3.  Explicit ownership, dynamic dispatch, and trait bounds.
4.  A stable endpoint model that can later power middleware, route
    introspection, and OpenAPI generation.
5.  Documentation and tests as features are implemented, not as a final
    cleanup task.

Avoid implementing speculative features before the underlying
abstractions are clear.

------------------------------------------------------------------------

## Design principles

-   Keep framework-independent functionality in the core.
-   Keep adapters thin and responsible for translating
    framework-specific requests, payloads, responses, and errors.
-   Require `Send`, `Sync`, and `'static` only where ownership, storage,
    or a framework integration genuinely requires them.
-   Distinguish objects stored for the lifetime of the router from
    request-local values and futures.
-   Use `Box<dyn ...>` only where dynamic dispatch or type erasure is
    actually needed.
-   Avoid unnecessary clones, allocations, and conversions, especially
    for request data and streaming bodies.
-   Prefer a small number of consistent traits over overlapping
    abstractions.
-   Document every public type, trait, and method.
-   Add tests alongside each feature.
-   Preserve streaming request and response bodies; do not buffer them
    unless an extractor explicitly needs the complete body.
-   Keep endpoint metadata separate from handler implementation details.

------------------------------------------------------------------------

# Phase 1 --- Core foundations

## 1. Error handling

Introduce a central public `Error` type and a public `Result<T>` alias.

Initial error categories to consider:

-   HTTP construction errors.
-   Request-body errors.
-   Handler errors.
-   Extractor errors.
-   Internal framework errors.

Use `thiserror` to derive `Debug`, `Display`, and `std::error::Error`
implementations.

Important decisions:

-   Avoid duplicate `#[from]` implementations for the same source type.
    For example, request and response builder errors both use
    `http::Error`, so they cannot each independently derive the same
    `From<http::Error>` implementation.
-   Preserve underlying error sources.
-   Keep `BoxError` an implementation detail where possible.
-   Define how errors from extractors and handlers become HTTP
    responses.
-   Keep framework execution errors distinct from application errors
    that intentionally represent HTTP responses.
-   Introduce a dedicated `ResponseError`-style trait if it proves
    useful for application errors.

## 2. Request extensions and application data

Separate the concepts currently represented by two `Extensions` maps.

### Request extensions

-   Belong to an individual request.
-   May be request-local.
-   Should not automatically require `Send + Sync` if the execution
    model does not require it.
-   Should support inserting, retrieving, mutating, and removing typed
    values.

### Application data

-   Belongs to the application/router.
-   Is shared across requests.
-   Must satisfy the thread-safety requirements of the chosen adapter
    and runtime.
-   Should provide typed access through an API such as
    `app_data::<T>()`.

Review the custom `NoOpHasher` implementation. Keep it only if
benchmarks justify the added complexity; otherwise prefer a standard map
implementation.

Do not force request-local data to meet application-wide thread-safety
requirements.

## 3. Introduce `HttpRequest`

Create a Uniroute request abstraction inspired by Actix.

Potential API:

``` rust
request.method()
request.uri()
request.path()
request.query_string()
request.headers()
request.version()
request.match_info()
request.extensions()
request.app_data::<T>()
```

The request abstraction should expose request metadata, route
information, request extensions, and application data without forcing
extractors to receive several unrelated parameters.

Keep the request payload separate because body extraction consumes it.

Refactor the extractor interface towards:

``` rust
pub trait FromRequest: Sized {
    type Error;
    type Future: Future<Output = Result<Self, Self::Error>>;

    fn from_request(
        request: &HttpRequest,
        payload: &mut Payload,
    ) -> Self::Future;
}
```

The exact ownership and sharing model for `HttpRequest` still needs to
be decided. Prefer cheap access to shared request state rather than
cloning all headers and metadata.

## 4. Introduce Actix-inspired `HttpResponse`

This is the highest-priority public API improvement.

Do not require users to construct `http::Response` with
`Response::builder()` for ordinary responses. Keep `http::Response` and
`http_body` as possible internal representations, but provide a pleasant
Uniroute wrapper.

Target ergonomics:

``` rust
async fn hello() -> HttpResponse {
    HttpResponse::Ok().body("Hello from Uniroute!")
}

async fn create_user() -> HttpResponse {
    HttpResponse::Created().json(serde_json::json!({
        "message": "User created!"
    }))
}

async fn not_found() -> HttpResponse {
    HttpResponse::NotFound().finish()
}
```

Features to consider:

-   Status constructors such as `Ok()`, `Created()`, `BadRequest()`, and
    `NotFound()`.
-   `.body()` for ordinary bodies.
-   `.json()` for JSON serialization.
-   `.finish()` for empty responses.
-   `.insert_header()` and `.append_header()`.
-   `.content_type()`.
-   `.status()`.
-   Access to the underlying HTTP response when necessary.
-   Custom response bodies.
-   Streaming response bodies.

Decide whether to follow Actix's familiar PascalCase status constructors
or use idiomatic Rust lowercase names. Favor the familiar Actix API if
that is the desired user experience.

## 5. Responder API

Review and likely rename `ToResponse` to `Responder` if the trait's
responsibilities align with Actix's terminology.

The responder abstraction should:

-   Convert handler return values into Uniroute responses.
-   Support `HttpResponse`.
-   Support common text and byte values.
-   Support `Option<T>` and `Result<T, E>` with clearly documented
    behavior.
-   Support custom response bodies and streaming.
-   Work consistently with the central error model.

Keep response conversion separate from error-to-response conversion. An
application error may need a dedicated `ResponseError`-style
implementation.

------------------------------------------------------------------------

# Phase 2 --- Endpoint and router

## 6. Endpoint model

Keep the existing `Endpoint` as the foundation. It should become a
stable representation of route metadata that can be inspected
independently of the handler.

Separate endpoint metadata from handler implementation details.

Expand endpoint configuration over time to support:

-   One or multiple HTTP methods.
-   Route names.
-   Guards and matching conditions.
-   Endpoint-specific middleware.
-   Summary and description.
-   Tags.
-   Operation ID.
-   Deprecation metadata.
-   Security metadata.
-   Parameter metadata for path, query, header, and cookie parameters.

Do not implement all metadata fields immediately. Establish an
extensible design without speculative complexity.

### Multiple methods

Support multiple methods on one endpoint, for example:

``` rust
Endpoint::path("/users")
    .methods([Method::GET, Method::POST])
    .handler(handler)
```

### Routing behavior

Distinguish:

-   `404 Not Found`: no matching path.
-   `405 Method Not Allowed`: path exists, but the requested method is
    not registered.

Also:

-   Detect duplicate method registrations rather than silently
    overwriting them.
-   Preserve matched route parameters in `HttpRequest`.
-   Add route introspection.
-   Test conflicting parameterized routes and document `matchit`
    matching behavior.
-   Keep `matchit`; do not replace it with a custom router without a
    demonstrated need.

## 7. Router cleanup

-   Implement `Default` if appropriate.
-   Remove duplicated registration logic between `endpoint()` and
    `extend_endpoints()`.
-   Centralize route registration and validation.
-   Define duplicate-route behavior.
-   Define how route matching and method matching interact.
-   Keep endpoint metadata accessible for introspection and future
    OpenAPI generation.

------------------------------------------------------------------------

# Phase 3 --- Handler system

## 8. Simplify handler type erasure

Keep the generic `Handler<Args>` trait if it continues to provide useful
argument inference and support for async functions with different
arities.

The router must store heterogeneous handlers, so some form of type
erasure or dynamic dispatch is required.

Review the current structure:

-   `Handler`
-   `ErasedHandler`
-   `HandlerAdapter`

Investigate removing `HandlerAdapter` and implementing the erased trait
directly for compatible handler types, or storing an erased closure.

Avoid blanket implementations if they create coherence problems or make
future extension difficult.

Review every trait bound independently:

  -----------------------------------------------------------------------
  Bound                               Review
  ----------------------------------- -----------------------------------
  `Clone` on `Handler`                Remove unless handlers genuinely
                                      need to be cloned.

  `'static` on `Handler`              Likely needed when handlers are
                                      owned by the router; verify the
                                      exact storage boundary.

  `Send + Sync` on stored handlers    Retain only if required by the
                                      router's cross-thread sharing
                                      contract.

  `'static` on extracted arguments    Investigate; request-local
                                      arguments may not need it.

  `'static` on responder output       Investigate independently.

  `Send` on handler futures           Do not require unless the
                                      adapter/runtime needs it.
  -----------------------------------------------------------------------

Do not impose `Send` on extracted arguments merely because the router
itself is shared across threads.

Clearly distinguish bounds required for stored objects from bounds
required for request-local execution.

------------------------------------------------------------------------

# Phase 4 --- Middleware

## 9. Replace request/response hooks with middleware

The current `on_request` and `on_response` hooks are useful lifecycle
callbacks but are not a complete middleware abstraction.

Introduce middleware that can wrap request processing.

Target capabilities:

-   Before-request execution.
-   After-response execution.
-   Short-circuiting with a response.
-   Request modification.
-   Response modification.
-   Error handling.
-   Async execution.
-   Global middleware.
-   Endpoint-specific middleware.

Illustrative API:

``` rust
async fn logging(
    request: HttpRequest,
    next: Next,
) -> Result<HttpResponse> {
    println!("Incoming request");

    let response = next.run(request).await?;

    println!("Outgoing response");

    Ok(response)
}
```

Define and document execution order before implementation.

Initial conceptual pipeline:

``` text
Request
  |
Global middleware
  |
Route matching
  |
Endpoint middleware
  |
Extractors
  |
Handler
  |
Endpoint middleware
  |
Global middleware
  |
Response
```

The exact ordering, error propagation, and request ownership semantics
must be designed explicitly.

Do not adopt the entire Tower service abstraction unless a concrete
requirement justifies it.

Once middleware replaces the hooks, remove or deprecate the old hook
API.

------------------------------------------------------------------------

# Phase 5 --- Extractors and responders

## 10. Extractor API cleanup

Review the extractor trait and standardize naming and behavior.

Potential names:

  Current            Proposed
  ------------------ ----------------
  `Extract`          `FromRequest`
  `JsonBody<T>`      `Json<T>`
  `QueryParams<T>`   `Query<T>`
  `PathParams<T>`    `Path<T>`
  `Extension<T>`     `Extension<T>`
  `AppData<T>`       `Data<T>`

Document:

-   What happens when JSON deserialization fails.
-   What happens when a requested extension or application value is
    missing.
-   What happens when multiple extractors consume the body.
-   Whether extractors can borrow from request data.
-   How optional extractors behave.
-   How extractor errors are converted into HTTP responses.
-   The order in which tuple extractors are initialized and polled.

Review `Option<T>` and `Result<T, E>` extractor implementations
carefully. Document exactly which errors they absorb or expose.

Ensure there is a clear policy for body-consuming extractors. A request
body should not accidentally be consumed by multiple extractors.

## 11. Common responders

Add common responder implementations as part of the `Responder` API:

-   Text.
-   Strings.
-   Bytes.
-   JSON.
-   Empty responses.
-   `Option<T>`.
-   `Result<T, E>`.
-   Custom and streaming bodies.

Avoid introducing separate abstractions that duplicate the
responsibilities of `HttpResponse` or `Responder`.

------------------------------------------------------------------------

# Phase 6 --- Adapters

## 12. Actix adapter

Treat the Actix adapter as the reference integration.

Keep it responsible for:

1.  Converting the Actix request.
2.  Converting the request payload.
3.  Executing the Uniroute router.
4.  Converting the Uniroute response.
5.  Translating errors into Actix errors.

Separate these concerns into small internal functions or modules where
that improves clarity.

Verify:

-   Request headers are preserved.
-   Duplicate response headers are preserved.
-   Streaming bodies remain streaming.
-   Body errors preserve their sources where possible.
-   HTTP versions are not silently downgraded.
-   Adapter errors are not all blindly converted into internal server
    errors.
-   Request and response conversions are tested.

## 13. Axum and Rocket adapters

After the core API and Actix adapter stabilize:

-   Implement an Axum adapter.
-   Implement a Rocket adapter.
-   Keep framework-specific types out of the core public API.
-   Reuse the same core request, response, payload, and error
    abstractions.
-   Test behavior parity across adapters.

Do not build all adapters before the core API is stable.

------------------------------------------------------------------------

# Phase 7 --- Documentation, testing, and quality

## 14. Documentation

Document every public:

-   Module.
-   Struct and enum.
-   Trait.
-   Associated type.
-   Function and method.
-   Public field.
-   Feature flag.

Documentation should explain behavior and constraints, not merely
restate names.

Include examples for:

-   Creating a router.
-   Registering endpoints.
-   Defining handlers.
-   Returning responses.
-   Extracting request data.
-   Using application data.
-   Writing middleware.
-   Using each adapter.

Use doctests where practical.

## 15. Tests

Add tests alongside each refactor.

Important test areas:

-   Error conversion and source preservation.
-   Request and response construction.
-   Responder behavior.
-   JSON serialization and deserialization.
-   Path and query extraction.
-   Missing extensions and application data.
-   Optional and result extractors.
-   Multiple body-consuming extractors.
-   Tuple extraction and polling.
-   Route registration and duplicate detection.
-   Multiple methods on one path.
-   404 and 405 behavior.
-   Parameterized route matching.
-   Middleware ordering and short-circuiting.
-   Streaming request and response bodies.
-   Adapter request/response conversion.
-   Router `Send + Sync` guarantees where required.

Use compile-time assertions for thread-safety contracts, but do not make
the entire core more restrictive than the supported adapters require.

## 16. Performance and bounds review

As part of the refactor, inspect:

-   Unnecessary `Send`, `Sync`, and `'static` bounds.
-   Unnecessary `Clone` bounds.
-   Unnecessary boxing and dynamic dispatch.
-   Unnecessary allocations and request metadata cloning.
-   Body buffering versus streaming.
-   Route lookup and endpoint storage.
-   The custom `NoOpHasher`.

Benchmark optimizations before retaining complexity solely for presumed
performance benefits.

------------------------------------------------------------------------

# Future capabilities

## 17. OpenAPI generation

Use the endpoint metadata as the foundation for OpenAPI support.

The endpoint representation should eventually expose enough information
to generate:

-   Paths and operations.
-   HTTP methods.
-   Operation IDs.
-   Summaries and descriptions.
-   Tags.
-   Path and query parameters.
-   Request bodies.
-   Response schemas.
-   Deprecation information.
-   Security requirements.

Keep OpenAPI-specific metadata optional and separate from runtime
handler internals.

## 18. Additional framework features

Potential future additions, after the core is stable:

-   More extractors.
-   More responders.
-   Guards.
-   Route groups and scopes.
-   Nested routers.
-   Authentication and authorization helpers.
-   Cookie support.
-   Multipart support.
-   WebSocket support, if in scope.
-   Additional middleware utilities.

These are not part of the initial refactoring milestone.

------------------------------------------------------------------------

# Implementation order

The recommended order is:

1.  **Central error and result types.**
2.  **Separate request extensions and application data.**
3.  **Introduce `HttpRequest`.**
4.  **Introduce Actix-inspired `HttpResponse`.**
5.  **Standardize `Responder` and extractor interfaces.**
6.  **Refactor handler type erasure and review bounds.**
7.  **Redesign endpoint options and route registration.**
8.  **Implement correct 404/405 behavior and route introspection.**
9.  **Design and implement middleware.**
10. **Clean up and test the Actix adapter.**
11. **Complete public documentation and integration tests.**
12. **Add OpenAPI generation.**
13. **Add Axum and Rocket adapters.**

The sequence can be adjusted when implementation reveals dependencies,
but avoid building middleware or OpenAPI on top of request, response,
and endpoint abstractions that are still changing.

------------------------------------------------------------------------

# Decisions to settle before implementation

These are the main design questions that should be resolved as the
corresponding phase begins:

1.  Should `HttpResponse` follow Actix's exact status constructor
    naming, such as `HttpResponse::Ok()`, or use lowercase constructors?
2.  Should `HttpRequest` own request metadata, wrap shared state, or use
    a hybrid model?
3.  Should request extensions support non-`Send` and non-`Sync` values
    independently of application data?
4.  What is the exact error-to-response contract for extractors,
    handlers, and application errors?
5.  What middleware ownership and execution model best fits the core
    without forcing Tower's architecture?
6.  Should endpoint methods be configured through `.method()` and
    `.methods()`, and how should duplicate registrations behave?
7.  Which handler and future bounds are actually required by the core
    versus individual adapters?

------------------------------------------------------------------------

## Definition of done for this refactoring milestone

The milestone is complete when:

-   Users can write handlers with Actix-like request and response
    ergonomics.
-   The core exposes a coherent request, response, error, extractor,
    responder, endpoint, and router API.
-   Middleware has a documented and tested execution model.
-   Endpoint metadata can be inspected independently of handler
    internals.
-   The Actix adapter works with the refactored API and preserves
    streaming.
-   Public APIs are documented.
-   Core behavior has meaningful unit and integration test coverage.
-   Every `Send`, `Sync`, `'static`, clone, allocation, and type-erasure
    boundary has an explicit reason.
-   The design is ready to support OpenAPI and additional adapters
    without requiring another foundational redesign.
