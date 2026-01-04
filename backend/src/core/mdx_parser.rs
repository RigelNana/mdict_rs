//! MDX file parser
//!
//! Parses MDict dictionary files (.mdx)

use std::collections::HashMap;
use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};

use byteorder::{BigEndian, LittleEndian, ReadBytesExt};
use encoding_rs::{UTF_16LE, UTF_8};

use crate::error::{AppError, Result};
use super::compression::{CompressionMethod, decompress_block};
use super::crypto::{ripemd128, fast_decrypt};

/// MDX file header information
#[derive(Debug, Clone)]
pub struct MdxHeader {
    /// Engine version (e.g., 1.2, 2.0, 3.0)
    pub version: f32,
    /// Dictionary encoding
    pub encoding: String,
    /// Dictionary title
    pub title: String,
    /// Dictionary description
    pub description: String,
    /// Stylesheet definitions
    pub stylesheet: HashMap<String, (String, String)>,
    /// Whether key blocks are encrypted
    pub encrypted: u8,
    /// Creation date
    pub creation_date: String,
}

/// Index entry for a word in MDX
#[derive(Debug, Clone)]
pub struct MdxIndex {
    /// The word/key text
    pub key_text: String,
    /// File position of the record block
    pub file_pos: u64,
    /// Compressed size of the record block
    pub compressed_size: u32,
    /// Decompressed size of the record block
    pub decompressed_size: u32,
    /// Record block type (compression + encryption info)
    pub record_block_type: u32,
    /// Start position within decompressed block
    pub record_start: u32,
    /// End position within decompressed block
    pub record_end: u32,
    /// Offset for this specific record
    pub offset: u32,
}

/// MDict dictionary (.mdx file)
pub struct MdxDictionary {
    /// File path
    path: PathBuf,
    /// Header information
    pub header: MdxHeader,
    /// Number format (4 or 8 bytes)
    number_width: usize,
    /// Key block header offset
    key_block_offset: u64,
    /// Record block offset
    record_block_offset: u64,
    /// Encryption key (if any)
    encrypted_key: Option<Vec<u8>>,
    /// UUID for this dictionary
    pub uuid: String,
}

impl MdxDictionary {
    /// Open an MDX file
    pub fn open(path: &Path) -> Result<Self> {
        let mut file = File::open(path)
            .map_err(|e| AppError::IoError(e))?;

        // Read header length (4 bytes, big-endian)
        let header_len = file.read_u32::<BigEndian>()
            .map_err(|e| AppError::IoError(e))? as usize;

        // Read header bytes
        let mut header_bytes = vec![0u8; header_len];
        file.read_exact(&mut header_bytes)
            .map_err(|e| AppError::IoError(e))?;

        // Read adler32 checksum (4 bytes)
        let _adler32 = file.read_u32::<LittleEndian>()
            .map_err(|e| AppError::IoError(e))?;

        // Parse header (UTF-16LE encoded XML)
        let header = Self::parse_header(&header_bytes)?;

        // Determine number width based on version
        let number_width = if header.version >= 2.0 { 8 } else { 4 };

        // Current position is the key block offset
        let key_block_offset = file.stream_position()
            .map_err(|e| AppError::IoError(e))?;

        // Generate UUID from file path
        let uuid = uuid::Uuid::new_v4().to_string();

        Ok(Self {
            path: path.to_path_buf(),
            header,
            number_width,
            key_block_offset,
            record_block_offset: 0, // Will be calculated when needed
            encrypted_key: None,
            uuid,
        })
    }

    /// Parse header XML
    fn parse_header(data: &[u8]) -> Result<MdxHeader> {
        // Decode UTF-16LE to string
        let (header_str, _, _) = UTF_16LE.decode(data);
        let header_str = header_str.trim_end_matches('\0');

        // Parse attributes from XML-like format: <Dict attr="value" ... />
        let mut attrs = HashMap::new();
        
        // Simple regex-like parsing
        let re = regex::Regex::new(r#"(\w+)="([^"]*)"#)
            .map_err(|e| AppError::InvalidMdx(e.to_string()))?;
        
        for cap in re.captures_iter(header_str) {
            let key = cap.get(1).map(|m| m.as_str()).unwrap_or("");
            let value = cap.get(2).map(|m| m.as_str()).unwrap_or("");
            // Unescape HTML entities
            let value = value
                .replace("&lt;", "<")
                .replace("&gt;", ">")
                .replace("&quot;", "\"")
                .replace("&amp;", "&");
            attrs.insert(key.to_string(), value);
        }

        // Extract version
        let version_str = attrs.get("GeneratedByEngineVersion")
            .or_else(|| attrs.get("RequiredEngineVersion"))
            .map(|s| s.as_str())
            .unwrap_or("2.0");
        let version: f32 = version_str.parse().unwrap_or(2.0);

        // Extract encoding
        let encoding = attrs.get("Encoding")
            .cloned()
            .unwrap_or_else(|| "UTF-8".to_string());

        // Extract encrypted flag
        let encrypted: u8 = attrs.get("Encrypted")
            .and_then(|s| {
                if s == "Yes" { Some(1) }
                else if s == "No" { Some(0) }
                else { s.parse().ok() }
            })
            .unwrap_or(0);

        Ok(MdxHeader {
            version,
            encoding,
            title: attrs.get("Title").cloned().unwrap_or_default(),
            description: attrs.get("Description").cloned().unwrap_or_default(),
            stylesheet: HashMap::new(), // TODO: Parse stylesheet
            encrypted,
            creation_date: attrs.get("CreationDate").cloned().unwrap_or_default(),
        })
    }

    /// Get dictionary title
    pub fn title(&self) -> &str {
        if self.header.title.is_empty() {
            self.path.file_stem()
                .and_then(|s| s.to_str())
                .unwrap_or("Unknown")
        } else {
            &self.header.title
        }
    }

    /// Get dictionary description (HTML)
    pub fn description(&self) -> &str {
        &self.header.description
    }

    /// Get file path
    pub fn path(&self) -> &Path {
        &self.path
    }

    /// Read a number from file based on version
    fn read_number(&self, file: &mut File) -> Result<u64> {
        if self.number_width == 8 {
            file.read_u64::<BigEndian>()
                .map_err(|e| AppError::IoError(e))
        } else {
            file.read_u32::<BigEndian>()
                .map(|v| v as u64)
                .map_err(|e| AppError::IoError(e))
        }
    }

    /// Build index entries from the MDX file
    /// 
    /// `progress_callback` is called with (current_block, total_blocks) during parsing
    pub fn build_index_with_progress<F>(&self, mut progress_callback: F) -> Result<Vec<MdxIndex>> 
    where
        F: FnMut(u64, u64, &str),
    {
        let mut file = File::open(&self.path)?;
        file.seek(SeekFrom::Start(self.key_block_offset))?;

        // Read key block header
        let num_key_blocks = self.read_number(&mut file)?;
        let num_entries = self.read_number(&mut file)?;
        
        let _key_block_info_decomp_size = if self.header.version >= 2.0 {
            self.read_number(&mut file)?
        } else {
            0
        };
        
        let key_block_info_size = self.read_number(&mut file)?;
        let key_block_size = self.read_number(&mut file)?;

        // Skip adler32 for version >= 2.0
        if self.header.version >= 2.0 {
            file.read_u32::<BigEndian>()?;
        }

        tracing::debug!(
            "Key blocks: {}, entries: {}, info_size: {}, block_size: {}",
            num_key_blocks, num_entries, key_block_info_size, key_block_size
        );

        progress_callback(0, num_key_blocks, "Reading key block info...");

        // Read key block info (compressed)
        let mut key_block_info_compressed = vec![0u8; key_block_info_size as usize];
        file.read_exact(&mut key_block_info_compressed)?;

        // Decompress key block info
        let key_block_info = self.decode_key_block_info(&key_block_info_compressed)?;

        progress_callback(0, num_key_blocks, "Reading key blocks...");

        // Read key blocks
        let _key_block_start = file.stream_position()?;
        let mut key_block_data = vec![0u8; key_block_size as usize];
        file.read_exact(&mut key_block_data)?;

        // Record block starts after key blocks
        let _record_block_offset = file.stream_position()?;

        // Parse key blocks to get all keys (with progress)
        let keys = self.decode_key_blocks_with_progress(&key_block_data, &key_block_info, &mut progress_callback)?;

        progress_callback(num_key_blocks, num_key_blocks, "Reading record info...");

        // Read record block header
        let num_record_blocks = self.read_number(&mut file)?;
        let _num_entries2 = self.read_number(&mut file)?;
        let _record_block_info_size = self.read_number(&mut file)?;
        let _record_block_size = self.read_number(&mut file)?;

        // Read record block info
        let mut record_block_info = Vec::new();
        for _ in 0..num_record_blocks {
            let compressed_size = self.read_number(&mut file)?;
            let decompressed_size = self.read_number(&mut file)?;
            record_block_info.push((compressed_size, decompressed_size));
        }

        // Build index entries with progress
        let record_data_offset = file.stream_position()?;
        let indexes = self.build_index_entries_with_progress(&keys, &record_block_info, record_data_offset, &mut progress_callback)?;

        Ok(indexes)
    }

    /// Build index entries from the MDX file (without progress)
    pub fn build_index(&self) -> Result<Vec<MdxIndex>> {
        self.build_index_with_progress(|_, _, _| {})
    }

    /// Decode key block info
    /// 
    /// For version >= 2.0, the key block info is:
    /// - 4 bytes: compression type (little-endian)
    /// - 4 bytes: adler32 checksum (big-endian)
    /// - remaining: compressed (and possibly encrypted) data
    /// 
    /// If header.encrypted has bit 1 set (value 2 or 3), the compressed data
    /// is encrypted using fast_decrypt with key = ripemd128(adler32 + "\x95\x36\x00\x00")
    fn decode_key_block_info(&self, data: &[u8]) -> Result<Vec<(u64, u64, u64, String, String)>> {
        // For version >= 2.0, data has compression header
        let decompressed = if self.header.version >= 2.0 {
            if data.len() < 8 {
                return Err(AppError::InvalidMdx("Key block info too short".into()));
            }
            
            // First 4 bytes: compression type (little-endian)
            let compression_type = u32::from_le_bytes(data[0..4].try_into().unwrap());
            let compression_method = (compression_type & 0xff) as u8;
            
            // Next 4 bytes: adler32 checksum (big-endian)
            let adler32_bytes: [u8; 4] = data[4..8].try_into().unwrap();
            
            // Remaining data is the compressed (and possibly encrypted) content
            let mut compressed_data = data[8..].to_vec();
            
            // Check if keyword index is encrypted (bit 1 of encrypted flag)
            // Encrypted=2 or Encrypted=3 means keyword index is encrypted
            if (self.header.encrypted & 0x02) != 0 {
                // Derive encryption key: ripemd128(adler32 + "\x95\x36\x00\x00")
                let mut key_data = Vec::with_capacity(8);
                key_data.extend_from_slice(&adler32_bytes);
                key_data.extend_from_slice(&[0x95, 0x36, 0x00, 0x00]);
                let key = ripemd128(&key_data);
                
                // Decrypt using fast_decrypt
                compressed_data = fast_decrypt(&compressed_data, &key);
            }
            
            // Decompress based on compression method
            match CompressionMethod::try_from(compression_method)? {
                CompressionMethod::None => compressed_data,
                CompressionMethod::Lzo => {
                    decompress_block(&compressed_data, CompressionMethod::Lzo, 0)?
                }
                CompressionMethod::Zlib => {
                    decompress_block(&compressed_data, CompressionMethod::Zlib, 0)?
                }
            }
        } else {
            data.to_vec()
        };

        // Parse key block info entries
        let mut result = Vec::new();
        let mut offset = 0;
        let bytes = &decompressed;

        while offset < bytes.len() {
            if self.number_width == 8 {
                if offset + 48 > bytes.len() { break; }
                let num_entries = u64::from_be_bytes(bytes[offset..offset+8].try_into().unwrap());
                offset += 8;
                
                let first_key_size = u16::from_be_bytes(bytes[offset..offset+2].try_into().unwrap()) as usize;
                offset += 2;
                
                // Read first key (UTF-16 or UTF-8 based on encoding)
                let first_key = if self.header.encoding.to_uppercase().contains("UTF-16") {
                    let key_bytes = &bytes[offset..offset + first_key_size * 2];
                    offset += first_key_size * 2 + 2; // +2 for null terminator
                    String::from_utf16_lossy(
                        &key_bytes.chunks(2)
                            .map(|c| u16::from_le_bytes([c[0], c.get(1).copied().unwrap_or(0)]))
                            .collect::<Vec<_>>()
                    )
                } else {
                    let key_bytes = &bytes[offset..offset + first_key_size];
                    offset += first_key_size + 1;
                    String::from_utf8_lossy(key_bytes).to_string()
                };

                let last_key_size = u16::from_be_bytes(bytes[offset..offset+2].try_into().unwrap()) as usize;
                offset += 2;

                let last_key = if self.header.encoding.to_uppercase().contains("UTF-16") {
                    let key_bytes = &bytes[offset..offset + last_key_size * 2];
                    offset += last_key_size * 2 + 2;
                    String::from_utf16_lossy(
                        &key_bytes.chunks(2)
                            .map(|c| u16::from_le_bytes([c[0], c.get(1).copied().unwrap_or(0)]))
                            .collect::<Vec<_>>()
                    )
                } else {
                    let key_bytes = &bytes[offset..offset + last_key_size];
                    offset += last_key_size + 1;
                    String::from_utf8_lossy(key_bytes).to_string()
                };

                let comp_size = u64::from_be_bytes(bytes[offset..offset+8].try_into().unwrap());
                offset += 8;
                let decomp_size = u64::from_be_bytes(bytes[offset..offset+8].try_into().unwrap());
                offset += 8;

                result.push((num_entries, comp_size, decomp_size, first_key, last_key));
            } else {
                // Version 1.x parsing (4-byte numbers)
                if offset + 16 > bytes.len() { break; }
                // Simplified for now
                break;
            }
        }

        Ok(result)
    }

    /// Decode key blocks
    fn decode_key_blocks(
        &self,
        data: &[u8],
        info: &[(u64, u64, u64, String, String)],
    ) -> Result<Vec<(String, u64)>> {
        // Pre-calculate total entries for capacity
        let total_entries: u64 = info.iter().map(|(n, _, _, _, _)| n).sum();
        let mut keys = Vec::with_capacity(total_entries as usize);
        let mut offset = 0;
        let mut key_id = 0u64;

        for (block_idx, (num_entries, comp_size, decomp_size, _, _)) in info.iter().enumerate() {
            if offset + *comp_size as usize > data.len() {
                tracing::warn!("Key block {} exceeds data length, skipping remaining blocks", block_idx);
                break;
            }

            let block_data = &data[offset..offset + *comp_size as usize];
            offset += *comp_size as usize;

            // Decode block
            let decompressed = self.decode_block(block_data, *decomp_size as usize)
                .map_err(|e| {
                    tracing::error!(
                        "Failed to decode key block {}: comp_size={}, decomp_size={}, first_bytes={:02x?}",
                        block_idx, comp_size, decomp_size, &block_data[..8.min(block_data.len())]
                    );
                    e
                })?;

            // Parse keys from decompressed data
            let mut key_offset = 0;
            for _ in 0..*num_entries {
                // Read key ID (8 or 4 bytes)
                if self.number_width == 8 {
                    if key_offset + 8 > decompressed.len() { break; }
                    key_id = u64::from_be_bytes(decompressed[key_offset..key_offset+8].try_into().unwrap());
                    key_offset += 8;
                } else {
                    if key_offset + 4 > decompressed.len() { break; }
                    key_id = u32::from_be_bytes(decompressed[key_offset..key_offset+4].try_into().unwrap()) as u64;
                    key_offset += 4;
                }

                // Read key text (null-terminated)
                let key_start = key_offset;
                if self.header.encoding.to_uppercase().contains("UTF-16") {
                    // UTF-16: look for double null bytes
                    while key_offset + 1 < decompressed.len() {
                        if decompressed[key_offset] == 0 && decompressed[key_offset + 1] == 0 {
                            break;
                        }
                        key_offset += 2;
                    }
                    let key_bytes = &decompressed[key_start..key_offset];
                    let key = String::from_utf16_lossy(
                        &key_bytes.chunks(2)
                            .map(|c| u16::from_le_bytes([c[0], c.get(1).copied().unwrap_or(0)]))
                            .collect::<Vec<_>>()
                    );
                    key_offset += 2; // Skip null terminator
                    keys.push((key, key_id));
                } else {
                    // UTF-8: look for single null byte
                    while key_offset < decompressed.len() && decompressed[key_offset] != 0 {
                        key_offset += 1;
                    }
                    let key = String::from_utf8_lossy(&decompressed[key_start..key_offset]).to_string();
                    key_offset += 1; // Skip null terminator
                    keys.push((key, key_id));
                }
            }
        }

        Ok(keys)
    }

    /// Decode key blocks with progress callback
    fn decode_key_blocks_with_progress<F>(
        &self,
        data: &[u8],
        info: &[(u64, u64, u64, String, String)],
        progress_callback: &mut F,
    ) -> Result<Vec<(String, u64)>>
    where
        F: FnMut(u64, u64, &str),
    {
        // Pre-calculate total entries for capacity
        let total_entries: u64 = info.iter().map(|(n, _, _, _, _)| n).sum();
        let mut keys = Vec::with_capacity(total_entries as usize);
        let mut offset = 0;
        let mut key_id = 0u64;
        let total_blocks = info.len() as u64;

        for (block_idx, (num_entries, comp_size, decomp_size, _, _)) in info.iter().enumerate() {
            // Update progress every 10 blocks or so
            if block_idx % 10 == 0 {
                progress_callback(
                    block_idx as u64,
                    total_blocks,
                    &format!("Parsing block {}/{}", block_idx, total_blocks)
                );
            }

            if offset + *comp_size as usize > data.len() {
                tracing::warn!("Key block {} exceeds data length, skipping remaining blocks", block_idx);
                break;
            }

            let block_data = &data[offset..offset + *comp_size as usize];
            offset += *comp_size as usize;

            // Decode block
            let decompressed = self.decode_block(block_data, *decomp_size as usize)
                .map_err(|e| {
                    tracing::error!(
                        "Failed to decode key block {}: comp_size={}, decomp_size={}, first_bytes={:02x?}",
                        block_idx, comp_size, decomp_size, &block_data[..8.min(block_data.len())]
                    );
                    e
                })?;

            // Parse keys from decompressed data
            let mut key_offset = 0;
            for _ in 0..*num_entries {
                // Read key ID (8 or 4 bytes)
                if self.number_width == 8 {
                    if key_offset + 8 > decompressed.len() { break; }
                    key_id = u64::from_be_bytes(decompressed[key_offset..key_offset+8].try_into().unwrap());
                    key_offset += 8;
                } else {
                    if key_offset + 4 > decompressed.len() { break; }
                    key_id = u32::from_be_bytes(decompressed[key_offset..key_offset+4].try_into().unwrap()) as u64;
                    key_offset += 4;
                }

                // Read key text (null-terminated)
                let key_start = key_offset;
                if self.header.encoding.to_uppercase().contains("UTF-16") {
                    // UTF-16: look for double null bytes
                    while key_offset + 1 < decompressed.len() {
                        if decompressed[key_offset] == 0 && decompressed[key_offset + 1] == 0 {
                            break;
                        }
                        key_offset += 2;
                    }
                    let key_bytes = &decompressed[key_start..key_offset];
                    let key = String::from_utf16_lossy(
                        &key_bytes.chunks(2)
                            .map(|c| u16::from_le_bytes([c[0], c.get(1).copied().unwrap_or(0)]))
                            .collect::<Vec<_>>()
                    );
                    key_offset += 2; // Skip null terminator
                    keys.push((key, key_id));
                } else {
                    // UTF-8: look for single null byte
                    while key_offset < decompressed.len() && decompressed[key_offset] != 0 {
                        key_offset += 1;
                    }
                    let key = String::from_utf8_lossy(&decompressed[key_start..key_offset]).to_string();
                    key_offset += 1; // Skip null terminator
                    keys.push((key, key_id));
                }
            }
        }

        Ok(keys)
    }

    /// Decode a compressed/encrypted block
    /// 
    /// Block format:
    /// - 4 bytes: compression type (little-endian u32: 0=none, 1=lzo, 2=zlib)
    /// - 4 bytes: adler32 checksum of uncompressed data (big-endian)
    /// - remaining: compressed data
    fn decode_block(&self, block: &[u8], decompressed_size: usize) -> Result<Vec<u8>> {
        if block.len() < 8 {
            return Err(AppError::InvalidMdx("Block too short".into()));
        }

        // First 4 bytes: compression type (little-endian)
        let compression_type = u32::from_le_bytes(block[0..4].try_into().unwrap());
        let compression_method = (compression_type & 0xff) as u8;

        // Next 4 bytes: Adler32 checksum (big-endian, for verification)
        let _adler32_bytes: [u8; 4] = block[4..8].try_into().unwrap();

        // Block data starts at offset 8
        let data = &block[8..];

        // Decompress based on compression method
        let decompressed = decompress_block(
            data,
            CompressionMethod::try_from(compression_method)?,
            decompressed_size,
        )?;

        Ok(decompressed)
    }

    /// Build index entries from keys and record block info
    fn build_index_entries(
        &self,
        keys: &[(String, u64)],
        record_info: &[(u64, u64)],
        record_data_offset: u64,
    ) -> Result<Vec<MdxIndex>> {
        self.build_index_entries_with_progress(keys, record_info, record_data_offset, &mut |_, _, _| {})
    }

    /// Build index entries from keys and record block info (with progress)
    fn build_index_entries_with_progress<F>(
        &self,
        keys: &[(String, u64)],
        record_info: &[(u64, u64)],
        record_data_offset: u64,
        progress_callback: &mut F,
    ) -> Result<Vec<MdxIndex>>
    where
        F: FnMut(u64, u64, &str),
    {
        let total_keys = keys.len() as u64;
        let mut indexes = Vec::with_capacity(keys.len());
        
        // Calculate cumulative offsets for record blocks
        // Each entry: (file_pos, cum_decomp_start, comp_size, decomp_size)
        let mut block_offsets: Vec<(u64, u64, u64, u64)> = Vec::with_capacity(record_info.len());
        let mut file_offset = record_data_offset;
        let mut cum_decomp = 0u64;
        
        for (comp_size, decomp_size) in record_info {
            block_offsets.push((file_offset, cum_decomp, *comp_size, *decomp_size));
            file_offset += comp_size;
            cum_decomp += decomp_size;
        }

        // Calculate update interval (update ~200 times)
        let update_interval = (keys.len() / 200).max(1000);

        progress_callback(0, total_keys, "Building index...");

        // For each key, find which record block it belongs to
        for i in 0..keys.len() {
            // Update progress periodically
            if i % update_interval == 0 {
                progress_callback(
                    i as u64, 
                    total_keys,
                    &format!("Building index {}/{}...", i, total_keys)
                );
            }

            let (key_text, record_offset) = &keys[i];
            
            // Binary search to find the block containing this record
            // We want the largest block whose cum_decomp_start <= record_offset
            let block_idx = match block_offsets.binary_search_by(|b| {
                // b.1 is cum_decomp_start, b.3 is decomp_size
                let block_start = b.1;
                let block_end = b.1 + b.3;
                
                if block_end <= *record_offset {
                    std::cmp::Ordering::Less
                } else if block_start > *record_offset {
                    std::cmp::Ordering::Greater
                } else {
                    std::cmp::Ordering::Equal
                }
            }) {
                Ok(idx) => idx,
                Err(idx) => idx.saturating_sub(1),
            };

            if block_idx < block_offsets.len() {
                let (file_pos, cum_decomp, comp_size, decomp_size) = block_offsets[block_idx];
                let record_start = (*record_offset - cum_decomp) as u32;
                
                // Find end position: next key's offset (if in same block) or block end
                let block_end = cum_decomp + decomp_size;
                let record_end = if i + 1 < keys.len() {
                    let next_offset = keys[i + 1].1;
                    if next_offset < block_end {
                        // Next key is in the same block
                        (next_offset - cum_decomp) as u32
                    } else {
                        // Next key is in a different block, use block end
                        decomp_size as u32
                    }
                } else {
                    // Last key, use block end
                    decomp_size as u32
                };

                indexes.push(MdxIndex {
                    key_text: key_text.clone(),
                    file_pos,
                    compressed_size: comp_size as u32,
                    decompressed_size: decomp_size as u32,
                    record_block_type: 0,
                    record_start,
                    record_end,
                    offset: *record_offset as u32,
                });
            }
        }

        progress_callback(total_keys, total_keys, "Index entries built");
        Ok(indexes)
    }

    /// Lookup a word and return the definition
    pub fn lookup(&self, word: &str, ignorecase: bool) -> Result<Vec<String>> {
        // This would typically use the index database
        // For now, return empty - actual lookup happens via IndexBuilder
        Ok(Vec::new())
    }
}
