//! Lone surrogates. A Python `str` can hold U+D800..U+DFFF on their own (`json.loads('"\ud800"')`,
//! argv bytes decoded with `surrogateescape`); a Rust `String` cannot. Each one is kept as the
//! character at the same offset in U+10F800..U+10FFFF, the end of the last private use plane,
//! and everything that prints or compares a string reads it back as the surrogate (ADR-010).

const BASE: u32 = 0x10_F800;
const FIRST: u32 = 0xD800;
const LAST: u32 = 0xDFFF;

/// The character that stands for the lone surrogate `unit` (U+D800..U+DFFF).
pub fn to_char(unit: u32) -> char {
    debug_assert!((FIRST..=LAST).contains(&unit));
    // INFALLIBLE: BASE + (unit - FIRST) is at most U+10FFFF, a valid scalar value.
    char::from_u32(BASE + (unit - FIRST)).unwrap_or('\u{fffd}')
}

/// The lone surrogate `c` stands for, if it is one of those characters.
pub fn of(c: char) -> Option<u32> {
    let cp = c as u32;
    (cp >= BASE).then(|| FIRST + (cp - BASE))
}

/// The code point Python sees for `c`.
pub fn code_point(c: char) -> u32 {
    of(c).unwrap_or(c as u32)
}

/// `str` comparison by code point, as Python orders strings.
pub fn cmp(a: &str, b: &str) -> std::cmp::Ordering {
    a.chars().map(code_point).cmp(b.chars().map(code_point))
}

/// The text with each lone surrogate written `\udxxx`, as a stream opened with
/// `errors='backslashreplace'` (Python's stderr) writes it.
pub fn backslash_replace(text: &str) -> std::borrow::Cow<'_, str> {
    if !text.chars().any(|c| of(c).is_some()) {
        return std::borrow::Cow::Borrowed(text);
    }
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        match of(c) {
            Some(unit) => out.push_str(&format!("\\u{unit:04x}")),
            None => out.push(c),
        }
    }
    std::borrow::Cow::Owned(out)
}

/// What writing `text` to a strict UTF-8 stream (Python's stdout) raises: the
/// `UnicodeEncodeError` text for the first run of lone surrogates, positions in characters.
pub fn encode_error(text: &str) -> Option<String> {
    let chars: Vec<char> = text.chars().collect();
    let start = chars.iter().position(|c| of(*c).is_some())?;
    let end = chars[start..]
        .iter()
        .position(|c| of(*c).is_none())
        .map_or(chars.len(), |n| start + n);
    Some(if end - start == 1 {
        format!(
            "'utf-8' codec can't encode character '\\u{:04x}' in position {start}: surrogates not allowed",
            code_point(chars[start])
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
    let mut rest = bytes;
    loop {
        match std::str::from_utf8(rest) {
            Ok(text) => {
                out.push_str(text);
                return out;
            }
            Err(e) => {
                let (good, bad) = rest.split_at(e.valid_up_to());
                // INFALLIBLE: `valid_up_to` marks where the valid UTF-8 prefix ends.
                out.push_str(std::str::from_utf8(good).unwrap_or_default());
                let skip = e.error_len().unwrap_or(bad.len());
                for b in &bad[..skip] {
                    out.push(to_char(0xDC00 + u32::from(*b)));
                }
                rest = &bad[skip..];
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn surrogates_round_trip_and_print_as_python_does() {
        let s: String = ['a', to_char(0xDD0E), 'b'].iter().collect();
        assert_eq!(of(s.chars().nth(1).unwrap()), Some(0xDD0E));
        assert_eq!(backslash_replace(&s), "a\\udd0eb");
        assert_eq!(
            encode_error(&s).unwrap(),
            "'utf-8' codec can't encode character '\\udd0e' in position 1: surrogates not allowed"
        );
        let two: String = [to_char(0xD800), to_char(0xDC00)].iter().collect();
        assert_eq!(
            encode_error(&two).unwrap(),
            "'utf-8' codec can't encode characters in position 0-1: surrogates not allowed"
        );
        assert_eq!(decode_escape(b"f\xedo"), format!("f{}o", to_char(0xDCED)));
        // U+D800 sorts below U+E000 and above U+D7FF, as in Python.
        assert!(cmp(&to_char(0xD800).to_string(), "\u{e000}").is_lt());
        assert!(cmp(&to_char(0xD800).to_string(), "\u{d7ff}").is_gt());
    }
}
