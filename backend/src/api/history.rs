//! History API routes

use std::sync::Arc;

use axum::{
    extract::{Path, Query, State},
    http::{header, StatusCode},
    response::{IntoResponse, Json},
    routing::{delete, get},
    Router,
};
use serde::Deserialize;

use crate::error::Result;
use crate::service::history_service::HistoryEntry;
use crate::state::AppState;

/// Build history router
pub fn router() -> Router<Arc<AppState>> {
    Router::new()
        .route("/history", get(get_history).delete(clear_history))
        .route("/history/:word", delete(delete_history_entry))
        .route("/history/export", get(export_history))
}

/// Query parameters for history
#[derive(Debug, Deserialize)]
pub struct HistoryQuery {
    #[serde(default = "default_limit")]
    pub limit: usize,
}

fn default_limit() -> usize {
    500
}

/// Get recent history
async fn get_history(
    State(state): State<Arc<AppState>>,
    Query(query): Query<HistoryQuery>,
) -> Result<Json<Vec<HistoryEntry>>> {
    let history = state.history_service.get_recent(query.limit)?;
    Ok(Json(history))
}

/// Clear all history
async fn clear_history(
    State(state): State<Arc<AppState>>,
) -> Result<StatusCode> {
    state.history_service.clear()?;
    Ok(StatusCode::NO_CONTENT)
}

/// Delete a specific history entry
async fn delete_history_entry(
    State(state): State<Arc<AppState>>,
    Path(word): Path<String>,
) -> Result<StatusCode> {
    state.history_service.delete(&word)?;
    Ok(StatusCode::NO_CONTENT)
}

/// Export history as CSV
async fn export_history(
    State(state): State<Arc<AppState>>,
) -> Result<impl IntoResponse> {
    let csv = state.history_service.export_csv()?;
    
    Ok((
        [
            (header::CONTENT_TYPE, "text/csv; charset=utf-8"),
            (header::CONTENT_DISPOSITION, "attachment; filename=\"history.csv\""),
        ],
        csv,
    ))
}
