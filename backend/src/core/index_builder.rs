//! Redb index builder for MDX/MDD files
//!
//! Creates and manages redb database indexes for fast word lookup

use std::path::{Path, PathBuf};
use std::fs::File;
use std::io::{Read, Seek, SeekFrom};

use indicatif::{ProgressBar, ProgressStyle, MultiProgress};
use rayon::prelude::*;
use redb::{Database, ReadableTable, TableDefinition};

use crate::error::{AppError, Result};
use super::mdx_parser::{MdxDictionary, MdxIndex};
use super::mdd_parser::{MddParser, MddIndex as MddIndexEntry, find_mdd_files};
use super::compression::{CompressionMethod, decompress_block};
use super::crypto::{EncryptionMethod, decrypt_block, ripemd128};

/// Index database version
const INDEX_VERSION: &str = "2.0";

/// Table definitions for redb
const MDX_INDEX_TABLE: TableDefinition<&str, &[u8]> = TableDefinition::new("mdx_index");
const MDX_KEYS_TABLE: TableDefinition<u64, &str> = TableDefinition::new("mdx_keys");
const META_TABLE: TableDefinition<&str, &str> = TableDefinition::new("meta");

/// MDD index table
const MDD_INDEX_TABLE: TableDefinition<&str, &[u8]> = TableDefinition::new("mdd_index");
const MDD_META_TABLE: TableDefinition<&str, &str> = TableDefinition::new("mdd_meta");

/// Serializable MDX index entry
#[derive(Debug, Clone)]
struct SerializedMdxIndex {
    file_pos: u64,
    compressed_size: u32,
    decompressed_size: u32,
    record_block_type: u32,
    record_start: u32,
    record_end: u32,
    offset: u32,
}

impl SerializedMdxIndex {
    fn to_bytes(&self) -> Vec<u8> {
        let mut bytes = Vec::with_capacity(32);
        bytes.extend_from_slice(&self.file_pos.to_le_bytes());
        bytes.extend_from_slice(&self.compressed_size.to_le_bytes());
        bytes.extend_from_slice(&self.decompressed_size.to_le_bytes());
        bytes.extend_from_slice(&self.record_block_type.to_le_bytes());
        bytes.extend_from_slice(&self.record_start.to_le_bytes());
        bytes.extend_from_slice(&self.record_end.to_le_bytes());
        bytes.extend_from_slice(&self.offset.to_le_bytes());
        bytes
    }

    fn from_bytes(bytes: &[u8]) -> Option<Self> {
        if bytes.len() < 32 {
            return None;
        }
        Some(Self {
            file_pos: u64::from_le_bytes(bytes[0..8].try_into().ok()?),
            compressed_size: u32::from_le_bytes(bytes[8..12].try_into().ok()?),
            decompressed_size: u32::from_le_bytes(bytes[12..16].try_into().ok()?),
            record_block_type: u32::from_le_bytes(bytes[16..20].try_into().ok()?),
            record_start: u32::from_le_bytes(bytes[20..24].try_into().ok()?),
            record_end: u32::from_le_bytes(bytes[24..28].try_into().ok()?),
            offset: u32::from_le_bytes(bytes[28..32].try_into().ok()?),
        })
    }
}

/// Serializable MDD index entry
#[derive(Debug, Clone)]
struct SerializedMddIndex {
    file_pos: u64,
    compressed_size: u32,
    decompressed_size: u32,
    record_start: u32,
    record_end: u32,
}

impl SerializedMddIndex {
    fn to_bytes(&self) -> Vec<u8> {
        let mut bytes = Vec::with_capacity(24);
        bytes.extend_from_slice(&self.file_pos.to_le_bytes());
        bytes.extend_from_slice(&self.compressed_size.to_le_bytes());
        bytes.extend_from_slice(&self.decompressed_size.to_le_bytes());
        bytes.extend_from_slice(&self.record_start.to_le_bytes());
        bytes.extend_from_slice(&self.record_end.to_le_bytes());
        bytes
    }

    fn from_bytes(bytes: &[u8]) -> Option<Self> {
        if bytes.len() < 24 {
            return None;
        }
        Some(Self {
            file_pos: u64::from_le_bytes(bytes[0..8].try_into().ok()?),
            compressed_size: u32::from_le_bytes(bytes[8..12].try_into().ok()?),
            decompressed_size: u32::from_le_bytes(bytes[12..16].try_into().ok()?),
            record_start: u32::from_le_bytes(bytes[16..20].try_into().ok()?),
            record_end: u32::from_le_bytes(bytes[20..24].try_into().ok()?),
        })
    }
}

/// Index builder for MDX/MDD files
pub struct IndexBuilder {
    /// MDX dictionary
    mdx: MdxDictionary,
    /// Index database path
    index_db_path: PathBuf,
    /// MDD file paths
    mdd_files: Vec<PathBuf>,
    /// MDD database paths
    mdd_db_paths: Vec<PathBuf>,
}

impl IndexBuilder {
    /// Create a new index builder
    pub fn new(mdx_path: &Path, index_dir: Option<&Path>) -> Result<Self> {
        let mdx = MdxDictionary::open(mdx_path)?;
        
        // Determine index database path
        let index_dir = index_dir.unwrap_or_else(|| mdx_path.parent().unwrap_or(Path::new(".")));
        let mdx_filename = mdx_path.file_name()
            .and_then(|s| s.to_str())
            .unwrap_or("dict");
        let index_db_path = index_dir.join(format!("{}.redb", mdx_filename));

        // Find MDD files
        let mdd_files = find_mdd_files(mdx_path);
        let mdd_db_paths: Vec<PathBuf> = mdd_files.iter()
            .map(|p| {
                let filename = p.file_name().and_then(|s| s.to_str()).unwrap_or("resource");
                index_dir.join(format!("{}.redb", filename))
            })
            .collect();

        Ok(Self {
            mdx,
            index_db_path,
            mdd_files,
            mdd_db_paths,
        })
    }

    /// Check if index needs to be rebuilt
    pub fn needs_rebuild(&self) -> Result<bool> {
        if !self.index_db_path.exists() {
            return Ok(true);
        }

        // Check modification time
        let mdx_mtime = std::fs::metadata(self.mdx.path())?
            .modified()?;
        
        let db = match Database::open(&self.index_db_path) {
            Ok(db) => db,
            Err(_) => return Ok(true),
        };
        
        let read_txn = db.begin_read().map_err(|e| AppError::Database(e.to_string()))?;
        
        let stored_mtime: Option<String> = read_txn
            .open_table(META_TABLE)
            .ok()
            .and_then(|table| table.get("m_time").ok().flatten())
            .map(|v| v.value().to_string());

        match stored_mtime {
            Some(mtime_str) => {
                let mdx_mtime_str = format!("{:?}", mdx_mtime);
                Ok(mtime_str != mdx_mtime_str)
            }
            None => Ok(true),
        }
    }

    /// Build or rebuild the index with progress display
    pub fn build_index(&self) -> Result<()> {
        let multi_progress = MultiProgress::new();
        
        // Build MDX index
        self.build_mdx_index(&multi_progress)?;

        // Build MDD indexes in parallel
        if !self.mdd_files.is_empty() {
            self.build_mdd_indexes_parallel(&multi_progress)?;
        }

        multi_progress.clear().ok();
        tracing::info!("Index built for {:?}", self.mdx.path());
        Ok(())
    }

    /// Build MDX index with progress bar
    fn build_mdx_index(&self, multi_progress: &MultiProgress) -> Result<()> {
        let title = self.mdx.title();
        let pb = multi_progress.add(ProgressBar::new_spinner());
        pb.set_style(
            ProgressStyle::default_spinner()
                .template("{spinner:.green} [{elapsed_precise}] {msg}")
                .unwrap()
        );
        pb.set_message(format!("Building MDX index: {}", title));
        pb.enable_steady_tick(std::time::Duration::from_millis(100));

        // Build index entries
        let indexes = self.mdx.build_index()?;
        
        pb.set_style(
            ProgressStyle::default_bar()
                .template("{spinner:.green} [{elapsed_precise}] [{bar:40.cyan/blue}] {pos}/{len} {msg}")
                .unwrap()
                .progress_chars("#>-")
        );
        pb.set_length(indexes.len() as u64);
        pb.set_message(format!("Saving MDX index: {}", title));

        // Save to redb
        self.save_mdx_index(&indexes, &pb)?;
        
        pb.finish_with_message(format!("✓ MDX index complete: {} ({} entries)", title, indexes.len()));
        Ok(())
    }

    /// Save MDX index to redb database
    fn save_mdx_index(&self, indexes: &[MdxIndex], pb: &ProgressBar) -> Result<()> {
        // Remove old database if exists
        if self.index_db_path.exists() {
            std::fs::remove_file(&self.index_db_path)?;
        }

        let db = Database::create(&self.index_db_path)
            .map_err(|e| AppError::Database(e.to_string()))?;

        let write_txn = db.begin_write()
            .map_err(|e| AppError::Database(e.to_string()))?;

        {
            let mut index_table = write_txn.open_table(MDX_INDEX_TABLE)
                .map_err(|e| AppError::Database(e.to_string()))?;
            let mut keys_table = write_txn.open_table(MDX_KEYS_TABLE)
                .map_err(|e| AppError::Database(e.to_string()))?;
            let mut meta_table = write_txn.open_table(META_TABLE)
                .map_err(|e| AppError::Database(e.to_string()))?;

            // Insert indexes
            for (i, idx) in indexes.iter().enumerate() {
                let serialized = SerializedMdxIndex {
                    file_pos: idx.file_pos,
                    compressed_size: idx.compressed_size,
                    decompressed_size: idx.decompressed_size,
                    record_block_type: idx.record_block_type,
                    record_start: idx.record_start,
                    record_end: idx.record_end,
                    offset: idx.offset,
                };

                // Store with lowercase key for case-insensitive lookup
                let key_lower = idx.key_text.to_lowercase();
                let key_with_idx = format!("{}:{}", key_lower, i);
                
                index_table.insert(key_with_idx.as_str(), serialized.to_bytes().as_slice())
                    .map_err(|e| AppError::Database(e.to_string()))?;
                
                // Store original key for display
                keys_table.insert(i as u64, idx.key_text.as_str())
                    .map_err(|e| AppError::Database(e.to_string()))?;

                if i % 1000 == 0 {
                    pb.set_position(i as u64);
                }
            }
            pb.set_position(indexes.len() as u64);

            // Insert metadata
            let mdx_mtime = std::fs::metadata(self.mdx.path())?
                .modified()?;
            
            meta_table.insert("version", INDEX_VERSION)
                .map_err(|e| AppError::Database(e.to_string()))?;
            meta_table.insert("encoding", self.mdx.header.encoding.as_str())
                .map_err(|e| AppError::Database(e.to_string()))?;
            meta_table.insert("title", self.mdx.header.title.as_str())
                .map_err(|e| AppError::Database(e.to_string()))?;
            meta_table.insert("description", self.mdx.header.description.as_str())
                .map_err(|e| AppError::Database(e.to_string()))?;
            meta_table.insert("m_time", format!("{:?}", mdx_mtime).as_str())
                .map_err(|e| AppError::Database(e.to_string()))?;
            meta_table.insert("count", indexes.len().to_string().as_str())
                .map_err(|e| AppError::Database(e.to_string()))?;
        }

        write_txn.commit()
            .map_err(|e| AppError::Database(e.to_string()))?;

        Ok(())
    }

    /// Build MDD indexes in parallel using rayon
    fn build_mdd_indexes_parallel(&self, multi_progress: &MultiProgress) -> Result<()> {
        // Collect MDD build tasks
        let tasks: Vec<_> = self.mdd_files.iter()
            .zip(&self.mdd_db_paths)
            .collect();

        // Process in parallel
        tasks.par_iter().try_for_each(|(mdd_path, mdd_db_path)| {
            let filename = mdd_path.file_name()
                .and_then(|s| s.to_str())
                .unwrap_or("MDD");
            
            let pb = multi_progress.add(ProgressBar::new_spinner());
            pb.set_style(
                ProgressStyle::default_spinner()
                    .template("{spinner:.blue} [{elapsed_precise}] {msg}")
                    .unwrap()
            );
            pb.set_message(format!("Building MDD index: {}", filename));
            pb.enable_steady_tick(std::time::Duration::from_millis(100));

            match MddParser::open(mdd_path) {
                Ok(mdd) => {
                    match mdd.build_index() {
                        Ok(indexes) => {
                            pb.set_style(
                                ProgressStyle::default_bar()
                                    .template("{spinner:.blue} [{elapsed_precise}] [{bar:40.magenta/blue}] {pos}/{len} {msg}")
                                    .unwrap()
                                    .progress_chars("#>-")
                            );
                            pb.set_length(indexes.len() as u64);
                            pb.set_message(format!("Saving MDD: {}", filename));
                            
                            self.save_mdd_index(mdd_path, mdd_db_path, &indexes, &pb)?;
                            pb.finish_with_message(format!("✓ MDD complete: {} ({} entries)", filename, indexes.len()));
                        }
                        Err(e) => {
                            pb.finish_with_message(format!("✗ MDD failed: {} - {}", filename, e));
                        }
                    }
                }
                Err(e) => {
                    pb.finish_with_message(format!("✗ MDD open failed: {} - {}", filename, e));
                }
            }
            Ok::<_, AppError>(())
        })?;

        Ok(())
    }

    /// Save MDD index to redb database
    fn save_mdd_index(
        &self,
        mdd_path: &Path,
        db_path: &Path,
        indexes: &[MddIndexEntry],
        pb: &ProgressBar,
    ) -> Result<()> {
        if db_path.exists() {
            std::fs::remove_file(db_path)?;
        }

        let db = Database::create(db_path)
            .map_err(|e| AppError::Database(e.to_string()))?;

        let write_txn = db.begin_write()
            .map_err(|e| AppError::Database(e.to_string()))?;

        {
            let mut index_table = write_txn.open_table(MDD_INDEX_TABLE)
                .map_err(|e| AppError::Database(e.to_string()))?;
            let mut meta_table = write_txn.open_table(MDD_META_TABLE)
                .map_err(|e| AppError::Database(e.to_string()))?;

            for (i, idx) in indexes.iter().enumerate() {
                let serialized = SerializedMddIndex {
                    file_pos: idx.file_pos,
                    compressed_size: idx.compressed_size,
                    decompressed_size: idx.decompressed_size,
                    record_start: idx.record_start,
                    record_end: idx.record_end,
                };

                // Use lowercase key for lookup
                let key_lower = idx.key.to_lowercase();
                index_table.insert(key_lower.as_str(), serialized.to_bytes().as_slice())
                    .map_err(|e| AppError::Database(e.to_string()))?;

                if i % 500 == 0 {
                    pb.set_position(i as u64);
                }
            }
            pb.set_position(indexes.len() as u64);

            let mdd_mtime = std::fs::metadata(mdd_path)?.modified()?;
            meta_table.insert("m_time", format!("{:?}", mdd_mtime).as_str())
                .map_err(|e| AppError::Database(e.to_string()))?;
        }

        write_txn.commit()
            .map_err(|e| AppError::Database(e.to_string()))?;

        Ok(())
    }

    /// Lookup a word in the index
    pub fn lookup_indexes(&self, word: &str, ignorecase: bool) -> Result<Vec<MdxIndex>> {
        let db = Database::open(&self.index_db_path)
            .map_err(|e| AppError::Database(e.to_string()))?;
        
        let read_txn = db.begin_read()
            .map_err(|e| AppError::Database(e.to_string()))?;
        
        let index_table = read_txn.open_table(MDX_INDEX_TABLE)
            .map_err(|e| AppError::Database(e.to_string()))?;
        let keys_table = read_txn.open_table(MDX_KEYS_TABLE)
            .map_err(|e| AppError::Database(e.to_string()))?;

        let search_key = if ignorecase {
            word.to_lowercase()
        } else {
            word.to_string()
        };

        let mut indexes = Vec::new();
        
        // Scan for matching keys (prefix search)
        let range = index_table.range(format!("{}:", search_key).as_str()..)
            .map_err(|e| AppError::Database(e.to_string()))?;

        for entry in range {
            let (key, value) = entry.map_err(|e| AppError::Database(e.to_string()))?;
            let key_str = key.value();
            
            // Check if this key matches (stops at first non-match)
            if !key_str.starts_with(&format!("{}:", search_key)) {
                break;
            }

            if let Some(serialized) = SerializedMdxIndex::from_bytes(value.value()) {
                // Extract original index from key
                let idx_str = key_str.rsplit(':').next().unwrap_or("0");
                let idx: u64 = idx_str.parse().unwrap_or(0);
                
                // Get original key text
                let key_text = keys_table.get(idx)
                    .map_err(|e| AppError::Database(e.to_string()))?
                    .map(|v| v.value().to_string())
                    .unwrap_or_else(|| word.to_string());

                indexes.push(MdxIndex {
                    key_text,
                    file_pos: serialized.file_pos,
                    compressed_size: serialized.compressed_size,
                    decompressed_size: serialized.decompressed_size,
                    record_block_type: serialized.record_block_type,
                    record_start: serialized.record_start,
                    record_end: serialized.record_end,
                    offset: serialized.offset,
                });
            }
        }

        Ok(indexes)
    }

    /// Get keys matching a prefix (for autocomplete)
    pub fn get_keys_by_prefix(&self, prefix: &str, limit: usize) -> Result<Vec<String>> {
        let db = Database::open(&self.index_db_path)
            .map_err(|e| AppError::Database(e.to_string()))?;
        
        let read_txn = db.begin_read()
            .map_err(|e| AppError::Database(e.to_string()))?;
        
        let index_table = read_txn.open_table(MDX_INDEX_TABLE)
            .map_err(|e| AppError::Database(e.to_string()))?;
        let keys_table = read_txn.open_table(MDX_KEYS_TABLE)
            .map_err(|e| AppError::Database(e.to_string()))?;

        let search_prefix = prefix.to_lowercase();
        let mut keys = Vec::new();
        let mut seen = std::collections::HashSet::new();

        // Range scan from prefix
        let range = index_table.range(search_prefix.as_str()..)
            .map_err(|e| AppError::Database(e.to_string()))?;

        for entry in range {
            if keys.len() >= limit {
                break;
            }

            let (key, _) = entry.map_err(|e| AppError::Database(e.to_string()))?;
            let key_str = key.value();
            
            // Extract the word part (before the colon)
            if let Some(word_part) = key_str.split(':').next() {
                if !word_part.starts_with(&search_prefix) {
                    break; // No more matches
                }

                // Get original index to retrieve proper case
                if let Some(idx_str) = key_str.rsplit(':').next() {
                    if let Ok(idx) = idx_str.parse::<u64>() {
                        if let Ok(Some(original)) = keys_table.get(idx) {
                            let original_key = original.value().to_string();
                            if !seen.contains(&original_key.to_lowercase()) {
                                seen.insert(original_key.to_lowercase());
                                keys.push(original_key);
                            }
                        }
                    }
                }
            }
        }

        Ok(keys)
    }

    /// Lookup word and return the actual content
    pub fn mdx_lookup(&self, word: &str, ignorecase: bool) -> Result<Vec<String>> {
        let indexes = self.lookup_indexes(word, ignorecase)?;
        let mut results = Vec::new();

        let mut file = File::open(self.mdx.path())?;

        for index in indexes {
            // Read the record block
            file.seek(SeekFrom::Start(index.file_pos))?;
            
            let mut block_data = vec![0u8; index.compressed_size as usize];
            file.read_exact(&mut block_data)?;

            // Decode the block
            let decompressed = self.decode_record_block(&block_data, index.decompressed_size as usize)?;

            // Extract the record
            let start = index.record_start as usize;
            let end = if index.record_end > 0 && (index.record_end as usize) <= decompressed.len() {
                index.record_end as usize
            } else {
                // Find next null or end of block
                let mut end = start;
                while end < decompressed.len() && decompressed[end] != 0 {
                    end += 1;
                }
                end
            };

            if start < decompressed.len() {
                let record = &decompressed[start..end.min(decompressed.len())];
                let content = String::from_utf8_lossy(record).to_string();
                results.push(content);
            }
        }

        Ok(results)
    }

    /// Decode a record block
    fn decode_record_block(&self, block: &[u8], decompressed_size: usize) -> Result<Vec<u8>> {
        if block.len() < 8 {
            return Err(AppError::InvalidMdx("Record block too short".into()));
        }

        let info = u32::from_le_bytes(block[0..4].try_into().unwrap());
        let compression = (info & 0xf) as u8;
        let encryption = ((info >> 4) & 0xf) as u8;
        let encryption_size = ((info >> 8) & 0xff) as usize;

        let adler32_bytes: [u8; 4] = block[4..8].try_into().unwrap();
        let data = &block[8..];

        let key = ripemd128(&adler32_bytes).to_vec();

        let decrypted = decrypt_block(
            data,
            EncryptionMethod::try_from(encryption)?,
            encryption_size.min(data.len()),
            &key,
        )?;

        let decompressed = decompress_block(
            &decrypted,
            CompressionMethod::try_from(compression)?,
            decompressed_size,
        )?;

        Ok(decompressed)
    }

    /// Lookup a resource from MDD files
    pub fn mdd_lookup(&self, key: &str, ignorecase: bool) -> Result<Option<Vec<u8>>> {
        // Normalize key (use backslashes like MDict)
        let normalized_key = key.replace('/', "\\");
        let normalized_key = if !normalized_key.starts_with('\\') {
            format!("\\{}", normalized_key)
        } else {
            normalized_key
        };

        let search_key = if ignorecase {
            normalized_key.to_lowercase()
        } else {
            normalized_key.clone()
        };

        for (mdd_path, mdd_db_path) in self.mdd_files.iter().zip(&self.mdd_db_paths) {
            if !mdd_db_path.exists() {
                continue;
            }

            let db = match Database::open(mdd_db_path) {
                Ok(db) => db,
                Err(_) => continue,
            };

            let read_txn = match db.begin_read() {
                Ok(txn) => txn,
                Err(_) => continue,
            };

            let index_table = match read_txn.open_table(MDD_INDEX_TABLE) {
                Ok(table) => table,
                Err(_) => continue,
            };

            if let Ok(Some(value)) = index_table.get(search_key.as_str()) {
                if let Some(serialized) = SerializedMddIndex::from_bytes(value.value()) {
                    let mut file = File::open(mdd_path)?;
                    file.seek(SeekFrom::Start(serialized.file_pos))?;

                    let mut block_data = vec![0u8; serialized.compressed_size as usize];
                    file.read_exact(&mut block_data)?;

                    let decompressed = self.decode_record_block(
                        &block_data, 
                        serialized.decompressed_size as usize
                    )?;

                    let start = serialized.record_start as usize;
                    let end = if serialized.record_end > 0 { 
                        serialized.record_end as usize 
                    } else { 
                        decompressed.len() 
                    };

                    if start < decompressed.len() {
                        return Ok(Some(decompressed[start..end.min(decompressed.len())].to_vec()));
                    }
                }
            }
        }

        Ok(None)
    }

    /// Get dictionary info
    pub fn get_dict_info(&self) -> DictInfo {
        DictInfo {
            uuid: self.mdx.uuid.clone(),
            title: self.mdx.title().to_string(),
            description: self.mdx.description().to_string(),
            encoding: self.mdx.header.encoding.clone(),
            version: self.mdx.header.version,
            path: self.mdx.path().to_path_buf(),
        }
    }

    /// Get index database path
    pub fn index_db_path(&self) -> &Path {
        &self.index_db_path
    }
}

/// Dictionary information
#[derive(Debug, Clone)]
pub struct DictInfo {
    pub uuid: String,
    pub title: String,
    pub description: String,
    pub encoding: String,
    pub version: f32,
    pub path: PathBuf,
}
