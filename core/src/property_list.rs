//! Reading property lists written by other programs, which can hold anything.
//!
//! `plist` builds nested values by calling itself, so a file with enough nested arrays ends the
//! whole program, and a small binary file can name the same value again and again until it fills
//! the memory. The parser is therefore stopped as soon as it goes past fixed limits. Every
//! property list Spacerise reads comes through here.

use std::fs::File;
use std::io::{Cursor, Read};
use std::path::Path;

use plist::Value;
use plist::stream::{Event, Reader};

/// Largest file. Real ones are a few kilobytes.
const MAX_FILE: u64 = 8 << 20;
/// Arrays and dictionaries inside one another.
const MAX_DEPTH: usize = 64;
/// Values and keys, each time they are named.
const MAX_VALUES: usize = 200_000;
/// Bytes of text and data, each time they are named.
const MAX_TEXT: usize = 32 << 20;

/// The dictionary in a property list of any format. `None` when it is not an ordinary file (a
/// pipe would never end), cannot be read, or goes past a limit.
pub(crate) fn read_dictionary(path: &Path) -> Option<plist::Dictionary> {
    let md = std::fs::metadata(path).ok()?;
    if !md.is_file() || md.len() > MAX_FILE {
        return None;
    }
    let mut bytes = Vec::new();
    let file = File::open(path).ok()?;
    file.take(MAX_FILE + 1).read_to_end(&mut bytes).ok()?;
    if bytes.len() as u64 > MAX_FILE {
        return None;
    }
    parse(bytes)?.into_dictionary()
}

fn parse(bytes: Vec<u8>) -> Option<Value> {
    let (mut depth, mut values, mut text) = (0_usize, 0_usize, 0_usize);
    // Ending the events early makes the value incomplete, which is an error.
    let events = Reader::new(Cursor::new(bytes)).take_while(|event| {
        values += 1;
        match event {
            Ok(Event::StartArray(_) | Event::StartDictionary(_)) => depth += 1,
            Ok(Event::EndCollection) => depth = depth.saturating_sub(1),
            Ok(Event::String(s)) => text += s.len(),
            Ok(Event::Data(d)) => text += d.len(),
            _ => {}
        }
        depth <= MAX_DEPTH && values <= MAX_VALUES && text <= MAX_TEXT
    });
    Value::from_events(events).ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn nested(levels: usize) -> Vec<u8> {
        format!(
            "<plist version=\"1.0\"><dict><key>a</key>{}{}</dict></plist>",
            "<array>".repeat(levels),
            "</array>".repeat(levels)
        )
        .into_bytes()
    }

    /// A binary property list. Every object is given as its bytes; the first is the root.
    fn binary(objects: &[Vec<u8>]) -> Vec<u8> {
        let mut out = b"bplist00".to_vec();
        let mut offsets = Vec::new();
        for object in objects {
            offsets.extend((out.len() as u32).to_be_bytes());
            out.extend(object);
        }
        let table = out.len() as u64;
        out.extend(offsets);
        out.extend([0, 0, 0, 0, 0, 0, 4, 4]);
        for number in [objects.len() as u64, 0, table] {
            out.extend(number.to_be_bytes());
        }
        out
    }

    /// An array of up to 14 objects, by number.
    fn array(items: &[u32]) -> Vec<u8> {
        let mut out = vec![0xA0 | items.len() as u8];
        out.extend(items.iter().flat_map(|i| i.to_be_bytes()));
        out
    }

    #[test]
    fn nesting_has_a_limit_in_every_format() {
        // The dictionary around them is a level too.
        assert!(parse(nested(MAX_DEPTH - 1)).is_some());
        assert!(parse(nested(MAX_DEPTH)).is_none());
        assert!(parse(nested(300_000)).is_none());
        assert!(parse([b"(".repeat(300_000), b")".repeat(300_000)].concat()).is_none());

        let chain = |n: u32| {
            let mut objects: Vec<Vec<u8>> = (1..=n).map(|i| array(&[i])).collect();
            objects.push(array(&[]));
            binary(&objects)
        };
        assert!(parse(chain(20)).is_some());
        assert!(parse(chain(100)).is_none());
        assert!(parse(chain(300_000)).is_none());
    }

    #[test]
    fn a_small_file_can_not_grow_without_end() {
        // Each array names the next one ten times: 10^30 values in a few hundred bytes.
        let mut objects: Vec<Vec<u8>> = (1..=30).map(|i| array(&[i; 10])).collect();
        objects.push(array(&[]));
        assert!(parse(binary(&objects)).is_none());
        // The same with one long text.
        let mut text = vec![0x5F, 0x12];
        text.extend(1_000_000_u32.to_be_bytes());
        text.extend(vec![b'x'; 1_000_000]);
        let objects = [array(&[1; 10]), array(&[2; 10]), text];
        assert!(parse(binary(&objects)).is_none());
    }

    #[test]
    fn only_ordinary_files_of_a_sensible_size_are_read() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("a.plist");
        std::fs::write(&file, nested(2)).unwrap();
        assert!(read_dictionary(&file).is_some_and(|d| d.contains_key("a")));
        let mut large = nested(2);
        large.resize(MAX_FILE as usize + 1, b' ');
        std::fs::write(&file, large).unwrap();
        assert!(read_dictionary(&file).is_none());
        assert!(read_dictionary(dir.path()).is_none());
        assert!(read_dictionary(&dir.path().join("none")).is_none());
    }
}
