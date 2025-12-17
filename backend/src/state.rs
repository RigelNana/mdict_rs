//! Application state management

use std::sync::Arc;

use crate::config::AppConfig;
use crate::service::{DictService, HistoryService, SearchService};

/// Shared application state
#[derive(Clone)]
pub struct AppState {
    pub config: Arc<AppConfig>,
    pub dict_service: Arc<DictService>,
    pub search_service: Arc<SearchService>,
    pub history_service: Arc<HistoryService>,
}

impl AppState {
    /// Create new application state
    pub async fn new(config: &AppConfig) -> anyhow::Result<Self> {
        // Ensure directories exist
        std::fs::create_dir_all(&config.mdict_dir)?;
        std::fs::create_dir_all(config.get_index_dir())?;

        // Initialize services
        let dict_service = Arc::new(DictService::new(config).await?);
        let search_service = SearchService::new(dict_service.clone());
        let history_service = HistoryService::new(&config.get_app_db_path())?;

        Ok(Self {
            config: Arc::new(config.clone()),
            dict_service,
            search_service: Arc::new(search_service),
            history_service: Arc::new(history_service),
        })
    }
}
