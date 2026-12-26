//! Small, exact text storage for frequently rebuilt catalogue badges.
//! A label's contents and formatting are unchanged; only the common short
//! result avoids allocating. Long or multilingual text falls back losslessly.
use std::{
    fmt::{self, Write},
    ops::Deref,
};

const INLINE_BYTES: usize = 24;

#[derive(Debug)]
pub(super) enum BadgeText {
    Inline { len: u8, bytes: [u8; INLINE_BYTES] },
    Heap(String),
}

impl BadgeText {
    pub(super) fn format(args: fmt::Arguments<'_>) -> Self {
        let mut text = Self::Inline {
            len: 0,
            bytes: [0; INLINE_BYTES],
        };
        // Equivalent to format!: the formatter itself may report an error,
        // but the destination always accepts the complete displayed text.
        fmt::write(&mut text, args).expect("format catalogue badge");
        text
    }

    pub(super) fn as_str(&self) -> &str {
        match self {
            Self::Inline { len, bytes } => {
                // write_str copies whole UTF-8 strings; it never splits a
                // code point or exposes the unused suffix.
                std::str::from_utf8(&bytes[..usize::from(*len)]).expect("valid badge text")
            }
            Self::Heap(text) => text,
        }
    }
}

impl Write for BadgeText {
    fn write_str(&mut self, text: &str) -> fmt::Result {
        match self {
            Self::Inline { len, bytes } => {
                let used = usize::from(*len);
                if text.len() <= INLINE_BYTES - used {
                    let end = used + text.len();
                    bytes[used..end].copy_from_slice(text.as_bytes());
                    *len = end as u8;
                } else {
                    let mut heap = String::with_capacity(used + text.len());
                    heap.push_str(std::str::from_utf8(&bytes[..used]).expect("valid badge prefix"));
                    heap.push_str(text);
                    *self = Self::Heap(heap);
                }
            }
            Self::Heap(heap) => heap.push_str(text),
        }
        Ok(())
    }
}

impl Deref for BadgeText {
    type Target = str;
    fn deref(&self) -> &str {
        self.as_str()
    }
}

impl fmt::Display for BadgeText {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.pad(self.as_str())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn short_synthetic_badge_text_matches_string_formatting_without_heap() {
        for label in ["", "A", "14", "neutral label", "A/B", "é × 中"] {
            let expected = format!("[{label}]");
            let actual = BadgeText::format(format_args!("[{label}]"));
            assert_eq!(actual.as_str(), expected);
            assert!(matches!(actual, BadgeText::Inline { .. }));
        }
        for (a, b) in [
            (0_f32, -0.0_f32),
            (1.234_f32, 5.678_f32),
            (10.12_f32, 1234.56_f32),
            (f32::INFINITY, f32::NAN),
        ] {
            let expected = format!("{a}/{b}m");
            let actual = BadgeText::format(format_args!("{a}/{b}m"));
            assert_eq!(actual.as_str(), expected);
            assert!(matches!(actual, BadgeText::Inline { .. }));
        }
    }

    #[test]
    fn exact_capacity_and_unicode_spill_preserve_every_byte() {
        let exact = "abcdefghijklmnopqrstuvwx";
        assert_eq!(exact.len(), INLINE_BYTES);
        let actual = BadgeText::format(format_args!("{exact}"));
        assert!(matches!(actual, BadgeText::Inline { .. }));
        assert_eq!(actual.as_str(), exact);

        let tail = "é中";
        let expected = format!("{exact}{tail}!");
        let actual = BadgeText::format(format_args!("{exact}{tail}!"));
        assert!(matches!(actual, BadgeText::Heap(_)));
        assert_eq!(actual.as_str(), expected);
        assert_eq!(format!("{actual}"), expected);

        let synthetic = format!("{}/{}m", f32::MAX, f32::MIN_POSITIVE);
        let actual = BadgeText::format(format_args!("{}/{}m", f32::MAX, f32::MIN_POSITIVE));
        assert!(matches!(actual, BadgeText::Heap(_)));
        assert_eq!(actual.as_str(), synthetic);
    }

    #[test]
    fn repeated_write_never_truncates_and_display_padding_matches_string() {
        let mut text = BadgeText::format(format_args!(""));
        for s in ["abcdefghijklmnopqrstuvw", "é", "tail", "中"] {
            text.write_str(s).unwrap();
        }
        let expected = "abcdefghijklmnopqrstuvwétail中";
        assert_eq!(text.as_str(), expected);
        assert_eq!(format!("{text:>40}"), format!("{expected:>40}"));
        assert!(std::mem::size_of::<BadgeText>() <= 40);
    }
}
