//! Search service
//!
//! Handles search operations across dictionaries

use std::collections::HashMap;
use std::sync::Arc;

use regex::Regex;
use once_cell::sync::Lazy;

use crate::service::DictService;

/// Regex patterns for HTML processing
static REGEX_WORD_LINK: Lazy<Regex> = Lazy::new(|| {
    // Match @@@LINK= at the start of content (with optional whitespace), capture the target word
    Regex::new(r"(?s)^\s*@@@LINK=(.+?)\s*$").unwrap()
});

// Match src attributes - we'll filter out data: URLs in the replacement function
static REGEX_SRC_SCHEMA: Lazy<Regex> = Lazy::new(|| {
    Regex::new(r#"([ "]src=["'])(/|file:///)?([^"']+["'])"#).unwrap()
});

static REGEX_HREF_SOUND: Lazy<Regex> = Lazy::new(|| {
    Regex::new(r#"([ "]href=["'])(sound://)([^#][^"']*["'])"#).unwrap()
});

static REGEX_HREF_ENTRY: Lazy<Regex> = Lazy::new(|| {
    Regex::new(r#"([ "]href=["'])(entry://)([^#][^"']*["'])"#).unwrap()
});

/// Search result for a single dictionary
#[derive(Debug, Clone, serde::Serialize)]
pub struct DictResult {
    pub uuid: String,
    pub title: String,
    pub content: String,
    pub enabled: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub css_url: Option<String>,
}

/// Search result across all dictionaries
#[derive(Debug, Clone, serde::Serialize)]
pub struct SearchResult {
    pub word: String,
    pub results: Vec<DictResult>,
    pub found: bool,
}

/// Search service
pub struct SearchService {
    dict_service: Arc<DictService>,
}

impl SearchService {
    /// Create a new search service
    pub fn new(dict_service: Arc<DictService>) -> Self {
        Self { dict_service }
    }

    /// Search all dictionaries
    pub fn search_all(&self, word: &str) -> SearchResult {
        let word = word.trim();
        let results_map = self.dict_service.lookup_all(word, true);

        let mut results = Vec::new();
        let dictionaries = self.dict_service.list_dictionaries();

        for dict_info in dictionaries {
            if let Some(records) = results_map.get(&dict_info.uuid) {
                let processed_records: Vec<String> = records
                    .iter()
                    .map(|r| self.process_record(r, &dict_info.uuid, word))
                    .collect();

                let content = processed_records.join("<hr />");

                // Get CSS URL if exists
                let css_url = self.dict_service.get_dictionary(&dict_info.uuid)
                    .and_then(|d| d.css_file.as_ref().map(|f| format!("/api/dict/{}/resource/{}", dict_info.uuid, f)));

                results.push(DictResult {
                    uuid: dict_info.uuid,
                    title: dict_info.title,
                    content,
                    enabled: dict_info.enabled,
                    css_url,
                });
            }
        }

        let found = !results.is_empty();

        SearchResult {
            word: word.to_string(),
            results,
            found,
        }
    }

    /// Search a specific dictionary
    pub fn search_dict(&self, uuid: &str, word: &str) -> Option<DictResult> {
        let word = word.trim();
        
        if let Ok(records) = self.dict_service.lookup(uuid, word, true) {
            if records.is_empty() {
                return None;
            }

            let dict_info = self.dict_service.list_dictionaries()
                .into_iter()
                .find(|d| d.uuid == uuid)?;

            let processed_records: Vec<String> = records
                .iter()
                .map(|r| self.process_record(r, uuid, word))
                .collect();

            let content = processed_records.join("<hr />");

            // Get CSS URL if exists
            let css_url = self.dict_service.get_dictionary(uuid)
                .and_then(|d| d.css_file.as_ref().map(|f| format!("/api/dict/{}/resource/{}", uuid, f)));

            Some(DictResult {
                uuid: uuid.to_string(),
                title: dict_info.title,
                content,
                enabled: dict_info.enabled,
                css_url,
            })
        } else {
            None
        }
    }

    /// Process a record to fix links and resources
    /// This method handles @@@LINK= redirects by recursively looking up the linked word
    fn process_record(&self, record: &str, uuid: &str, word: &str) -> String {
        self.process_record_with_depth(record, uuid, word, 0)
    }

    /// Process record with depth tracking to prevent infinite loops
    fn process_record_with_depth(&self, record: &str, uuid: &str, _word: &str, depth: usize) -> String {
        // Prevent infinite redirect loops (max 10 levels)
        const MAX_REDIRECT_DEPTH: usize = 10;
        
        let mut result = record.to_string();

        // Handle @@@LINK= redirects
        if let Some(caps) = REGEX_WORD_LINK.captures(&result) {
            if let Some(link) = caps.get(1) {
                // Clean link word: remove newlines, null chars, and trim whitespace
                let link_word = link.as_str()
                    .replace('\r', "")
                    .replace('\n', "")
                    .replace('\0', "")
                    .trim()
                    .to_string();
                
                tracing::debug!("@@@LINK= detected, redirecting to: {:?}", link_word);
                
                // Check depth to prevent infinite loops
                if depth >= MAX_REDIRECT_DEPTH {
                    return format!(
                        r#"<p class="mdict-link-error">Redirect loop detected for: {}</p>"#,
                        link_word
                    );
                }
                
                // Recursively lookup the linked word
                match self.dict_service.lookup(uuid, &link_word, true) {
                    Ok(linked_records) if !linked_records.is_empty() => {
                        tracing::debug!("Found {} records for linked word: {}", linked_records.len(), link_word);
                        // Process each linked record recursively
                        let processed: Vec<String> = linked_records
                            .iter()
                            .map(|r| self.process_record_with_depth(r, uuid, &link_word, depth + 1))
                            .collect();
                        return processed.join("<hr />");
                    }
                    Ok(_) => {
                        tracing::debug!("No records found for linked word: {}", link_word);
                    }
                    Err(e) => {
                        tracing::debug!("Error looking up linked word {}: {}", link_word, e);
                    }
                }
                
                // If lookup failed, show a link for manual navigation
                return format!(
                    r#"<p>→ <a href="javascript:void(0)" onclick="window.searchWord && window.searchWord('{}')">{}</a></p>"#,
                    link_word.replace('\'', "\\'"),
                    link_word
                );
            }
        }

        // Fix image sources (skip data: URLs)
        let resource_prefix = format!("/api/dict/{}/resource/", uuid);
        result = REGEX_SRC_SCHEMA
            .replace_all(&result, |caps: &regex::Captures| {
                let path = caps.get(3).map(|m| m.as_str()).unwrap_or("");
                // Skip data: URLs
                if path.starts_with("data:") {
                    return caps.get(0).map(|m| m.as_str()).unwrap_or("").to_string();
                }
                format!("{}{}{}",
                    caps.get(1).map(|m| m.as_str()).unwrap_or(""),
                    &resource_prefix,
                    path
                )
            })
            .to_string();

        // Fix sound:// links
        result = REGEX_HREF_SOUND
            .replace_all(&result, |caps: &regex::Captures| {
                let sound_path = caps.get(3).map(|m| m.as_str()).unwrap_or("");
                format!(
                    r#" data-sound-url="{}{}" {}sound://{}"#,
                    &resource_prefix,
                    sound_path.trim_matches('"').trim_matches('\''),
                    caps.get(1).map(|m| m.as_str()).unwrap_or(""),
                    sound_path
                )
            })
            .to_string();

        // Fix entry:// links
        result = REGEX_HREF_ENTRY
            .replace_all(&result, |caps: &regex::Captures| {
                let entry_word = caps.get(3).map(|m| m.as_str()).unwrap_or("");
                let clean_word = entry_word.trim_matches('"').trim_matches('\'');
                format!(
                    r#" data-entry-url="/api/dict/{}/lookup/{}" {}entry://{}"#,
                    uuid,
                    clean_word,
                    caps.get(1).map(|m| m.as_str()).unwrap_or(""),
                    entry_word
                )
            })
            .to_string();

        result
    }

    /// Get suggestions for autocomplete
    pub fn get_suggestions(&self, prefix: &str, limit: usize) -> Vec<String> {
        self.dict_service.get_suggestions(prefix, limit)
    }
}
