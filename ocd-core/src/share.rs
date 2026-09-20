//! Share codes.
//!
//! A community dungeon travels as one URL, so the game needs no backend at all
//! to accept contributions: paste a link, play someone's map.
//!
//! base64url with no padding, because the code ends up inside a query string
//! where `+`, `/` and `=` would all have to be escaped. Encoding is not
//! compression and not security — the map text is recoverable by anyone, which
//! is the point.

const ALPHABET: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";

pub fn encode(src: &str) -> String {
    let bytes = src.as_bytes();
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let b = [
            chunk[0],
            *chunk.get(1).unwrap_or(&0),
            *chunk.get(2).unwrap_or(&0),
        ];
        let n = ((b[0] as u32) << 16) | ((b[1] as u32) << 8) | b[2] as u32;
        let digits = [
            (n >> 18) & 63,
            (n >> 12) & 63,
            (n >> 6) & 63,
            n & 63,
        ];
        for (i, d) in digits.iter().enumerate() {
            if i <= chunk.len() {
                out.push(ALPHABET[*d as usize] as char);
            }
        }
    }
    out
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum DecodeError {
    BadCharacter(char),
    BadLength,
    NotUtf8,
}

impl core::fmt::Display for DecodeError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            DecodeError::BadCharacter(c) => write!(f, "{c:?} is not part of a share code"),
            DecodeError::BadLength => write!(f, "the share code is truncated"),
            DecodeError::NotUtf8 => write!(f, "the share code does not decode to text"),
        }
    }
}

pub fn decode(code: &str) -> Result<String, DecodeError> {
    let mut acc: u32 = 0;
    let mut bits = 0;
    let mut bytes = Vec::with_capacity(code.len() * 3 / 4 + 1);
    for c in code.chars() {
        // Tolerate whitespace and padding: share codes get wrapped by chat
        // clients and pasted back with stray newlines.
        if c.is_whitespace() || c == '=' {
            continue;
        }
        let v = ALPHABET
            .iter()
            .position(|a| *a as char == c)
            .ok_or(DecodeError::BadCharacter(c))? as u32;
        acc = (acc << 6) | v;
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            bytes.push((acc >> bits) as u8);
        }
    }
    // Leftover bits must be zero padding; anything else means a mangled code.
    if bits >= 6 {
        return Err(DecodeError::BadLength);
    }
    String::from_utf8(bytes).map_err(|_| DecodeError::NotUtf8)
}
