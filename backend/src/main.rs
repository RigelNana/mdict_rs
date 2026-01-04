//! MDict Server - A high-performance dictionary server written in Rust
//! 
//! This server provides a REST API for querying MDict dictionaries (.mdx/.mdd files)
//! with a React frontend.

use std::net::SocketAddr;
use std::sync::Arc;

use axum::Router;
use tower_http::cors::{Any, CorsLayer};
use tower_http::compression::CompressionLayer;
use tower_http::trace::TraceLayer;
use tower_http::services::{ServeDir, ServeFile};
use tracing_subscriber::{layer::SubscriberExt, util::SubscriberInitExt};

mod api;
mod config;
mod core;
mod db;
mod error;
mod service;
mod state;

use config::AppConfig;
use state::AppState;

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    // Initialize tracing
    tracing_subscriber::registry()
        .with(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| "mdict_server=debug,tower_http=debug".into()),
        )
        .with(tracing_subscriber::fmt::layer())
        .init();

    // Load configuration
    let config = AppConfig::load()?;
    tracing::info!("Loaded configuration: {:?}", config);

    // Initialize application state
    let state = AppState::new(&config).await?;
    let state = Arc::new(state);

    tracing::info!(
        "Loaded {} dictionaries from {}",
        state.dict_service.dict_count(),
        config.mdict_dir.display()
    );

    // Setup frontend static file serving
    // In production, frontend is at ./frontend/dist
    // In development, frontend runs separately on vite dev server
    let frontend_dir = std::path::Path::new("frontend/dist");
    let serve_frontend = frontend_dir.exists();
    
    if serve_frontend {
        tracing::info!("Serving frontend from {:?}", frontend_dir);
    } else {
        tracing::info!("Frontend directory not found, API-only mode");
    }

    // Build router
    let api_router = Router::new()
        .nest("/api", api::router())
        .with_state(state);

    let app = if serve_frontend {
        // Serve frontend with SPA fallback
        let serve_dir = ServeDir::new(frontend_dir)
            .not_found_service(ServeFile::new(frontend_dir.join("index.html")));
        
        api_router
            .fallback_service(serve_dir)
            .layer(CompressionLayer::new())
            .layer(
                CorsLayer::new()
                    .allow_origin(Any)
                    .allow_methods(Any)
                    .allow_headers(Any),
            )
            .layer(TraceLayer::new_for_http())
    } else {
        // API-only mode (for development)
        api_router
            .layer(CompressionLayer::new())
            .layer(
                CorsLayer::new()
                    .allow_origin(Any)
                    .allow_methods(Any)
                    .allow_headers(Any),
            )
            .layer(TraceLayer::new_for_http())
    };

    // Start server
    let addr = SocketAddr::from(([0, 0, 0, 0], config.port));
    tracing::info!("🚀 Server listening on http://{}", addr);

    let listener = tokio::net::TcpListener::bind(addr).await?;
    axum::serve(listener, app).await?;

    Ok(())
}
