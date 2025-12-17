//! MDD file parser
//!
//! Parses MDict resource files (.mdd) containing images, audio, CSS, etc.

use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};

use byteorder::{BigEndian, LittleEndian, ReadBytesExt};
use encoding_rs::UTF_16LE;

use crate::error::{AppError, Result};
use super::compression::{CompressionMethod, decompress_block};
use super::crypto::{EncryptionMethod, decrypt_block, ripemd128};

/// MDD resource file header
#[derive(Debug, Clone)]
pub struct MddHeader {
    /// Engine version
    pub version: f32,
    /// File format
    pub format: String,
    /// Encryption flag
    pub encrypted: u8,
}

/// MDD resource file parser
pub struct MddParser {
    /// File path
    path: PathBuf,
    /// Header information
    pub header: MddHeader,
    /// Number format width (4 or 8 bytes)
    number_width: usize,
    /// Key block offset
    key_block_offset: u64,
}

/// Index entry for a resource
#[derive(Debug, Clone)]
pub struct MddIndex {
    /// Resource key (e.g., "\\css\\style.css")
    pub key: String,
    /// File position
    pub file_pos: u64,
    /// Compressed size
    pub compressed_size: u32,
    /// Decompressed size
    pub decompressed_size: u32,
    /// Record start offset
    pub record_start: u32,
    /// Record end offset
    pub record_end: u32,
}

impl MddParser {
    /// Open an MDD file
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

        // Read adler32 checksum
        let _adler32 = file.read_u32::<LittleEndian>()
            .map_err(|e| AppError::IoError(e))?;

        // Parse header
        let header = Self::parse_header(&header_bytes)?;

        // Determine number width based on version
        let number_width = if header.version >= 2.0 { 8 } else { 4 };

        // Current position is the key block offset
        let key_block_offset = file.stream_position()
            .map_err(|e| AppError::IoError(e))?;

        Ok(Self {
            path: path.to_path_buf(),
            header,
            number_width,
            key_block_offset,
        })
    }

    /// Parse header XML
    fn parse_header(data: &[u8]) -> Result<MddHeader> {
        let (header_str, _, _) = UTF_16LE.decode(data);
        let header_str = header_str.trim_end_matches('\0');

        // Parse attributes
        let mut version: f32 = 2.0;
        let mut format = String::new();
        let mut encrypted: u8 = 0;

        let re = regex::Regex::new(r#"(\w+)="([^"]*)"#)
            .map_err(|e| AppError::InvalidMdx(e.to_string()))?;

        for cap in re.captures_iter(header_str) {
            let key = cap.get(1).map(|m| m.as_str()).unwrap_or("");
            let value = cap.get(2).map(|m| m.as_str()).unwrap_or("");
            
            match key {
                "GeneratedByEngineVersion" | "RequiredEngineVersion" => {
                    version = value.parse().unwrap_or(2.0);
                }
                "Format" => {
                    format = value.to_string();
                }
                "Encrypted" => {
                    encrypted = if value == "Yes" { 1 } else { value.parse().unwrap_or(0) };
                }
                _ => {}
            }
        }

        Ok(MddHeader {
            version,
            format,
            encrypted,
        })
    }

    /// Get file path
    pub fn path(&self) -> &Path {
        &self.path
    }

    /// Read a number based on version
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

    /// Build index entries
    pub fn build_index(&self) -> Result<Vec<MddIndex>> {
        let mut file = File::open(&self.path)?;
        file.seek(SeekFrom::Start(self.key_block_offset))?;

        // Read key block header
        let num_key_blocks = self.read_number(&mut file)?;
        let num_entries = self.read_number(&mut file)?;

        let key_block_info_decomp_size = if self.header.version >= 2.0 {
            self.read_number(&mut file)?
        } else {
            0
        };

        let key_block_info_size = self.read_number(&mut file)?;
        let key_block_size = self.read_number(&mut file)?;

        if self.header.version >= 2.0 {
            file.read_u32::<BigEndian>()?; // Adler32
        }

        tracing::debug!(
            "MDD Key blocks: {}, entries: {}, info_size: {}, block_size: {}",
            num_key_blocks, num_entries, key_block_info_size, key_block_size
        );

        // Read key block info (compressed for v2.0+)
        let mut key_block_info_compressed = vec![0u8; key_block_info_size as usize];
        file.read_exact(&mut key_block_info_compressed)?;

        // Decode key block info
        let key_block_info = self.decode_key_block_info(&key_block_info_compressed, key_block_info_decomp_size as usize)?;

        // Read key blocks
        let mut key_block_data = vec![0u8; key_block_size as usize];
        file.read_exact(&mut key_block_data)?;

        // Parse keys from key blocks
        let keys = self.decode_key_blocks(&key_block_data, &key_block_info)?;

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

        // Record data starts here
        let record_data_offset = file.stream_position()?;

        // Build index entries
        let indexes = self.build_index_entries(&keys, &record_block_info, record_data_offset)?;

        Ok(indexes)
    }

    /// Decode key block info
    fn decode_key_block_info(&self, data: &[u8], decomp_size: usize) -> Result<Vec<(u64, u64, u64)>> {
        // For version >= 2.0, data is zlib compressed
        let decompressed = if self.header.version >= 2.0 && data.len() >= 4 && data[0] == 0x02 {
            // Skip 8 bytes header, decompress rest
            if data.len() > 8 {
                decompress_block(&data[8..], CompressionMethod::Zlib, decomp_size)?
            } else {
                return Err(AppError::InvalidMdx("Key block info too short".into()));
            }
        } else {
            data.to_vec()
        };

        // Parse key block info entries (num_entries, comp_size, decomp_size)
        let mut result = Vec::new();
        let mut offset = 0;
        let bytes = &decompressed;

        while offset < bytes.len() {
            if self.number_width == 8 {
                if offset + 24 > bytes.len() { break; }
                let num_entries = u64::from_be_bytes(bytes[offset..offset+8].try_into().unwrap());
                offset += 8;
                
                // First key size (UTF-16LE)
                let first_key_size = u16::from_be_bytes(bytes[offset..offset+2].try_into().unwrap()) as usize;
                offset += 2;
                offset += first_key_size * 2 + 2; // Skip first key + null terminator
                
                // Last key size
                let last_key_size = u16::from_be_bytes(bytes[offset..offset+2].try_into().unwrap()) as usize;
                offset += 2;
                offset += last_key_size * 2 + 2; // Skip last key + null terminator
                
                if offset + 16 > bytes.len() { break; }
                let comp_size = u64::from_be_bytes(bytes[offset..offset+8].try_into().unwrap());
                offset += 8;
                let decomp_size = u64::from_be_bytes(bytes[offset..offset+8].try_into().unwrap());
                offset += 8;

                result.push((num_entries, comp_size, decomp_size));
            } else {
                // Version 1.x
                if offset + 12 > bytes.len() { break; }
                let num_entries = u32::from_be_bytes(bytes[offset..offset+4].try_into().unwrap()) as u64;
                offset += 4;
                
                let first_key_size = bytes[offset] as usize;
                offset += 1;
                offset += first_key_size + 1;
                
                let last_key_size = bytes[offset] as usize;
                offset += 1;
                offset += last_key_size + 1;
                
                if offset + 8 > bytes.len() { break; }
                let comp_size = u32::from_be_bytes(bytes[offset..offset+4].try_into().unwrap()) as u64;
                offset += 4;
                let decomp_size = u32::from_be_bytes(bytes[offset..offset+4].try_into().unwrap()) as u64;
                offset += 4;

                result.push((num_entries, comp_size, decomp_size));
            }
        }

        Ok(result)
    }

    /// Decode key blocks
    fn decode_key_blocks(&self, data: &[u8], info: &[(u64, u64, u64)]) -> Result<Vec<(String, u64)>> {
        let mut keys = Vec::new();
        let mut offset = 0;

        for (num_entries, comp_size, decomp_size) in info {
            if offset + *comp_size as usize > data.len() {
                break;
            }

            let block_data = &data[offset..offset + *comp_size as usize];
            offset += *comp_size as usize;

            // Decode block
            let decompressed = self.decode_block(block_data, *decomp_size as usize)?;

            // Parse keys from decompressed data (UTF-16LE for MDD)
            let mut key_offset = 0;
            for _ in 0..*num_entries {
                // Read key ID (8 or 4 bytes)
                if self.number_width == 8 {
                    if key_offset + 8 > decompressed.len() { break; }
                    let key_id = u64::from_be_bytes(decompressed[key_offset..key_offset+8].try_into().unwrap());
                    key_offset += 8;

                    // Read key text (UTF-16LE, null-terminated)
                    let key_start = key_offset;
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
                    if key_offset + 4 > decompressed.len() { break; }
                    let key_id = u32::from_be_bytes(decompressed[key_offset..key_offset+4].try_into().unwrap()) as u64;
                    key_offset += 4;

                    let key_start = key_offset;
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
                    key_offset += 2;
                    keys.push((key, key_id));
                }
            }
        }

        Ok(keys)
    }

    /// Decode a compressed block
    fn decode_block(&self, block: &[u8], decompressed_size: usize) -> Result<Vec<u8>> {
        if block.len() < 8 {
            return Err(AppError::InvalidMdx("Block too short".into()));
        }

        let info = u32::from_le_bytes(block[0..4].try_into().unwrap());
        let compression_method = (info & 0xf) as u8;
        let encryption_method = ((info >> 4) & 0xf) as u8;
        let encryption_size = ((info >> 8) & 0xff) as usize;

        let adler32_bytes: [u8; 4] = block[4..8].try_into().unwrap();
        let data = &block[8..];

        let key = ripemd128(&adler32_bytes).to_vec();

        let decrypted = decrypt_block(
            data,
            EncryptionMethod::try_from(encryption_method)?,
            encryption_size.min(data.len()),
            &key,
        )?;

        decompress_block(
            &decrypted,
            CompressionMethod::try_from(compression_method)?,
            decompressed_size,
        )
    }

    /// Build index entries from keys and record block info
    fn build_index_entries(
        &self,
        keys: &[(String, u64)],
        record_info: &[(u64, u64)],
        record_data_offset: u64,
    ) -> Result<Vec<MddIndex>> {
        let mut indexes = Vec::new();

        // Build block offsets
        let mut block_offsets = Vec::new();
        let mut offset = record_data_offset;
        let mut decomp_offset = 0u64;

        for (comp_size, decomp_size) in record_info {
            block_offsets.push((offset, decomp_offset, *comp_size, *decomp_size));
            offset += comp_size;
            decomp_offset += decomp_size;
        }

        // For each key, find which record block it belongs to
        for i in 0..keys.len() {
            let (key_text, record_offset) = &keys[i];
            
            // Find the block containing this record
            let mut block_idx = 0;
            let mut cum_decomp = 0u64;
            
            for (j, (_, _, _, decomp_size)) in block_offsets.iter().enumerate() {
                if *record_offset < cum_decomp + decomp_size {
                    block_idx = j;
                    break;
                }
                cum_decomp += decomp_size;
            }

            if block_idx < block_offsets.len() {
                let (file_pos, _, comp_size, decomp_size) = block_offsets[block_idx];
                let record_start = (*record_offset - cum_decomp) as u32;
                
                // Find end position
                let block_end = cum_decomp + decomp_size;
                let record_end = if i + 1 < keys.len() {
                    let next_offset = keys[i + 1].1;
                    if next_offset < block_end {
                        (next_offset - cum_decomp) as u32
                    } else {
                        decomp_size as u32
                    }
                } else {
                    decomp_size as u32
                };

                indexes.push(MddIndex {
                    key: key_text.clone(),
                    file_pos,
                    compressed_size: comp_size as u32,
                    decompressed_size: decomp_size as u32,
                    record_start,
                    record_end,
                });
            }
        }

        Ok(indexes)
    }

    /// Lookup a resource by key and return the data
    pub fn lookup(&self, key: &str) -> Result<Option<Vec<u8>>> {
        // This would typically use the index database
        // Actual implementation happens via IndexBuilder
        Ok(None)
    }
}

/// Find all MDD files for an MDX file
pub fn find_mdd_files(mdx_path: &Path) -> Vec<PathBuf> {
    let mut mdd_files = Vec::new();
    
    let parent = mdx_path.parent().unwrap_or(Path::new("."));
    let stem = mdx_path.file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("");

    // Main MDD file (same name as MDX)
    let main_mdd = mdx_path.with_extension("mdd");
    if main_mdd.exists() {
        mdd_files.push(main_mdd);
    }

    // Additional MDD files (name.1.mdd, name.2.mdd, etc.)
    if let Ok(entries) = std::fs::read_dir(parent) {
        let re = regex::Regex::new(&format!(r"^{}\.\d+\.mdd$", regex::escape(stem)))
            .unwrap();
        
        for entry in entries.filter_map(|e| e.ok()) {
            let filename = entry.file_name();
            let filename_str = filename.to_string_lossy();
            if re.is_match(&filename_str) {
                mdd_files.push(entry.path());
            }
        }
    }

    // Sort by name to ensure consistent order
    mdd_files.sort();
    mdd_files
}
