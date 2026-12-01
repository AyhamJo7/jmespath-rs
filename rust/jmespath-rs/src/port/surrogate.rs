//! Python text in a Rust `String`. A Python `str` is any sequence of code points, lone surrogates
//! (U+D800..U+DFFF, from a `"\ud800"` JSON escape or an argument byte that is not UTF-8) included;
//! a Rust `String` cannot hold those. The port keeps Python text in a prefix code (ADR-010):
//!
//! - a lone surrogate `u` is `ESC` followed by the character U+10F000 + (`u` - U+D800);
//! - U+10FFFF, `ESC` itself, is written twice;
//! - every other code point is itself.
//!
//! `ESC` is U+10FFFF, a permanent noncharacter, so plain Rust text is already in this form unless
//! it holds U+10FFFF: text read from outside goes through [`escape`]. Anything that counts, orders,
//! prints or splits characters reads the code points back with [`points`].

use std::borrow::Cow;
use std::fmt::Write as _;

const ESC: char = '\u{10FFFF}';
const SURROGATE_BASE: u32 = 0x10_F000;
const FIRST: u32 = 0xD800;
const LAST: u32 = 0xDFFF;

fn is_surrogate(cp: u32) -> bool {
    (FIRST..=LAST).contains(&cp)
}

/// Append the code point `cp` (a lone surrogate allowed) to `out`.
pub fn push(out: &mut String, cp: u32) {
    if is_surrogate(cp) {
        out.push(ESC);
        // INFALLIBLE: U+10F000..U+10F7FF are scalar values.
        out.push(char::from_u32(SURROGATE_BASE + (cp - FIRST)).unwrap_or(ESC));
    } else if cp == ESC as u32 {
        out.push(ESC);
        out.push(ESC);
    } else if let Some(c) = char::from_u32(cp) {
        out.push(c);
    }
}

/// The Python text of these code points.
pub fn encode(points: &[u32]) -> String {
    let mut out = String::with_capacity(points.len());
    for &cp in points {
        push(&mut out, cp);
    }
    out
}

/// Plain text (read from a file, standard input, a UTF-8 argument) as Python text.
pub fn escape(plain: &str) -> Cow<'_, str> {
    if plain.contains(ESC) {
        Cow::Owned(plain.replace(ESC, "\u{10FFFF}\u{10FFFF}"))
    } else {
        Cow::Borrowed(plain)
    }
}

/// The code points of Python text, as Python iterates the `str`.
pub fn points(text: &str) -> impl Iterator<Item = u32> + '_ {
    let mut chars = text.chars();
    std::iter::from_fn(move || {
        let c = chars.next()?;
        if c != ESC {
            return Some(c as u32);
        }
        Some(match chars.clone().next() {
            Some(ESC) => {
                chars.next();
                ESC as u32
            }
            Some(n) if (SURROGATE_BASE..SURROGATE_BASE + 0x800).contains(&(n as u32)) => {
                chars.next();
                FIRST + (n as u32 - SURROGATE_BASE)
            }
            _ => ESC as u32,
        })
    })
}

/// `len(text)`.
pub fn len(text: &str) -> usize {
    points(text).count()
}

/// One `char` per code point, for code that only classifies characters: a lone surrogate reads
/// as U+FFFD, which no tokenizer rule treats specially either. Build text from the code points.
pub fn split(text: &str) -> (Vec<char>, Vec<u32>) {
    let points: Vec<u32> = points(text).collect();
    let chars = points
        .iter()
        .map(|&cp| char::from_u32(cp).unwrap_or('\u{fffd}'))
        .collect();
    (chars, points)
}

/// Whether `cp` is a lone surrogate.
pub fn is_lone(cp: u32) -> bool {
    is_surrogate(cp)
}

/// `str` comparison by code point, as Python orders strings.
pub fn cmp(a: &str, b: &str) -> std::cmp::Ordering {
    points(a).cmp(points(b))
}

/// The text with each lone surrogate written `\udxxx`, as a stream opened with
/// `errors='backslashreplace'` (Python's stderr) writes it; plain UTF-8 otherwise.
pub fn backslash_replace(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for cp in points(text) {
        match char::from_u32(cp) {
            Some(c) => out.push(c),
            None => {
                let _ = write!(out, "\\u{cp:04x}");
            }
        }
    }
    out
}

/// Python text written to a strict UTF-8 stream (Python's stdout): the plain text, or the
/// `UnicodeEncodeError` message for the first run of lone surrogates, positions in code points.
pub fn to_utf8(text: &str) -> Result<String, String> {
    let points: Vec<u32> = points(text).collect();
    let Some(start) = points.iter().position(|&cp| is_surrogate(cp)) else {
        return Ok(points.iter().filter_map(|&cp| char::from_u32(cp)).collect());
    };
    let end = points[start..]
        .iter()
        .position(|&cp| !is_surrogate(cp))
        .map_or(points.len(), |n| start + n);
    Err(if end - start == 1 {
        format!(
            "'utf-8' codec can't encode character '\\u{:04x}' in position {start}: surrogates not allowed",
            points[start]
        )
    } else {
        format!(
            "'utf-8' codec can't encode characters in position {start}-{}: surrogates not allowed",
            end - 1
        )
    })
}

/// `os.fsdecode(bytes)`: UTF-8, each byte that does not decode becoming U+DC80..U+DCFF
/// (`surrogateescape`), as Python reads `sys.argv`.
pub fn decode_escape(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len());
    for chunk in bytes.utf8_chunks() {
        out.push_str(&escape(chunk.valid()));
        for b in chunk.invalid() {
            push(&mut out, 0xDC00 + u32::from(*b));
        }
    }
    out
}

/// `os.fsencode(text)`: the bytes `decode_escape` read, U+DC80..U+DCFF back to single bytes.
/// `None` for a lone surrogate outside that range, which Python cannot encode either.
pub fn encode_escape(text: &str) -> Option<Vec<u8>> {
    let mut out = Vec::with_capacity(text.len());
    for cp in points(text) {
        match char::from_u32(cp) {
            Some(c) => out.extend_from_slice(c.encode_utf8(&mut [0; 4]).as_bytes()),
            // INFALLIBLE: the range check leaves cp - 0xDC00 in 0x80..=0xFF.
            None if (0xDC80..=0xDCFF).contains(&cp) => out.push(u8::try_from(cp - 0xDC00).ok()?),
            None => return None,
        }
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_code_point_round_trips_and_none_collide() {
        let all: Vec<u32> = (0..=0x10FFFF).collect();
        let text = encode(&all);
        assert!(points(&text).eq(all.iter().copied()));
        // The band the old one-character mapping used is plain text again.
        assert_eq!(len("\u{10f800}\u{10fffe}"), 2);
        assert_eq!(len(&escape("\u{10ffff}")), 1);
    }

    #[test]
    fn surrogates_print_compare_and_decode_as_python_does() {
        let s = encode(&[0x61, 0xDD0E, 0x62]);
        assert_eq!(len(&s), 3);
        assert_eq!(backslash_replace(&s), "a\\udd0eb");
        assert_eq!(
            to_utf8(&s).unwrap_err(),
            "'utf-8' codec can't encode character '\\udd0e' in position 1: surrogates not allowed"
        );
        assert_eq!(
            to_utf8(&encode(&[0xD800, 0xDC00])).unwrap_err(),
            "'utf-8' codec can't encode characters in position 0-1: surrogates not allowed"
        );
        assert_eq!(to_utf8(&escape("x\u{10ffff}")).unwrap(), "x\u{10ffff}");
        assert_eq!(decode_escape(b"f\xedo"), encode(&[0x66, 0xDCED, 0x6F]));
        assert_eq!(
            encode_escape(&decode_escape(b"f\xed\xf4\x8f\xbf\xbfo")).unwrap(),
            b"f\xed\xf4\x8f\xbf\xbfo"
        );
        assert!(cmp(&encode(&[0xD800]), "\u{e000}").is_lt());
        assert!(cmp(&encode(&[0xD800]), "\u{d7ff}").is_gt());
        assert!(cmp(&encode(&[0xDFFF]), "\u{10f800}").is_lt());
    }
}
