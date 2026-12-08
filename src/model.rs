//! Document model: documents hold pages, pages hold shapes. Connectors are
//! shapes too (one-dimensional shapes), mirroring how diagramming tools treat them.

use serde::{Deserialize, Serialize};

pub const FILE_VERSION: u32 = 1;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Hash)]
pub struct Rgba(pub u8, pub u8, pub u8, pub u8);

impl Rgba {
    pub const BLACK: Rgba = Rgba(0, 0, 0, 255);
    pub const WHITE: Rgba = Rgba(255, 255, 255, 255);
    pub const NONE: Rgba = Rgba(0, 0, 0, 0);
    pub fn rgb(r: u8, g: u8, b: u8) -> Self {
        Rgba(r, g, b, 255)
    }
    pub fn hex(&self) -> String {
        format!("#{:02X}{:02X}{:02X}", self.0, self.1, self.2)
    }
    pub fn from_hex(s: &str) -> Option<Rgba> {
        let s = s.trim().trim_start_matches('#');
        if s.len() < 6 || !s.is_char_boundary(6) || !s[..6].is_ascii() {
            return None;
        }
        let r = u8::from_str_radix(&s[0..2], 16).ok()?;
        let g = u8::from_str_radix(&s[2..4], 16).ok()?;
        let b = u8::from_str_radix(&s[4..6], 16).ok()?;
        Some(Rgba(r, g, b, 255))
    }
    pub fn is_none(&self) -> bool {
        self.3 == 0
    }
    pub fn alpha_f(&self) -> f32 {
        self.3 as f32 / 255.0
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum Dash {
    #[default]
    Solid,
    Dash,
    Dot,
    DashDot,
    LongDash,
}

impl Dash {
    pub const ALL: [Dash; 5] = [Dash::Solid, Dash::Dash, Dash::Dot, Dash::DashDot, Dash::LongDash];
    pub fn label(&self) -> &'static str {
        match self {
            Dash::Solid => "Solid",
            Dash::Dash => "Dashed",
            Dash::Dot => "Dotted",
            Dash::DashDot => "Dash-dot",
            Dash::LongDash => "Long dash",
        }
    }
    /// Pattern of on/off lengths, in multiples of the line width.
    pub fn pattern(&self) -> &'static [f32] {
        match self {
            Dash::Solid => &[],
            Dash::Dash => &[4.0, 3.0],
            Dash::Dot => &[1.0, 2.0],
            Dash::DashDot => &[5.0, 2.0, 1.0, 2.0],
            Dash::LongDash => &[9.0, 4.0],
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum Arrow {
    #[default]
    None,
    Filled,
    Open,
    Hollow,
    DiamondFilled,
    DiamondHollow,
    Circle,
    CrowsFoot,
    Bar,
}

impl Arrow {
    pub const ALL: [Arrow; 9] = [
        Arrow::None,
        Arrow::Filled,
        Arrow::Open,
        Arrow::Hollow,
        Arrow::DiamondFilled,
        Arrow::DiamondHollow,
        Arrow::Circle,
        Arrow::CrowsFoot,
        Arrow::Bar,
    ];
    pub fn label(&self) -> &'static str {
        match self {
            Arrow::None => "None",
            Arrow::Filled => "Arrow (filled)",
            Arrow::Open => "Arrow (open)",
            Arrow::Hollow => "Triangle (hollow)",
            Arrow::DiamondFilled => "Diamond (filled)",
            Arrow::DiamondHollow => "Diamond (hollow)",
            Arrow::Circle => "Circle",
            Arrow::CrowsFoot => "Crow's foot",
            Arrow::Bar => "Bar",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum Routing {
    Straight,
    #[default]
    RightAngle,
    Curved,
}

impl Routing {
    pub fn label(&self) -> &'static str {
        match self {
            Routing::Straight => "Straight",
            Routing::RightAngle => "Right-angle",
            Routing::Curved => "Curved",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum HAlign {
    Left,
    #[default]
    Center,
    Right,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum VAlign {
    Top,
    #[default]
    Middle,
    Bottom,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Style {
    pub fill: Rgba,
    pub line: Rgba,
    pub line_width: f32,
    pub dash: Dash,
    pub shadow: bool,
    pub rounding: f32,
}

impl Default for Style {
    fn default() -> Self {
        Style {
            fill: Rgba::rgb(0xDE, 0xEB, 0xF7),
            line: Rgba::rgb(0x2E, 0x5C, 0x8A),
            line_width: 1.5,
            dash: Dash::Solid,
            shadow: false,
            rounding: 0.0,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct TextStyle {
    pub size: f32,
    pub color: Rgba,
    pub bold: bool,
    pub italic: bool,
    pub underline: bool,
    pub monospace: bool,
    pub halign: HAlign,
    pub valign: VAlign,
}

impl Default for TextStyle {
    fn default() -> Self {
        TextStyle {
            size: 11.0,
            color: Rgba::rgb(0x1F, 0x1F, 0x1F),
            bold: false,
            italic: false,
            underline: false,
            monospace: false,
            halign: HAlign::Center,
            valign: VAlign::Middle,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Default)]
pub struct DataField {
    pub label: String,
    pub value: String,
}

/// Where a connector end is attached.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Glue {
    pub shape: u64,
    /// Index of a connection point; `None` means dynamic glue (nearest point).
    pub point: Option<usize>,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct End {
    pub x: f32,
    pub y: f32,
    pub glue: Option<Glue>,
}

impl End {
    pub fn free(x: f32, y: f32) -> Self {
        End { x, y, glue: None }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ConnectorData {
    pub start: End,
    pub end: End,
    pub routing: Routing,
    pub arrow_start: Arrow,
    pub arrow_end: Arrow,
    /// Offset applied to the middle segment of a right-angle route.
    #[serde(default)]
    pub bend: f32,
    #[serde(default = "default_arrow_size")]
    pub arrow_size: f32,
}

fn default_arrow_size() -> f32 {
    1.0
}

/// A sub-path of a custom geometry, in normalised 0..1 coordinates of the shape box.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct CustomPath {
    pub points: Vec<[f32; 2]>,
    pub closed: bool,
    pub filled: bool,
    #[serde(default = "yes")]
    pub stroked: bool,
    /// Per-path colour overrides (used by imported multi-colour masters).
    #[serde(default)]
    pub fill_color: Option<Rgba>,
    #[serde(default)]
    pub line_color: Option<Rgba>,
}

fn yes() -> bool {
    true
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Shape {
    pub id: u64,
    /// Key of the master in the stencil catalogue (e.g. "basic.rectangle").
    pub kind: String,
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
    /// Rotation about the centre, in degrees (clockwise on screen).
    pub angle: f32,
    #[serde(default)]
    pub flip_x: bool,
    #[serde(default)]
    pub flip_y: bool,
    pub text: String,
    pub style: Style,
    pub text_style: TextStyle,
    #[serde(default)]
    pub data: Vec<DataField>,
    #[serde(default)]
    pub layer: u32,
    #[serde(default)]
    pub group: Option<u64>,
    #[serde(default)]
    pub locked: bool,
    #[serde(default)]
    pub hyperlink: String,
    #[serde(default)]
    pub comment: String,
    /// Base64-encoded PNG/JPEG for picture shapes.
    #[serde(default)]
    pub image: Option<String>,
    #[serde(default)]
    pub paths: Option<Vec<CustomPath>>,
    #[serde(default)]
    pub connector: Option<ConnectorData>,
}

impl Shape {
    pub fn is_connector(&self) -> bool {
        self.connector.is_some()
    }
    pub fn center(&self) -> (f32, f32) {
        (self.x + self.w / 2.0, self.y + self.h / 2.0)
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Layer {
    pub id: u32,
    pub name: String,
    pub visible: bool,
    pub locked: bool,
    pub print: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Page {
    pub name: String,
    pub width: f32,
    pub height: f32,
    pub background: Rgba,
    pub shapes: Vec<Shape>,
    pub layers: Vec<Layer>,
    #[serde(default)]
    pub active_layer: u32,
    #[serde(default)]
    pub show_data: bool,
}

impl Page {
    pub fn new(name: &str) -> Self {
        Page {
            name: name.to_string(),
            width: A4_LANDSCAPE.0,
            height: A4_LANDSCAPE.1,
            background: Rgba::WHITE,
            shapes: Vec::new(),
            layers: vec![Layer { id: 0, name: "Default".into(), visible: true, locked: false, print: true }],
            active_layer: 0,
            show_data: false,
        }
    }
    pub fn shape(&self, id: u64) -> Option<&Shape> {
        self.shapes.iter().find(|s| s.id == id)
    }
    pub fn shape_mut(&mut self, id: u64) -> Option<&mut Shape> {
        self.shapes.iter_mut().find(|s| s.id == id)
    }
    pub fn index_of(&self, id: u64) -> Option<usize> {
        self.shapes.iter().position(|s| s.id == id)
    }
    pub fn layer(&self, id: u32) -> Option<&Layer> {
        self.layers.iter().find(|l| l.id == id)
    }
    pub fn layer_visible(&self, id: u32) -> bool {
        self.layer(id).map(|l| l.visible).unwrap_or(true)
    }
    pub fn layer_locked(&self, id: u32) -> bool {
        self.layer(id).map(|l| l.locked).unwrap_or(false)
    }
    pub fn layer_prints(&self, id: u32) -> bool {
        self.layer(id).map(|l| l.print && l.visible).unwrap_or(true)
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Default)]
pub struct DocProps {
    pub title: String,
    pub subject: String,
    pub author: String,
    pub company: String,
    pub keywords: String,
    pub description: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Document {
    pub version: u32,
    pub pages: Vec<Page>,
    pub next_id: u64,
    #[serde(default)]
    pub props: DocProps,
}

impl Default for Document {
    fn default() -> Self {
        Document { version: FILE_VERSION, pages: vec![Page::new("Page-1")], next_id: 1, props: DocProps::default() }
    }
}

impl Document {
    pub fn alloc_id(&mut self) -> u64 {
        let id = self.next_id;
        self.next_id += 1;
        id
    }
    /// Make sure `next_id` is beyond any id in use (after loading or importing).
    pub fn fix_ids(&mut self) {
        let max = self.pages.iter().flat_map(|p| p.shapes.iter().map(|s| s.id.max(s.group.unwrap_or(0)))).max().unwrap_or(0);
        if self.next_id <= max {
            self.next_id = max + 1;
        }
    }
    pub fn to_json(&self) -> Result<String, String> {
        serde_json::to_string_pretty(self).map_err(|e| e.to_string())
    }
    pub fn from_json(s: &str) -> Result<Document, String> {
        let mut d: Document = serde_json::from_str(s).map_err(|e| format!("Not a valid Viswright drawing: {e}"))?;
        if d.pages.is_empty() {
            d.pages.push(Page::new("Page-1"));
        }
        d.sanitize();
        d.fix_ids();
        Ok(d)
    }

    /// Clamp every number that came from a file into a sane, finite range so
    /// hostile or corrupt files cannot produce NaN/infinite geometry.
    pub fn sanitize(&mut self) {
        fn f(v: &mut f32, lo: f32, hi: f32, default: f32) {
            *v = if v.is_finite() { v.clamp(lo, hi) } else { default };
        }
        const BIG: f32 = 1.0e6;
        for p in &mut self.pages {
            f(&mut p.width, 10.0, BIG, A4_LANDSCAPE.0);
            f(&mut p.height, 10.0, BIG, A4_LANDSCAPE.1);
            if p.layers.is_empty() {
                p.layers.push(Layer { id: 0, name: "Default".into(), visible: true, locked: false, print: true });
            }
            for s in &mut p.shapes {
                f(&mut s.x, -BIG, BIG, 0.0);
                f(&mut s.y, -BIG, BIG, 0.0);
                f(&mut s.w, 0.0, BIG, 100.0);
                f(&mut s.h, 0.0, BIG, 100.0);
                f(&mut s.angle, -360.0, 360.0, 0.0);
                f(&mut s.style.line_width, 0.0, 100.0, 1.0);
                f(&mut s.style.rounding, 0.0, 1000.0, 0.0);
                f(&mut s.text_style.size, 1.0, 500.0, 11.0);
                if let Some(ps) = &mut s.paths {
                    ps.retain(|cp| !cp.points.is_empty());
                    for cp in ps.iter_mut() {
                        for pt in cp.points.iter_mut() {
                            f(&mut pt[0], -100.0, 100.0, 0.0);
                            f(&mut pt[1], -100.0, 100.0, 0.0);
                        }
                    }
                }
                if let Some(c) = &mut s.connector {
                    for e in [&mut c.start, &mut c.end] {
                        f(&mut e.x, -BIG, BIG, 0.0);
                        f(&mut e.y, -BIG, BIG, 0.0);
                    }
                    f(&mut c.bend, -BIG, BIG, 0.0);
                    f(&mut c.arrow_size, 0.1, 10.0, 1.0);
                }
            }
        }
    }
}

/// 96 units per inch.
pub const UNITS_PER_INCH: f32 = 96.0;
pub const UNITS_PER_MM: f32 = 96.0 / 25.4;
pub const A4_LANDSCAPE: (f32, f32) = (297.0 * UNITS_PER_MM, 210.0 * UNITS_PER_MM);

pub const PAGE_SIZES: &[(&str, f32, f32)] = &[
    ("A5", 148.0 * UNITS_PER_MM, 210.0 * UNITS_PER_MM),
    ("A4", 210.0 * UNITS_PER_MM, 297.0 * UNITS_PER_MM),
    ("A3", 297.0 * UNITS_PER_MM, 420.0 * UNITS_PER_MM),
    ("A2", 420.0 * UNITS_PER_MM, 594.0 * UNITS_PER_MM),
    ("A1", 594.0 * UNITS_PER_MM, 841.0 * UNITS_PER_MM),
    ("A0", 841.0 * UNITS_PER_MM, 1189.0 * UNITS_PER_MM),
    ("Letter", 8.5 * UNITS_PER_INCH, 11.0 * UNITS_PER_INCH),
    ("Legal", 8.5 * UNITS_PER_INCH, 14.0 * UNITS_PER_INCH),
    ("Tabloid", 11.0 * UNITS_PER_INCH, 17.0 * UNITS_PER_INCH),
];

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn json_roundtrip() {
        let mut d = Document::default();
        let id = d.alloc_id();
        d.pages[0].shapes.push(crate::stencils::make_shape("basic.rectangle", id, 10.0, 10.0));
        let s = d.to_json().unwrap();
        let d2 = Document::from_json(&s).unwrap();
        assert_eq!(d, d2);
    }
    #[test]
    fn hex() {
        assert_eq!(Rgba::from_hex("#1a2B3c"), Some(Rgba::rgb(0x1a, 0x2b, 0x3c)));
        assert_eq!(Rgba::rgb(1, 2, 255).hex(), "#0102FF");
    }
}
