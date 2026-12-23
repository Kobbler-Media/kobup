use super::chunk::{STRING_POOL, chunks, string_pool, u8_at, u16_at, u32_at};
use super::value::Value;

const XML: u16 = 0x0003;
const START_ELEMENT: u16 = 0x0102;
const END_ELEMENT: u16 = 0x0103;
const MAX_DEPTH: usize = 64;

#[derive(Debug, Default)]
pub struct Element {
    pub name: String,
    attrs: Vec<(String, Value)>,
    pub children: Vec<Element>,
}

impl Element {
    pub fn attr(&self, name: &str) -> Option<&Value> {
        self.attrs.iter().find(|(n, _)| n == name).map(|(_, v)| v)
    }

    pub fn number(&self, name: &str) -> Option<f32> {
        self.attr(name)?.number()
    }

    pub fn child(&self, name: &str) -> Option<&Element> {
        self.children.iter().find(|c| c.name == name)
    }
}

pub fn parse(data: &[u8]) -> Option<Element> {
    if u16_at(data, 0)? != XML {
        return None;
    }
    let mut strings = Vec::new();
    let mut open: Vec<Element> = Vec::new();
    for chunk in chunks(data, u16_at(data, 2)? as usize) {
        match chunk.kind {
            STRING_POOL => strings = string_pool(&chunk),
            START_ELEMENT if open.len() < MAX_DEPTH => {
                open.push(start_element(chunk.data, chunk.header_size, &strings)?);
            }
            START_ELEMENT => return None,
            END_ELEMENT => {
                let done = open.pop()?;
                match open.last_mut() {
                    Some(parent) => parent.children.push(done),
                    None => return Some(done),
                }
            }
            _ => {}
        }
    }
    None
}

fn start_element(data: &[u8], header: usize, strings: &[String]) -> Option<Element> {
    let string = |at| strings.get(u32_at(data, at)? as usize).cloned();
    let first_attr = header + u16_at(data, header + 8)? as usize;
    let attr_size = u16_at(data, header + 10)? as usize;
    let count = u16_at(data, header + 12)? as usize;
    let attrs = (0..count)
        .filter_map(|i| {
            let at = first_attr + i * attr_size;
            let value = Value::decode(u8_at(data, at + 15)?, u32_at(data, at + 16)?, strings)?;
            Some((string(at + 4)?, value))
        })
        .collect();
    Some(Element {
        name: string(header + 4)?,
        attrs,
        children: Vec::new(),
    })
}
