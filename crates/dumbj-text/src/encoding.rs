use thiserror::Error;

const UTF8_BOM: &[u8] = &[0xEF, 0xBB, 0xBF];
const UTF16LE_BOM: &[u8] = &[0xFF, 0xFE];
const UTF16BE_BOM: &[u8] = &[0xFE, 0xFF];

/// The characters windows-1252 puts at 0x80..=0x9F. The five bytes it leaves undefined map
/// to the C1 control of the same value, as the WHATWG encoding standard does, so every byte
/// decodes and encodes back to itself.
const WINDOWS_1252_HIGH: [char; 32] = [
    '€', '\u{81}', '‚', 'ƒ', '„', '…', '†', '‡', 'ˆ', '‰', 'Š', '‹', 'Œ', '\u{8D}', 'Ž', '\u{8F}',
    '\u{90}', '‘', '’', '“', '”', '•', '–', '—', '˜', '™', 'š', '›', 'œ', '\u{9D}', 'ž', 'Ÿ',
];

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum TextEncoding {
    #[default]
    Utf8,
    Utf8Bom,
    Utf16Le,
    Utf16Be,
    Latin1,
    Windows1252,
}

#[derive(Debug, Error, PartialEq, Eq)]
#[error("{character:?} cannot be written in {encoding}")]
pub struct EncodeError {
    pub character: char,
    pub encoding: &'static str,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Decoded {
    pub text: String,
    pub encoding: TextEncoding,
    /// Whether encoding `text` again gives back the original bytes, so the file may be
    /// edited and saved.
    pub round_trips: bool,
}

impl TextEncoding {
    /// An `.editorconfig` `charset` value.
    #[must_use]
    pub fn from_charset(charset: &str) -> Option<Self> {
        match charset.to_ascii_lowercase().as_str() {
            "utf-8" => Some(Self::Utf8),
            "utf-8-bom" => Some(Self::Utf8Bom),
            "utf-16le" => Some(Self::Utf16Le),
            "utf-16be" => Some(Self::Utf16Be),
            "latin1" => Some(Self::Latin1),
            _ => None,
        }
    }

    #[must_use]
    pub fn name(self) -> &'static str {
        match self {
            Self::Utf8 => "UTF-8",
            Self::Utf8Bom => "UTF-8 BOM",
            Self::Utf16Le => "UTF-16LE",
            Self::Utf16Be => "UTF-16BE",
            Self::Latin1 => "ISO-8859-1",
            Self::Windows1252 => "windows-1252",
        }
    }

    fn bom(self) -> &'static [u8] {
        match self {
            Self::Utf8Bom => UTF8_BOM,
            Self::Utf16Le => UTF16LE_BOM,
            Self::Utf16Be => UTF16BE_BOM,
            Self::Utf8 | Self::Latin1 | Self::Windows1252 => &[],
        }
    }

    fn from_bom(bytes: &[u8]) -> Option<Self> {
        if bytes.starts_with(UTF8_BOM) {
            Some(Self::Utf8Bom)
        } else if bytes.starts_with(UTF16LE_BOM) {
            Some(Self::Utf16Le)
        } else if bytes.starts_with(UTF16BE_BOM) {
            Some(Self::Utf16Be)
        } else {
            None
        }
    }

    /// Decodes `bytes`: a byte order mark decides first, then `declared`, then valid UTF-8,
    /// and anything else is read as windows-1252, which decodes every byte.
    #[must_use]
    pub fn decode(bytes: &[u8], declared: Option<Self>) -> Decoded {
        let encoding = Self::from_bom(bytes).or(declared).unwrap_or_else(|| {
            match std::str::from_utf8(bytes) {
                Ok(_) => Self::Utf8,
                Err(_) => Self::Windows1252,
            }
        });
        let has_bom = !encoding.bom().is_empty() && bytes.starts_with(encoding.bom());
        let body = if has_bom {
            &bytes[encoding.bom().len()..]
        } else {
            bytes
        };
        let text = match encoding {
            Self::Utf8 | Self::Utf8Bom => String::from_utf8_lossy(body).into_owned(),
            Self::Utf16Le | Self::Utf16Be => decode_utf16(body, encoding == Self::Utf16Le),
            Self::Latin1 => body.iter().map(|&byte| char::from(byte)).collect(),
            Self::Windows1252 => body.iter().map(|&byte| windows_1252_char(byte)).collect(),
        };
        let round_trips = encoding.encode(&text).is_ok_and(|encoded| encoded == bytes);
        Decoded {
            text,
            encoding,
            round_trips,
        }
    }

    /// The bytes to write for `text`, with the byte order mark the encoding carries.
    pub fn encode(self, text: &str) -> Result<Vec<u8>, EncodeError> {
        let mut out = Vec::with_capacity(text.len() + 3);
        out.extend_from_slice(self.bom());
        match self {
            Self::Utf8 | Self::Utf8Bom => out.extend_from_slice(text.as_bytes()),
            Self::Utf16Le => text
                .encode_utf16()
                .for_each(|unit| out.extend_from_slice(&unit.to_le_bytes())),
            Self::Utf16Be => text
                .encode_utf16()
                .for_each(|unit| out.extend_from_slice(&unit.to_be_bytes())),
            Self::Latin1 | Self::Windows1252 => {
                for character in text.chars() {
                    let byte = if self == Self::Latin1 {
                        u8::try_from(u32::from(character)).ok()
                    } else {
                        windows_1252_byte(character)
                    };
                    out.push(byte.ok_or(EncodeError {
                        character,
                        encoding: self.name(),
                    })?);
                }
            }
        }
        Ok(out)
    }
}

fn decode_utf16(bytes: &[u8], little_endian: bool) -> String {
    let units = bytes.chunks(2).map(|pair| match (pair, little_endian) {
        ([low, high], true) | ([high, low], false) => u16::from_le_bytes([*low, *high]),
        _ => 0xFFFD,
    });
    char::decode_utf16(units)
        .map(|unit| unit.unwrap_or(char::REPLACEMENT_CHARACTER))
        .collect()
}

fn windows_1252_char(byte: u8) -> char {
    match byte {
        0x80..=0x9F => WINDOWS_1252_HIGH[usize::from(byte - 0x80)],
        _ => char::from(byte),
    }
}

fn windows_1252_byte(character: char) -> Option<u8> {
    let code = u32::from(character);
    if code < 0x80 || (0xA0..=0xFF).contains(&code) {
        return u8::try_from(code).ok();
    }
    let index = WINDOWS_1252_HIGH.iter().position(|c| *c == character)?;
    u8::try_from(0x80 + index).ok()
}

#[cfg(test)]
mod tests {
    use proptest::prelude::*;

    use super::*;

    #[test]
    fn the_bom_wins_then_the_declaration_then_utf8() {
        let decoded = TextEncoding::decode(b"\xEF\xBB\xBFhi", Some(TextEncoding::Latin1));
        assert_eq!(decoded.text, "hi");
        assert_eq!(decoded.encoding, TextEncoding::Utf8Bom);
        assert!(decoded.round_trips);
        let latin = TextEncoding::decode(b"caf\xE9", Some(TextEncoding::Latin1));
        assert_eq!((latin.text.as_str(), latin.round_trips), ("café", true));
        let utf8 = TextEncoding::decode("café".as_bytes(), None);
        assert_eq!(utf8.encoding, TextEncoding::Utf8);
        let guessed = TextEncoding::decode(b"\x93quoted\x94 caf\xE9", None);
        assert_eq!(guessed.encoding, TextEncoding::Windows1252);
        assert_eq!(guessed.text, "“quoted” café");
        assert!(guessed.round_trips);
    }

    #[test]
    fn utf16_with_and_without_a_bom() {
        let le = TextEncoding::decode(b"\xFF\xFEa\x00\xE9\x00", None);
        assert_eq!(
            (le.text.as_str(), le.encoding),
            ("aé", TextEncoding::Utf16Le)
        );
        assert!(le.round_trips);
        let be = TextEncoding::decode(b"\x00a", Some(TextEncoding::Utf16Be));
        assert_eq!(be.text, "a");
        assert!(!be.round_trips, "saving would add a byte order mark");
        let odd = TextEncoding::decode(b"\xFF\xFEa", None);
        assert!(!odd.round_trips);
    }

    #[test]
    fn invalid_utf8_declared_as_utf8_cannot_be_saved() {
        let decoded = TextEncoding::decode(b"a\xFFb", Some(TextEncoding::Utf8));
        assert_eq!(decoded.text, "a\u{FFFD}b");
        assert!(!decoded.round_trips);
    }

    #[test]
    fn characters_outside_the_encoding_are_refused() {
        assert_eq!(
            TextEncoding::Latin1.encode("a€"),
            Err(EncodeError {
                character: '€',
                encoding: "ISO-8859-1"
            })
        );
        assert_eq!(TextEncoding::Windows1252.encode("a€"), Ok(vec![b'a', 0x80]));
        assert!(TextEncoding::Windows1252.encode("漢").is_err());
        assert_eq!(
            TextEncoding::from_charset("UTF-8-BOM"),
            Some(TextEncoding::Utf8Bom)
        );
        assert_eq!(TextEncoding::from_charset("koi8-r"), None);
    }

    proptest! {
        #[test]
        fn every_byte_string_round_trips_through_windows_1252(bytes in prop::collection::vec(any::<u8>(), 0..64)) {
            let text: String = bytes.iter().map(|&byte| windows_1252_char(byte)).collect();
            prop_assert_eq!(TextEncoding::Windows1252.encode(&text).unwrap(), bytes);
        }

        #[test]
        fn utf16_round_trips(text in "\\PC{0,30}") {
            for encoding in [TextEncoding::Utf16Le, TextEncoding::Utf16Be] {
                let bytes = encoding.encode(&text).unwrap();
                let decoded = TextEncoding::decode(&bytes, None);
                prop_assert_eq!(&decoded.text, &text);
                prop_assert!(decoded.round_trips);
            }
        }
    }
}
