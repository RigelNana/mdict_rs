//! Service layer module

pub mod dict_service;
pub mod history_service;
pub mod search_service;

pub use dict_service::DictService;
pub use history_service::HistoryService;
pub use search_service::SearchService;
