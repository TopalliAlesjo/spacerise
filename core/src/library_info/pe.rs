//! A minimal reader for Windows programs (PE files): machine type, version resource, import
//! tables and whether a signature block is present.
//!
//! The input is untrusted. Every number read from the file is checked against the file's
//! length, every table has a maximum length, every loop a maximum count, and all reads
//! together a budget, so a crafted file can only make the answer incomplete. It is written by
//! hand because it needs very little of the format: the general crates (`object`, `goblin`)
//! do not decode version resources, and expect the whole file in memory or a cache of it.

use std::io::{Read, Seek, SeekFrom};

use super::Signed;

/// Most bytes read from one file, all reads together.
const READ_BUDGET: u64 = 2 * 1024 * 1024;
/// Largest version resource considered (real ones are a few kilobytes).
const MAX_VERSION: u64 = 64 * 1024;
const MAX_SECTIONS: usize = 96;
const MAX_IMPORTS: usize = 1_024;
const MAX_RESOURCE_ENTRIES: usize = 512;
const MAX_NAME: usize = 256;
/// Most characters kept of one text.
const MAX_TEXT: usize = 256;

/// Entries of the data directory.
const IMPORTS: usize = 1;
const RESOURCES: usize = 2;
const CERTIFICATES: usize = 4;
const DELAY_IMPORTS: usize = 13;
const DOTNET: usize = 14;
/// Resource type of version information.
const RT_VERSION: u32 = 16;

fn u16_at(data: &[u8], at: usize) -> Option<u16> {
    let bytes = data.get(at..at.checked_add(2)?)?;
    Some(u16::from_le_bytes(bytes.try_into().ok()?))
}

fn u32_at(data: &[u8], at: usize) -> Option<u32> {
    let bytes = data.get(at..at.checked_add(4)?)?;
    Some(u32::from_le_bytes(bytes.try_into().ok()?))
}

struct Section {
    address: u32,
    raw_offset: u32,
    raw_size: u32,
}

/// An open PE file whose headers made sense.
pub struct Pe<R> {
    input: R,
    len: u64,
    budget: u64,
    machine: u16,
    is_32_bit: bool,
    directories: Vec<(u32, u32)>,
    sections: Vec<Section>,
}

impl<R: Read + Seek> Pe<R> {
    /// Reads the headers. `None` when this is not a PE file.
    pub fn open(input: R, len: u64) -> Option<Pe<R>> {
        let mut pe = Pe {
            input,
            len,
            budget: READ_BUDGET,
            machine: 0,
            is_32_bit: false,
            directories: Vec::new(),
            sections: Vec::new(),
        };
        let dos = pe.read(0, 64)?;
        if dos.get(..2)? != b"MZ" {
            return None;
        }
        let at = u64::from(u32_at(&dos, 0x3c)?);
        let coff = pe.read(at, 24)?;
        if coff.get(..4)? != b"PE\0\0" {
            return None;
        }
        pe.machine = u16_at(&coff, 4)?;
        let section_count = usize::from(u16_at(&coff, 6)?).min(MAX_SECTIONS);
        let optional_len = u64::from(u16_at(&coff, 20)?);
        // 16 directories end at byte 240 of the longer variant.
        let optional = pe.read(at + 24, optional_len.min(240))?;
        let table = match u16_at(&optional, 0)? {
            0x10b => {
                pe.is_32_bit = true;
                96
            }
            0x20b => 112,
            _ => return None,
        };
        let count = (u32_at(&optional, table - 4)? as usize).min(16);
        pe.directories = (0..count)
            .map_while(|i| {
                let entry = table + i * 8;
                Some((u32_at(&optional, entry)?, u32_at(&optional, entry + 4)?))
            })
            .collect();
        let headers = pe.read(at + 24 + optional_len, section_count as u64 * 40)?;
        pe.sections = headers
            .as_chunks::<40>()
            .0
            .iter()
            .filter_map(|h| {
                Some(Section {
                    address: u32_at(h, 12)?,
                    raw_size: u32_at(h, 16)?,
                    raw_offset: u32_at(h, 20)?,
                })
            })
            .collect();
        Some(pe)
    }

    /// Exactly `size` bytes at `offset`, or `None` when the file or the budget is too small.
    fn read(&mut self, offset: u64, size: u64) -> Option<Vec<u8>> {
        if offset.checked_add(size)? > self.len || size > self.budget {
            return None;
        }
        self.budget -= size;
        self.input.seek(SeekFrom::Start(offset)).ok()?;
        let mut data = vec![0; usize::try_from(size).ok()?];
        self.input.read_exact(&mut data).ok()?;
        Some(data)
    }

    /// Up to `size` bytes at a memory address of the loaded program, less at the end of the
    /// section that holds it.
    fn read_address(&mut self, address: u32, size: u64) -> Option<Vec<u8>> {
        let (offset, available) = self.sections.iter().find_map(|s| {
            let inside = address.checked_sub(s.address)?;
            let available = s.raw_size.checked_sub(inside).filter(|a| *a > 0)?;
            Some((
                u64::from(s.raw_offset) + u64::from(inside),
                u64::from(available),
            ))
        })?;
        let size = size.min(available).min(self.len.checked_sub(offset)?);
        self.read(offset, size)
    }

    fn directory(&self, index: usize) -> Option<(u32, u32)> {
        let entry = *self.directories.get(index)?;
        (entry.0 != 0 && entry.1 != 0).then_some(entry)
    }

    /// The processor the program is for, when it is one Windows knows.
    pub fn architecture(&mut self) -> Option<&'static str> {
        let machine = self.machine;
        match machine {
            0x014c if self.is_32_bit && self.is_portable_dotnet() => Some("any"),
            0x014c => Some("x86"),
            0x8664 => Some("x64"),
            0xaa64 => Some("arm64"),
            0x01c0 | 0x01c2 | 0x01c4 => Some("arm"),
            _ => None,
        }
    }

    /// .NET code without native parts, which does not ask for a 32-bit process.
    fn is_portable_dotnet(&mut self) -> bool {
        const IL_ONLY: u32 = 1;
        const REQUIRES_32_BIT: u32 = 2;
        self.directory(DOTNET)
            .and_then(|(address, _)| self.read_address(address, 72))
            .and_then(|header| u32_at(&header, 16))
            .is_some_and(|flags| flags & (IL_ONLY | REQUIRES_32_BIT) == IL_ONLY)
    }

    /// Whether a signature block is present. It is not checked.
    pub fn signed(&mut self) -> Signed {
        // Unlike the others, this entry holds a position in the file, not an address.
        let Some((offset, size)) = self.directory(CERTIFICATES) else {
            return Signed::None;
        };
        let offset = u64::from(offset);
        let fits = size >= 8 && offset + u64::from(size) <= self.len;
        let Some(header) = fits.then(|| self.read(offset, 8)).flatten() else {
            return Signed::Unknown;
        };
        const PKCS_SIGNED_DATA: u16 = 2;
        let length = u32_at(&header, 0).unwrap_or(0);
        if length > 8 && length <= size && u16_at(&header, 6) == Some(PKCS_SIGNED_DATA) {
            Signed::Embedded
        } else {
            Signed::Unknown
        }
    }

    /// Whether the import tables name `library` (in lower case).
    pub fn imports(&mut self, library: &str) -> bool {
        // (entry of the directory, bytes per row, where the row keeps the address of the name)
        [(IMPORTS, 20, 12), (DELAY_IMPORTS, 32, 4)]
            .into_iter()
            .any(|(index, row, name_at)| {
                let Some((address, _)) = self.directory(index) else {
                    return false;
                };
                let table = self
                    .read_address(address, (MAX_IMPORTS * row) as u64)
                    .unwrap_or_default();
                table
                    .chunks_exact(row)
                    .map_while(|r| u32_at(r, name_at).filter(|a| *a != 0))
                    .any(|a| self.name_is(a, library))
            })
    }

    /// Whether the zero-ended text at `address` is `name` (in lower case).
    fn name_is(&mut self, address: u32, name: &str) -> bool {
        name.len() < MAX_NAME
            && self
                .read_address(address, name.len() as u64 + 1)
                .is_some_and(|text| {
                    text.split_last().is_some_and(|(end, text)| {
                        *end == 0 && String::from_utf8_lossy(text).to_lowercase() == name
                    })
                })
    }

    /// The version resource: the first one of the first language.
    pub fn version_info(&mut self) -> Option<Version> {
        let (base, _) = self.directory(RESOURCES)?;
        // Three levels: type, name, language. Offsets count from the start of the resources.
        let mut at = self.resource_entry(base, 0, Some(RT_VERSION))?;
        for _ in 0..2 {
            const SUBFOLDER: u32 = 0x8000_0000;
            if at & SUBFOLDER == 0 {
                return None;
            }
            at = self.resource_entry(base, at & !SUBFOLDER, None)?;
        }
        let entry = self.read_address(base.checked_add(at)?, 16)?;
        let (address, size) = (u32_at(&entry, 0)?, u32_at(&entry, 4)?);
        let data = self.read_address(address, u64::from(size).min(MAX_VERSION))?;
        Version::parse(&data)
    }

    /// Offset field of an entry in a resource folder: the one with this id, or the first one.
    fn resource_entry(&mut self, base: u32, folder: u32, id: Option<u32>) -> Option<u32> {
        let at = base.checked_add(folder)?;
        let header = self.read_address(at, 16)?;
        let count = usize::from(u16_at(&header, 12)?) + usize::from(u16_at(&header, 14)?);
        let size = count.min(MAX_RESOURCE_ENTRIES) as u64 * 8;
        let entries = self.read_address(at.checked_add(16)?, size)?;
        entries
            .as_chunks::<8>()
            .0
            .iter()
            .find(|e| id.is_none() || u32_at(*e, 0) == id)
            .and_then(|e| u32_at(e, 4))
    }
}

/// Texts of a version resource.
#[derive(Debug, Default)]
pub struct Version {
    strings: Vec<(String, String)>,
    /// The numeric file version, for files without a text one.
    pub file_version: Option<String>,
}

/// One block of a version resource: a name, a value and nested blocks.
struct Block<'a> {
    key: String,
    value: &'a [u8],
    children: &'a [u8],
}

/// The next position that is a multiple of four.
fn align(at: usize) -> usize {
    at.saturating_add(3) & !3
}

/// Splits a list of blocks. Each step moves forward by at least the six bytes of a header.
fn blocks(mut data: &[u8]) -> impl Iterator<Item = Block<'_>> {
    std::iter::from_fn(move || {
        let length = usize::from(u16_at(data, 0)?);
        let value_length = usize::from(u16_at(data, 2)?);
        let is_text = u16_at(data, 4)? == 1;
        if length < 6 {
            return None;
        }
        let block = data.get(..length.min(data.len()))?;
        data = data.get(align(length)..).unwrap_or_default();

        let units: Vec<u16> = block[6..]
            .as_chunks()
            .0
            .iter()
            .map(|c| u16::from_le_bytes(*c))
            .take_while(|u| *u != 0)
            .take(MAX_NAME)
            .collect();
        let value_at = align(6 + (units.len() + 1) * 2);
        // Texts count characters, other values bytes. Some tools get this wrong: the block's
        // own end always wins.
        let value_bytes = if is_text {
            value_length * 2
        } else {
            value_length
        };
        let rest = block.get(value_at..).unwrap_or_default();
        let value = &rest[..value_bytes.min(rest.len())];
        Some(Block {
            key: String::from_utf16_lossy(&units),
            value,
            children: rest.get(align(value_bytes)..).unwrap_or_default(),
        })
    })
}

/// A text from the file, safe to show: no control characters, nor invisible ones that
/// reorder or hide text.
fn clean_text(value: &[u8]) -> Option<String> {
    let units = value
        .as_chunks()
        .0
        .iter()
        .map(|c| u16::from_le_bytes(*c))
        .take_while(|u| *u != 0);
    let text: String = char::decode_utf16(units)
        .filter_map(std::result::Result::ok)
        .filter(|c| {
            !c.is_control()
                && !matches!(c, '\u{61c}' | '\u{200b}'..='\u{200f}' | '\u{2028}'..='\u{202e}'
                    | '\u{2060}'..='\u{2069}' | '\u{feff}')
        })
        .take(MAX_TEXT)
        .collect();
    let text = text.trim();
    (!text.is_empty()).then(|| text.to_string())
}

impl Version {
    fn parse(data: &[u8]) -> Option<Version> {
        const MAX_BLOCKS: usize = 64;
        let root = blocks(data).next()?;
        if root.key != "VS_VERSION_INFO" {
            return None;
        }
        let mut version = Version {
            file_version: fixed_version(root.value),
            ..Version::default()
        };
        // StringFileInfo > one table per language > texts. The first table with texts is used.
        version.strings = blocks(root.children)
            .take(MAX_BLOCKS)
            .filter(|b| b.key == "StringFileInfo")
            .flat_map(|info| blocks(info.children).take(MAX_BLOCKS))
            .map(|table| {
                blocks(table.children)
                    .take(MAX_BLOCKS)
                    .filter_map(|s| Some((s.key, clean_text(s.value)?)))
                    .collect::<Vec<_>>()
            })
            .find(|strings| !strings.is_empty())
            .unwrap_or_default();
        Some(version)
    }

    /// The text with this name.
    pub fn get(&self, key: &str) -> Option<String> {
        let found = self.strings.iter().find(|(k, _)| k == key);
        found.map(|(_, value)| value.clone())
    }
}

/// File version of a `VS_FIXEDFILEINFO`.
fn fixed_version(value: &[u8]) -> Option<String> {
    if u32_at(value, 0)? != 0xfeef_04bd {
        return None;
    }
    let (high, low) = (u32_at(value, 8)?, u32_at(value, 12)?);
    (high != 0 || low != 0).then(|| {
        let parts = [high >> 16, high & 0xffff, low >> 16, low & 0xffff];
        parts.map(|n| n.to_string()).join(".")
    })
}

/// Builds small PE files for tests.
#[cfg(test)]
pub mod build {
    /// What to put in the file.
    #[derive(Clone)]
    pub struct Spec {
        pub machine: u16,
        pub plus: bool,
        pub dotnet: Option<u32>,
        pub strings: Vec<(&'static str, &'static str)>,
        pub imports: Vec<&'static str>,
        pub delay_imports: Vec<&'static str>,
        pub signed: bool,
    }

    impl Default for Spec {
        fn default() -> Self {
            Spec {
                machine: 0x8664,
                plus: true,
                dotnet: None,
                strings: Vec::new(),
                imports: Vec::new(),
                delay_imports: Vec::new(),
                signed: false,
            }
        }
    }

    const ADDRESS: u32 = 0x1000;
    const RAW: usize = 0x400;

    fn pad(data: &mut Vec<u8>) {
        while !data.len().is_multiple_of(4) {
            data.push(0);
        }
    }

    fn block(key: &str, text: bool, value: &[u8], children: &[u8]) -> Vec<u8> {
        let mut b = vec![0; 6];
        b.extend(key.encode_utf16().chain([0]).flat_map(u16::to_le_bytes));
        pad(&mut b);
        b.extend(value);
        if !children.is_empty() {
            pad(&mut b);
            b.extend(children);
        }
        let length = b.len() as u16;
        let value_length = if text { value.len() / 2 } else { value.len() } as u16;
        b[0..2].copy_from_slice(&length.to_le_bytes());
        b[2..4].copy_from_slice(&value_length.to_le_bytes());
        b[4..6].copy_from_slice(&u16::from(text).to_le_bytes());
        pad(&mut b);
        b
    }

    fn version(strings: &[(&str, &str)]) -> Vec<u8> {
        let texts: Vec<u8> = strings
            .iter()
            .flat_map(|(k, v)| {
                let value: Vec<u8> = v
                    .encode_utf16()
                    .chain([0])
                    .flat_map(u16::to_le_bytes)
                    .collect();
                block(k, true, &value, &[])
            })
            .collect();
        let table = block("040904b0", true, &[], &texts);
        let info = block("StringFileInfo", true, &[], &table);
        let mut fixed = [0u32; 13];
        fixed[0] = 0xfeef_04bd;
        fixed[2] = 0x0004_0002;
        fixed[3] = 0x0001_0000;
        let fixed: Vec<u8> = fixed.iter().flat_map(|n| n.to_le_bytes()).collect();
        block("VS_VERSION_INFO", false, &fixed, &info)
    }

    /// The bytes of the file.
    pub fn build(spec: &Spec) -> Vec<u8> {
        let mut body: Vec<u8> = Vec::new();
        let mut directories = [(0u32, 0u32); 16];
        let here = |body: &Vec<u8>| ADDRESS + body.len() as u32;
        for (index, names, row, name_at) in
            [(1, &spec.imports, 20, 12), (13, &spec.delay_imports, 32, 4)]
        {
            if names.is_empty() {
                continue;
            }
            let table = body.len();
            directories[index] = (here(&body), ((names.len() + 1) * row) as u32);
            body.resize(table + (names.len() + 1) * row, 0);
            for (i, name) in names.iter().enumerate() {
                let address = here(&body);
                let at = table + i * row + name_at;
                body[at..at + 4].copy_from_slice(&address.to_le_bytes());
                body.extend(name.as_bytes());
                body.push(0);
            }
            pad(&mut body);
        }
        if let Some(flags) = spec.dotnet {
            directories[14] = (here(&body), 72);
            let mut header = vec![0; 72];
            header[16..20].copy_from_slice(&flags.to_le_bytes());
            body.extend(header);
        }
        if !spec.strings.is_empty() {
            let base = here(&body);
            let data = version(&spec.strings);
            directories[2] = (base, 88 + data.len() as u32);
            for (id, next) in [(16u32, 0x8000_0018u32), (1, 0x8000_0030), (0x409, 0x48)] {
                body.extend([0; 14]);
                body.extend(1u16.to_le_bytes());
                body.extend(id.to_le_bytes());
                body.extend(next.to_le_bytes());
            }
            body.extend((base + 88).to_le_bytes());
            body.extend((data.len() as u32).to_le_bytes());
            body.extend([0; 8]);
            body.extend(data);
        }
        let table = if spec.plus { 112 } else { 96 };
        let mut optional = vec![0; table + 128];
        let magic: u16 = if spec.plus { 0x20b } else { 0x10b };
        optional[0..2].copy_from_slice(&magic.to_le_bytes());
        optional[table - 4..table].copy_from_slice(&16u32.to_le_bytes());
        if spec.signed {
            directories[4] = ((RAW + body.len()) as u32, 16);
        }
        for (i, (address, size)) in directories.iter().enumerate() {
            let at = table + i * 8;
            optional[at..at + 4].copy_from_slice(&address.to_le_bytes());
            optional[at + 4..at + 8].copy_from_slice(&size.to_le_bytes());
        }
        let mut file = vec![0; 64];
        file[0..2].copy_from_slice(b"MZ");
        file[0x3c..0x40].copy_from_slice(&64u32.to_le_bytes());
        file.extend(b"PE\0\0");
        file.extend(spec.machine.to_le_bytes());
        file.extend(1u16.to_le_bytes());
        file.extend([0; 12]);
        file.extend((optional.len() as u16).to_le_bytes());
        file.extend([0; 2]);
        file.extend(optional);
        file.extend(b".rsrc\0\0\0");
        for n in [body.len() as u32, ADDRESS, body.len() as u32, RAW as u32] {
            file.extend(n.to_le_bytes());
        }
        file.extend([0; 16]);
        file.resize(RAW, 0);
        file.extend(body);
        if spec.signed {
            file.extend(16u32.to_le_bytes());
            file.extend([0, 2, 2, 0]);
            file.extend([0x30; 8]);
        }
        file
    }
}

#[cfg(test)]
mod tests {
    use std::io::Cursor;

    use super::build::{Spec, build};
    use super::*;

    fn open(data: &[u8]) -> Option<Pe<Cursor<&[u8]>>> {
        Pe::open(Cursor::new(data), data.len() as u64)
    }

    fn full() -> Spec {
        Spec {
            strings: vec![("CompanyName", "Città Ltd"), ("FileDescription", "Text")],
            imports: vec!["KERNEL32.dll", "zlib1.dll"],
            delay_imports: vec!["Lazy.dll"],
            signed: true,
            ..Spec::default()
        }
    }

    /// Asks everything there is to ask.
    fn exercise(data: &[u8]) {
        let Some(mut pe) = open(data) else { return };
        pe.architecture();
        pe.signed();
        pe.imports("zlib1.dll");
        if let Some(v) = pe.version_info() {
            for key in ["CompanyName", "FileDescription"] {
                assert!(v.get(key).is_none_or(|t| t.chars().count() <= MAX_TEXT));
            }
        }
        assert!(pe.budget <= READ_BUDGET);
    }

    #[test]
    fn reads_versions_and_imports() {
        for plus in [true, false] {
            let data = build(&Spec { plus, ..full() });
            let mut pe = open(&data).unwrap();
            let version = pe.version_info().unwrap();
            assert_eq!(version.get("CompanyName").as_deref(), Some("Città Ltd"));
            assert_eq!(version.get("ProductName"), None);
            assert_eq!(version.file_version.as_deref(), Some("4.2.1.0"));
            for (name, used) in [
                ("zlib1.dll", true),
                ("kernel32.dll", true),
                ("lazy.dll", true),
                ("zlib1.dl", false),
                ("lib1.dll", false),
                ("other.dll", false),
            ] {
                assert_eq!(pe.imports(name), used, "{name}");
            }
        }
    }

    #[test]
    fn names_the_architecture() {
        let of = |machine, plus, dotnet| {
            let data = build(&Spec {
                machine,
                plus,
                dotnet,
                ..Spec::default()
            });
            open(&data).unwrap().architecture()
        };
        assert_eq!(of(0x8664, true, None), Some("x64"));
        assert_eq!(of(0xaa64, true, None), Some("arm64"));
        assert_eq!(of(0x01c4, false, None), Some("arm"));
        assert_eq!(of(0x014c, false, None), Some("x86"));
        assert_eq!(of(0x014c, false, Some(1)), Some("any"));
        assert_eq!(of(0x014c, false, Some(3)), Some("x86"));
        assert_eq!(of(0x1234, true, None), None);
    }

    #[test]
    fn a_signature_is_present_absent_or_unclear() {
        let mut data = build(&full());
        assert_eq!(open(&data).unwrap().signed(), Signed::Embedded);
        // Cut off, or not a signature at all.
        assert_eq!(
            open(&data[..data.len() - 1]).unwrap().signed(),
            Signed::Unknown
        );
        let at = data.len() - 16;
        data[at..].fill(0);
        assert_eq!(open(&data).unwrap().signed(), Signed::Unknown);
        let plain = build(&Spec::default());
        assert_eq!(open(&plain).unwrap().signed(), Signed::None);
    }

    #[test]
    fn texts_cannot_disguise_themselves() {
        let data = build(&Spec {
            strings: vec![
                ("CompanyName", "\u{202e}tfosorciM\n\u{1b}[2J"),
                ("ProductName", " \u{200b}\t "),
            ],
            ..Spec::default()
        });
        let version = open(&data).unwrap().version_info().unwrap();
        assert_eq!(version.get("CompanyName").as_deref(), Some("tfosorciM[2J"));
        assert_eq!(version.get("ProductName"), None);
    }

    #[test]
    fn a_resource_folder_that_points_to_itself_ends() {
        let mut data = build(&full());
        // Every entry that points to a subfolder points to the first folder instead.
        for next in [0x8000_0018u32, 0x8000_0030] {
            let bytes = next.to_le_bytes();
            let at = data.windows(4).position(|w| w == bytes).unwrap();
            data[at..at + 4].copy_from_slice(&0x8000_0000u32.to_le_bytes());
        }
        assert!(open(&data).unwrap().version_info().is_none());
    }

    #[test]
    fn huge_numbers_are_refused() {
        let good = build(&full());
        for at in (0..good.len().saturating_sub(4)).step_by(2) {
            for value in [0xffff_ffffu32, 0x7fff_ffff, 0x8000_0000, 0] {
                let mut data = good.clone();
                data[at..at + 4].copy_from_slice(&value.to_le_bytes());
                exercise(&data);
            }
        }
    }

    #[test]
    fn truncated_files_never_panic() {
        let good = build(&full());
        for end in 0..good.len() {
            exercise(&good[..end]);
            // The length on record can be wrong too: the file shrank meanwhile.
            if let Some(mut pe) = Pe::open(Cursor::new(&good[..end]), good.len() as u64) {
                pe.version_info();
                pe.imports("zlib1.dll");
                pe.signed();
            }
        }
    }

    #[test]
    fn random_damage_never_panics() {
        let good = build(&full());
        let mut state = 0x9e37_79b9_7f4a_7c15u64;
        let mut random = move || {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            state
        };
        for _ in 0..20_000 {
            let mut data = good.clone();
            for _ in 0..1 + random() % 8 {
                let at = (random() % data.len() as u64) as usize;
                data[at] = random() as u8;
            }
            if random().is_multiple_of(4) {
                data.truncate((random() % data.len() as u64) as usize);
            }
            exercise(&data);
        }
        for _ in 0..2_000 {
            let mut noise: Vec<u8> = (0..random() % 2_048).map(|_| random() as u8).collect();
            exercise(&noise);
            if noise.len() > 64 {
                noise[..64].copy_from_slice(&good[..64]);
                exercise(&noise);
            }
        }
    }
}
