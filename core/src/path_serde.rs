//! Paths in JSON. A file name on disk need not be valid Unicode, and `serde` refuses to write one
//! that is not: the whole output or log line would be lost with it.
//!
//! A path that is valid Unicode is written as it always was. In any other, each byte (on Windows,
//! each 16-bit unit) that is not valid is written as a NUL and its hexadecimal digits: no path can
//! contain a NUL, so nothing else can look like it. What reads the text back gets the same path.
//!
//! For fields: `#[serde(with = "crate::path_serde")]`, or `serialize_with` when it is only written.
//! An optional one that may be left out also needs `default`.

use std::borrow::Cow;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Deserializer, Serialize, Serializer, de::Error};

/// A path on its own, for what the app and its interface tell each other.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct JsonPath(#[serde(with = "self")] pub PathBuf);

/// Paths that can be written: one, or an optional one, or a list.
pub trait WritePaths {
    /// Writes them.
    fn write<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error>;
}

struct Written<'a, T: ?Sized>(&'a T);

impl<T: WritePaths + ?Sized> Serialize for Written<'_, T> {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        self.0.write(serializer)
    }
}

impl WritePaths for Path {
    fn write<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(&encode(self))
    }
}

impl WritePaths for PathBuf {
    fn write<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        self.as_path().write(serializer)
    }
}

impl<T: WritePaths + ?Sized> WritePaths for &T {
    fn write<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        (**self).write(serializer)
    }
}

impl<T: WritePaths> WritePaths for Option<T> {
    fn write<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        self.as_ref().map(Written).serialize(serializer)
    }
}

impl<T: WritePaths> WritePaths for [T] {
    fn write<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.collect_seq(self.iter().map(Written))
    }
}

impl<T: WritePaths> WritePaths for Vec<T> {
    fn write<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        self.as_slice().write(serializer)
    }
}

/// Paths that can be read back: one, or an optional one, or a list.
pub trait ReadPaths: Sized {
    /// Reads them.
    fn read<'de, D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error>;
}

fn parse<E: Error>(text: String) -> Result<PathBuf, E> {
    decode(text).ok_or_else(|| E::custom("not a path"))
}

impl ReadPaths for PathBuf {
    fn read<'de, D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        parse(String::deserialize(deserializer)?)
    }
}

impl ReadPaths for Option<PathBuf> {
    fn read<'de, D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let text = Option::<String>::deserialize(deserializer)?;
        text.map(parse).transpose()
    }
}

impl ReadPaths for Vec<PathBuf> {
    fn read<'de, D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let texts = Vec::<String>::deserialize(deserializer)?;
        texts.into_iter().map(parse).collect()
    }
}

/// Writes paths so that they can be read back as they are.
pub fn serialize<T: WritePaths + ?Sized, S: Serializer>(
    paths: &T,
    s: S,
) -> Result<S::Ok, S::Error> {
    paths.write(s)
}

/// Reads what [`serialize`] wrote, or a version that knew only valid Unicode.
pub fn deserialize<'de, T: ReadPaths, D: Deserializer<'de>>(d: D) -> Result<T, D::Error> {
    T::read(d)
}

fn encode(path: &Path) -> Cow<'_, str> {
    if let Some(text) = path.to_str() {
        return text.into();
    }
    #[cfg(unix)]
    {
        use std::os::unix::ffi::OsStrExt;
        encode_bytes(path.as_os_str().as_bytes()).into()
    }
    #[cfg(windows)]
    {
        use std::os::windows::ffi::OsStrExt;
        encode_wide(path.as_os_str().encode_wide()).into()
    }
    #[cfg(not(any(unix, windows)))]
    path.to_string_lossy()
}

/// `None` when what follows a NUL is not what [`encode`] writes there.
fn decode(text: String) -> Option<PathBuf> {
    if !text.contains('\0') {
        return Some(text.into());
    }
    #[cfg(unix)]
    {
        use std::os::unix::ffi::OsStringExt;
        Some(std::ffi::OsString::from_vec(decode_bytes(&text)?).into())
    }
    #[cfg(windows)]
    {
        use std::os::windows::ffi::OsStringExt;
        Some(std::ffi::OsString::from_wide(&decode_wide(&text)?).into())
    }
    #[cfg(not(any(unix, windows)))]
    None
}

/// The number in the first `digits` characters, and the text after them.
fn hex(text: &str, digits: usize) -> Option<(u16, &str)> {
    let (number, rest) = text.split_at_checked(digits)?;
    let plain = number.bytes().all(|b| b.is_ascii_hexdigit());
    let number = plain.then(|| u16::from_str_radix(number, 16).ok())??;
    // No path contains a NUL.
    (number != 0).then_some((number, rest))
}

#[cfg(any(unix, test))]
fn encode_bytes(bytes: &[u8]) -> String {
    let mut text = String::new();
    for chunk in bytes.utf8_chunks() {
        text.push_str(chunk.valid());
        text.extend(chunk.invalid().iter().map(|b| format!("\0{b:02x}")));
    }
    text
}

#[cfg(any(unix, test))]
fn decode_bytes(text: &str) -> Option<Vec<u8>> {
    let mut parts = text.split('\0');
    let mut bytes = parts.next()?.as_bytes().to_vec();
    for part in parts {
        let (byte, rest) = hex(part, 2)?;
        bytes.push(u8::try_from(byte).ok()?);
        bytes.extend(rest.as_bytes());
    }
    Some(bytes)
}

#[cfg(any(windows, test))]
fn encode_wide(units: impl IntoIterator<Item = u16>) -> String {
    let mut text = String::new();
    for unit in char::decode_utf16(units) {
        match unit {
            Ok(c) => text.push(c),
            Err(e) => text.push_str(&format!("\0{:04x}", e.unpaired_surrogate())),
        }
    }
    text
}

#[cfg(any(windows, test))]
fn decode_wide(text: &str) -> Option<Vec<u16>> {
    let mut parts = text.split('\0');
    let mut units: Vec<u16> = parts.next()?.encode_utf16().collect();
    for part in parts {
        let (unit, rest) = hex(part, 4)?;
        units.push(unit);
        units.extend(rest.encode_utf16());
    }
    Some(units)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Debug, PartialEq, Serialize, Deserialize)]
    struct Kept {
        #[serde(with = "super")]
        path: PathBuf,
        #[serde(default, with = "super")]
        other: Option<PathBuf>,
    }

    #[derive(Serialize)]
    struct Shown<'a> {
        #[serde(serialize_with = "super::serialize")]
        one: &'a Path,
        #[serde(serialize_with = "super::serialize")]
        maybe: Option<PathBuf>,
        #[serde(serialize_with = "super::serialize")]
        list: Vec<PathBuf>,
        #[serde(serialize_with = "super::serialize")]
        slice: &'a [PathBuf],
    }

    /// `/caf?/x`, where `?` is not valid Unicode.
    fn odd() -> PathBuf {
        #[cfg(windows)]
        {
            use std::os::windows::ffi::OsStringExt;
            let mut units: Vec<u16> = "/caf".encode_utf16().collect();
            units.push(0xd800);
            units.extend("/x".encode_utf16());
            std::ffi::OsString::from_wide(&units).into()
        }
        #[cfg(unix)]
        {
            use std::os::unix::ffi::OsStringExt;
            std::ffi::OsString::from_vec(b"/caf\xe9/x".to_vec()).into()
        }
    }

    #[test]
    fn ordinary_paths_are_written_as_always() {
        for text in ["/home/me/perché \"x\"\n.txt", r"C:\Users\me", "", "/�"] {
            let plain = serde_json::json!({ "path": text, "other": text });
            let kept = Kept {
                path: text.into(),
                other: Some(text.into()),
            };
            assert_eq!(serde_json::to_value(&kept).unwrap(), plain);
            assert_eq!(serde_json::from_value::<Kept>(plain).unwrap(), kept);
        }
        // Old files leave out what there is not.
        let old: Kept = serde_json::from_str(r#"{"path":"/x"}"#).unwrap();
        assert_eq!(old.other, None);
        let old: Kept = serde_json::from_str(r#"{"path":"/x","other":null}"#).unwrap();
        assert_eq!(old.other, None);
    }

    #[test]
    fn single_paths_and_lists_come_back_as_they_were() {
        let path = JsonPath(odd());
        let text = serde_json::to_string(&path).unwrap();
        assert_eq!(serde_json::from_str::<JsonPath>(&text).unwrap(), path);
        assert_eq!(
            serde_json::to_string(&JsonPath("/a".into())).unwrap(),
            r#""/a""#
        );

        let settings = crate::settings::Settings {
            protected: vec!["/a".into(), odd()],
            ..Default::default()
        };
        let text = serde_json::to_string(&settings).unwrap();
        let read: crate::settings::Settings = serde_json::from_str(&text).unwrap();
        assert_eq!(read.protected, settings.protected);
    }

    #[test]
    fn a_path_that_is_not_unicode_comes_back_as_it_was() {
        assert!(serde_json::to_string(&odd()).is_err(), "why this is needed");
        let kept = Kept {
            path: odd(),
            other: Some(odd()),
        };
        let text = serde_json::to_string(&kept).unwrap();
        assert_eq!(serde_json::from_str::<Kept>(&text).unwrap(), kept);
    }

    #[test]
    fn single_ones_and_lists_are_written_alike() {
        let list = [odd(), "/plain".into()];
        let shown = Shown {
            one: &list[0],
            maybe: None,
            list: list.to_vec(),
            slice: &list,
        };
        let odd = serde_json::to_value(JsonPath(odd())).unwrap();
        assert_eq!(
            serde_json::to_value(&shown).unwrap(),
            serde_json::json!({
                "one": odd, "maybe": null, "list": [odd, "/plain"], "slice": [odd, "/plain"]
            })
        );
    }

    #[test]
    fn both_encodings_keep_every_byte() {
        for bytes in [&b"/a\xff\xfe/\xe2\x82"[..], b"\xe9", b"/\xc3\xa8\xe9ab"] {
            let text = encode_bytes(bytes);
            assert_eq!(decode_bytes(&text).as_deref(), Some(bytes), "{text:?}");
        }
        assert_eq!(encode_bytes(b"/caf\xe9.txt"), "/caf\0e9.txt");
        let units = [0x61, 0xd800, 0x62, 0xdc00, 0xd83d, 0xde00];
        let text = encode_wide(units);
        assert_eq!(text, "a\0d800b\0dc00😀");
        assert_eq!(decode_wide(&text).as_deref(), Some(&units[..]));
        for bad in [
            "/a\0",
            "/a\0e",
            "/a\0zz",
            "/a\0+1",
            "/a\0\u{e9}x",
            "/a\x0000",
        ] {
            assert_eq!((decode_bytes(bad), decode_wide(bad)), (None, None));
        }
    }
}
