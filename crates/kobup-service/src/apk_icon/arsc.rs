use std::collections::HashMap;

use super::chunk::{Chunk, STRING_POOL, chunks, string_pool, u8_at, u16_at, u32_at};
use super::value::Value;

const TABLE: u16 = 0x0002;
const PACKAGE: u16 = 0x0200;
const TYPE: u16 = 0x0201;

const FLAG_SPARSE: u8 = 0x01;
const FLAG_OFFSET16: u8 = 0x02;
const ENTRY_COMPLEX: u16 = 0x0001;
const ENTRY_COMPACT: u16 = 0x0008;

const DENSITY_ANY: u16 = 0xfffe;
const DENSITY_NONE: u16 = 0xffff;

/// Ordered so the greatest is the variant a current phone in day mode would pick at the
/// highest resolution.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
struct Rank {
    default_mode: bool,
    density: u16,
    sdk: u16,
}

pub struct ResourceTable {
    values: HashMap<u32, (Rank, Value)>,
}

impl ResourceTable {
    pub fn parse(data: &[u8]) -> Option<Self> {
        if u16_at(data, 0)? != TABLE {
            return None;
        }
        let mut strings = Vec::new();
        let mut table = Self {
            values: HashMap::new(),
        };
        for chunk in chunks(data, u16_at(data, 2)? as usize) {
            match chunk.kind {
                STRING_POOL => strings = string_pool(&chunk),
                PACKAGE => {
                    let package = u32_at(chunk.data, 8)?;
                    for inner in chunks(chunk.data, chunk.header_size) {
                        if inner.kind == TYPE {
                            table.read_type(package, &inner, &strings);
                        }
                    }
                }
                _ => {}
            }
        }
        Some(table)
    }

    pub fn get(&self, id: u32) -> Option<&Value> {
        self.values.get(&id).map(|(_, value)| value)
    }

    fn read_type(&mut self, package: u32, chunk: &Chunk, strings: &[String]) -> Option<()> {
        let data = chunk.data;
        let type_id = u32::from(u8_at(data, 8)?);
        let flags = u8_at(data, 9)?;
        let count = u32_at(data, 12)? as usize;
        let entries_start = u32_at(data, 16)? as usize;
        let rank = rank(data.get(20..)?)?;
        let slots = chunk.header_size;

        for i in 0..count {
            let slot = if flags & FLAG_SPARSE != 0 {
                let at = slots + i * 4;
                (
                    u32::from(u16_at(data, at)?),
                    usize::from(u16_at(data, at + 2)?) * 4,
                )
            } else if flags & FLAG_OFFSET16 != 0 {
                match u16_at(data, slots + i * 2)? {
                    u16::MAX => continue,
                    offset => (i as u32, usize::from(offset) * 4),
                }
            } else {
                match u32_at(data, slots + i * 4)? {
                    u32::MAX => continue,
                    offset => (i as u32, offset as usize),
                }
            };
            let (entry, offset) = slot;
            let Some(value) = read_entry(data, entries_start + offset, strings) else {
                continue;
            };
            let id = (package << 24) | (type_id << 16) | entry;
            let replace = self.values.get(&id).is_none_or(|(best, _)| rank > *best);
            if replace {
                self.values.insert(id, (rank, value));
            }
        }
        Some(())
    }
}

fn read_entry(data: &[u8], at: usize, strings: &[String]) -> Option<Value> {
    let flags = u16_at(data, at + 2)?;
    if flags & ENTRY_COMPACT != 0 {
        return Value::decode((flags >> 8) as u8, u32_at(data, at + 4)?, strings);
    }
    if flags & ENTRY_COMPLEX != 0 {
        return None;
    }
    let value = at + u16_at(data, at)? as usize;
    Value::decode(u8_at(data, value + 3)?, u32_at(data, value + 4)?, strings)
}

/// `ResTable_config`, which older tools write shorter than current ones.
fn rank(config: &[u8]) -> Option<Rank> {
    const NIGHT_MASK: u8 = 0x30;
    const NIGHT_YES: u8 = 0x20;
    let config = config.get(..u32_at(config, 0)? as usize)?;
    let locale = u32_at(config, 8).unwrap_or(0);
    let ui_mode = u8_at(config, 29).unwrap_or(0);
    Some(Rank {
        default_mode: locale == 0 && ui_mode & NIGHT_MASK != NIGHT_YES,
        density: match u16_at(config, 14).unwrap_or(0) {
            DENSITY_NONE => 0,
            DENSITY_ANY => DENSITY_ANY,
            density => density,
        },
        sdk: u16_at(config, 24).unwrap_or(0),
    })
}
