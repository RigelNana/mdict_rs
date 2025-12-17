//! Dictionary API routes

use std::sync::Arc;

use axum::{
    body::Body,
    extract::{Path, State},
    http::{header, Response, StatusCode},
    response::{IntoResponse, Json},
    routing::get,
    Router,
};
use serde::Serialize;

use crate::error::{AppError, Result};
use crate::service::dict_service::DictInfo;
use crate::service::search_service::DictResult;
use crate::state::AppState;

/// Build dictionary router
pub fn router() -> Router<Arc<AppState>> {
    Router::new()
        .route("/dictionaries", get(list_dictionaries))
        .route("/dict/:uuid", get(get_dictionary))
        .route("/dict/:uuid/lookup/:word", get(lookup_word))
        .route("/dict/:uuid/resource/*path", get(get_resource))
}

/// List all dictionaries
async fn list_dictionaries(
    State(state): State<Arc<AppState>>,
) -> Json<Vec<DictInfo>> {
    let dictionaries = state.dict_service.list_dictionaries();
    Json(dictionaries)
}

/// Dictionary detail response
#[derive(Debug, Serialize)]
pub struct DictDetailResponse {
    pub uuid: String,
    pub title: String,
    pub description: String,
    pub enabled: bool,
}

/// Get dictionary info
async fn get_dictionary(
    State(state): State<Arc<AppState>>,
    Path(uuid): Path<String>,
) -> Result<Json<DictDetailResponse>> {
    let dict = state.dict_service.get_dictionary(&uuid)
        .ok_or_else(|| AppError::DictNotFound(uuid.clone()))?;

    Ok(Json(DictDetailResponse {
        uuid,
        title: dict.title.clone(),
        description: dict.description.clone(),
        enabled: dict.enabled,
    }))
}

/// Lookup a word in a specific dictionary
async fn lookup_word(
    State(state): State<Arc<AppState>>,
    Path((uuid, word)): Path<(String, String)>,
) -> Result<Json<Option<DictResult>>> {
    let result = state.search_service.search_dict(&uuid, &word);
    Ok(Json(result))
}

/// Get a resource from a dictionary
async fn get_resource(
    State(state): State<Arc<AppState>>,
    Path((uuid, path)): Path<(String, String)>,
) -> impl IntoResponse {
    match state.dict_service.get_resource(&uuid, &path) {
        Ok(Some(data)) => {
            // Determine content type from extension
            let content_type = guess_content_type(&path);
            
            Response::builder()
                .status(StatusCode::OK)
                .header(header::CONTENT_TYPE, content_type)
                .header(header::CACHE_CONTROL, "max-age=86400")
                .header(header::ACCESS_CONTROL_ALLOW_ORIGIN, "*")
                .body(Body::from(data))
                .unwrap()
        }
        Ok(None) => {
            Response::builder()
                .status(StatusCode::NOT_FOUND)
                .body(Body::from("Resource not found"))
                .unwrap()
        }
        Err(_) => {
            Response::builder()
                .status(StatusCode::INTERNAL_SERVER_ERROR)
                .body(Body::from("Error loading resource"))
                .unwrap()
        }
    }
}

/// Guess content type from file extension
fn guess_content_type(path: &str) -> &'static str {
    let ext = path.rsplit('.').next().unwrap_or("").to_lowercase();
    
    match ext.as_str() {
        "html" | "htm" => "text/html; charset=utf-8",
        "css" => "text/css; charset=utf-8",
        "js" => "application/javascript; charset=utf-8",
        "json" => "application/json; charset=utf-8",
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "gif" => "image/gif",
        "svg" => "image/svg+xml",
        "ico" => "image/x-icon",
        "webp" => "image/webp",
        "mp3" => "audio/mpeg",
        "ogg" => "audio/ogg",
        "wav" => "audio/wav",
        "mp4" => "video/mp4",
        "webm" => "video/webm",
        "woff" => "font/woff",
        "woff2" => "font/woff2",
        "ttf" => "font/ttf",
        "otf" => "font/otf",
        "eot" => "application/vnd.ms-fontobject",
        "xml" => "application/xml",
        "txt" => "text/plain; charset=utf-8",
        _ => "application/octet-stream",
    }
}
