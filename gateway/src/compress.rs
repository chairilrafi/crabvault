use std::io::{Read, Write};

use flate2::read::GzDecoder;
use flate2::write::GzEncoder;
use flate2::Compression;

/// Gzip-compress `data`.
pub fn compress(data: &[u8]) -> Vec<u8> {
    let mut enc = GzEncoder::new(Vec::new(), Compression::default());
    enc.write_all(data).expect("write to vec cannot fail");
    enc.finish().expect("finish cannot fail")
}

/// Decompress gzip `data`.
pub fn decompress(data: &[u8]) -> std::io::Result<Vec<u8>> {
    let mut dec = GzDecoder::new(data);
    let mut out = Vec::new();
    dec.read_to_end(&mut out)?;
    Ok(out)
}

/// Whether `data` begins with the gzip magic bytes.
pub fn is_gzipped(data: &[u8]) -> bool {
    data.len() >= 2 && data[0] == 0x1f && data[1] == 0x8b
}

/// Whether a content type benefits from compression. Binary formats (png/jpg/mp4)
/// are typically already compressed, so this helper flags text-like types only.
pub fn is_compressible(content_type: &str) -> bool {
    matches!(
        content_type.to_lowercase().as_str(),
        "application/json"
            | "text/plain"
            | "text/html"
            | "text/css"
            | "text/javascript"
            | "application/javascript"
            | "application/xml"
            | "image/svg+xml"
            | "application/x-www-form-urlencoded"
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn roundtrip() {
        let data = b"hello world hello world".repeat(100);
        let c = compress(&data);
        assert!(is_gzipped(&c));
        assert!(c.len() < data.len());
        let d = decompress(&c).unwrap();
        assert_eq!(d, data);
    }

    #[test]
    fn content_type_heuristics() {
        assert!(is_compressible("application/json"));
        assert!(is_compressible("text/plain"));
        assert!(!is_compressible("image/png"));
        assert!(!is_compressible("image/jpeg"));
    }
}
