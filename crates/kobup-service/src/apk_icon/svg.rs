use std::fmt::Write;

pub fn escape(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

/// `name="#rrggbb" name-opacity="a"`, from an ARGB colour.
pub fn paint(name: &str, argb: u32, alpha: f32) -> String {
    let opacity = (argb >> 24) as f32 / 255.0 * alpha;
    let opacity_name = if name == "stop-color" {
        "stop-opacity".to_string()
    } else {
        format!("{name}-opacity")
    };
    format!(
        r##" {name}="#{:06x}" {opacity_name}="{opacity}""##,
        argb & 0xff_ffff
    )
}

/// Collects gradients and clip paths, which SVG refers to by document-wide id.
#[derive(Default)]
pub struct Defs {
    body: String,
    next: usize,
}

impl Defs {
    pub fn add(&mut self, element: &str, attrs: &str, content: &str) -> String {
        let id = format!("d{}", self.next);
        self.next += 1;
        let _ = write!(
            self.body,
            r#"<{element} id="{id}"{attrs}>{content}</{element}>"#
        );
        id
    }

    pub fn document(&self, (x, y, w, h): (f32, f32, f32, f32), content: &str) -> String {
        format!(
            r#"<svg xmlns="http://www.w3.org/2000/svg" xmlns:xlink="http://www.w3.org/1999/xlink" width="{w}" height="{h}" viewBox="{x} {y} {w} {h}"><defs>{}</defs>{content}</svg>"#,
            self.body
        )
    }
}
