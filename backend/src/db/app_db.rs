//! Application database (history, settings) - redb version

use std::path::Path;
use redb::{Database, TableDefinition};

/// History table: word -> (count, last_time_unix)
const HISTORY_TABLE: TableDefinition<&str, (u32, i64)> = TableDefinition::new("history");
/// Settings table: name -> value  
const SETTINGS_TABLE: TableDefinition<&str, &str> = TableDefinition::new("settings");

/// Initialize the application database
pub fn init_app_db(path: &Path) -> anyhow::Result<Database> {
    // Ensure parent directory exists
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }

    // Use redb extension
    let redb_path = path.with_extension("redb");
    let db = Database::create(&redb_path)?;

    // Initialize tables
    {
        let write_txn = db.begin_write()?;
        let _ = write_txn.open_table(HISTORY_TABLE)?;
        let _ = write_txn.open_table(SETTINGS_TABLE)?;
        write_txn.commit()?;
    }

    Ok(db)
}
