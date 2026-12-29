use std::sync::Arc;

use uniroute::{HttpRequest, Router, test};

use crate::support::inspect;

// -------------------- Extensions --------------------

#[tokio::test]
async fn extensions_are_shared_by_clones() {
    // ----- Execute Request
    let value = inspect(test::TestRequest::get().extension(1_u32), |request| {
        let clone: HttpRequest = request.clone();
        assert_eq!(clone.extension::<u32>(), Some(1));

        clone.extensions_mut().insert(2_u32);
        assert!(request.extension::<String>().is_none());
        request.extensions().get::<u32>().unwrap().to_string()
    })
    .await;

    // ----- Verify Value
    assert_eq!(value, "2");
}

// -------------------- Application Data --------------------

#[tokio::test]
async fn app_data_can_be_borrowed_or_shared() {
    // ----- Setup
    let mut router = Router::new().on_request(|request, _| async move {
        let shared: Arc<String> = request.app_data_arc().unwrap();
        assert_eq!(request.app_data::<String>(), Some(&*shared));
        assert!(request.app_data::<u32>().is_none());
        assert!(request.app_data_arc::<u32>().is_none());
        uniroute::OnRequest::response(shared.as_str())
    });

    // ----- Register Data
    router
        .add_app_data("replaced".to_owned())
        .add_app_data("data".to_owned());

    // ----- Verify Data
    let body = test::call_and_read_body(&router, test::TestRequest::get()).await;
    assert_eq!(body.unwrap(), "data");
    assert_eq!(router.get_app_data::<String>().unwrap(), "data");
    assert!(router.get_app_data::<u32>().is_none());
}
