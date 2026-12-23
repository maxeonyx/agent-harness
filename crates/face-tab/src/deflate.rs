//! The link's messages, deflated: a tab's rows are mostly keys and ids, and
//! a step mostly repeats a row it sent before.
//!
//! A tab whose link says `&deflate` is sent every message but the keepalive
//! in a binary frame. The frames of one link are one raw DEFLATE stream
//! (RFC 1951), flushed at the end of each, so a message costs what it says
//! that the last 32 KiB didn't; a message ends with a newline, which JSON
//! text never holds raw. A tab may deflate the rows it says it holds
//! ([`Hold`](harness_substrate::Hold)) too, alone, in a binary frame.

use std::io::{self, Read, Write};

use flate2::Compression;
use flate2::read::DeflateDecoder;
use flate2::write::{DeflateDecoder as Inflater, DeflateEncoder};

/// The brain's end of a link's stream.
pub struct Deflate(DeflateEncoder<Vec<u8>>);

impl Default for Deflate {
    fn default() -> Self {
        Deflate(DeflateEncoder::new(Vec::new(), Compression::default()))
    }
}

impl Deflate {
    /// The frame that carries `message`.
    pub fn frame(&mut self, message: &str) -> io::Result<Vec<u8>> {
        self.0.write_all(message.as_bytes())?;
        self.0.write_all(b"\n")?;
        self.0.flush()?;
        Ok(std::mem::take(self.0.get_mut()))
    }
}

/// The tab's end of a link's stream.
pub struct Inflate(Inflater<Vec<u8>>);

impl Default for Inflate {
    fn default() -> Self {
        Inflate(Inflater::new(Vec::new()))
    }
}

impl Inflate {
    /// The messages `frames`, one or more in a row, carry.
    pub fn messages(&mut self, frames: &[u8]) -> io::Result<Vec<u8>> {
        self.0.write_all(frames)?;
        self.0.flush()?;
        Ok(std::mem::take(self.0.get_mut()))
    }
}

/// `text` deflated alone.
pub fn deflated(text: &[u8]) -> io::Result<Vec<u8>> {
    let mut out = DeflateEncoder::new(Vec::new(), Compression::default());
    out.write_all(text)?;
    out.finish()
}

/// What [`deflated`] was given, refused past `limit` bytes.
pub fn inflated(bytes: &[u8], limit: u64) -> io::Result<String> {
    let mut text = String::new();
    DeflateDecoder::new(bytes)
        .take(limit + 1)
        .read_to_string(&mut text)?;
    if text.len() as u64 > limit {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            format!("over {limit} bytes"),
        ));
    }
    Ok(text)
}
