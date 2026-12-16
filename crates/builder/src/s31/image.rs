//! Convert rust-lld's ELF32 shared image into the dangoOS S31 loader format.
use super::ABI_VERSION;
use crate::Result;
use std::{collections::BTreeMap, ops::Range};

pub(crate) const MAX_IMAGE: usize = 256 * 1024;
const MAGIC: &[u8; 8] = b"DGTSAOT\0";
const ELF_HEADER: usize = 52;
const PROGRAM_HEADER: usize = 32;
const LOAD: u32 = 1;
const DYNAMIC: u32 = 2;
const INTERPRETER: u32 = 3;
const TLS: u32 = 7;
const EXEC: u32 = 1;
const WRITE: u32 = 2;
const RELA: u32 = 7;
const RELA_SIZE: u32 = 8;
const RELA_ENTRY: u32 = 9;
const RELATIVE: u32 = 3;

pub(crate) fn validate_abi(header: &[u8; 12]) -> Result<()> {
    if !header.starts_with(MAGIC) {
        return Err("invalid S31 App image".into());
    }
    let version = word(header, MAGIC.len());
    if version != ABI_VERSION {
        return Err(format!(
            "S31 App ABI {version} must be rebuilt for ABI {ABI_VERSION}"
        ));
    }
    Ok(())
}

/// Same bounds as the ABI 4 dynamic loader; no trust or signature claim.
pub(crate) fn inspect(file: &[u8]) -> Result<serde_json::Value> {
    validate_abi(file.first_chunk().ok_or("truncated S31 header")?)?;
    if !(36..=MAX_IMAGE).contains(&file.len()) {
        return Err("invalid S31 image length".into());
    }
    let [entry, init, memory, start, end, count] =
        [12, 16, 20, 24, 28, 32].map(|i| word(file, i) as usize);
    if memory > MAX_IMAGE
        || init > memory
        || init > file.len() - 36
        || start > entry
        || !entry.is_multiple_of(2)
        || entry.checked_add(2).is_none_or(|pos| pos > end)
        || end > init
    {
        return Err("invalid S31 image layout".into());
    }
    let (data, fixups) = file[36..].split_at(init);
    if count.checked_mul(4) != Some(fixups.len()) {
        return Err("invalid S31 relocation table".into());
    }
    let mut previous = None;
    for record in fixups.as_chunks::<4>().0 {
        let offset = word(record, 0) as usize;
        let field = range(offset, 4, init).ok_or("S31 relocation outside data")?;
        if !offset.is_multiple_of(4)
            || (offset < end && field.end > start)
            || previous.is_some_and(|last| offset <= last)
            || word(data, offset) as usize > memory
        {
            return Err("invalid S31 relocation".into());
        }
        previous = Some(offset);
    }
    Ok(serde_json::json!({
        "format": "etapp", "target": "s31", "abi": ABI_VERSION,
        "image_bytes": file.len(), "loaded_bytes": memory, "initialized_bytes": init,
        "zero_fill_bytes": memory - init, "entry_offset": entry,
        "text_bytes": end - start, "relocations": count,
    }))
}

fn half(bytes: &[u8], start: usize) -> u16 {
    u16::from_le_bytes(bytes[start..start + 2].try_into().unwrap())
}

fn word(bytes: &[u8], start: usize) -> u32 {
    u32::from_le_bytes(bytes[start..start + 4].try_into().unwrap())
}

fn range(start: usize, size: usize, limit: usize) -> Option<Range<usize>> {
    start
        .checked_add(size)
        .filter(|&end| end <= limit)
        .map(|end| start..end)
}

struct Load {
    address: Range<usize>,
    file: Range<usize>,
    permissions: u32,
}

impl Load {
    fn initialized(&self) -> Range<usize> {
        self.address.start..self.address.start + self.file.len()
    }

    fn contains(&self, region: &Range<usize>) -> bool {
        let own = self.initialized();
        own.start <= region.start && region.end <= own.end
    }
}

pub(super) fn pack(elf: &[u8]) -> Result<Vec<u8>> {
    if elf.len() < ELF_HEADER
        || &elf[..7] != b"\x7fELF\x01\x01\x01"
        || half(elf, 16) != 3
        || half(elf, 18) != 243
        || word(elf, 20) != 1
        || !matches!(word(elf, 36), 2 | 3)
        || usize::from(half(elf, 40)) != ELF_HEADER
        || usize::from(half(elf, 42)) != PROGRAM_HEADER
    {
        return Err("expected a little-endian RISC-V ILP32F shared ELF".into());
    }

    let entry = word(elf, 24) as usize;
    let headers = range(
        word(elf, 28) as usize,
        usize::from(half(elf, 44)) * PROGRAM_HEADER,
        elf.len(),
    )
    .ok_or("invalid ELF program headers")?;
    let mut loads = Vec::new();
    let mut dynamic = None;
    for header in elf[headers].as_chunks::<PROGRAM_HEADER>().0 {
        let kind = word(header, 0);
        if matches!(kind, INTERPRETER | TLS) {
            return Err("S31 apps cannot use an ELF interpreter or TLS".into());
        }
        if !matches!(kind, LOAD | DYNAMIC) {
            continue;
        }
        let file_bytes = word(header, 16) as usize;
        let mem_bytes = word(header, 20) as usize;
        let file = range(word(header, 4) as usize, file_bytes, elf.len())
            .filter(|_| file_bytes <= mem_bytes)
            .ok_or("invalid ELF segment")?;
        if kind == DYNAMIC {
            if dynamic.replace(file).is_some() || !file_bytes.is_multiple_of(8) {
                return Err("invalid ELF dynamic segment".into());
            }
            continue;
        }
        let address = range(word(header, 8) as usize, mem_bytes, MAX_IMAGE)
            .filter(|_| word(header, 28) <= 64)
            .ok_or("unsupported ELF load alignment or size")?;
        if !address.is_empty() {
            loads.push(Load {
                address,
                file,
                permissions: word(header, 24),
            });
        }
    }
    loads.sort_by_key(|load| load.address.start);
    if loads.first().is_none_or(|load| load.address.start != 0)
        || loads
            .windows(2)
            .any(|pair| pair[0].address.end > pair[1].address.start)
    {
        return Err("ELF load segments overlap or are not zero-based".into());
    }
    let mut executable = loads.iter().filter(|load| load.permissions & EXEC != 0);
    let text = executable
        .next()
        .ok_or("ELF is missing its executable segment")?
        .initialized();
    if executable.next().is_some()
        || text.len() < 2
        || !entry.is_multiple_of(2)
        || entry < text.start
        || entry > text.end - 2
    {
        return Err("ELF entry is outside the executable segment".into());
    }
    let memory = loads.last().unwrap().address.end;
    let initialized = loads
        .iter()
        .filter(|load| !load.file.is_empty())
        .map(|load| load.initialized().end)
        .max()
        .ok_or("ELF is missing initialized data")?;
    let mut image = vec![0; initialized];
    for load in loads.iter().filter(|load| !load.file.is_empty()) {
        image[load.initialized()].copy_from_slice(&elf[load.file.clone()]);
    }

    let mut tags = BTreeMap::new();
    let dynamic = dynamic.ok_or("ELF is missing its dynamic segment")?;
    let mut ended = false;
    for record in elf[dynamic].as_chunks::<8>().0 {
        let tag = word(record, 0);
        let value = word(record, 4);
        if tag == 0 {
            ended = true;
            break;
        }
        // Accept only linker metadata needed by a self-contained shared image.
        if !matches!(
            tag,
            4 | 5 | 6 | RELA | RELA_SIZE | RELA_ENTRY | 10 | 11 | 16 | 30 | 0x6ffffef5 | 0x6ffffff9
        ) || (tag == 30 && value != 2)
            || tags.insert(tag, value).is_some()
        {
            return Err(format!("unsupported ELF dynamic tag {tag:#x}"));
        }
    }
    if !ended {
        return Err("unterminated ELF dynamic segment".into());
    }

    let mut fixups = BTreeMap::new();
    if [RELA, RELA_SIZE, RELA_ENTRY]
        .iter()
        .any(|tag| tags.contains_key(tag))
    {
        let (Some(&address), Some(&size), Some(&12)) =
            (tags.get(&RELA), tags.get(&RELA_SIZE), tags.get(&RELA_ENTRY))
        else {
            return Err("invalid ELF RELA table".into());
        };
        let table = range(address as usize, size as usize, initialized)
            .filter(|table| {
                size.is_multiple_of(12) && loads.iter().any(|load| load.contains(table))
            })
            .ok_or("invalid ELF RELA table")?;
        for record in image[table].as_chunks::<12>().0 {
            let offset = word(record, 0) as usize;
            let addend = word(record, 8);
            let valid_target = range(offset, 4, initialized).is_some_and(|field| {
                loads
                    .iter()
                    .any(|load| load.permissions & (WRITE | EXEC) == WRITE && load.contains(&field))
            });
            // A symbol index of zero and type R_RISCV_RELATIVE.
            if word(record, 4) != RELATIVE
                || addend as usize > memory
                || !offset.is_multiple_of(4)
                || !valid_target
                || fixups.insert(offset, addend).is_some()
            {
                return Err("unsupported ELF relocation".into());
            }
        }
    }
    for (&offset, &addend) in &fixups {
        image[offset..offset + 4].copy_from_slice(&addend.to_le_bytes());
    }

    if 36 + initialized + fixups.len() * 4 > MAX_IMAGE {
        return Err("native app image exceeds the 256 KiB S31 loader limit".into());
    }
    let mut package = MAGIC.to_vec();
    for value in [
        ABI_VERSION,
        entry as u32,
        initialized as u32,
        memory as u32,
        text.start as u32,
        text.end as u32,
        fixups.len() as u32,
    ] {
        package.extend(value.to_le_bytes());
    }
    package.extend(image);
    for offset in fixups.into_keys() {
        package.extend((offset as u32).to_le_bytes());
    }
    Ok(package)
}
