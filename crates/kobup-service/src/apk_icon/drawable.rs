use std::fmt::Write;
use std::io::{Read, Seek};

use base64::Engine;
use base64::prelude::BASE64_STANDARD;

use super::axml::{self, Element};
use super::svg::{Defs, escape, paint};
use super::value::Value;
use super::{IconError, Resources};

const LAYER_SIZE: f32 = 108.0;
/// Launchers show the middle 72dp of an adaptive icon's 108dp layers.
const VISIBLE_INSET: f32 = 18.0;
const MAX_DEPTH: usize = 16;

#[derive(Clone, Copy)]
struct Rect {
    x: f32,
    y: f32,
    w: f32,
    h: f32,
}

const CANVAS: Rect = Rect {
    x: 0.0,
    y: 0.0,
    w: LAYER_SIZE,
    h: LAYER_SIZE,
};

pub fn icon_svg(
    resources: &mut Resources<impl Read + Seek>,
    icon: &Value,
) -> Result<String, IconError> {
    let mut painter = Painter {
        resources,
        defs: Defs::default(),
        depth: 0,
        adaptive: false,
    };
    let body = painter.value(icon, CANVAS)?;
    let view = if painter.adaptive {
        let visible = LAYER_SIZE - 2.0 * VISIBLE_INSET;
        (VISIBLE_INSET, VISIBLE_INSET, visible, visible)
    } else {
        (0.0, 0.0, LAYER_SIZE, LAYER_SIZE)
    };
    Ok(painter.defs.document(view, &body))
}

struct Painter<'a, R> {
    resources: &'a mut Resources<R>,
    defs: Defs,
    depth: usize,
    adaptive: bool,
}

impl<R: Read + Seek> Painter<'_, R> {
    fn value(&mut self, value: &Value, at: Rect) -> Result<String, IconError> {
        if self.depth >= MAX_DEPTH {
            return Err(IconError::Unsupported("drawables nested too deeply"));
        }
        self.depth += 1;
        let drawn = match self.resources.resolve(value) {
            Some(Value::Color(argb)) => Ok(rect(at, &paint("fill", argb, 1.0))),
            Some(Value::String(path)) => self.file(&path, at),
            _ => Err(IconError::Unsupported("unresolved drawable")),
        };
        self.depth -= 1;
        drawn
    }

    fn file(&mut self, path: &str, at: Rect) -> Result<String, IconError> {
        let data = self.resources.read(path)?;
        if let Some(root) = axml::parse(&data) {
            return self.element(&root, at);
        }
        let mime = match data.as_slice() {
            [0x89, b'P', b'N', b'G', ..] => "image/png",
            [0xff, 0xd8, ..] => "image/jpeg",
            [
                b'R',
                b'I',
                b'F',
                b'F',
                _,
                _,
                _,
                _,
                b'W',
                b'E',
                b'B',
                b'P',
                ..,
            ] => "image/webp",
            _ => return Err(IconError::Unsupported("unknown image format")),
        };
        let Rect { x, y, w, h } = at;
        Ok(format!(
            r#"<image x="{x}" y="{y}" width="{w}" height="{h}" xlink:href="data:{mime};base64,{}"/>"#,
            BASE64_STANDARD.encode(data)
        ))
    }

    fn element(&mut self, el: &Element, at: Rect) -> Result<String, IconError> {
        match el.name.as_str() {
            "adaptive-icon" => {
                self.adaptive = true;
                let mut out = String::new();
                for layer in ["background", "foreground"] {
                    if let Some(layer) = el.child(layer) {
                        out += &self.content(layer, at)?;
                    }
                }
                Ok(out)
            }
            "layer-list" => {
                let mut out = String::new();
                for item in &el.children {
                    let at = Rect {
                        w: item.number("width").unwrap_or(at.w),
                        h: item.number("height").unwrap_or(at.h),
                        ..at
                    };
                    out +=
                        &self.content(item, inset(item, ["left", "top", "right", "bottom"], at))?;
                }
                Ok(out)
            }
            "inset" => {
                let sides = ["insetLeft", "insetTop", "insetRight", "insetBottom"];
                self.content(el, inset(el, sides, at))
            }
            "bitmap" => match el.attr("src") {
                Some(src) => self.value(src, at),
                None => Err(IconError::Unsupported("bitmap without a source")),
            },
            "color" => match el.attr("color").and_then(|c| self.color(c)) {
                Some(argb) => Ok(rect(at, &paint("fill", argb, 1.0))),
                None => Err(IconError::Unsupported("unresolved colour")),
            },
            "selector" => match el.children.last() {
                Some(item) => self.content(item, at),
                None => Err(IconError::Unsupported("empty selector")),
            },
            "shape" => self.shape(el, at),
            "vector" => self.vector(el, at),
            _ => Err(IconError::Unsupported("unsupported drawable")),
        }
    }

    /// A layer names its drawable or holds it inline.
    fn content(&mut self, el: &Element, at: Rect) -> Result<String, IconError> {
        match (el.attr("drawable"), el.children.first()) {
            (Some(drawable), _) => self.value(drawable, at),
            (None, Some(child)) => self.element(child, at),
            (None, None) => Err(IconError::Unsupported("empty layer")),
        }
    }

    fn shape(&mut self, el: &Element, at: Rect) -> Result<String, IconError> {
        let fill = if let Some(gradient) = el.child("gradient") {
            self.shape_gradient(gradient, at)
        } else {
            el.child("solid")
                .and_then(|s| s.attr("color"))
                .and_then(|c| self.color(c))
                .map(|argb| paint("fill", argb, 1.0))
        };
        let fill = fill.unwrap_or_else(|| r#" fill="none""#.into());
        // `android:shape` 1 is an oval.
        if el.number("shape") == Some(1.0) {
            let (rx, ry) = (at.w / 2.0, at.h / 2.0);
            let (cx, cy) = (at.x + rx, at.y + ry);
            return Ok(format!(
                r#"<ellipse cx="{cx}" cy="{cy}" rx="{rx}" ry="{ry}"{fill}/>"#
            ));
        }
        Ok(rect(at, &fill))
    }

    /// Shape gradients run across the shape at an angle instead of between two points.
    fn shape_gradient(&mut self, el: &Element, at: Rect) -> Option<String> {
        let stops = self.stops(el);
        let (cx, cy) = (at.x + at.w / 2.0, at.y + at.h / 2.0);
        if el.number("type") == Some(1.0) {
            let r = el.number("gradientRadius").unwrap_or(at.w / 2.0);
            return self.gradient(
                "radialGradient",
                &format!(r#" cx="{cx}" cy="{cy}" r="{r}""#),
                &stops,
            );
        }
        let angle = el.number("angle").unwrap_or(0.0).to_radians();
        let (dx, dy) = (angle.cos().round(), -angle.sin().round());
        let (dx, dy) = (dx * at.w / 2.0, dy * at.h / 2.0);
        let line = format!(
            r#" x1="{}" y1="{}" x2="{}" y2="{}""#,
            cx - dx,
            cy - dy,
            cx + dx,
            cy + dy
        );
        self.gradient("linearGradient", &line, &stops)
    }

    fn vector(&mut self, el: &Element, at: Rect) -> Result<String, IconError> {
        let (Some(vw), Some(vh)) = (el.number("viewportWidth"), el.number("viewportHeight")) else {
            return Err(IconError::Unsupported("vector without a viewport"));
        };
        let body = self.vector_children(el);
        let alpha = el.number("alpha").unwrap_or(1.0);
        let Rect { x, y, w, h } = at;
        Ok(format!(
            r#"<g opacity="{alpha}" transform="translate({x} {y}) scale({} {})">{body}</g>"#,
            w / vw,
            h / vh
        ))
    }

    fn vector_children(&mut self, el: &Element) -> String {
        let mut out = String::new();
        let mut clips = 0;
        for child in &el.children {
            match child.name.as_str() {
                "path" => out += &self.path(child),
                "group" => {
                    let body = self.vector_children(child);
                    let _ = write!(out, "<g{}>{body}</g>", group_transform(child));
                }
                // A clip applies to the siblings that follow it.
                "clip-path" => {
                    if let Some(data) = self.string(child, "pathData") {
                        let path = format!(r#"<path d="{}"/>"#, escape(&data));
                        let id = self.defs.add("clipPath", "", &path);
                        let _ = write!(out, r##"<g clip-path="url(#{id})">"##);
                        clips += 1;
                    }
                }
                _ => {}
            }
        }
        out + &"</g>".repeat(clips)
    }

    fn path(&mut self, el: &Element) -> String {
        let Some(data) = self.string(el, "pathData") else {
            return String::new();
        };
        let fill = self
            .path_paint(el, "fill", "fillColor", "fillAlpha")
            .unwrap_or_else(|| r#" fill="none""#.into());
        let stroke = self
            .path_paint(el, "stroke", "strokeColor", "strokeAlpha")
            .unwrap_or_default();
        let keyword = |name, words: [&'static str; 3]| {
            words
                .get(el.number(name).unwrap_or(0.0) as usize)
                .copied()
                .unwrap_or(words[0])
        };
        format!(
            r#"<path d="{}"{fill}{stroke} fill-rule="{}" stroke-width="{}" stroke-linecap="{}" stroke-linejoin="{}" stroke-miterlimit="{}"/>"#,
            escape(&data),
            keyword("fillType", ["nonzero", "evenodd", "nonzero"]),
            el.number("strokeWidth").unwrap_or(0.0),
            keyword("strokeLineCap", ["butt", "round", "square"]),
            keyword("strokeLineJoin", ["miter", "round", "bevel"]),
            el.number("strokeMiterLimit").unwrap_or(4.0),
        )
    }

    fn path_paint(&mut self, el: &Element, name: &str, color: &str, alpha: &str) -> Option<String> {
        let color = el.attr(color)?;
        let alpha = el.number(alpha).unwrap_or(1.0);
        if let Some(argb) = self.color(color) {
            return Some(paint(name, argb, alpha));
        }
        let Some(Value::String(path)) = self.resources.resolve(color) else {
            return None;
        };
        let gradient = axml::parse(&self.resources.read(&path).ok()?)?;
        let fill = self.path_gradient(&gradient)?;
        Some(format!(
            "{} {name}-opacity=\"{alpha}\"",
            fill.replacen("fill", name, 1)
        ))
    }

    fn path_gradient(&mut self, el: &Element) -> Option<String> {
        let stops = self.stops(el);
        let n = |name| el.number(name).unwrap_or(0.0);
        match n("type") as i32 {
            0 => {
                let (x1, y1, x2, y2) = (n("startX"), n("startY"), n("endX"), n("endY"));
                let line = format!(r#" x1="{x1}" y1="{y1}" x2="{x2}" y2="{y2}""#);
                self.gradient("linearGradient", &line, &stops)
            }
            1 => {
                let (cx, cy, r) = (n("centerX"), n("centerY"), n("gradientRadius"));
                let circle = format!(r#" cx="{cx}" cy="{cy}" r="{r}""#);
                self.gradient("radialGradient", &circle, &stops)
            }
            // SVG has no sweep gradient.
            _ => stops.first().map(|(_, argb)| paint("fill", *argb, 1.0)),
        }
    }

    fn gradient(&mut self, element: &str, geometry: &str, stops: &[(f32, u32)]) -> Option<String> {
        if stops.is_empty() {
            return None;
        }
        let stops: String = stops
            .iter()
            .map(|(offset, argb)| {
                format!(
                    r#"<stop offset="{offset}"{}/>"#,
                    paint("stop-color", *argb, 1.0)
                )
            })
            .collect();
        let attrs = format!(r#" gradientUnits="userSpaceOnUse"{geometry}"#);
        let id = self.defs.add(element, &attrs, &stops);
        Some(format!(r##" fill="url(#{id})""##))
    }

    fn stops(&self, el: &Element) -> Vec<(f32, u32)> {
        let color = |el: &Element, name| el.attr(name).and_then(|c| self.color(c));
        let items: Vec<_> = el
            .children
            .iter()
            .filter(|c| c.name == "item")
            .filter_map(|item| Some((item.number("offset")?, color(item, "color")?)))
            .collect();
        if !items.is_empty() {
            return items;
        }
        [("startColor", 0.0), ("centerColor", 0.5), ("endColor", 1.0)]
            .into_iter()
            .filter_map(|(name, offset)| Some((offset, color(el, name)?)))
            .collect()
    }

    fn color(&self, value: &Value) -> Option<u32> {
        match self.resources.resolve(value)? {
            Value::Color(argb) => Some(argb),
            _ => None,
        }
    }

    fn string(&self, el: &Element, name: &str) -> Option<String> {
        match self.resources.resolve(el.attr(name)?)? {
            Value::String(s) => Some(s),
            _ => None,
        }
    }
}

fn rect(Rect { x, y, w, h }: Rect, fill: &str) -> String {
    format!(r#"<rect x="{x}" y="{y}" width="{w}" height="{h}"{fill}/>"#)
}

fn inset(el: &Element, [left, top, right, bottom]: [&str; 4], at: Rect) -> Rect {
    let side = |name, length: f32| match el.attr(name).or_else(|| el.attr("inset")) {
        Some(Value::Fraction(f)) => f * length,
        Some(v) => v.number().unwrap_or(0.0),
        None => 0.0,
    };
    let (l, t) = (side(left, at.w), side(top, at.h));
    Rect {
        x: at.x + l,
        y: at.y + t,
        w: (at.w - l - side(right, at.w)).max(0.0),
        h: (at.h - t - side(bottom, at.h)).max(0.0),
    }
}

fn group_transform(el: &Element) -> String {
    let n = |name, default| el.number(name).unwrap_or(default);
    let (px, py) = (n("pivotX", 0.0), n("pivotY", 0.0));
    format!(
        r#" transform="translate({} {}) rotate({}) scale({} {}) translate({} {})""#,
        n("translateX", 0.0) + px,
        n("translateY", 0.0) + py,
        n("rotation", 0.0),
        n("scaleX", 1.0),
        n("scaleY", 1.0),
        -px,
        -py
    )
}
