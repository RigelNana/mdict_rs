//! Application configuration management

use std::path::PathBuf;

use serde::Deserialize;

/// Application configuration
#[derive(Debug, Clone, Deserialize)]
pub struct AppConfig {
    /// Server port
    #[serde(default = "default_port")]
    pub port: u16,

    /// Directory containing MDict files (.mdx, .mdd)
    #[serde(default = "default_mdict_dir")]
    pub mdict_dir: PathBuf,

    /// Directory for index database files
    #[serde(default)]
    pub index_dir: Option<PathBuf>,

    /// Enable resource caching
    #[serde(default = "default_cache_enabled")]
    pub cache_enabled: bool,

    /// Maximum cache size in MB
    #[serde(default = "default_cache_size")]
    pub cache_size_mb: usize,

    /// Application database path
    #[serde(default)]
    pub app_db: Option<PathBuf>,
}

fn default_port() -> u16 {
    5248
}

fn default_mdict_dir() -> PathBuf {
    PathBuf::from("content")
}

fn default_cache_enabled() -> bool {
    true
}

fn default_cache_size() -> usize {
    100
}

impl Default for AppConfig {
    fn default() -> Self {
        Self {
            port: default_port(),
            mdict_dir: default_mdict_dir(),
            index_dir: None,
            cache_enabled: default_cache_enabled(),
            cache_size_mb: default_cache_size(),
            app_db: None,
        }
    }
}

impl AppConfig {
    /// Load configuration from file and environment
    pub fn load() -> anyhow::Result<Self> {
        let config = config::Config::builder()
            // Default values
            .set_default("port", 5248)?
            .set_default("mdict_dir", "content")?
            .set_default("cache_enabled", true)?
            .set_default("cache_size_mb", 100)?
            // Load from config file if exists
            .add_source(
                config::File::with_name("mdict-config")
                    .required(false)
            )
            // Override with environment variables (MDICT_PORT, MDICT_DIR, etc.)
            .add_source(
                config::Environment::with_prefix("MDICT")
                    .separator("_")
            )
            .build()?;

        let app_config: AppConfig = config.try_deserialize()?;
        
        Ok(app_config)
    }

    /// Get the application database path
    pub fn get_app_db_path(&self) -> PathBuf {
        self.app_db.clone().unwrap_or_else(|| {
            // Put app database in index directory to avoid writing to potentially read-only mdict_dir
            self.get_index_dir().join("mdict_app.db")
        })
    }

    /// Get the index directory path
    pub fn get_index_dir(&self) -> PathBuf {
        self.index_dir.clone().unwrap_or_else(|| {
            self.mdict_dir.join(".index")
        })
    }
}
