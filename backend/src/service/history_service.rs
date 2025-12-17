//! History service
//!
//! Manages search history using redb

use std::path::Path;

use chrono::{DateTime, Utc};
use parking_lot::RwLock;
use redb::{Database, ReadableTable, TableDefinition};

use crate::error::Result;

/// History table: word -> (count, last_time_unix)
const HISTORY_TABLE: TableDefinition<&str, (u32, i64)> = TableDefinition::new("history");
/// Settings table: name -> value
const SETTINGS_TABLE: TableDefinition<&str, &str> = TableDefinition::new("settings");

/// History entry
#[derive(Debug, Clone, serde::Serialize)]
pub struct HistoryEntry {
    pub word: String,
    pub count: i32,
    pub last_time: String,
}

/// History service
pub struct HistoryService {
    /// Database
    db: RwLock<Database>,
}

impl HistoryService {
    /// Create a new history service
    pub fn new(db_path: &Path) -> anyhow::Result<Self> {
        // Ensure parent directory exists
        if let Some(parent) = db_path.parent() {
            std::fs::create_dir_all(parent)?;
        }

        // Use redb extension
        let redb_path = db_path.with_extension("redb");
        let db = Database::create(&redb_path)?;

        // Initialize tables
        {
            let write_txn = db.begin_write()?;
            let _ = write_txn.open_table(HISTORY_TABLE)?;
            let _ = write_txn.open_table(SETTINGS_TABLE)?;
            write_txn.commit()?;
        }

        Ok(Self {
            db: RwLock::new(db),
        })
    }

    /// Add a word to history
    pub fn add(&self, word: &str) -> Result<()> {
        let db = self.db.read();
        let write_txn = db.begin_write().map_err(|e| crate::error::AppError::Database(e.to_string()))?;
        
        {
            let mut table = write_txn.open_table(HISTORY_TABLE)
                .map_err(|e| crate::error::AppError::Database(e.to_string()))?;
            
            let now = Utc::now().timestamp();
            
            // Get existing count or start at 0
            let count = table.get(word)
                .map_err(|e| crate::error::AppError::Database(e.to_string()))?
                .map(|v| v.value().0)
                .unwrap_or(0);
            
            table.insert(word, (count + 1, now))
                .map_err(|e| crate::error::AppError::Database(e.to_string()))?;
        }
        
        write_txn.commit().map_err(|e| crate::error::AppError::Database(e.to_string()))?;
        Ok(())
    }

    /// Get recent history
    pub fn get_recent(&self, limit: usize) -> Result<Vec<HistoryEntry>> {
        let db = self.db.read();
        let read_txn = db.begin_read()
            .map_err(|e| crate::error::AppError::Database(e.to_string()))?;
        
        let table = read_txn.open_table(HISTORY_TABLE)
            .map_err(|e| crate::error::AppError::Database(e.to_string()))?;

        // Collect all entries and sort by time
        let mut entries: Vec<HistoryEntry> = Vec::new();
        
        let iter = table.iter()
            .map_err(|e| crate::error::AppError::Database(e.to_string()))?;
        
        for item in iter {
            let (key, value) = item.map_err(|e| crate::error::AppError::Database(e.to_string()))?;
            let (count, timestamp) = value.value();
            
            let datetime = DateTime::<Utc>::from_timestamp(timestamp, 0)
                .map(|dt| dt.format("%Y-%m-%d %H:%M:%S").to_string())
                .unwrap_or_else(|| "unknown".to_string());
            
            entries.push(HistoryEntry {
                word: key.value().to_string(),
                count: count as i32,
                last_time: datetime,
            });
        }

        // Sort by last_time descending
        entries.sort_by(|a, b| b.last_time.cmp(&a.last_time));
        entries.truncate(limit);

        Ok(entries)
    }

    /// Get all history
    pub fn get_all(&self) -> Result<Vec<HistoryEntry>> {
        self.get_recent(usize::MAX)
    }

    /// Clear all history
    pub fn clear(&self) -> Result<()> {
        let db = self.db.read();
        let write_txn = db.begin_write()
            .map_err(|e| crate::error::AppError::Database(e.to_string()))?;
        
        {
            let mut table = write_txn.open_table(HISTORY_TABLE)
                .map_err(|e| crate::error::AppError::Database(e.to_string()))?;
            
            // Collect keys first to avoid borrowing issues
            let keys: Vec<String> = {
                let iter = table.iter()
                    .map_err(|e| crate::error::AppError::Database(e.to_string()))?;
                iter.filter_map(|r| r.ok().map(|(k, _)| k.value().to_string())).collect()
            };
            
            for key in keys {
                table.remove(key.as_str())
                    .map_err(|e| crate::error::AppError::Database(e.to_string()))?;
            }
        }
        
        write_txn.commit().map_err(|e| crate::error::AppError::Database(e.to_string()))?;
        Ok(())
    }

    /// Delete a specific word from history
    pub fn delete(&self, word: &str) -> Result<()> {
        let db = self.db.read();
        let write_txn = db.begin_write()
            .map_err(|e| crate::error::AppError::Database(e.to_string()))?;
        
        {
            let mut table = write_txn.open_table(HISTORY_TABLE)
                .map_err(|e| crate::error::AppError::Database(e.to_string()))?;
            table.remove(word)
                .map_err(|e| crate::error::AppError::Database(e.to_string()))?;
        }
        
        write_txn.commit().map_err(|e| crate::error::AppError::Database(e.to_string()))?;
        Ok(())
    }

    /// Export history as CSV
    pub fn export_csv(&self) -> Result<String> {
        let entries = self.get_all()?;
        
        let mut csv = String::from("word,count,last_time\n");
        for entry in entries {
            csv.push_str(&format!(
                "{},{},{}\n",
                entry.word.replace(',', "\\,"),
                entry.count,
                entry.last_time
            ));
        }

        Ok(csv)
    }

    /// Get a setting value
    pub fn get_setting(&self, name: &str) -> Result<Option<String>> {
        let db = self.db.read();
        let read_txn = db.begin_read()
            .map_err(|e| crate::error::AppError::Database(e.to_string()))?;
        
        let table = read_txn.open_table(SETTINGS_TABLE)
            .map_err(|e| crate::error::AppError::Database(e.to_string()))?;
        
        let result = table.get(name)
            .map_err(|e| crate::error::AppError::Database(e.to_string()))?
            .map(|v| v.value().to_string());

        Ok(result)
    }

    /// Set a setting value
    pub fn set_setting(&self, name: &str, value: &str) -> Result<()> {
        let db = self.db.read();
        let write_txn = db.begin_write()
            .map_err(|e| crate::error::AppError::Database(e.to_string()))?;
        
        {
            let mut table = write_txn.open_table(SETTINGS_TABLE)
                .map_err(|e| crate::error::AppError::Database(e.to_string()))?;
            table.insert(name, value)
                .map_err(|e| crate::error::AppError::Database(e.to_string()))?;
        }
        
        write_txn.commit().map_err(|e| crate::error::AppError::Database(e.to_string()))?;
        Ok(())
    }
}
