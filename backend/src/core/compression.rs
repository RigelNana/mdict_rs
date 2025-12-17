//! Compression/decompression utilities for MDX/MDD files
//!
//! Supports:
//! - zlib (engine version >= 2.0)
//! - LZO (engine version < 2.0)

use crate::error::{AppError, Result};
use flate2::read::ZlibDecoder;
use std::io::Read;

/// Compression method used in MDict files
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum CompressionMethod {
    None = 0,
    Lzo = 1,
    Zlib = 2,
}

impl TryFrom<u8> for CompressionMethod {
    type Error = AppError;

    fn try_from(value: u8) -> Result<Self> {
        match value {
            0 => Ok(CompressionMethod::None),
            1 => Ok(CompressionMethod::Lzo),
            2 => Ok(CompressionMethod::Zlib),
            _ => Err(AppError::DecompressionError(format!(
                "Unknown compression method: {}",
                value
            ))),
        }
    }
}

/// Decompress data using zlib
pub fn decompress_zlib(data: &[u8]) -> Result<Vec<u8>> {
    let mut decoder = ZlibDecoder::new(data);
    let mut decompressed = Vec::new();
    decoder
        .read_to_end(&mut decompressed)
        .map_err(|e| AppError::DecompressionError(format!("Zlib decompression failed: {}", e)))?;
    Ok(decompressed)
}

/// Decompress data using LZO
pub fn decompress_lzo(data: &[u8], decompressed_size: usize) -> Result<Vec<u8>> {
    // LZO header format: 0xf0 + big-endian u32 decompressed size
    let mut lzo_data = Vec::with_capacity(5 + data.len());
    lzo_data.push(0xf0);
    lzo_data.extend_from_slice(&(decompressed_size as u32).to_be_bytes());
    lzo_data.extend_from_slice(data);

    let lzo = minilzo_rs::LZO::init()
        .map_err(|e| AppError::DecompressionError(format!("LZO initialization failed: {:?}", e)))?;
    lzo.decompress_safe(&lzo_data, decompressed_size)
        .map_err(|e| AppError::DecompressionError(format!("LZO decompression failed: {:?}", e)))
}

/// Decompress a block based on compression method
pub fn decompress_block(
    data: &[u8],
    method: CompressionMethod,
    decompressed_size: usize,
) -> Result<Vec<u8>> {
    match method {
        CompressionMethod::None => Ok(data.to_vec()),
        CompressionMethod::Lzo => decompress_lzo(data, decompressed_size),
        CompressionMethod::Zlib => decompress_zlib(data),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use flate2::write::ZlibEncoder;
    use flate2::Compression;
    use std::io::Write;

    #[test]
    fn test_zlib_roundtrip() {
        let original = b"Hello, MDict! This is a test string for compression.";

        // Compress
        let mut encoder = ZlibEncoder::new(Vec::new(), Compression::default());
        encoder.write_all(original).unwrap();
        let compressed = encoder.finish().unwrap();

        // Decompress
        let decompressed = decompress_zlib(&compressed).unwrap();

        assert_eq!(original.as_slice(), decompressed.as_slice());
    }
}
