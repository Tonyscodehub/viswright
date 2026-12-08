//! Visio Open XML (VSDX/VSSX/VSTX/VSDM/VSSM) import and VSDX export, written
//! clean-room from the published [MS-VSDX] package structure.

use crate::geometry::{self, P};
use crate::model::*;
use crate::route;
use crate::stencils::{geom_of, make_connector, make_shape, UserMaster, UserStencil};
use base64::Engine;
use std::collections::HashMap;
use std::io::{Cursor, Read, Write};

// ======================================================================
// Minimal XML DOM
// ======================================================================

#[derive(Debug, Clone, Default)]
pub struct El {
    pub name: String,
    pub attrs: Vec<(String, String)>,
    pub children: Vec<Node>,
}

#[derive(Debug, Clone)]
pub enum Node {
    El(El),
    Text(String),
}

impl El {
    pub fn attr(&self, k: &str) -> Option<&str> {
        self.attrs.iter().find(|(n, _)| n == k || n.rsplit(':').next() == Some(k)).map(|(_, v)| v.as_str())
    }
    pub fn els(&self) -> impl Iterator<Item = &El> {
        self.children.iter().filter_map(|c| if let Node::El(e) = c { Some(e) } else { None })
    }
    pub fn child(&self, name: &str) -> Option<&El> {
        self.els().find(|e| e.name == name)
    }
    pub fn all(&self, name: &'static str) -> impl Iterator<Item = &El> + '_ {
        self.els().filter(move |e| e.name == name)
    }
    pub fn text(&self) -> String {
        let mut s = String::new();
        for c in &self.children {
            match c {
                Node::Text(t) => s.push_str(t),
                Node::El(e) => s.push_str(&e.text()),
            }
        }
        s
    }
}

fn local(n: &str) -> String {
    let s = n.to_string();
    match s.rsplit_once(':') {
        Some((_, l)) => l.to_string(),
        None => s,
    }
}

pub fn parse_xml(src: &str) -> Result<El, String> {
    use quick_xml::events::Event;
    let mut r = quick_xml::Reader::from_str(src);
    r.config_mut().trim_text(false);
    let mut stack: Vec<El> = vec![El { name: "#root".into(), ..Default::default() }];
    const MAX_DEPTH: usize = 256;
    let mk = |e: &quick_xml::events::BytesStart| -> El {
        let mut el = El { name: local(e.name().as_ref()), ..Default::default() };
        for a in e.attributes().flatten() {
            let v = a.normalized_value(quick_xml::XmlVersion::Implicit1_0).map(|c| c.to_string()).unwrap_or_default();
            el.attrs.push((a.key.as_ref().to_string(), v));
        }
        el
    };
    let push_text = |stack: &mut Vec<El>, t: String| {
        if let Some(top) = stack.last_mut() {
            if let Some(Node::Text(prev)) = top.children.last_mut() {
                prev.push_str(&t);
            } else {
                top.children.push(Node::Text(t));
            }
        }
    };
    loop {
        match r.read_event().map_err(|e| format!("XML error: {e}"))? {
            Event::Start(e) => {
                if stack.len() > MAX_DEPTH {
                    // Unwind iteratively so dropping the partial tree cannot overflow either.
                    drop_iteratively(stack);
                    return Err("The file is too deeply nested to be a valid drawing.".into());
                }
                stack.push(mk(&e))
            }
            Event::Empty(e) => {
                let el = mk(&e);
                stack.last_mut().unwrap().children.push(Node::El(el));
            }
            Event::End(_) => {
                if stack.len() > 1 {
                    let el = stack.pop().unwrap();
                    stack.last_mut().unwrap().children.push(Node::El(el));
                }
            }
            Event::Text(t) => push_text(&mut stack, t.xml10_content().to_string()),
            Event::CData(t) => push_text(&mut stack, t.into_inner().to_string()),
            Event::GeneralRef(rf) => {
                let s = if let Ok(Some(c)) = rf.resolve_char_ref() {
                    c.to_string()
                } else {
                    let nm: &str = &rf;
                    match nm {
                        "amp" => "&".into(),
                        "lt" => "<".into(),
                        "gt" => ">".into(),
                        "quot" => "\"".into(),
                        "apos" => "'".into(),
                        other => format!("&{other};"),
                    }
                };
                push_text(&mut stack, s);
            }
            Event::Eof => break,
            _ => {}
        }
    }
    let root = stack.swap_remove(0);
    let first = root.els().next().cloned();
    first.ok_or_else(|| "Empty XML".to_string())
}

fn drop_iteratively(stack: Vec<El>) {
    let mut work: Vec<El> = stack;
    while let Some(mut e) = work.pop() {
        for c in e.children.drain(..) {
            if let Node::El(child) = c {
                work.push(child);
            }
        }
    }
}

// ======================================================================
// Package access
// ======================================================================

struct Pkg {
    zip: zip::ZipArchive<Cursor<Vec<u8>>>,
    /// Total bytes decompressed so far, to stop zip bombs.
    used: u64,
}

/// Largest file we will open, largest single part, and total decompressed budget.
pub const MAX_FILE: usize = 256 << 20;
const MAX_PART: u64 = 64 << 20;
const MAX_TOTAL: u64 = 512 << 20;
const MAX_ENTRIES: usize = 20_000;

impl Pkg {
    fn open(bytes: Vec<u8>) -> Result<Pkg, String> {
        if bytes.len() > MAX_FILE {
            return Err("This file is too large to open (over 256 MB).".into());
        }
        let zip = zip::ZipArchive::new(Cursor::new(bytes)).map_err(|_| "This is not a Visio Open XML file (VSDX/VSSX). Older binary .vsd/.vss files must be re-saved as .vsdx/.vssx in Visio first.".to_string())?;
        if zip.len() > MAX_ENTRIES {
            return Err("This file contains too many parts to be a valid drawing.".into());
        }
        Ok(Pkg { zip, used: 0 })
    }
    fn bytes(&mut self, path: &str) -> Option<Vec<u8>> {
        let path = path.trim_start_matches('/');
        let f = self.zip.by_name(path).ok()?;
        let budget = MAX_PART.min(MAX_TOTAL.saturating_sub(self.used));
        // Read at most budget+1 bytes; anything larger is refused rather than inflated.
        let mut v = Vec::new();
        f.take(budget + 1).read_to_end(&mut v).ok()?;
        if v.len() as u64 > budget {
            self.used = MAX_TOTAL;
            return None;
        }
        self.used += v.len() as u64;
        Some(v)
    }
    fn xml(&mut self, path: &str) -> Option<El> {
        let b = self.bytes(path)?;
        parse_xml(&String::from_utf8_lossy(&b)).ok()
    }
    /// Relationships of a part: id -> (type, absolute target).
    fn rels(&mut self, part: &str) -> HashMap<String, (String, String)> {
        let part = part.trim_start_matches('/');
        let (dir, file) = match part.rsplit_once('/') {
            Some((d, f)) => (d.to_string(), f.to_string()),
            None => (String::new(), part.to_string()),
        };
        let rel_path = if dir.is_empty() { format!("_rels/{file}.rels") } else { format!("{dir}/_rels/{file}.rels") };
        let mut out = HashMap::new();
        if let Some(x) = self.xml(&rel_path) {
            for r in x.all("Relationship") {
                let id = r.attr("Id").unwrap_or("").to_string();
                let ty = r.attr("Type").unwrap_or("").to_string();
                let target = r.attr("Target").unwrap_or("");
                out.insert(id, (ty, resolve_path(&dir, target)));
            }
        }
        out
    }
}

fn resolve_path(dir: &str, target: &str) -> String {
    if let Some(t) = target.strip_prefix('/') {
        return t.to_string();
    }
    let mut parts: Vec<&str> = if dir.is_empty() { vec![] } else { dir.split('/').collect() };
    for seg in target.split('/') {
        match seg {
            ".." => {
                parts.pop();
            }
            "." | "" => {}
            s => parts.push(s),
        }
    }
    parts.join("/")
}

// ======================================================================
// Visio ShapeSheet model (as read)
// ======================================================================

#[derive(Debug, Clone, Default)]
struct VRow {
    t: String,
    ix: String,
    del: bool,
    cells: HashMap<String, String>,
    formulas: HashMap<String, String>,
}

#[derive(Debug, Clone, Default)]
struct VSection {
    n: String,
    ix: String,
    del: bool,
    cells: HashMap<String, String>,
    rows: Vec<VRow>,
}

#[derive(Debug, Clone, Default)]
struct VShape {
    id: String,
    typ: String,
    name: String,
    master: Option<String>,
    master_shape: Option<String>,
    styles: [Option<String>; 3], // line, fill, text
    cells: HashMap<String, String>,
    sections: Vec<VSection>,
    text: Option<String>,
    children: Vec<VShape>,
    foreign_rel: Option<String>,
}

fn read_cells(e: &El) -> (HashMap<String, String>, HashMap<String, String>) {
    let mut v = HashMap::new();
    let mut f = HashMap::new();
    for c in e.all("Cell") {
        let n = c.attr("N").unwrap_or("").to_string();
        if let Some(val) = c.attr("V") {
            v.insert(n.clone(), val.to_string());
        }
        if let Some(fm) = c.attr("F") {
            f.insert(n, fm.to_string());
        }
    }
    (v, f)
}

fn read_shape(e: &El) -> VShape {
    let (cells, _) = read_cells(e);
    let mut s = VShape {
        id: e.attr("ID").unwrap_or("").to_string(),
        typ: e.attr("Type").unwrap_or("Shape").to_string(),
        name: e.attr("NameU").or(e.attr("Name")).unwrap_or("").to_string(),
        master: e.attr("Master").map(String::from),
        master_shape: e.attr("MasterShape").map(String::from),
        styles: [e.attr("LineStyle").map(String::from), e.attr("FillStyle").map(String::from), e.attr("TextStyle").map(String::from)],
        cells,
        ..Default::default()
    };
    for sec in e.all("Section") {
        let (cells, _) = read_cells(sec);
        let mut vs = VSection {
            n: sec.attr("N").unwrap_or("").to_string(),
            ix: sec.attr("IX").unwrap_or("0").to_string(),
            del: sec.attr("Del") == Some("1"),
            cells,
            rows: Vec::new(),
        };
        for (i, row) in sec.all("Row").enumerate() {
            let (cells, formulas) = read_cells(row);
            vs.rows.push(VRow {
                t: row.attr("T").unwrap_or("").to_string(),
                ix: row.attr("IX").or(row.attr("N")).map(String::from).unwrap_or_else(|| i.to_string()),
                del: row.attr("Del") == Some("1"),
                cells,
                formulas,
            });
        }
        s.sections.push(vs);
    }
    if let Some(t) = e.child("Text") {
        s.text = Some(t.text().replace("\r\n", "\n").replace('\u{2028}', "\n").replace('\u{2029}', "\n"));
    }
    if let Some(fd) = e.child("ForeignData") {
        if let Some(rel) = fd.child("Rel") {
            s.foreign_rel = rel.attr("id").map(String::from);
        }
    }
    if let Some(shapes) = e.child("Shapes") {
        s.children = shapes.all("Shape").map(read_shape).collect();
    }
    s
}

fn find_shape<'a>(list: &'a [VShape], id: &str) -> Option<&'a VShape> {
    let mut work: Vec<&VShape> = list.iter().collect();
    while let Some(s) = work.pop() {
        if s.id == id {
            return Some(s);
        }
        work.extend(s.children.iter());
    }
    None
}

#[derive(Default)]
struct Ctx {
    styles: HashMap<String, VShape>,
    masters: HashMap<String, (String, Vec<VShape>, HashMap<String, (String, String)>, String)>, // id -> (name, shapes, rels, part dir)
    media: HashMap<String, Vec<u8>>,                                                            // absolute part path -> bytes
}

/// A shape together with the master shape it inherits from.
#[derive(Clone, Copy)]
struct Eff<'a> {
    s: &'a VShape,
    m: Option<&'a VShape>,
}

impl<'a> Eff<'a> {
    fn style_kind(name: &str) -> usize {
        if name.starts_with("Line") || name.contains("Arrow") || name == "Rounding" {
            0
        } else if name.starts_with("Fill") || name.starts_with("Shdw") {
            1
        } else {
            2
        }
    }
    fn style_chain(&self, ctx: &'a Ctx, kind: usize) -> Vec<&'a VShape> {
        let mut out = Vec::new();
        let mut cur = self.s.styles[kind].clone().or_else(|| self.m.and_then(|m| m.styles[kind].clone()));
        let mut guard = 0;
        while let Some(id) = cur {
            guard += 1;
            if guard > 12 {
                break;
            }
            match ctx.styles.get(&id) {
                Some(st) => {
                    out.push(st);
                    cur = st.styles[kind].clone().filter(|p| *p != id);
                }
                None => break,
            }
        }
        out
    }
    fn cell(&self, ctx: &Ctx, name: &str) -> Option<String> {
        if let Some(v) = self.s.cells.get(name) {
            return Some(v.clone());
        }
        if let Some(m) = self.m {
            if let Some(v) = m.cells.get(name) {
                return Some(v.clone());
            }
        }
        for st in self.style_chain(ctx, Self::style_kind(name)) {
            if let Some(v) = st.cells.get(name) {
                return Some(v.clone());
            }
        }
        None
    }
    fn num(&self, ctx: &Ctx, name: &str) -> Option<f32> {
        self.cell(ctx, name).and_then(|v| v.trim().parse::<f32>().ok()).filter(|v| v.is_finite()).map(|v| v.clamp(-1.0e4, 1.0e4))
    }
    /// First row of a single-row section (Character, Paragraph), with inheritance.
    fn row_cell(&self, ctx: &Ctx, section: &str, name: &str) -> Option<String> {
        let find = |s: &VShape| s.sections.iter().find(|x| x.n == section).and_then(|x| x.rows.first()).and_then(|r| r.cells.get(name).cloned());
        if let Some(v) = find(self.s) {
            return Some(v);
        }
        if let Some(m) = self.m {
            if let Some(v) = find(m) {
                return Some(v);
            }
        }
        for st in self.style_chain(ctx, 2) {
            if let Some(v) = find(st) {
                return Some(v);
            }
        }
        None
    }
    fn text(&self) -> String {
        self.s.text.clone().or_else(|| self.m.and_then(|m| m.text.clone())).unwrap_or_default().trim_end_matches('\n').to_string()
    }
    /// Geometry sections, merged: master rows overridden by local rows with the same IX.
    fn geometry(&self) -> Vec<VSection> {
        let mut out: Vec<VSection> = Vec::new();
        if let Some(m) = self.m {
            out.extend(m.sections.iter().filter(|x| x.n == "Geometry").cloned());
        }
        for local in self.s.sections.iter().filter(|x| x.n == "Geometry") {
            match out.iter_mut().find(|x| x.ix == local.ix) {
                Some(base) => {
                    if local.del {
                        base.del = true;
                        continue;
                    }
                    for (k, v) in &local.cells {
                        base.cells.insert(k.clone(), v.clone());
                    }
                    for r in &local.rows {
                        match base.rows.iter_mut().find(|b| b.ix == r.ix) {
                            Some(br) => {
                                if r.del {
                                    br.del = true;
                                } else {
                                    if !r.t.is_empty() {
                                        br.t = r.t.clone();
                                    }
                                    for (k, v) in &r.cells {
                                        br.cells.insert(k.clone(), v.clone());
                                    }
                                    for (k, v) in &r.formulas {
                                        br.formulas.insert(k.clone(), v.clone());
                                    }
                                }
                            }
                            None => base.rows.push(r.clone()),
                        }
                    }
                }
                None => out.push(local.clone()),
            }
        }
        out.retain(|s| !s.del);
        for s in &mut out {
            s.rows.retain(|r| !r.del);
            s.rows.sort_by_key(|r| r.ix.parse::<i64>().unwrap_or(0));
        }
        out
    }
    fn props(&self) -> Vec<DataField> {
        let mut out: Vec<(String, DataField)> = Vec::new();
        let mut add = |s: &VShape| {
            for sec in s.sections.iter().filter(|x| x.n == "Property") {
                for r in &sec.rows {
                    let label = r.cells.get("Label").cloned().unwrap_or_else(|| r.ix.trim_start_matches("Prop.").to_string());
                    let value = r.cells.get("Value").cloned().unwrap_or_default();
                    match out.iter_mut().find(|(k, _)| *k == r.ix) {
                        Some((_, f)) => {
                            if r.cells.contains_key("Label") {
                                f.label = label;
                            }
                            if r.cells.contains_key("Value") {
                                f.value = value;
                            }
                        }
                        None => out.push((r.ix.clone(), DataField { label, value })),
                    }
                }
            }
        };
        if let Some(m) = self.m {
            add(m);
        }
        add(self.s);
        out.into_iter().map(|(_, f)| f).filter(|f| !f.label.is_empty()).collect()
    }
}

const PALETTE: [&str; 24] = [
    "#000000", "#FFFFFF", "#FF0000", "#00FF00", "#0000FF", "#FFFF00", "#FF00FF", "#00FFFF", "#800000", "#008000", "#000080", "#808000",
    "#800080", "#008080", "#C0C0C0", "#E6E6E6", "#CDCDCD", "#B3B3B3", "#9A9A9A", "#808080", "#666666", "#4D4D4D", "#333333", "#1A1A1A",
];

fn parse_color(v: &str) -> Option<Rgba> {
    let v = v.trim();
    if v.starts_with('#') {
        return Rgba::from_hex(v);
    }
    if let Some(inner) = v.strip_prefix("RGB(").and_then(|x| x.strip_suffix(')')) {
        let p: Vec<u8> = inner.split(',').filter_map(|x| x.trim().parse().ok()).collect();
        if p.len() == 3 {
            return Some(Rgba::rgb(p[0], p[1], p[2]));
        }
    }
    v.parse::<usize>().ok().and_then(|i| PALETTE.get(i)).and_then(|h| Rgba::from_hex(h))
}

// ---------- affine transforms ----------

#[derive(Clone, Copy, Debug)]
struct Aff([f32; 6]); // a b c d e f : x' = a x + c y + e ; y' = b x + d y + f

impl Aff {
    fn id() -> Aff {
        Aff([1.0, 0.0, 0.0, 1.0, 0.0, 0.0])
    }
    fn tr(x: f32, y: f32) -> Aff {
        Aff([1.0, 0.0, 0.0, 1.0, x, y])
    }
    fn rot(a: f32) -> Aff {
        let (s, c) = a.sin_cos();
        Aff([c, s, -s, c, 0.0, 0.0])
    }
    fn scale(x: f32, y: f32) -> Aff {
        Aff([x, 0.0, 0.0, y, 0.0, 0.0])
    }
    /// self ∘ o  (apply o first)
    fn mul(&self, o: &Aff) -> Aff {
        let [a, b, c, d, e, f] = self.0;
        let [a2, b2, c2, d2, e2, f2] = o.0;
        Aff([a * a2 + c * b2, b * a2 + d * b2, a * c2 + c * d2, b * c2 + d * d2, a * e2 + c * f2 + e, b * e2 + d * f2 + f])
    }
    fn apply(&self, p: P) -> P {
        let [a, b, c, d, e, f] = self.0;
        [a * p[0] + c * p[1] + e, b * p[0] + d * p[1] + f]
    }
}

fn shape_xform(eff: &Eff, ctx: &Ctx) -> Aff {
    let w = eff.num(ctx, "Width").unwrap_or(0.0);
    let h = eff.num(ctx, "Height").unwrap_or(0.0);
    let px = eff.num(ctx, "PinX").unwrap_or(0.0);
    let py = eff.num(ctx, "PinY").unwrap_or(0.0);
    let lx = eff.num(ctx, "LocPinX").unwrap_or(w / 2.0);
    let ly = eff.num(ctx, "LocPinY").unwrap_or(h / 2.0);
    let ang = eff.num(ctx, "Angle").unwrap_or(0.0);
    let fx = if eff.num(ctx, "FlipX").unwrap_or(0.0) != 0.0 { -1.0 } else { 1.0 };
    let fy = if eff.num(ctx, "FlipY").unwrap_or(0.0) != 0.0 { -1.0 } else { 1.0 };
    Aff::tr(px, py).mul(&Aff::rot(ang)).mul(&Aff::scale(fx, fy)).mul(&Aff::tr(-lx, -ly))
}

// ---------- geometry rows -> polylines ----------

fn circle_through(p0: P, p1: P, p2: P) -> Option<(P, f32)> {
    let d = 2.0 * (p0[0] * (p1[1] - p2[1]) + p1[0] * (p2[1] - p0[1]) + p2[0] * (p0[1] - p1[1]));
    if d.abs() < 1e-9 {
        return None;
    }
    let s0 = p0[0] * p0[0] + p0[1] * p0[1];
    let s1 = p1[0] * p1[0] + p1[1] * p1[1];
    let s2 = p2[0] * p2[0] + p2[1] * p2[1];
    let ux = (s0 * (p1[1] - p2[1]) + s1 * (p2[1] - p0[1]) + s2 * (p0[1] - p1[1])) / d;
    let uy = (s0 * (p2[0] - p1[0]) + s1 * (p0[0] - p2[0]) + s2 * (p1[0] - p0[0])) / d;
    Some(([ux, uy], ((p0[0] - ux).powi(2) + (p0[1] - uy).powi(2)).sqrt()))
}

/// Arc from p0 to p2 passing through p1, sampled (excluding p0).
fn arc3(p0: P, p1: P, p2: P) -> Vec<P> {
    let Some((c, r)) = circle_through(p0, p1, p2) else { return vec![p2] };
    let ang = |p: P| (p[1] - c[1]).atan2(p[0] - c[0]);
    let (a0, a1, a2) = (ang(p0), ang(p1), ang(p2));
    let tau = std::f32::consts::TAU;
    let norm = |x: f32| ((x % tau) + tau) % tau;
    // Choose direction so that the mid point lies on the sweep.
    let ccw_to2 = norm(a2 - a0);
    let ccw_to1 = norm(a1 - a0);
    let sweep = if ccw_to1 <= ccw_to2 { ccw_to2 } else { ccw_to2 - tau };
    let n = ((sweep.abs() / tau * 48.0).ceil() as usize).max(4);
    (1..=n).map(|i| {
        let a = a0 + sweep * i as f32 / n as f32;
        [c[0] + r * a.cos(), c[1] + r * a.sin()]
    }).collect()
}

fn elliptical_arc(p0: P, end: P, ctrl: P, angle: f32, ratio: f32) -> Vec<P> {
    let ratio = if ratio.abs() < 1e-6 { 1.0 } else { ratio };
    let to = |p: P| {
        let r = Aff::rot(-angle).apply(p);
        [r[0] / ratio, r[1]]
    };
    let back = |p: P| Aff::rot(angle).apply([p[0] * ratio, p[1]]);
    arc3(to(p0), to(ctrl), to(end)).into_iter().map(back).collect()
}

fn parse_fn_numbers(f: &str) -> Vec<f32> {
    let inner = f.split_once('(').map(|(_, r)| r.trim_end_matches(')')).unwrap_or("");
    inner.split(',').filter_map(|t| t.trim().parse::<f32>().ok()).filter(|v| v.is_finite()).take(100_000).collect()
}

struct RawPath {
    pts: Vec<P>,
    closed: bool,
    filled: bool,
    stroked: bool,
}

fn geometry_paths(eff: &Eff, ctx: &Ctx, w: f32, h: f32) -> Vec<RawPath> {
    let mut out = Vec::new();
    for sec in eff.geometry() {
        let flag = |n: &str| sec.cells.get(n).map(|v| v.trim() == "1" || v.trim().eq_ignore_ascii_case("true")).unwrap_or(false);
        if flag("NoShow") {
            continue;
        }
        let (no_fill, no_line) = (flag("NoFill"), flag("NoLine"));
        let mut cur: Vec<P> = Vec::new();
        let flush = |cur: &mut Vec<P>, out: &mut Vec<RawPath>| {
            if cur.len() >= 2 {
                let closed = geometry::dist(cur[0], *cur.last().unwrap()) < 1e-4;
                out.push(RawPath { pts: std::mem::take(cur), closed, filled: !no_fill && closed, stroked: !no_line });
            }
            cur.clear();
        };
        for r in &sec.rows {
            let g = |n: &str| r.cells.get(n).and_then(|v| v.parse::<f32>().ok()).filter(|v| v.is_finite()).map(|v| v.clamp(-1.0e4, 1.0e4)).unwrap_or(0.0);
            let last = cur.last().copied().unwrap_or([0.0, 0.0]);
            match r.t.as_str() {
                "MoveTo" => {
                    flush(&mut cur, &mut out);
                    cur.push([g("X"), g("Y")]);
                }
                "RelMoveTo" => {
                    flush(&mut cur, &mut out);
                    cur.push([g("X") * w, g("Y") * h]);
                }
                "LineTo" => cur.push([g("X"), g("Y")]),
                "RelLineTo" => cur.push([g("X") * w, g("Y") * h]),
                "ArcTo" => {
                    let end = [g("X"), g("Y")];
                    let bow = g("A");
                    if bow.abs() < 1e-6 {
                        cur.push(end);
                    } else {
                        let mid = [(last[0] + end[0]) / 2.0, (last[1] + end[1]) / 2.0];
                        let d = geometry::dist(last, end).max(1e-6);
                        let n = [-(end[1] - last[1]) / d, (end[0] - last[0]) / d];
                        // Positive bow bulges to the right of travel direction.
                        let ctrl = [mid[0] - n[0] * bow, mid[1] - n[1] * bow];
                        cur.extend(arc3(last, ctrl, end));
                    }
                }
                "EllipticalArcTo" => cur.extend(elliptical_arc(last, [g("X"), g("Y")], [g("A"), g("B")], g("C"), g("D"))),
                "RelEllipticalArcTo" => cur.extend(elliptical_arc(last, [g("X") * w, g("Y") * h], [g("A") * w, g("B") * h], g("C"), g("D"))),
                "RelCubBezTo" => {
                    let (e, c1, c2) = ([g("X") * w, g("Y") * h], [g("A") * w, g("B") * h], [g("C") * w, g("D") * h]);
                    for i in 1..=16 {
                        let t = i as f32 / 16.0;
                        let u = 1.0 - t;
                        let (a, b, c, d) = (u * u * u, 3.0 * u * u * t, 3.0 * u * t * t, t * t * t);
                        cur.push([a * last[0] + b * c1[0] + c * c2[0] + d * e[0], a * last[1] + b * c1[1] + c * c2[1] + d * e[1]]);
                    }
                }
                "RelQuadBezTo" => {
                    let (e, c1) = ([g("X") * w, g("Y") * h], [g("A") * w, g("B") * h]);
                    for i in 1..=12 {
                        let t = i as f32 / 12.0;
                        let u = 1.0 - t;
                        cur.push([u * u * last[0] + 2.0 * u * t * c1[0] + t * t * e[0], u * u * last[1] + 2.0 * u * t * c1[1] + t * t * e[1]]);
                    }
                }
                "Ellipse" => {
                    flush(&mut cur, &mut out);
                    let c = [g("X"), g("Y")];
                    let a = [g("A") - c[0], g("B") - c[1]];
                    let b = [g("C") - c[0], g("D") - c[1]];
                    let mut pts: Vec<P> = (0..=48).map(|i| {
                        let t = i as f32 / 48.0 * std::f32::consts::TAU;
                        [c[0] + a[0] * t.cos() + b[0] * t.sin(), c[1] + a[1] * t.cos() + b[1] * t.sin()]
                    }).collect();
                    pts.pop();
                    out.push(RawPath { pts, closed: true, filled: !no_fill, stroked: !no_line });
                }
                "PolylineTo" => {
                    let f = r.formulas.get("A").cloned().unwrap_or_default();
                    let nums = parse_fn_numbers(&f);
                    if nums.len() >= 2 {
                        let (xr, yr) = (nums[0] != 0.0, nums[1] != 0.0);
                        for pair in nums[2..].chunks(2) {
                            if pair.len() == 2 {
                                cur.push([if xr { pair[0] * w } else { pair[0] }, if yr { pair[1] * h } else { pair[1] }]);
                            }
                        }
                    }
                    cur.push([g("X"), g("Y")]);
                }
                "NURBSTo" => {
                    let f = r.formulas.get("E").cloned().unwrap_or_default();
                    let nums = parse_fn_numbers(&f);
                    if nums.len() >= 4 {
                        let (xr, yr) = (nums[2] != 0.0, nums[3] != 0.0);
                        for q in nums[4..].chunks(4) {
                            if q.len() >= 2 {
                                cur.push([if xr { q[0] * w } else { q[0] }, if yr { q[1] * h } else { q[1] }]);
                            }
                        }
                    }
                    cur.push([g("X"), g("Y")]);
                }
                "SplineStart" | "SplineKnot" => cur.push([g("X"), g("Y")]),
                _ => {}
            }
        }
        flush(&mut cur, &mut out);
    }
    let _ = ctx;
    out
}

// ---------- building model shapes ----------

struct Built {
    w: f32,
    h: f32,
    paths: Vec<CustomPath>,
    style: Style,
    text_style: TextStyle,
    text: String,
    data: Vec<DataField>,
    hyperlink: String,
    image: Option<String>,
}

fn read_style(eff: &Eff, ctx: &Ctx) -> (Style, TextStyle) {
    let mut st = Style::default();
    let fill_pat = eff.num(ctx, "FillPattern").unwrap_or(1.0);
    st.fill = if fill_pat == 0.0 { Rgba::NONE } else { eff.cell(ctx, "FillForegnd").and_then(|v| parse_color(&v)).unwrap_or(Rgba::WHITE) };
    if let Some(t) = eff.num(ctx, "FillForegndTrans") {
        if !st.fill.is_none() {
            st.fill.3 = ((1.0 - t.clamp(0.0, 1.0)) * 255.0) as u8;
        }
    }
    let line_pat = eff.num(ctx, "LinePattern").unwrap_or(1.0);
    st.line = if line_pat == 0.0 { Rgba::NONE } else { eff.cell(ctx, "LineColor").and_then(|v| parse_color(&v)).unwrap_or(Rgba::BLACK) };
    st.dash = match line_pat as i32 {
        2 | 9 | 16 => Dash::Dash,
        3 | 10 | 17 => Dash::Dot,
        4 | 5 | 11 | 12 => Dash::DashDot,
        x if x > 5 => Dash::LongDash,
        _ => Dash::Solid,
    };
    st.line_width = (eff.num(ctx, "LineWeight").unwrap_or(0.01041667) * UNITS_PER_INCH).clamp(0.25, 40.0);
    st.rounding = eff.num(ctx, "Rounding").unwrap_or(0.0) * UNITS_PER_INCH;
    st.shadow = eff.num(ctx, "ShdwPattern").unwrap_or(0.0) != 0.0;
    let mut ts = TextStyle::default();
    if let Some(sz) = eff.row_cell(ctx, "Character", "Size").and_then(|v| v.parse::<f32>().ok()) {
        ts.size = (sz * 72.0).clamp(4.0, 200.0);
    }
    if let Some(c) = eff.row_cell(ctx, "Character", "Color").and_then(|v| parse_color(&v)) {
        ts.color = c;
    }
    let style_bits = eff.row_cell(ctx, "Character", "Style").and_then(|v| v.parse::<f32>().ok()).unwrap_or(0.0) as i32;
    ts.bold = style_bits & 1 != 0;
    ts.italic = style_bits & 2 != 0;
    ts.underline = style_bits & 4 != 0;
    ts.halign = match eff.row_cell(ctx, "Paragraph", "HorzAlign").and_then(|v| v.parse::<f32>().ok()).unwrap_or(1.0) as i32 {
        0 => HAlign::Left,
        2 => HAlign::Right,
        _ => HAlign::Center,
    };
    ts.valign = match eff.num(ctx, "VerticalAlign").unwrap_or(1.0) as i32 {
        0 => VAlign::Top,
        2 => VAlign::Bottom,
        _ => VAlign::Middle,
    };
    (st, ts)
}

fn master_for<'a>(ctx: &'a Ctx, master_id: Option<&str>, s: &VShape, master_main: Option<&'a VShape>) -> Option<&'a VShape> {
    // Explicit master reference (top-level instances).
    if let Some(mid) = s.master.as_deref().or(master_id) {
        if let Some((_, shapes, _, _)) = ctx.masters.get(mid) {
            return match &s.master_shape {
                Some(ms) => find_shape(shapes, ms),
                None if s.master.is_some() => shapes.first(),
                None => None,
            };
        }
    }
    let _ = master_main;
    None
}

/// Flatten a shape (and its group children) into custom paths in the shape's own local frame.
fn build(s: &VShape, master_id: Option<&str>, ctx: &Ctx, media_rels: &HashMap<String, (String, String)>) -> Built {
    let m = master_for(ctx, master_id, s, None);
    let eff = Eff { s, m };
    let w = eff.num(ctx, "Width").unwrap_or(1.0);
    let h = eff.num(ctx, "Height").unwrap_or(1.0);
    let (style, text_style) = read_style(&eff, ctx);
    let wn = if w.abs() < 1e-6 { 1.0 } else { w };
    let hn = if h.abs() < 1e-6 { 1.0 } else { h };
    let norm = |p: P| [if w.abs() < 1e-6 { 0.5 } else { p[0] / wn }, if h.abs() < 1e-6 { 0.5 } else { 1.0 - p[1] / hn }];
    let mut paths = Vec::new();
    for rp in geometry_paths(&eff, ctx, w, h) {
        paths.push(CustomPath { points: rp.pts.into_iter().map(norm).collect(), closed: rp.closed, filled: rp.filled, stroked: rp.stroked, fill_color: None, line_color: None });
    }
    let mut text = eff.text();
    let mid = s.master.as_deref().or(master_id);
    // Children: use instance children, or the master's children if the instance has none.
    let children: Vec<VShape> = if !s.children.is_empty() {
        s.children.clone()
    } else if s.master.is_some() {
        m.map(|m| m.children.clone()).unwrap_or_default()
    } else {
        Vec::new()
    };
    let mut child_texts = Vec::new();
    for c in &children {
        flatten_child(c, mid, ctx, Aff::id(), &mut Walk::default(), &mut |pts: Vec<P>, closed, filled, stroked, fc, lc| {
            paths.push(CustomPath { points: pts.into_iter().map(norm).collect(), closed, filled, stroked, fill_color: fc, line_color: lc });
        }, &mut child_texts);
    }
    if text.trim().is_empty() && !child_texts.is_empty() {
        text = child_texts.join("\n");
    }
    let mut hyperlink = String::new();
    for src in [Some(s), m].into_iter().flatten() {
        if let Some(sec) = src.sections.iter().find(|x| x.n == "Hyperlink") {
            if let Some(addr) = sec.rows.first().and_then(|r| r.cells.get("Address")) {
                hyperlink = addr.clone();
            }
        }
    }
    let mut image = None;
    if let Some(rid) = &s.foreign_rel {
        if let Some((_, target)) = media_rels.get(rid) {
            if let Some(bytes) = ctx.media.get(target) {
                image = Some(base64::engine::general_purpose::STANDARD.encode(bytes));
            }
        }
    }
    Built { w: w.abs() * UNITS_PER_INCH, h: h.abs() * UNITS_PER_INCH, paths, style, text_style, text, data: eff.props(), hyperlink, image }
}

type Sink<'a> = dyn FnMut(Vec<P>, bool, bool, bool, Option<Rgba>, Option<Rgba>) + 'a;

/// Group nesting deeper than this is ignored (also breaks self-referencing master loops).
const MAX_GROUP_DEPTH: usize = 16;

/// Guards for walking group children: depth, a node budget, and the chain of
/// master shapes already being expanded (so self-referencing masters stop).
#[derive(Default)]
struct Walk {
    depth: usize,
    visited: usize,
    chain: Vec<*const VShape>,
}

const MAX_SHAPES_PER_GROUP: usize = 20_000;

fn flatten_child(c: &VShape, master_id: Option<&str>, ctx: &Ctx, parent: Aff, walk: &mut Walk, sink: &mut Sink, texts: &mut Vec<String>) {
    walk.visited += 1;
    if walk.depth > MAX_GROUP_DEPTH || walk.visited > MAX_SHAPES_PER_GROUP {
        return;
    }
    let m = master_for(ctx, master_id, c, None);
    if let Some(mp) = m {
        if walk.chain.contains(&(mp as *const VShape)) {
            return;
        }
    }
    let eff = Eff { s: c, m };
    let xf = parent.mul(&shape_xform(&eff, ctx));
    let w = eff.num(ctx, "Width").unwrap_or(0.0);
    let h = eff.num(ctx, "Height").unwrap_or(0.0);
    let (st, _) = read_style(&eff, ctx);
    for rp in geometry_paths(&eff, ctx, w, h) {
        let pts = rp.pts.iter().map(|p| xf.apply(*p)).collect();
        sink(pts, rp.closed, rp.filled && !st.fill.is_none(), rp.stroked && !st.line.is_none(), Some(st.fill), Some(st.line));
    }
    let t = eff.text();
    if !t.trim().is_empty() {
        texts.push(t);
    }
    let kids: Vec<VShape> = if !c.children.is_empty() { c.children.clone() } else { m.map(|m| m.children.clone()).unwrap_or_default() };
    if let Some(mp) = m {
        walk.chain.push(mp as *const VShape);
    }
    walk.depth += 1;
    for k in &kids {
        flatten_child(k, master_id, ctx, xf, walk, sink, texts);
    }
    walk.depth -= 1;
    if m.is_some() {
        walk.chain.pop();
    }
}

fn is_one_d(eff: &Eff, ctx: &Ctx) -> bool {
    eff.cell(ctx, "BeginX").is_some() && eff.cell(ctx, "EndX").is_some() && eff.num(ctx, "ObjType").map(|v| v as i32 != 1).unwrap_or(true)
}

fn map_arrow(v: f32) -> Arrow {
    match v as i32 {
        0 => Arrow::None,
        1 | 6 | 7 => Arrow::Open,
        2 | 9 | 10 | 11 | 12 => Arrow::Hollow,
        20 | 21 | 41 => Arrow::Circle,
        22 => Arrow::DiamondHollow,
        23 | 24 => Arrow::DiamondFilled,
        25..=28 => Arrow::Bar,
        29..=40 => Arrow::CrowsFoot,
        _ => Arrow::Filled,
    }
}

fn arrow_code(a: Arrow) -> i32 {
    match a {
        Arrow::None => 0,
        Arrow::Open => 1,
        Arrow::Filled => 13,
        Arrow::Hollow => 9,
        Arrow::Circle => 20,
        Arrow::DiamondHollow => 22,
        Arrow::DiamondFilled => 23,
        Arrow::Bar => 25,
        Arrow::CrowsFoot => 29,
    }
}

fn load_ctx(pkg: &mut Pkg, doc_part: &str) -> Ctx {
    let mut ctx = Ctx::default();
    if let Some(doc) = pkg.xml(doc_part) {
        if let Some(sheets) = doc.child("StyleSheets") {
            for ss in sheets.all("StyleSheet") {
                let vs = read_shape(ss);
                ctx.styles.insert(vs.id.clone(), vs);
            }
        }
    }
    let doc_rels = pkg.rels(doc_part);
    if let Some((_, masters_part)) = doc_rels.values().find(|(t, _)| t.ends_with("/masters")) {
        let masters_part = masters_part.clone();
        let mrels = pkg.rels(&masters_part);
        if let Some(mx) = pkg.xml(&masters_part) {
            for me in mx.all("Master") {
                let id = me.attr("ID").unwrap_or("").to_string();
                let name = me.attr("NameU").or(me.attr("Name")).unwrap_or("Master").to_string();
                let hidden = me.attr("Hidden") == Some("1");
                let Some(rid) = me.child("Rel").and_then(|r| r.attr("id")) else { continue };
                let Some((_, part)) = mrels.get(rid).cloned() else { continue };
                let rels = pkg.rels(&part);
                load_media(pkg, &rels, &mut ctx);
                if let Some(content) = pkg.xml(&part) {
                    let shapes: Vec<VShape> = content.child("Shapes").map(|s| s.all("Shape").map(read_shape).collect()).unwrap_or_default();
                    let dir = part.rsplit_once('/').map(|(d, _)| d.to_string()).unwrap_or_default();
                    let name = if hidden { format!("{name} (hidden)") } else { name };
                    ctx.masters.insert(id, (name, shapes, rels, dir));
                }
            }
        }
    }
    ctx
}

fn load_media(pkg: &mut Pkg, rels: &HashMap<String, (String, String)>, ctx: &mut Ctx) {
    for (ty, target) in rels.values() {
        if ty.ends_with("/image") && !ctx.media.contains_key(target) {
            if let Some(b) = pkg.bytes(target) {
                if b.len() <= 32 << 20 {
                    ctx.media.insert(target.clone(), b);
                }
            }
        }
    }
}

fn find_document_part(pkg: &mut Pkg) -> Result<String, String> {
    let rels = pkg.rels("");
    rels.values().find(|(t, _)| t.ends_with("/document")).map(|(_, p)| p.clone()).ok_or_else(|| "No Visio document part found in package".to_string())
}

// ======================================================================
// Public: import drawings
// ======================================================================

pub fn import_vsdx(bytes: Vec<u8>) -> Result<Document, String> {
    let mut pkg = Pkg::open(bytes)?;
    let doc_part = find_document_part(&mut pkg)?;
    let ctx_master = load_ctx(&mut pkg, &doc_part);
    let doc_rels = pkg.rels(&doc_part);
    let pages_part = doc_rels.values().find(|(t, _)| t.ends_with("/pages")).map(|(_, p)| p.clone()).ok_or("No pages in this file (stencil files are imported with File > Import Visio stencil)")?;
    let pages_xml = pkg.xml(&pages_part).ok_or("Unreadable pages part")?;
    let prels = pkg.rels(&pages_part);
    let mut doc = Document { pages: Vec::new(), ..Default::default() };
    let mut ctx = ctx_master;
    for pe in pages_xml.all("Page") {
        if pe.attr("Background") == Some("1") {
            continue;
        }
        let name = pe.attr("NameU").or(pe.attr("Name")).unwrap_or("Page").to_string();
        let (ps, _) = pe.child("PageSheet").map(read_cells).unwrap_or_default();
        let pw = ps.get("PageWidth").and_then(|v| v.parse::<f32>().ok()).unwrap_or(11.0);
        let ph = ps.get("PageHeight").and_then(|v| v.parse::<f32>().ok()).unwrap_or(8.5);
        let mut page = Page::new(&name);
        page.width = pw * UNITS_PER_INCH;
        page.height = ph * UNITS_PER_INCH;
        let Some(rid) = pe.child("Rel").and_then(|r| r.attr("id")) else { continue };
        let Some((_, part)) = prels.get(rid).cloned() else { continue };
        let page_rels = pkg.rels(&part);
        load_media(&mut pkg, &page_rels, &mut ctx);
        let Some(content) = pkg.xml(&part) else { continue };
        let vshapes: Vec<VShape> = content.child("Shapes").map(|s| s.all("Shape").map(read_shape).collect()).unwrap_or_default();
        let to_page = Aff::scale(UNITS_PER_INCH, -UNITS_PER_INCH).mul(&Aff::tr(0.0, -ph));
        let mut idmap: HashMap<String, u64> = HashMap::new();
        for vs in &vshapes {
            add_page_shape(&mut doc, &mut page, vs, &ctx, &to_page, &page_rels, &mut idmap);
        }
        if let Some(connects) = content.child("Connects") {
            for c in connects.all("Connect") {
                let (Some(from), Some(to)) = (c.attr("FromSheet"), c.attr("ToSheet")) else { continue };
                let (Some(&cid), Some(&sid)) = (idmap.get(from), idmap.get(to)) else { continue };
                let cell = c.attr("FromCell").unwrap_or("");
                if let Some(conn) = page.shape_mut(cid).and_then(|s| s.connector.as_mut()) {
                    let g = Some(Glue { shape: sid, point: None });
                    if cell.starts_with("Begin") {
                        conn.start.glue = g;
                    } else if cell.starts_with("End") {
                        conn.end.glue = g;
                    }
                }
            }
        }
        route::refresh(&mut page);
        doc.pages.push(page);
    }
    if doc.pages.is_empty() {
        doc.pages.push(Page::new("Page-1"));
    }
    if let Some(core) = pkg.xml("docProps/core.xml") {
        doc.props.title = core.child("title").map(|e| e.text()).unwrap_or_default();
        doc.props.author = core.child("creator").map(|e| e.text()).unwrap_or_default();
        doc.props.subject = core.child("subject").map(|e| e.text()).unwrap_or_default();
        doc.props.keywords = core.child("keywords").map(|e| e.text()).unwrap_or_default();
    }
    doc.sanitize();
    doc.fix_ids();
    Ok(doc)
}

fn add_page_shape(doc: &mut Document, page: &mut Page, vs: &VShape, ctx: &Ctx, parent: &Aff, rels: &HashMap<String, (String, String)>, idmap: &mut HashMap<String, u64>) {
    let m = master_for(ctx, None, vs, None);
    let eff = Eff { s: vs, m };
    let id = doc.alloc_id();
    idmap.insert(vs.id.clone(), id);
    if is_one_d(&eff, ctx) {
        let b = parent.apply([eff.num(ctx, "BeginX").unwrap_or(0.0), eff.num(ctx, "BeginY").unwrap_or(0.0)]);
        let e = parent.apply([eff.num(ctx, "EndX").unwrap_or(0.0), eff.num(ctx, "EndY").unwrap_or(0.0)]);
        let built = build(vs, None, ctx, rels);
        // Right-angle if the drawn path has more than two orthogonal segments.
        let xf = parent.mul(&shape_xform(&eff, ctx));
        let w = eff.num(ctx, "Width").unwrap_or(0.0);
        let h = eff.num(ctx, "Height").unwrap_or(0.0);
        let raw = geometry_paths(&eff, ctx, w, h);
        let pts: Vec<P> = raw.first().map(|r| r.pts.iter().map(|p| xf.apply(*p)).collect()).unwrap_or_default();
        let orth = pts.len() > 2 && pts.windows(2).all(|q| (q[0][0] - q[1][0]).abs() < 0.5 || (q[0][1] - q[1][1]).abs() < 0.5);
        let routing = if orth { Routing::RightAngle } else { Routing::Straight };
        let mut c = make_connector(id, End::free(b[0], b[1]), End::free(e[0], e[1]), routing);
        if let Some(cd) = &mut c.connector {
            cd.arrow_start = map_arrow(eff.num(ctx, "BeginArrow").unwrap_or(0.0));
            cd.arrow_end = map_arrow(eff.num(ctx, "EndArrow").unwrap_or(0.0));
        }
        c.style = built.style;
        c.style.fill = Rgba::NONE;
        if c.style.line.is_none() {
            c.style.line = Rgba::BLACK;
        }
        c.text = built.text;
        c.text_style = built.text_style;
        c.data = built.data;
        page.shapes.push(c);
        return;
    }
    let built = build(vs, None, ctx, rels);
    let xf = parent.mul(&shape_xform(&eff, ctx));
    let _w_in = eff.num(ctx, "Width").unwrap_or(1.0);
    let h_in = eff.num(ctx, "Height").unwrap_or(1.0);
    // Our local (px, y down) -> Visio local (inches, y up) -> page.
    let ours_to_visio = Aff::tr(0.0, h_in).mul(&Aff::scale(1.0 / UNITS_PER_INCH, -1.0 / UNITS_PER_INCH));
    let full = xf.mul(&ours_to_visio);
    let (w, h) = (built.w.max(1.0), built.h.max(1.0));
    let c = full.apply([w / 2.0, h / 2.0]);
    let o = full.apply([0.0, 0.0]);
    let ux = full.apply([1.0, 0.0]);
    let angle = (ux[1] - o[1]).atan2(ux[0] - o[0]).to_degrees();
    let [a, b, cc, d, _, _] = full.0;
    let det = a * d - b * cc;
    let mut s = make_shape("internal.custom", id, c[0], c[1]);
    s.w = w;
    s.h = h;
    s.x = c[0] - w / 2.0;
    s.y = c[1] - h / 2.0;
    s.angle = if angle.abs() < 0.01 { 0.0 } else { angle };
    s.flip_y = det < 0.0;
    s.text = built.text;
    s.style = built.style;
    s.text_style = built.text_style;
    s.data = built.data;
    s.hyperlink = built.hyperlink;
    if built.image.is_some() {
        s.kind = "internal.image".into();
        s.image = built.image;
        s.style.fill = Rgba::NONE;
        s.style.line = Rgba::NONE;
    } else if built.paths.is_empty() {
        // Text-only shapes.
        s.kind = "basic.text".into();
        s.style.fill = Rgba::NONE;
        s.style.line = Rgba::NONE;
    } else {
        s.paths = Some(built.paths);
    }
    page.shapes.push(s);
}

// ======================================================================
// Public: import stencils (Visio shapes)
// ======================================================================

/// Import the masters of a Visio stencil (.vssx/.vssm), template (.vstx) or
/// drawing (.vsdx) as a user stencil.
pub fn import_stencil(bytes: Vec<u8>, name: &str) -> Result<UserStencil, String> {
    let mut pkg = Pkg::open(bytes)?;
    let doc_part = find_document_part(&mut pkg)?;
    let ctx = load_ctx(&mut pkg, &doc_part);
    let mut ids: Vec<&String> = ctx.masters.keys().collect();
    ids.sort_by_key(|k| k.parse::<i64>().unwrap_or(0));
    let mut masters = Vec::new();
    for id in ids {
        let (mname, shapes, rels, _) = &ctx.masters[id];
        if mname.ends_with("(hidden)") {
            continue;
        }
        let Some(main) = shapes.first() else { continue };
        let built = build(main, Some(id.as_str()), &ctx, rels);
        let eff = Eff { s: main, m: None };
        let one_d = is_one_d(&eff, &ctx);
        if built.paths.is_empty() && built.text.is_empty() && built.image.is_none() {
            continue;
        }
        let mut style = built.style;
        if one_d {
            style.fill = Rgba::NONE;
        }
        masters.push(UserMaster {
            name: mname.clone(),
            w: built.w.max(8.0),
            h: built.h.max(8.0),
            text: built.text,
            style,
            text_style: built.text_style,
            paths: if built.paths.is_empty() {
                vec![CustomPath { points: vec![[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]], closed: true, filled: false, stroked: false, fill_color: None, line_color: None }]
            } else {
                built.paths
            },
            data: built.data,
        });
    }
    if masters.is_empty() {
        return Err("No usable shapes (masters) were found in this file.".into());
    }
    Ok(UserStencil { name: name.to_string(), masters })
}

// ======================================================================
// Export
// ======================================================================

fn x(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}

fn cell(o: &mut String, n: &str, v: impl std::fmt::Display) {
    o.push_str(&format!("<Cell N=\"{n}\" V=\"{v}\"/>"));
}

fn inch(v: f32) -> String {
    format!("{:.6}", v / UNITS_PER_INCH)
}

const NS: &str = "xmlns=\"http://schemas.microsoft.com/office/visio/2012/main\" xmlns:r=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships\"";

fn style_cells(o: &mut String, st: &Style) {
    cell(o, "LineWeight", inch(st.line_width));
    cell(o, "LineColor", if st.line.is_none() { "#000000".into() } else { st.line.hex() });
    let pat = if st.line.is_none() {
        0
    } else {
        match st.dash {
            Dash::Solid => 1,
            Dash::Dash => 2,
            Dash::Dot => 3,
            Dash::DashDot => 4,
            Dash::LongDash => 9,
        }
    };
    cell(o, "LinePattern", pat);
    cell(o, "FillForegnd", if st.fill.is_none() { "#FFFFFF".into() } else { st.fill.hex() });
    cell(o, "FillPattern", if st.fill.is_none() { 0 } else { 1 });
    if !st.fill.is_none() && st.fill.3 < 255 {
        cell(o, "FillForegndTrans", format!("{:.3}", 1.0 - st.fill.alpha_f()));
    }
    if st.rounding > 0.0 {
        cell(o, "Rounding", inch(st.rounding));
    }
    if st.shadow {
        cell(o, "ShdwPattern", 1);
    }
}

fn text_sections(o: &mut String, ts: &TextStyle) {
    let bits = (ts.bold as i32) | ((ts.italic as i32) << 1) | ((ts.underline as i32) << 2);
    o.push_str("<Section N=\"Character\"><Row IX=\"0\">");
    cell(o, "Color", ts.color.hex());
    cell(o, "Size", format!("{:.6}", ts.size / 72.0));
    cell(o, "Style", bits);
    o.push_str("</Row></Section><Section N=\"Paragraph\"><Row IX=\"0\">");
    cell(o, "HorzAlign", match ts.halign { HAlign::Left => 0, HAlign::Center => 1, HAlign::Right => 2 });
    o.push_str("</Row></Section>");
}

fn data_sections(o: &mut String, s: &Shape) {
    if !s.data.is_empty() {
        o.push_str("<Section N=\"Property\">");
        for (i, d) in s.data.iter().enumerate() {
            o.push_str(&format!("<Row N=\"Prop{}\"><Cell N=\"Label\" V=\"{}\" U=\"STR\"/><Cell N=\"Value\" V=\"{}\" U=\"STR\"/></Row>", i + 1, x(&d.label), x(&d.value)));
        }
        o.push_str("</Section>");
    }
    if !s.hyperlink.is_empty() {
        o.push_str(&format!("<Section N=\"Hyperlink\"><Row N=\"Row_1\"><Cell N=\"Address\" V=\"{}\" U=\"STR\"/></Row></Section>", x(&s.hyperlink)));
    }
}

fn geometry_sections(o: &mut String, subs: &[geometry::SubPath], h: f32) {
    for (i, sp) in subs.iter().enumerate() {
        if sp.pts.len() < 2 {
            continue;
        }
        o.push_str(&format!("<Section N=\"Geometry\" IX=\"{i}\">"));
        cell(o, "NoFill", if sp.fill && sp.closed { 0 } else { 1 });
        cell(o, "NoLine", if sp.stroke { 0 } else { 1 });
        cell(o, "NoShow", 0);
        cell(o, "NoSnap", 0);
        let mut pts = sp.pts.clone();
        if sp.closed {
            pts.push(pts[0]);
        }
        for (j, p) in pts.iter().enumerate() {
            o.push_str(&format!("<Row T=\"{}\" IX=\"{}\">", if j == 0 { "MoveTo" } else { "LineTo" }, j + 1));
            cell(o, "X", inch(p[0]));
            cell(o, "Y", inch(h - p[1]));
            o.push_str("</Row>");
        }
        o.push_str("</Section>");
    }
}

pub fn export_vsdx(doc: &Document) -> Result<Vec<u8>, String> {
    use zip::write::SimpleFileOptions;
    let mut zw = zip::ZipWriter::new(Cursor::new(Vec::new()));
    let opts = SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);
    let mut files: Vec<(String, Vec<u8>)> = Vec::new();
    let mut overrides = String::new();
    let mut pages_xml = format!("<?xml version=\"1.0\" encoding=\"utf-8\" standalone=\"yes\"?><Pages {NS} xml:space=\"preserve\">");
    let mut pages_rels = String::from("<?xml version=\"1.0\" encoding=\"utf-8\" standalone=\"yes\"?><Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\">");
    let mut media_n = 0;
    for (pi, page) in doc.pages.iter().enumerate() {
        let n = pi + 1;
        let (pw, ph) = (page.width, page.height);
        pages_xml.push_str(&format!("<Page ID=\"{}\" NameU=\"{}\" Name=\"{}\" ViewScale=\"-1\" ViewCenterX=\"{}\" ViewCenterY=\"{}\"><PageSheet LineStyle=\"0\" FillStyle=\"0\" TextStyle=\"0\">", pi, x(&page.name), x(&page.name), inch(pw / 2.0), inch(ph / 2.0)));
        cell(&mut pages_xml, "PageWidth", inch(pw));
        cell(&mut pages_xml, "PageHeight", inch(ph));
        cell(&mut pages_xml, "PageScale", 1);
        cell(&mut pages_xml, "DrawingScale", 1);
        cell(&mut pages_xml, "DrawingSizeType", 3);
        cell(&mut pages_xml, "DrawingScaleType", 0);
        cell(&mut pages_xml, "InhibitSnap", 0);
        cell(&mut pages_xml, "PrintPageOrientation", if pw > ph { 2 } else { 1 });
        pages_xml.push_str(&format!("</PageSheet><Rel r:id=\"rId{n}\"/></Page>"));
        pages_rels.push_str(&format!("<Relationship Id=\"rId{n}\" Type=\"http://schemas.microsoft.com/visio/2010/relationships/page\" Target=\"page{n}.xml\"/>"));
        overrides.push_str(&format!("<Override PartName=\"/visio/pages/page{n}.xml\" ContentType=\"application/vnd.ms-visio.page+xml\"/>"));

        let mut page_rel = String::from("<?xml version=\"1.0\" encoding=\"utf-8\" standalone=\"yes\"?><Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\">");
        let mut o = format!("<?xml version=\"1.0\" encoding=\"utf-8\" standalone=\"yes\"?><PageContents {NS} xml:space=\"preserve\"><Shapes>");
        let mut connects = String::new();
        let mut sid: HashMap<u64, usize> = HashMap::new();
        for (i, s) in page.shapes.iter().enumerate() {
            sid.insert(s.id, i + 1);
        }
        for s in &page.shapes {
            let id = sid[&s.id];
            if let Some(c) = &s.connector {
                let pts = route::route(page, s);
                if pts.len() < 2 {
                    continue;
                }
                let (b, e) = (pts[0], *pts.last().unwrap());
                // Visio page coordinates (inches, y up).
                let vb = [b[0], ph - b[1]];
                let ve = [e[0], ph - e[1]];
                let len = geometry::dist(vb, ve).max(0.01);
                let ang = (ve[1] - vb[1]).atan2(ve[0] - vb[0]);
                o.push_str(&format!("<Shape ID=\"{id}\" NameU=\"Dynamic connector.{id}\" Type=\"Shape\" LineStyle=\"0\" FillStyle=\"0\" TextStyle=\"0\">"));
                cell(&mut o, "PinX", inch((vb[0] + ve[0]) / 2.0));
                cell(&mut o, "PinY", inch((vb[1] + ve[1]) / 2.0));
                cell(&mut o, "Width", inch(len));
                cell(&mut o, "Height", 0);
                cell(&mut o, "LocPinX", inch(len / 2.0));
                cell(&mut o, "LocPinY", 0);
                cell(&mut o, "Angle", format!("{ang:.6}"));
                cell(&mut o, "BeginX", inch(vb[0]));
                cell(&mut o, "BeginY", inch(vb[1]));
                cell(&mut o, "EndX", inch(ve[0]));
                cell(&mut o, "EndY", inch(ve[1]));
                cell(&mut o, "ObjType", 2);
                cell(&mut o, "ShapeRouteStyle", if c.routing == Routing::RightAngle { 16 } else { 2 });
                cell(&mut o, "ConLineRouteExt", if c.routing == Routing::Curved { 2 } else { 1 });
                cell(&mut o, "BeginArrow", arrow_code(c.arrow_start));
                cell(&mut o, "EndArrow", arrow_code(c.arrow_end));
                cell(&mut o, "BeginArrowSize", 2);
                cell(&mut o, "EndArrowSize", 2);
                let mut st = s.style.clone();
                st.fill = Rgba::NONE;
                style_cells(&mut o, &st);
                text_sections(&mut o, &s.text_style);
                data_sections(&mut o, s);
                // Local frame of a 1-D shape: origin at begin, x along begin->end.
                let inv = Aff::rot(-ang).mul(&Aff::tr(-vb[0], -vb[1]));
                o.push_str("<Section N=\"Geometry\" IX=\"0\">");
                cell(&mut o, "NoFill", 1);
                cell(&mut o, "NoLine", 0);
                cell(&mut o, "NoShow", 0);
                for (j, p) in pts.iter().enumerate() {
                    let l = inv.apply([p[0], ph - p[1]]);
                    o.push_str(&format!("<Row T=\"{}\" IX=\"{}\">", if j == 0 { "MoveTo" } else { "LineTo" }, j + 1));
                    cell(&mut o, "X", inch(l[0]));
                    cell(&mut o, "Y", inch(l[1]));
                    o.push_str("</Row>");
                }
                o.push_str("</Section>");
                if !s.text.is_empty() {
                    o.push_str(&format!("<Text>{}</Text>", x(&s.text)));
                }
                o.push_str("</Shape>");
                for (end, cellname, part) in [(&c.start, "BeginX", 9), (&c.end, "EndX", 12)] {
                    if let Some(g) = end.glue {
                        if let Some(&to) = sid.get(&g.shape) {
                            connects.push_str(&format!("<Connect FromSheet=\"{id}\" FromCell=\"{cellname}\" FromPart=\"{part}\" ToSheet=\"{to}\" ToCell=\"PinX\" ToPart=\"3\"/>"));
                        }
                    }
                }
                continue;
            }
            let (cx, cy) = s.center();
            let is_image = s.image.is_some();
            o.push_str(&format!("<Shape ID=\"{id}\" NameU=\"{}.{id}\" Type=\"{}\" LineStyle=\"0\" FillStyle=\"0\" TextStyle=\"0\">", x(crate::stencils::master(&s.kind).map(|m| m.name).unwrap_or("Shape")), if is_image { "Foreign" } else { "Shape" }));
            cell(&mut o, "PinX", inch(cx));
            cell(&mut o, "PinY", inch(ph - cy));
            cell(&mut o, "Width", inch(s.w));
            cell(&mut o, "Height", inch(s.h));
            cell(&mut o, "LocPinX", inch(s.w / 2.0));
            cell(&mut o, "LocPinY", inch(s.h / 2.0));
            cell(&mut o, "Angle", format!("{:.6}", -s.angle.to_radians()));
            cell(&mut o, "FlipX", s.flip_x as i32);
            cell(&mut o, "FlipY", s.flip_y as i32);
            cell(&mut o, "ObjType", 1);
            cell(&mut o, "VerticalAlign", match s.text_style.valign { VAlign::Top => 0, VAlign::Middle => 1, VAlign::Bottom => 2 });
            style_cells(&mut o, &s.style);
            if is_image {
                cell(&mut o, "ImgOffsetX", 0);
                cell(&mut o, "ImgOffsetY", 0);
                cell(&mut o, "ImgWidth", inch(s.w));
                cell(&mut o, "ImgHeight", inch(s.h));
            }
            text_sections(&mut o, &s.text_style);
            data_sections(&mut o, s);
            if !is_image {
                let subs = geometry::outline(geom_of(s), s);
                geometry_sections(&mut o, &subs, s.h);
            }
            if is_image {
                if let Some(bytes) = s.image.as_ref().and_then(|b| base64::engine::general_purpose::STANDARD.decode(b).ok()) {
                    media_n += 1;
                    let ext = if crate::export::mime_of(&bytes) == "image/jpeg" { "jpeg" } else { "png" };
                    let fname = format!("image{media_n}.{ext}");
                    let rid = format!("rIdImg{media_n}");
                    page_rel.push_str(&format!("<Relationship Id=\"{rid}\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/image\" Target=\"../media/{fname}\"/>"));
                    o.push_str(&format!("<ForeignData ForeignType=\"Bitmap\" CompressionType=\"{}\"><Rel r:id=\"{rid}\"/></ForeignData>", if ext == "png" { "PNG" } else { "JPEG" }));
                    files.push((format!("visio/media/{fname}"), bytes));
                }
            }
            if !s.text.is_empty() {
                o.push_str(&format!("<Text>{}</Text>", x(&s.text)));
            }
            o.push_str("</Shape>");
        }
        o.push_str("</Shapes>");
        if !connects.is_empty() {
            o.push_str(&format!("<Connects>{connects}</Connects>"));
        }
        o.push_str("</PageContents>");
        page_rel.push_str("</Relationships>");
        files.push((format!("visio/pages/page{n}.xml"), o.into_bytes()));
        files.push((format!("visio/pages/_rels/page{n}.xml.rels"), page_rel.into_bytes()));
    }
    pages_xml.push_str("</Pages>");
    pages_rels.push_str("</Relationships>");
    files.push(("visio/pages/pages.xml".into(), pages_xml.into_bytes()));
    files.push(("visio/pages/_rels/pages.xml.rels".into(), pages_rels.into_bytes()));

    // Document with a default style sheet.
    let mut d = format!("<?xml version=\"1.0\" encoding=\"utf-8\" standalone=\"yes\"?><VisioDocument {NS} xml:space=\"preserve\"><DocumentSettings TopPage=\"0\" DefaultTextStyle=\"0\" DefaultLineStyle=\"0\" DefaultFillStyle=\"0\" DefaultGuideStyle=\"0\"><GlueSettings>9</GlueSettings><SnapSettings>65847</SnapSettings><SnapExtensions>34</SnapExtensions><SnapAngles/><DynamicGridEnabled>1</DynamicGridEnabled><ProtectStyles>0</ProtectStyles><ProtectShapes>0</ProtectShapes><ProtectMasters>0</ProtectMasters><ProtectBkgnds>0</ProtectBkgnds></DocumentSettings><Colors/><FaceNames><FaceName NameU=\"Calibri\" UnicodeRanges=\"-536859905 -1073732485 9 0\" CharSets=\"536871423 0\" Panose=\"2 15 5 2 2 2 4 3 2 4\" Flags=\"325\"/></FaceNames><StyleSheets><StyleSheet ID=\"0\" NameU=\"No Style\" Name=\"No Style\">");
    for (n, v) in [("EnableLineProps", "1"), ("EnableFillProps", "1"), ("EnableTextProps", "1"), ("HideForApply", "0"), ("LineWeight", "0.01041666666666667"), ("LineColor", "0"), ("LinePattern", "1"), ("Rounding", "0"), ("EndArrowSize", "2"), ("BeginArrow", "0"), ("EndArrow", "0"), ("LineCap", "0"), ("BeginArrowSize", "2"), ("FillForegnd", "1"), ("FillBkgnd", "0"), ("FillPattern", "1"), ("ShdwForegnd", "0"), ("ShdwPattern", "0"), ("LeftMargin", "0.05555555555555555"), ("RightMargin", "0.05555555555555555"), ("TopMargin", "0.05555555555555555"), ("BottomMargin", "0.05555555555555555"), ("VerticalAlign", "1"), ("TextBkgnd", "0")] {
        cell(&mut d, n, v);
    }
    d.push_str("<Section N=\"Character\"><Row IX=\"0\"><Cell N=\"Font\" V=\"Calibri\"/><Cell N=\"Color\" V=\"0\"/><Cell N=\"Style\" V=\"0\"/><Cell N=\"Size\" V=\"0.1666666666666667\"/></Row></Section><Section N=\"Paragraph\"><Row IX=\"0\"><Cell N=\"HorzAlign\" V=\"1\"/></Row></Section></StyleSheet></StyleSheets></VisioDocument>");
    files.push(("visio/document.xml".into(), d.into_bytes()));
    files.push(("visio/_rels/document.xml.rels".into(), b"<?xml version=\"1.0\" encoding=\"utf-8\" standalone=\"yes\"?><Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\"><Relationship Id=\"rId1\" Type=\"http://schemas.microsoft.com/visio/2010/relationships/pages\" Target=\"pages/pages.xml\"/></Relationships>".to_vec()));
    files.push(("_rels/.rels".into(), b"<?xml version=\"1.0\" encoding=\"utf-8\" standalone=\"yes\"?><Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\"><Relationship Id=\"rId1\" Type=\"http://schemas.microsoft.com/visio/2010/relationships/document\" Target=\"visio/document.xml\"/><Relationship Id=\"rId2\" Type=\"http://schemas.openxmlformats.org/package/2006/relationships/metadata/core-properties\" Target=\"docProps/core.xml\"/><Relationship Id=\"rId3\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/extended-properties\" Target=\"docProps/app.xml\"/></Relationships>".to_vec()));
    let core = format!("<?xml version=\"1.0\" encoding=\"utf-8\" standalone=\"yes\"?><cp:coreProperties xmlns:cp=\"http://schemas.openxmlformats.org/package/2006/metadata/core-properties\" xmlns:dc=\"http://purl.org/dc/elements/1.1/\" xmlns:dcterms=\"http://purl.org/dc/terms/\" xmlns:xsi=\"http://www.w3.org/2001/XMLSchema-instance\"><dc:title>{}</dc:title><dc:subject>{}</dc:subject><dc:creator>{}</dc:creator><cp:keywords>{}</cp:keywords><dc:description>{}</dc:description></cp:coreProperties>", x(&doc.props.title), x(&doc.props.subject), x(&doc.props.author), x(&doc.props.keywords), x(&doc.props.description));
    files.push(("docProps/core.xml".into(), core.into_bytes()));
    let app = format!("<?xml version=\"1.0\" encoding=\"utf-8\" standalone=\"yes\"?><Properties xmlns=\"http://schemas.openxmlformats.org/officeDocument/2006/extended-properties\"><Application>Viswright</Application><Company>{}</Company></Properties>", x(&doc.props.company));
    files.push(("docProps/app.xml".into(), app.into_bytes()));
    let ct = format!("<?xml version=\"1.0\" encoding=\"utf-8\" standalone=\"yes\"?><Types xmlns=\"http://schemas.openxmlformats.org/package/2006/content-types\"><Default Extension=\"rels\" ContentType=\"application/vnd.openxmlformats-package.relationships+xml\"/><Default Extension=\"xml\" ContentType=\"application/xml\"/><Default Extension=\"png\" ContentType=\"image/png\"/><Default Extension=\"jpeg\" ContentType=\"image/jpeg\"/><Override PartName=\"/visio/document.xml\" ContentType=\"application/vnd.ms-visio.drawing.main+xml\"/><Override PartName=\"/visio/pages/pages.xml\" ContentType=\"application/vnd.ms-visio.pages+xml\"/>{overrides}<Override PartName=\"/docProps/core.xml\" ContentType=\"application/vnd.openxmlformats-package.core-properties+xml\"/><Override PartName=\"/docProps/app.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.extended-properties+xml\"/></Types>");
    // [Content_Types].xml first, as is conventional.
    zw.start_file("[Content_Types].xml", opts).map_err(|e| e.to_string())?;
    zw.write_all(ct.as_bytes()).map_err(|e| e.to_string())?;
    for (name, data) in files {
        zw.start_file(name, opts).map_err(|e| e.to_string())?;
        zw.write_all(&data).map_err(|e| e.to_string())?;
    }
    let cur = zw.finish().map_err(|e| e.to_string())?;
    Ok(cur.into_inner())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn roundtrip_vsdx() {
        let mut d = Document::default();
        d.props.title = "Round & trip".into();
        let a = d.alloc_id();
        let mut sa = make_shape("flow.process", a, 200.0, 200.0);
        sa.text = "Hello <world>".into();
        sa.data.push(DataField { label: "Owner".into(), value: "Tony".into() });
        d.pages[0].shapes.push(sa);
        let b = d.alloc_id();
        let mut sb = make_shape("basic.ellipse", b, 500.0, 300.0);
        sb.angle = 30.0;
        d.pages[0].shapes.push(sb);
        let c = d.alloc_id();
        d.pages[0].shapes.push(make_connector(c, End { x: 0.0, y: 0.0, glue: Some(Glue { shape: a, point: None }) }, End { x: 0.0, y: 0.0, glue: Some(Glue { shape: b, point: None }) }, Routing::RightAngle));
        let mut p2 = Page::new("Second");
        p2.shapes.push(make_shape("net.server", 99, 100.0, 100.0));
        d.pages.push(p2);
        route::refresh(&mut d.pages[0]);
        let bytes = export_vsdx(&d).unwrap();
        std::fs::write(std::env::temp_dir().join("viswright_test.vsdx"), &bytes).unwrap();
        let back = import_vsdx(bytes.clone()).unwrap();
        assert_eq!(back.pages.len(), 2);
        assert_eq!(back.pages[1].name, "Second");
        assert_eq!(back.props.title, "Round & trip");
        let p = &back.pages[0];
        assert_eq!(p.shapes.len(), 3);
        let s0 = &p.shapes[0];
        assert_eq!(s0.text, "Hello <world>");
        assert!((s0.x - (200.0 - 60.0)).abs() < 0.5, "x {}", s0.x);
        assert!((s0.y - (200.0 - 32.0)).abs() < 0.5, "y {}", s0.y);
        assert!(s0.data.iter().any(|d| d.value == "Tony"));
        assert!((p.shapes[1].angle - 30.0).abs() < 0.1, "angle {}", p.shapes[1].angle);
        let conn = p.shapes[2].connector.as_ref().unwrap();
        assert!(conn.start.glue.is_some() && conn.end.glue.is_some());
        // Stencil import of the same file picks up nothing (no masters) -> error.
        assert!(import_stencil(bytes, "x").is_err());
    }

    #[test]
    fn stencil_with_masters_and_inheritance() {
        // Hand-build a tiny stencil: one master (rectangle via RelLineTo geometry + text),
        // and a page instance that inherits from it.
        let master = r##"<?xml version="1.0"?><MasterContents xmlns="http://schemas.microsoft.com/office/visio/2012/main"><Shapes><Shape ID="5" Type="Shape" LineStyle="3" FillStyle="3" TextStyle="3"><Cell N="Width" V="1"/><Cell N="Height" V="0.5"/><Cell N="PinX" V="0.5"/><Cell N="PinY" V="0.25"/><Cell N="FillForegnd" V="#FF8000"/><Section N="Geometry" IX="0"><Row T="RelMoveTo" IX="1"><Cell N="X" V="0"/><Cell N="Y" V="0"/></Row><Row T="RelLineTo" IX="2"><Cell N="X" V="1"/><Cell N="Y" V="0"/></Row><Row T="RelLineTo" IX="3"><Cell N="X" V="1"/><Cell N="Y" V="1"/></Row><Row T="RelLineTo" IX="4"><Cell N="X" V="0"/><Cell N="Y" V="1"/></Row><Row T="RelLineTo" IX="5"><Cell N="X" V="0"/><Cell N="Y" V="0"/></Row></Section><Section N="Property"><Row N="Cost"><Cell N="Label" V="Cost"/><Cell N="Value" V="10"/></Row></Section><Text>Box</Text></Shape></Shapes></MasterContents>"##;
        let doc = r##"<?xml version="1.0"?><VisioDocument xmlns="http://schemas.microsoft.com/office/visio/2012/main"><StyleSheets><StyleSheet ID="3" NameU="Normal"><Cell N="LineColor" V="#123456"/><Cell N="LineWeight" V="0.02"/></StyleSheet></StyleSheets></VisioDocument>"##;
        let masters = r#"<?xml version="1.0"?><Masters xmlns="http://schemas.microsoft.com/office/visio/2012/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships"><Master ID="2" NameU="Orange box"><Rel r:id="rId1"/></Master></Masters>"#;
        let page = r#"<?xml version="1.0"?><PageContents xmlns="http://schemas.microsoft.com/office/visio/2012/main"><Shapes><Shape ID="1" Master="2"><Cell N="PinX" V="2"/><Cell N="PinY" V="3"/><Section N="Property"><Row N="Cost"><Cell N="Value" V="42"/></Row></Section></Shape></Shapes></PageContents>"#;
        let pages = r#"<?xml version="1.0"?><Pages xmlns="http://schemas.microsoft.com/office/visio/2012/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships"><Page ID="0" NameU="P"><PageSheet><Cell N="PageWidth" V="8"/><Cell N="PageHeight" V="6"/></PageSheet><Rel r:id="rId1"/></Page></Pages>"#;
        let rel = |id: &str, ty: &str, t: &str| format!("<?xml version=\"1.0\"?><Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\"><Relationship Id=\"{id}\" Type=\"{ty}\" Target=\"{t}\"/></Relationships>");
        let mut zw = zip::ZipWriter::new(Cursor::new(Vec::new()));
        let o = zip::write::SimpleFileOptions::default();
        let docrels = "<?xml version=\"1.0\"?><Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\"><Relationship Id=\"rId1\" Type=\"http://schemas.microsoft.com/visio/2010/relationships/masters\" Target=\"masters/masters.xml\"/><Relationship Id=\"rId2\" Type=\"http://schemas.microsoft.com/visio/2010/relationships/pages\" Target=\"pages/pages.xml\"/></Relationships>".to_string();
        for (n, c) in [
            ("_rels/.rels", rel("rId1", "http://schemas.microsoft.com/visio/2010/relationships/document", "visio/document.xml")),
            ("visio/document.xml", doc.to_string()),
            ("visio/_rels/document.xml.rels", docrels),
            ("visio/masters/masters.xml", masters.to_string()),
            ("visio/masters/_rels/masters.xml.rels", rel("rId1", "http://schemas.microsoft.com/visio/2010/relationships/master", "master1.xml")),
            ("visio/masters/master1.xml", master.to_string()),
            ("visio/pages/pages.xml", pages.to_string()),
            ("visio/pages/_rels/pages.xml.rels", rel("rId1", "http://schemas.microsoft.com/visio/2010/relationships/page", "page1.xml")),
            ("visio/pages/page1.xml", page.to_string()),
        ] {
            zw.start_file(n, o).unwrap();
            zw.write_all(c.as_bytes()).unwrap();
        }
        let bytes = zw.finish().unwrap().into_inner();
        let st = import_stencil(bytes.clone(), "Test").unwrap();
        assert_eq!(st.masters.len(), 1);
        let m = &st.masters[0];
        assert_eq!(m.name, "Orange box");
        assert_eq!(m.text, "Box");
        assert_eq!(m.style.fill, Rgba::rgb(0xFF, 0x80, 0x00));
        assert_eq!(m.style.line, Rgba::rgb(0x12, 0x34, 0x56));
        assert!((m.w - 96.0).abs() < 0.01 && (m.h - 48.0).abs() < 0.01);
        assert_eq!(m.paths.len(), 1);
        assert!(m.paths[0].closed);
        let d = import_vsdx(bytes).unwrap();
        let s = &d.pages[0].shapes[0];
        assert_eq!(s.text, "Box");
        assert_eq!(s.data[0].value, "42");
        assert_eq!(s.data[0].label, "Cost");
        assert!((s.x - (2.0 * 96.0 - 48.0)).abs() < 0.1);
        assert!((s.y - ((6.0 - 3.0) * 96.0 - 24.0)).abs() < 0.1);
    }
}
