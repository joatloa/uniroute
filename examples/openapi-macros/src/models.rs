#![allow(dead_code)]

use uniroute::ToSchema;

// -------------------- Models --------------------

#[derive(Clone, ToSchema)]
pub struct Todo {
    pub id: u32,
    pub title: String,
    pub completed: bool,
}

// -------------------- Responses --------------------

#[derive(ToSchema)]
pub struct HealthResponse {
    pub status: String,
    pub app: String,
    pub version: String,
}

#[derive(ToSchema)]
pub struct ErrorResponse {
    pub error: String,
}
