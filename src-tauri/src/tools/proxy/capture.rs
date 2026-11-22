//! Recording of request/response bodies as they pass through the proxy, and turning them into
//! displayable text (Content-Encoding decoded, binary detected, size-capped).

use std::io::Read;

use super::models::CapturedBody;

/// Raw bytes kept per body (the rest is forwarded but not recorded).
pub const MAX_CAPTURE: usize = 4 * 1024 * 1024;
/// Decoded text shown per body.
pub const MAX_DISPLAY: usize = 1024 * 1024;

/// Accumulates a body's first [`MAX_CAPTURE`] bytes and counts its full size.
#[derive(Debug, Default)]
pub struct BodyRecorder {
    buf: Vec<u8>,
    size: u64,
}

impl BodyRecorder {
    pub fn push(&mut self, chunk: &[u8]) {
        self.size += chunk.len() as u64;
        let room = MAX_CAPTURE.saturating_sub(self.buf.len());
        self.buf.extend_from_slice(&chunk[..chunk.len().min(room)]);
    }

    pub fn size(&self) -> u64 {
        self.size
    }

    pub fn finish(
        &self,
        content_encoding: Option<&str>,
        content_type: Option<&str>,
    ) -> CapturedBody {
        captured_body(&self.buf, self.size, content_encoding, content_type)
    }
}

/// Builds the displayable body from the recorded bytes (`raw`, possibly cut) and the full size.
pub fn captured_body(
    raw: &[u8],
    total: u64,
    content_encoding: Option<&str>,
    content_type: Option<&str>,
) -> CapturedBody {
    let mut body = CapturedBody {
        size_bytes: total,
        ..CapturedBody::default()
    };
    if total == 0 {
        return body;
    }
    let raw_cut = (raw.len() as u64) < total;

    let encoding = content_encoding
        .map(|e| e.trim().to_ascii_lowercase())
        .filter(|e| !e.is_empty() && e != "identity");
    let (decoded, decode_cut) = match encoding.as_deref() {
        None => (raw[..raw.len().min(MAX_DISPLAY + 1)].to_vec(), false),
        Some(enc) => match decode(enc, raw) {
            Ok((bytes, cut)) => {
                body.decoded_from = Some(enc.to_string());
                (bytes, cut)
            }
            Err(e) => {
                body.decode_error = Some(e);
                return body;
            }
        },
    };

    if is_binary_type(content_type) || looks_binary(&decoded) {
        body.is_binary = true;
        return body;
    }
    let shown = &decoded[..decoded.len().min(MAX_DISPLAY)];
    body.truncated = raw_cut || decode_cut || decoded.len() > MAX_DISPLAY;
    body.text = Some(utf8_prefix(shown));
    body
}

/// Decodes up to `MAX_DISPLAY + 1` bytes. A stream that ends early (cut capture) keeps what was
/// decoded and reports it as cut.
fn decode(encoding: &str, raw: &[u8]) -> Result<(Vec<u8>, bool), String> {
    let limit = (MAX_DISPLAY + 1) as u64;
    let mut out = Vec::new();
    let result = match encoding {
        "gzip" | "x-gzip" => flate2::read::MultiGzDecoder::new(raw)
            .take(limit)
            .read_to_end(&mut out),
        "deflate" => {
            // "deflate" is meant to be zlib-wrapped, but some servers send raw deflate.
            let zlib = flate2::read::ZlibDecoder::new(raw)
                .take(limit)
                .read_to_end(&mut out);
            if zlib.is_err() && out.is_empty() {
                flate2::read::DeflateDecoder::new(raw)
                    .take(limit)
                    .read_to_end(&mut out)
            } else {
                zlib
            }
        }
        "br" => brotli::Decompressor::new(raw, 4096)
            .take(limit)
            .read_to_end(&mut out),
        other => return Err(format!("{other}-encoded body is not decoded for display")),
    };
    match result {
        Ok(_) => Ok((out, false)),
        Err(_) if !out.is_empty() => Ok((out, true)),
        Err(e) => Err(format!("could not decode the {encoding} body: {e}")),
    }
}

fn is_binary_type(content_type: Option<&str>) -> bool {
    let Some(ct) = content_type else { return false };
    let ct = ct.to_ascii_lowercase();
    let mime = ct.split(';').next().unwrap_or("").trim();
    ["image/", "audio/", "video/", "font/"]
        .iter()
        .any(|p| mime.starts_with(p) && mime != "image/svg+xml")
        || matches!(
            mime,
            "application/octet-stream"
                | "application/pdf"
                | "application/zip"
                | "application/gzip"
                | "application/wasm"
                | "application/x-protobuf"
                | "application/protobuf"
                | "application/grpc"
        )
}

/// NUL bytes or invalid UTF-8 (other than a character cut at the very end).
fn looks_binary(bytes: &[u8]) -> bool {
    if bytes.contains(&0) {
        return true;
    }
    match std::str::from_utf8(bytes) {
        Ok(_) => false,
        Err(e) => e.error_len().is_some() || bytes.len() - e.valid_up_to() > 3,
    }
}

/// The longest valid UTF-8 prefix (drops a character cut at the end).
fn utf8_prefix(bytes: &[u8]) -> String {
    match std::str::from_utf8(bytes) {
        Ok(s) => s.to_string(),
        Err(e) => String::from_utf8_lossy(&bytes[..e.valid_up_to()]).into_owned(),
    }
}

#[cfg(test)]
#[path = "capture_tests.rs"]
mod tests;
