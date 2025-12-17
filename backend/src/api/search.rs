//! Search API routes

use std::sync::Arc;

use axum::{
    extract::{Path, Query, State},
    response::Json,
    routing::get,
    Router,
};
use serde::{Deserialize, Serialize};

use crate::error::Result;
use crate::service::search_service::SearchResult;
use crate::state::AppState;

/// Build search router
pub fn router() -> Router<Arc<AppState>> {
    Router::new()
        .route("/search/:word", get(search_all))
        .route("/suggest/:prefix", get(suggest))
}

/// Query parameters for search
#[derive(Debug, Deserialize)]
pub struct SearchQuery {
    /// Add to history
    #[serde(default = "default_true")]
    pub history: bool,
}

fn default_true() -> bool {
    true
}

/// Search all dictionaries
async fn search_all(
    State(state): State<Arc<AppState>>,
    Path(word): Path<String>,
    Query(query): Query<SearchQuery>,
) -> Result<Json<SearchResult>> {
    let result = state.search_service.search_all(&word);

    // Add to history if found and history is enabled
    if query.history && result.found {
        let _ = state.history_service.add(&word);
    }

    Ok(Json(result))
}

/// Suggestion response
#[derive(Debug, Serialize)]
pub struct SuggestResponse {
    pub suggestions: Vec<String>,
}

/// Query parameters for suggestions
#[derive(Debug, Deserialize)]
pub struct SuggestQuery {
    #[serde(default = "default_limit")]
    pub limit: usize,
}

fn default_limit() -> usize {
    20
}

/// Get autocomplete suggestions
async fn suggest(
    State(state): State<Arc<AppState>>,
    Path(prefix): Path<String>,
    Query(query): Query<SuggestQuery>,
) -> Json<SuggestResponse> {
    let suggestions = state.search_service.get_suggestions(&prefix, query.limit);
    Json(SuggestResponse { suggestions })
}
