use std::io::Write;

use super::*;

fn gzip(data: &[u8]) -> Vec<u8> {
    let mut e = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::default());
    e.write_all(data).unwrap();
    e.finish().unwrap()
}

#[test]
fn empty_body_has_no_text() {
    let b = captured_body(b"", 0, None, Some("text/html"));
    assert_eq!(b, CapturedBody::default());
}

#[test]
fn plain_text_is_shown_as_is() {
    let b = captured_body("héllo".as_bytes(), 6, None, Some("text/plain"));
    assert_eq!(b.text.as_deref(), Some("héllo"));
    assert_eq!((b.size_bytes, b.is_binary, b.truncated), (6, false, false));
    assert_eq!(b.decoded_from, None);
}

#[test]
fn decodes_gzip_brotli_and_deflate() {
    let gz = gzip(b"zipped");
    let b = captured_body(&gz, gz.len() as u64, Some("gzip"), None);
    assert_eq!(
        (b.text.as_deref(), b.decoded_from.as_deref()),
        (Some("zipped"), Some("gzip"))
    );
    assert_eq!(b.size_bytes, gz.len() as u64);

    let mut br = Vec::new();
    brotli::CompressorWriter::new(&mut br, 4096, 5, 22)
        .write_all(b"brotli!")
        .unwrap();
    let b = captured_body(&br, br.len() as u64, Some("BR"), None);
    assert_eq!(b.text.as_deref(), Some("brotli!"));

    let mut z = flate2::write::ZlibEncoder::new(Vec::new(), flate2::Compression::default());
    z.write_all(b"zlib").unwrap();
    let z = z.finish().unwrap();
    assert_eq!(
        captured_body(&z, z.len() as u64, Some("deflate"), None)
            .text
            .as_deref(),
        Some("zlib")
    );

    let mut raw = flate2::write::DeflateEncoder::new(Vec::new(), flate2::Compression::default());
    raw.write_all(b"raw deflate").unwrap();
    let raw = raw.finish().unwrap();
    assert_eq!(
        captured_body(&raw, raw.len() as u64, Some("deflate"), None)
            .text
            .as_deref(),
        Some("raw deflate")
    );
}

#[test]
fn unknown_or_broken_encodings_report_an_error() {
    let b = captured_body(b"abc", 3, Some("zstd"), None);
    assert_eq!(b.text, None);
    assert!(b.decode_error.unwrap().contains("zstd"));

    let b = captured_body(b"not gzip", 8, Some("gzip"), None);
    assert!(b.decode_error.is_some());
}

#[test]
fn identity_encoding_is_plain() {
    let b = captured_body(b"x", 1, Some("identity"), None);
    assert_eq!((b.text.as_deref(), b.decoded_from), (Some("x"), None));
}

#[test]
fn binary_by_content_type_or_bytes() {
    assert!(captured_body(b"GIF89a", 6, None, Some("image/gif")).is_binary);
    assert!(captured_body(b"abc", 3, None, Some("application/octet-stream; x=1")).is_binary);
    assert!(captured_body(b"a\0b", 3, None, Some("text/plain")).is_binary);
    assert!(captured_body(&[0xff, 0xfe, 0x41, 0x42], 4, None, None).is_binary);
    // SVG is text.
    assert!(!captured_body(b"<svg/>", 6, None, Some("image/svg+xml")).is_binary);
}

#[test]
fn long_bodies_are_cut_for_display() {
    let big = "a".repeat(MAX_DISPLAY + 10);
    let b = captured_body(big.as_bytes(), big.len() as u64, None, None);
    assert!(b.truncated);
    assert_eq!(b.text.unwrap().len(), MAX_DISPLAY);

    // Recorded bytes shorter than the body: cut too.
    let b = captured_body(b"abc", 100, None, None);
    assert!(b.truncated);
    assert_eq!(b.size_bytes, 100);
}

#[test]
fn a_character_cut_at_the_end_is_dropped() {
    let mut bytes = "abc".as_bytes().to_vec();
    bytes.extend_from_slice(&"é".as_bytes()[..1]);
    let b = captured_body(&bytes, 10, None, None);
    assert!(!b.is_binary);
    assert_eq!(b.text.as_deref(), Some("abc"));
}

#[test]
fn a_cut_gzip_stream_keeps_what_was_decoded() {
    let data = "line of text\n".repeat(5000);
    let gz = gzip(data.as_bytes());
    let half = &gz[..gz.len() / 2];
    let b = captured_body(half, gz.len() as u64, Some("gzip"), None);
    assert!(b.truncated);
    assert!(b.text.unwrap().starts_with("line of text\n"));
}

#[test]
fn recorder_counts_everything_but_keeps_the_first_bytes() {
    let mut r = BodyRecorder::default();
    let chunk = vec![b'x'; 1024 * 1024];
    for _ in 0..5 {
        r.push(&chunk);
    }
    assert_eq!(r.size(), 5 * 1024 * 1024);
    let b = r.finish(None, Some("text/plain"));
    assert!(b.truncated);
    assert_eq!(b.size_bytes, 5 * 1024 * 1024);
}
