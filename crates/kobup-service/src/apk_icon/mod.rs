//! Renders an APK's launcher icon to a square PNG.
//!
//! Most apps ship only an adaptive icon, which exists as binary XML layers rather than an
//! image, so the layers are resolved through the resource table and redrawn as SVG.

mod arsc;
mod axml;
mod chunk;
mod drawable;
mod svg;
mod value;

use std::io::{Read, Seek};
use std::path::PathBuf;

use resvg::{tiny_skia, usvg};
use thiserror::Error;
use zip::ZipArchive;

use arsc::ResourceTable;
use value::Value;

const ICON_PX: u32 = 256;
const MAX_ENTRY_BYTES: u64 = 32 * 1024 * 1024;

#[derive(Debug, Error)]
pub enum IconError {
    #[error("cannot read APK: {0}")]
    Io(#[from] std::io::Error),
    #[error("invalid ZIP archive: {0}")]
    Zip(#[from] zip::result::ZipError),
    #[error("{0}")]
    Unsupported(&'static str),
    #[error("cannot draw icon: {0}")]
    Render(String),
}

pub async fn from_file(path: PathBuf) -> Result<Vec<u8>, IconError> {
    tokio::task::spawn_blocking(move || extract(std::fs::File::open(path)?))
        .await
        .map_err(|e| IconError::Render(e.to_string()))?
}

pub fn extract(apk: impl Read + Seek) -> Result<Vec<u8>, IconError> {
    let mut resources = Resources::open(apk)?;
    let manifest = resources.read("AndroidManifest.xml")?;
    let manifest = axml::parse(&manifest).ok_or(IconError::Unsupported("unreadable manifest"))?;
    let icon = manifest
        .child("application")
        .and_then(|app| app.attr("icon"))
        .cloned()
        .ok_or(IconError::Unsupported("no application icon"))?;
    render(&drawable::icon_svg(&mut resources, &icon)?)
}

fn render(svg: &str) -> Result<Vec<u8>, IconError> {
    let tree = usvg::Tree::from_str(svg, &usvg::Options::default(), &usvg::Resolvers::default())
        .map_err(|e| IconError::Render(e.to_string()))?;
    let mut pixmap = tiny_skia::Pixmap::new(ICON_PX, ICON_PX)
        .ok_or_else(|| IconError::Render("no canvas".into()))?;
    let scale = tiny_skia::Transform::from_scale(
        ICON_PX as f32 / tree.size().width(),
        ICON_PX as f32 / tree.size().height(),
    );
    resvg::render(&tree, scale, &mut pixmap.as_mut());
    if pixmap.pixels().iter().all(|p| p.alpha() == 0) {
        return Err(IconError::Unsupported("icon draws nothing"));
    }
    pixmap
        .encode_png()
        .map_err(|e| IconError::Render(e.to_string()))
}

struct Resources<R> {
    archive: ZipArchive<R>,
    table: ResourceTable,
}

impl<R: Read + Seek> Resources<R> {
    fn open(apk: R) -> Result<Self, IconError> {
        let mut archive = ZipArchive::new(apk)?;
        let table = read_entry(&mut archive, "resources.arsc")?;
        let table =
            ResourceTable::parse(&table).ok_or(IconError::Unsupported("unreadable resources"))?;
        Ok(Self { archive, table })
    }

    fn read(&mut self, path: &str) -> Result<Vec<u8>, IconError> {
        read_entry(&mut self.archive, path)
    }

    /// Follows reference chains to a concrete value.
    fn resolve(&self, value: &Value) -> Option<Value> {
        let mut value = value;
        for _ in 0..16 {
            let Value::Reference(id) = value else {
                return Some(value.clone());
            };
            if let Some(color) = framework_color(*id) {
                return Some(Value::Color(color));
            }
            value = self.table.get(*id)?;
        }
        None
    }
}

/// The framework's own resources are not in the APK; these are the ones icons use.
fn framework_color(id: u32) -> Option<u32> {
    match id {
        0x0106_000b => Some(0xffff_ffff),
        0x0106_000c => Some(0xff00_0000),
        0x0106_000d => Some(0),
        _ => None,
    }
}

fn read_entry(
    archive: &mut ZipArchive<impl Read + Seek>,
    path: &str,
) -> Result<Vec<u8>, IconError> {
    let mut data = Vec::new();
    archive
        .by_name(path)?
        .take(MAX_ENTRY_BYTES)
        .read_to_end(&mut data)?;
    Ok(data)
}
