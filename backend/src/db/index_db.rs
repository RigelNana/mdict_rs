//! Index database utilities (redb version)

use std::path::Path;
use redb::{Database, ReadableTable, TableDefinition};

/// Meta table definition
const META_TABLE: TableDefinition<&str, &str> = TableDefinition::new("meta");

/// Check if index database exists and is valid
pub fn check_index_db(path: &Path) -> bool {
    if !path.exists() {
        return false;
    }

    if let Ok(db) = Database::open(path) {
        if let Ok(read_txn) = db.begin_read() {
            // Check for meta table
            read_txn.open_table(META_TABLE).is_ok()
        } else {
            false
        }
    } else {
        false
    }
}

/// Get metadata value from index database
pub fn get_meta_value(db: &Database, key: &str) -> Option<String> {
    let read_txn = db.begin_read().ok()?;
    let table = read_txn.open_table(META_TABLE).ok()?;
    table.get(key).ok().flatten().map(|v| v.value().to_string())
}
