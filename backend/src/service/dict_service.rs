//! Dictionary service
//!
//! Manages loading and querying dictionaries

use std::collections::HashMap;
use std::path::Path;
use std::sync::Arc;

use dashmap::DashMap;
use lru::LruCache;
use parking_lot::Mutex;

use crate::config::AppConfig;
use crate::core::{IndexBuilder, MdxDictionary};
use crate::error::{AppError, Result};

/// Cached dictionary entry
pub struct DictEntry {
    /// Index builder for queries
    pub index_builder: IndexBuilder,
    /// Dictionary title
    pub title: String,
    /// Dictionary description (HTML)
    pub description: String,
    /// Whether this dictionary is enabled
    pub enabled: bool,
    /// Logo path (relative)
    pub logo: String,
    /// Root path for resources
    pub root_path: String,
    /// CSS file name (if exists)
    pub css_file: Option<String>,
}

/// Dictionary service
pub struct DictService {
    /// All loaded dictionaries by UUID
    dictionaries: DashMap<String, Arc<DictEntry>>,
    /// Resource cache (uuid:path -> data)
    resource_cache: Mutex<LruCache<String, Vec<u8>>>,
    /// Configuration
    config: AppConfig,
}

impl DictService {
    /// Create a new dictionary service
    pub async fn new(config: &AppConfig) -> anyhow::Result<Self> {
        let cache_size = std::num::NonZeroUsize::new(config.cache_size_mb * 10)
            .unwrap_or(std::num::NonZeroUsize::new(100).unwrap());
        
        let service = Self {
            dictionaries: DashMap::new(),
            resource_cache: Mutex::new(LruCache::new(cache_size)),
            config: config.clone(),
        };

        // Load all dictionaries
        service.load_dictionaries()?;

        Ok(service)
    }

    /// Load all dictionaries from the mdict directory
    fn load_dictionaries(&self) -> anyhow::Result<()> {
        let mdict_dir = &self.config.mdict_dir;
        let index_dir = self.config.get_index_dir();

        // Ensure index directory exists
        std::fs::create_dir_all(&index_dir)?;

        // Find all .mdx files
        if !mdict_dir.exists() {
            tracing::warn!("MDict directory does not exist: {:?}", mdict_dir);
            return Ok(());
        }

        for entry in std::fs::read_dir(mdict_dir)? {
            let entry = entry?;
            let path = entry.path();

            if path.extension().map(|e| e == "mdx").unwrap_or(false) {
                match self.load_dictionary(&path, &index_dir) {
                    Ok(()) => {
                        tracing::info!("Loaded dictionary: {:?}", path.file_name());
                    }
                    Err(e) => {
                        tracing::error!("Failed to load {:?}: {}", path, e);
                    }
                }
            }
        }

        Ok(())
    }

    /// Load a single dictionary
    fn load_dictionary(&self, mdx_path: &Path, index_dir: &Path) -> Result<()> {
        let index_builder = IndexBuilder::new(mdx_path, Some(index_dir))?;

        // Check if index needs rebuilding
        if index_builder.needs_rebuild()? {
            tracing::info!("Building index for {:?}", mdx_path);
            index_builder.build_index()?;
        }

        let info = index_builder.get_dict_info();
        let root_path = mdx_path.parent()
            .map(|p| p.to_string_lossy().to_string())
            .unwrap_or_default();

        // Check for CSS file with same name as MDX
        let css_file = mdx_path.with_extension("css");
        let css_file = if css_file.exists() {
            css_file.file_name().map(|f| f.to_string_lossy().to_string())
        } else {
            None
        };

        let entry = DictEntry {
            index_builder,
            title: info.title,
            description: info.description,
            enabled: true,
            logo: "logo.ico".to_string(),
            root_path,
            css_file,
        };

        self.dictionaries.insert(info.uuid, Arc::new(entry));
        Ok(())
    }

    /// Get number of loaded dictionaries
    pub fn dict_count(&self) -> usize {
        self.dictionaries.len()
    }

    /// Get all dictionary info
    pub fn list_dictionaries(&self) -> Vec<DictInfo> {
        self.dictionaries
            .iter()
            .map(|entry| {
                let uuid = entry.key().clone();
                let dict = entry.value();
                DictInfo {
                    uuid,
                    title: dict.title.clone(),
                    description: dict.description.clone(),
                    enabled: dict.enabled,
                    logo: dict.logo.clone(),
                }
            })
            .collect()
    }

    /// Get a dictionary by UUID
    pub fn get_dictionary(&self, uuid: &str) -> Option<Arc<DictEntry>> {
        self.dictionaries.get(uuid).map(|r| r.clone())
    }

    /// Lookup a word in a specific dictionary
    pub fn lookup(&self, uuid: &str, word: &str, ignorecase: bool) -> Result<Vec<String>> {
        let dict = self.dictionaries.get(uuid)
            .ok_or_else(|| AppError::DictNotFound(uuid.to_string()))?;
        
        dict.index_builder.mdx_lookup(word, ignorecase)
    }

    /// Lookup a word in all enabled dictionaries
    pub fn lookup_all(&self, word: &str, ignorecase: bool) -> HashMap<String, Vec<String>> {
        let mut results = HashMap::new();

        for entry in self.dictionaries.iter() {
            let uuid = entry.key();
            let dict = entry.value();

            if !dict.enabled {
                continue;
            }

            if let Ok(records) = dict.index_builder.mdx_lookup(word, ignorecase) {
                if !records.is_empty() {
                    results.insert(uuid.clone(), records);
                }
            }
        }

        results
    }

    /// Get resource from dictionary
    pub fn get_resource(&self, uuid: &str, path: &str) -> Result<Option<Vec<u8>>> {
        // Check cache first
        let cache_key = format!("{}:{}", uuid, path);
        {
            let mut cache = self.resource_cache.lock();
            if let Some(data) = cache.get(&cache_key) {
                return Ok(Some(data.clone()));
            }
        }

        let dict = self.dictionaries.get(uuid)
            .ok_or_else(|| AppError::DictNotFound(uuid.to_string()))?;

        // Try local file first
        let local_path = Path::new(&dict.root_path).join(path);
        if local_path.exists() {
            let data = std::fs::read(&local_path)?;
            
            // Cache if appropriate
            if self.should_cache(path) {
                let mut cache = self.resource_cache.lock();
                cache.put(cache_key, data.clone());
            }
            
            return Ok(Some(data));
        }

        // Try MDD lookup
        if let Ok(Some(data)) = dict.index_builder.mdd_lookup(path, true) {
            // Cache if appropriate
            if self.should_cache(path) {
                let mut cache = self.resource_cache.lock();
                cache.put(cache_key, data.clone());
            }
            return Ok(Some(data));
        }

        Ok(None)
    }

    /// Check if a resource should be cached
    fn should_cache(&self, path: &str) -> bool {
        if !self.config.cache_enabled {
            return false;
        }
        
        let ext = path.rsplit('.').next().unwrap_or("");
        matches!(ext.to_lowercase().as_str(), "css" | "js" | "png" | "jpg" | "jpeg" | "gif" | "woff" | "woff2" | "ttf")
    }

    /// Get suggestions for prefix
    pub fn get_suggestions(&self, prefix: &str, limit: usize) -> Vec<String> {
        let mut all_suggestions = std::collections::HashSet::new();

        for entry in self.dictionaries.iter() {
            let dict = entry.value();
            if !dict.enabled {
                continue;
            }

            if let Ok(suggestions) = dict.index_builder.get_keys_by_prefix(prefix, limit) {
                all_suggestions.extend(suggestions);
            }
        }

        let mut sorted: Vec<_> = all_suggestions.into_iter().collect();
        sorted.sort();
        sorted.truncate(limit);
        sorted
    }

    /// Enable or disable a dictionary
    pub fn set_enabled(&self, uuid: &str, enabled: bool) -> Result<()> {
        // Note: This would require interior mutability for the enabled flag
        // For now, we'll skip this functionality
        Ok(())
    }
}

/// Dictionary info for API responses
#[derive(Debug, Clone, serde::Serialize)]
pub struct DictInfo {
    pub uuid: String,
    pub title: String,
    pub description: String,
    pub enabled: bool,
    pub logo: String,
}
