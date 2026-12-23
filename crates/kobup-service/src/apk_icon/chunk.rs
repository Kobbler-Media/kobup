/// Bounds-checked little-endian reads and the string pool shared by Android's binary XML
/// and resource table formats.
pub fn u8_at(data: &[u8], at: usize) -> Option<u8> {
    data.get(at).copied()
}

pub fn u16_at(data: &[u8], at: usize) -> Option<u16> {
    let bytes = data.get(at..at.checked_add(2)?)?;
    Some(u16::from_le_bytes(bytes.try_into().ok()?))
}

pub fn u32_at(data: &[u8], at: usize) -> Option<u32> {
    let bytes = data.get(at..at.checked_add(4)?)?;
    Some(u32::from_le_bytes(bytes.try_into().ok()?))
}

pub struct Chunk<'a> {
    pub kind: u16,
    pub header_size: usize,
    pub data: &'a [u8],
}

/// Walks the sibling chunks that fill `data` from `at`, stopping at the first malformed one.
pub fn chunks(data: &[u8], mut at: usize) -> impl Iterator<Item = Chunk<'_>> {
    std::iter::from_fn(move || {
        let kind = u16_at(data, at)?;
        let header_size = u16_at(data, at + 2)? as usize;
        let size = u32_at(data, at + 4)? as usize;
        if size < 8 {
            return None;
        }
        let end = at.checked_add(size)?;
        let chunk = data.get(at..end)?;
        at = end;
        Some(Chunk {
            kind,
            header_size,
            data: chunk,
        })
    })
}

pub const STRING_POOL: u16 = 0x0001;
const UTF8_FLAG: u32 = 1 << 8;

pub fn string_pool(chunk: &Chunk) -> Vec<String> {
    let data = chunk.data;
    let read = || {
        let count = u32_at(data, 8)? as usize;
        let utf8 = u32_at(data, 16)? & UTF8_FLAG != 0;
        let strings_start = u32_at(data, 20)? as usize;
        let offsets = data.get(chunk.header_size..)?.as_chunks::<4>().0;
        Some(
            offsets
                .iter()
                .take(count)
                .map(|raw| {
                    let offset = u32::from_le_bytes(*raw) as usize;
                    let at = strings_start.checked_add(offset)?;
                    if utf8 {
                        utf8_string(data, at)
                    } else {
                        utf16_string(data, at)
                    }
                })
                .map(Option::unwrap_or_default)
                .collect(),
        )
    };
    read().unwrap_or_default()
}

fn utf8_string(data: &[u8], at: usize) -> Option<String> {
    let char_len_size = if u8_at(data, at)? & 0x80 != 0 { 2 } else { 1 };
    let at = at + char_len_size;
    let first = u8_at(data, at)? as usize;
    let (len, at) = if first & 0x80 != 0 {
        (
            ((first & 0x7f) << 8) | u8_at(data, at + 1)? as usize,
            at + 2,
        )
    } else {
        (first, at + 1)
    };
    Some(String::from_utf8_lossy(data.get(at..at.checked_add(len)?)?).into_owned())
}

fn utf16_string(data: &[u8], at: usize) -> Option<String> {
    let first = u16_at(data, at)? as usize;
    let (len, at) = if first & 0x8000 != 0 {
        (
            ((first & 0x7fff) << 16) | u16_at(data, at + 2)? as usize,
            at + 4,
        )
    } else {
        (first, at + 2)
    };
    let units: Vec<u16> = data
        .get(at..at.checked_add(len.checked_mul(2)?)?)?
        .as_chunks::<2>()
        .0
        .iter()
        .map(|unit| u16::from_le_bytes(*unit))
        .collect();
    Some(String::from_utf16_lossy(&units))
}
