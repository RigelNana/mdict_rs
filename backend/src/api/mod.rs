//! API routes module

use axum::Router;
use std::sync::Arc;

use crate::state::AppState;

pub mod dictionary;
pub mod history;
pub mod search;

/// Build the API router
pub fn router() -> Router<Arc<AppState>> {
    Router::new()
        .merge(search::router())
        .merge(dictionary::router())
        .merge(history::router())
}
