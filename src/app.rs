//! Application state, commands, menus and side panels.

use crate::export;
use crate::geometry::{self, P};
use crate::layout::{self, LayoutKind};
use crate::model::*;
use crate::route;
use crate::stencils::{self, make_shape, UserStencil};
use crate::vsdx;
use base64::Engine;
use egui::{Color32, RichText, Vec2};
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;

pub const NATIVE_EXT: &str = "vwd";

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Tool {
    Pointer,
    Connector,
    Text,
    Rect,
    Ellipse,
    Line,
    Pencil,
}

impl Tool {
    pub fn label(&self) -> &'static str {
        match self {
            Tool::Pointer => "Pointer",
            Tool::Connector => "Connector",
            Tool::Text => "Text",
            Tool::Rect => "Rectangle",
            Tool::Ellipse => "Ellipse",
            Tool::Line => "Line",
            Tool::Pencil => "Freeform",
        }
    }
    pub fn icon(&self) -> &'static str {
        match self {
            Tool::Pointer => "⬉",
            Tool::Connector => "⤷",
            Tool::Text => "A",
            Tool::Rect => "▭",
            Tool::Ellipse => "◯",
            Tool::Line => "╱",
            Tool::Pencil => "✏",
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum RightTab {
    Shape,
    Text,
    Data,
    Arrange,
    Layers,
    Page,
}

#[derive(Clone)]
pub enum Drag {
    None,
    Pan { start_pan: Vec2 },
    Move { start: P, orig: Vec<(u64, f32, f32)>, ends: Vec<(u64, End, End)> },
    Resize { id: u64, handle: usize, orig: Box<Shape> },
    Rotate { id: u64 },
    Rubber { start: P },
    ConnEnd { id: u64, which: u8 },
    Bend { id: u64, start: P, orig: f32 },
    Draw { start: P },
    Pencil { pts: Vec<P> },
}

pub struct Dialogs {
    pub page_setup: bool,
    pub find: bool,
    pub find_text: String,
    pub replace_text: String,
    pub match_case: bool,
    pub props: bool,
    pub about: bool,
    pub shortcuts: bool,
    pub layout: bool,
    pub layout_kind: LayoutKind,
    pub layout_selection_only: bool,
    pub confirm_close: bool,
    pub confirm_new: bool,
    pub png_scale: f32,
    pub png_transparent: bool,
    pub export_png: bool,
    pub custom_w: f32,
    pub custom_h: f32,
}

pub struct App {
    pub doc: Document,
    pub path: Option<PathBuf>,
    pub dirty: bool,
    pub page: usize,
    pub sel: Vec<u64>,
    pub zoom: f32,
    pub pan: Vec2,
    pub fit_pending: bool,
    pub tool: Tool,
    pub drag: Drag,
    pub undo: Vec<(Document, usize)>,
    pub redo: Vec<(Document, usize)>,
    pub clipboard: Vec<Shape>,
    pub editing: Option<(u64, String, bool)>,
    pub user_stencils: Vec<UserStencil>,
    pub stencil_filter: String,
    pub show_grid: bool,
    pub show_rulers: bool,
    pub snap: bool,
    pub guides: bool,
    pub glue: bool,
    pub units_mm: bool,
    pub default_routing: Routing,
    pub right_tab: RightTab,
    pub dlg: Dialogs,
    pub status: String,
    pub textures: HashMap<u64, (usize, egui::TextureHandle)>,
    pub format_painter: Option<(Style, TextStyle)>,
    pub recent: Vec<String>,
    pub hover: Option<u64>,
    pub drop_target: Option<(u64, Option<usize>)>,
    pub guide_lines: Vec<(bool, f32)>,
    pub rubber: Option<[P; 2]>,
    pub dark: bool,
    pub renaming_page: Option<(usize, String)>,
    pub quit_after_save: bool,
    pub allow_close: bool,
    pub scroll_to_selection: bool,
    pub edit_focus: bool,
    pub pending_link: Option<String>,
    pub canvas_rect: egui::Rect,
}

#[derive(serde::Serialize, serde::Deserialize, Default)]
struct Settings {
    recent: Vec<String>,
    user_stencils: Vec<UserStencil>,
    show_grid: Option<bool>,
    show_rulers: Option<bool>,
    snap: Option<bool>,
    guides: Option<bool>,
    units_mm: Option<bool>,
    dark: Option<bool>,
}

pub fn c32(c: Rgba) -> Color32 {
    Color32::from_rgba_unmultiplied(c.0, c.1, c.2, c.3)
}

pub fn from_c32(c: Color32) -> Rgba {
    let [r, g, b, a] = c.to_srgba_unmultiplied();
    Rgba(r, g, b, a)
}

pub const THEMES: &[(&str, [u8; 3], [u8; 3], [u8; 3], [u8; 3])] = &[
    // name, fill, line, text, connector
    ("Office blue", [0xDE, 0xEB, 0xF7], [0x2E, 0x5C, 0x8A], [0x1F, 0x1F, 0x1F], [0x40, 0x40, 0x40]),
    ("Slate", [0x44, 0x54, 0x6A], [0x22, 0x2B, 0x36], [0xFF, 0xFF, 0xFF], [0x44, 0x54, 0x6A]),
    ("Forest", [0xE3, 0xF2, 0xE8], [0x2E, 0x6B, 0x45], [0x1B, 0x3A, 0x26], [0x2E, 0x6B, 0x45]),
    ("Sunset", [0xFF, 0xE8, 0xD6], [0xC4, 0x5A, 0x1C], [0x4A, 0x22, 0x0A], [0xC4, 0x5A, 0x1C]),
    ("Plum", [0xF3, 0xE8, 0xF8], [0x5E, 0x35, 0x7A], [0x2E, 0x14, 0x40], [0x5E, 0x35, 0x7A]),
    ("Monochrome", [0xFF, 0xFF, 0xFF], [0x20, 0x20, 0x20], [0x20, 0x20, 0x20], [0x20, 0x20, 0x20]),
    ("Blueprint", [0x0F, 0x3D, 0x6E], [0xBF, 0xDB, 0xFE], [0xFF, 0xFF, 0xFF], [0x1E, 0x3A, 0x5F]),
    ("Sticky notes", [0xFF, 0xF4, 0xB3], [0xB0, 0x90, 0x20], [0x3A, 0x30, 0x00], [0x80, 0x70, 0x30]),
];

impl App {
    pub fn new(cc: &eframe::CreationContext<'_>) -> Self {
        let settings: Settings = cc.storage.and_then(|s| eframe::get_value(s, "viswright")).unwrap_or_default();
        let mut app = App {
            doc: Document::default(),
            path: None,
            dirty: false,
            page: 0,
            sel: Vec::new(),
            zoom: 1.0,
            pan: Vec2::new(40.0, 40.0),
            fit_pending: true,
            tool: Tool::Pointer,
            drag: Drag::None,
            undo: Vec::new(),
            redo: Vec::new(),
            clipboard: Vec::new(),
            editing: None,
            user_stencils: settings.user_stencils,
            stencil_filter: String::new(),
            show_grid: settings.show_grid.unwrap_or(true),
            show_rulers: settings.show_rulers.unwrap_or(true),
            snap: settings.snap.unwrap_or(true),
            guides: settings.guides.unwrap_or(true),
            glue: true,
            units_mm: settings.units_mm.unwrap_or(true),
            default_routing: Routing::RightAngle,
            right_tab: RightTab::Shape,
            dlg: Dialogs {
                page_setup: false,
                find: false,
                find_text: String::new(),
                replace_text: String::new(),
                match_case: false,
                props: false,
                about: false,
                shortcuts: false,
                layout: false,
                layout_kind: LayoutKind::TopToBottom,
                layout_selection_only: false,
                confirm_close: false,
                confirm_new: false,
                png_scale: 2.0,
                png_transparent: false,
                export_png: false,
                custom_w: 297.0,
                custom_h: 210.0,
            },
            status: "Ready".into(),
            textures: HashMap::new(),
            format_painter: None,
            recent: settings.recent,
            hover: None,
            drop_target: None,
            guide_lines: Vec::new(),
            rubber: None,
            dark: settings.dark.unwrap_or(false),
            renaming_page: None,
            quit_after_save: false,
            allow_close: false,
            scroll_to_selection: false,
            edit_focus: false,
            pending_link: None,
            canvas_rect: egui::Rect::from_min_size(egui::Pos2::ZERO, Vec2::new(800.0, 600.0)),
        };
        app.apply_visuals(&cc.egui_ctx);
        // Open a file passed on the command line.
        if let Some(arg) = std::env::args().nth(1) {
            let p = PathBuf::from(arg);
            if p.exists() {
                app.open_path(p);
            }
        }
        app
    }

    pub fn apply_visuals(&self, ctx: &egui::Context) {
        ctx.set_visuals(if self.dark { egui::Visuals::dark() } else { egui::Visuals::light() });
    }

    pub fn save_settings(&self, storage: &mut dyn eframe::Storage) {
        let s = Settings {
            recent: self.recent.clone(),
            user_stencils: self.user_stencils.clone(),
            show_grid: Some(self.show_grid),
            show_rulers: Some(self.show_rulers),
            snap: Some(self.snap),
            guides: Some(self.guides),
            units_mm: Some(self.units_mm),
            dark: Some(self.dark),
        };
        eframe::set_value(storage, "viswright", &s);
    }

    // ---------- accessors ----------

    pub fn pg(&self) -> &Page {
        &self.doc.pages[self.page]
    }
    pub fn pg_mut(&mut self) -> &mut Page {
        &mut self.doc.pages[self.page]
    }
    pub fn selected_shapes(&self) -> Vec<&Shape> {
        self.sel.iter().filter_map(|id| self.pg().shape(*id)).collect()
    }
    pub fn first_selected(&self) -> Option<&Shape> {
        self.sel.first().and_then(|id| self.pg().shape(*id))
    }

    pub fn set_status(&mut self, s: impl Into<String>) {
        self.status = s.into();
    }

    pub fn title(&self) -> String {
        let name = self.path.as_ref().and_then(|p| p.file_name()).map(|n| n.to_string_lossy().to_string()).unwrap_or_else(|| "Untitled".into());
        format!("{}{} - Viswright", if self.dirty { "*" } else { "" }, name)
    }

    // ---------- undo ----------

    pub fn push_undo(&mut self) {
        self.undo.push((self.doc.clone(), self.page));
        if self.undo.len() > 100 {
            self.undo.remove(0);
        }
        self.redo.clear();
        self.dirty = true;
    }
    pub fn do_undo(&mut self) {
        if let Some((d, p)) = self.undo.pop() {
            self.redo.push((std::mem::replace(&mut self.doc, d), self.page));
            self.page = p.min(self.doc.pages.len() - 1);
            self.sel.retain(|id| self.doc.pages[self.page].shape(*id).is_some());
            self.dirty = true;
        }
    }
    pub fn do_redo(&mut self) {
        if let Some((d, p)) = self.redo.pop() {
            self.undo.push((std::mem::replace(&mut self.doc, d), self.page));
            self.page = p.min(self.doc.pages.len() - 1);
            self.sel.retain(|id| self.doc.pages[self.page].shape(*id).is_some());
            self.dirty = true;
        }
    }

    // ---------- file ----------

    pub fn new_doc(&mut self) {
        self.doc = Document::default();
        self.path = None;
        self.dirty = false;
        self.page = 0;
        self.sel.clear();
        self.undo.clear();
        self.redo.clear();
        self.fit_pending = true;
        self.textures.clear();
    }

    fn add_recent(&mut self, p: &std::path::Path) {
        let s = p.to_string_lossy().to_string();
        self.recent.retain(|r| r != &s);
        self.recent.insert(0, s);
        self.recent.truncate(10);
    }

    pub fn open_dialog(&mut self) {
        if let Some(p) = rfd::FileDialog::new()
            .add_filter("All drawings", &[NATIVE_EXT, "vsdx", "vsdm", "vstx", "vstm"])
            .add_filter("Viswright drawing", &[NATIVE_EXT])
            .add_filter("Visio drawing", &["vsdx", "vsdm", "vstx", "vstm"])
            .pick_file()
        {
            self.open_path(p);
        }
    }

    pub fn open_path(&mut self, p: PathBuf) {
        let ext = p.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
        let res: Result<Document, String> = match read_limited(&p) {
            Err(e) => Err(e),
            Ok(bytes) => {
                if ext == NATIVE_EXT || ext == "json" {
                    Document::from_json(&String::from_utf8_lossy(&bytes))
                } else if ext == "vsd" || ext == "vss" {
                    Err("Binary .vsd/.vss files are not supported. Save them as .vsdx/.vssx in Visio first.".into())
                } else {
                    vsdx::import_vsdx(bytes)
                }
            }
        };
        match res {
            Ok(mut d) => {
                for pg in &mut d.pages {
                    route::refresh(pg);
                }
                self.new_doc();
                self.doc = d;
                self.add_recent(&p);
                // Imported Visio drawings are saved as native files unless the user chooses .vsdx.
                self.path = if ext == NATIVE_EXT || ext == "vsdx" { Some(p.clone()) } else { None };
                self.set_status(format!("Opened {}", p.display()));
            }
            Err(e) => {
                self.recent.retain(|r| *r != p.to_string_lossy());
                rfd::MessageDialog::new().set_title("Could not open").set_description(&e).set_level(rfd::MessageLevel::Error).show();
            }
        }
    }

    pub fn save(&mut self) -> bool {
        match self.path.clone() {
            Some(p) => self.save_to(p),
            None => self.save_as(),
        }
    }

    pub fn save_as(&mut self) -> bool {
        let default = self.path.as_ref().and_then(|p| p.file_stem()).map(|s| s.to_string_lossy().to_string()).unwrap_or_else(|| "Drawing".into());
        if let Some(p) = rfd::FileDialog::new()
            .add_filter("Viswright drawing", &[NATIVE_EXT])
            .add_filter("Visio drawing (.vsdx)", &["vsdx"])
            .set_file_name(format!("{default}.{NATIVE_EXT}"))
            .save_file()
        {
            return self.save_to(p);
        }
        false
    }

    pub fn save_to(&mut self, mut p: PathBuf) -> bool {
        let ext = p.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
        if ext != NATIVE_EXT && ext != "vsdx" {
            p.set_extension(NATIVE_EXT);
        }
        let ext = p.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
        let bytes = if ext == "vsdx" { vsdx::export_vsdx(&self.doc) } else { self.doc.to_json().map(|s| s.into_bytes()) };
        match bytes.and_then(|b| std::fs::write(&p, b).map_err(|e| e.to_string())) {
            Ok(()) => {
                self.dirty = false;
                self.add_recent(&p);
                self.set_status(format!("Saved {}", p.display()));
                self.path = Some(p);
                true
            }
            Err(e) => {
                rfd::MessageDialog::new().set_title("Could not save").set_description(&e).set_level(rfd::MessageLevel::Error).show();
                false
            }
        }
    }

    fn save_bytes(&mut self, what: &str, ext: &str, bytes: Result<Vec<u8>, String>) {
        let stem = self.path.as_ref().and_then(|p| p.file_stem()).map(|s| s.to_string_lossy().to_string()).unwrap_or_else(|| "Drawing".into());
        match bytes {
            Ok(b) => {
                if let Some(p) = rfd::FileDialog::new().add_filter(what, &[ext]).set_file_name(format!("{stem}.{ext}")).save_file() {
                    match std::fs::write(&p, b) {
                        Ok(()) => self.set_status(format!("Exported {}", p.display())),
                        Err(e) => self.set_status(format!("Export failed: {e}")),
                    }
                }
            }
            Err(e) => {
                rfd::MessageDialog::new().set_title("Export failed").set_description(&e).set_level(rfd::MessageLevel::Error).show();
            }
        }
    }

    pub fn export_svg(&mut self) {
        let svg = export::page_svg(self.pg(), &export::SvgOptions { background: true, printable_only: true });
        self.save_bytes("SVG image", "svg", Ok(svg.into_bytes()));
    }
    pub fn export_png(&mut self) {
        let b = export::page_png(self.pg(), self.dlg.png_scale, self.dlg.png_transparent);
        self.save_bytes("PNG image", "png", b);
    }
    pub fn export_pdf(&mut self) {
        let b = export::document_pdf(&self.doc);
        self.save_bytes("PDF document", "pdf", b);
    }
    pub fn export_vsdx(&mut self) {
        let b = vsdx::export_vsdx(&self.doc);
        self.save_bytes("Visio drawing", "vsdx", b);
    }

    /// Print: render to PDF and hand it to the system viewer's print dialog.
    pub fn print(&mut self) {
        match export::document_pdf(&self.doc) {
            Ok(b) => {
                // Unpredictable name, created exclusively, so another local user
                // cannot pre-plant a file or symlink at that path.
                let nonce = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_nanos()).unwrap_or(0) ^ ((std::process::id() as u128) << 64);
                let p = std::env::temp_dir().join(format!("viswright-print-{nonce:x}.pdf"));
                let written = std::fs::OpenOptions::new().write(true).create_new(true).open(&p).and_then(|mut f| std::io::Write::write_all(&mut f, &b));
                if written.is_ok() {
                    open_with_system(&p);
                    self.set_status("Opened a print-ready PDF in your default viewer");
                }
            }
            Err(e) => self.set_status(format!("Print failed: {e}")),
        }
    }

    pub fn export_report(&mut self) {
        let mut labels: Vec<String> = Vec::new();
        for pg in &self.doc.pages {
            for s in &pg.shapes {
                for d in &s.data {
                    if !labels.contains(&d.label) {
                        labels.push(d.label.clone());
                    }
                }
            }
        }
        let q = |s: &str| csv_cell(s);
        let mut out = String::from("Page,Shape ID,Type,Text");
        for l in &labels {
            out.push(',');
            out.push_str(&q(l));
        }
        out.push('\n');
        for pg in &self.doc.pages {
            for s in pg.shapes.iter().filter(|s| !s.is_connector()) {
                let ty = stencils::master(&s.kind).map(|m| m.name).unwrap_or("Shape");
                out.push_str(&format!("{},{},{},{}", q(&pg.name), s.id, q(ty), q(&s.text.replace('\n', " "))));
                for l in &labels {
                    let v = s.data.iter().find(|d| &d.label == l).map(|d| d.value.as_str()).unwrap_or("");
                    out.push(',');
                    out.push_str(&q(v));
                }
                out.push('\n');
            }
        }
        self.save_bytes("CSV report", "csv", Ok(out.into_bytes()));
    }

    pub fn import_stencil_dialog(&mut self) {
        if let Some(files) = rfd::FileDialog::new()
            .add_filter("Visio stencils and drawings", &["vssx", "vssm", "vsdx", "vsdm", "vstx", "vstm"])
            .pick_files()
        {
            let mut added = 0;
            for p in files {
                let name = p.file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_else(|| "Stencil".into());
                let res = read_limited(&p).and_then(|b| vsdx::import_stencil(b, &name));
                match res {
                    Ok(st) => {
                        added += st.masters.len();
                        self.user_stencils.retain(|s| s.name != st.name);
                        self.user_stencils.push(st);
                    }
                    Err(e) => {
                        rfd::MessageDialog::new().set_title("Could not import shapes").set_description(format!("{}: {e}", p.display())).set_level(rfd::MessageLevel::Warning).show();
                    }
                }
            }
            if added > 0 {
                self.set_status(format!("Imported {added} Visio shapes into My Shapes"));
            }
        }
    }

    pub fn import_csv(&mut self, org: bool) {
        if let Some(p) = rfd::FileDialog::new().add_filter("CSV", &["csv", "txt", "tsv"]).pick_file() {
            let Ok(text) = read_limited(&p).map(|b| String::from_utf8_lossy(&b).into_owned()) else { return };
            self.push_undo();
            let page = self.page;
            let r = if org { layout::org_chart_from_csv(&mut self.doc, page, &text) } else { layout::flowchart_from_csv(&mut self.doc, page, &text) };
            match r {
                Ok(n) => {
                    self.set_status(format!("Created {n} shapes from {}", p.display()));
                    self.fit_pending = true;
                }
                Err(e) => {
                    self.undo.pop();
                    rfd::MessageDialog::new().set_title("CSV import").set_description(&e).set_level(rfd::MessageLevel::Warning).show();
                }
            }
        }
    }

    pub fn insert_image_dialog(&mut self, at: P) {
        if let Some(p) = rfd::FileDialog::new().add_filter("Images", &["png", "jpg", "jpeg", "gif", "bmp"]).pick_file() {
            let Ok(bytes) = std::fs::read(&p) else { return };
            if bytes.len() > 50 << 20 {
                self.set_status("That image is too large (over 50 MB)");
                return;
            }
            let Some(img) = decode_image_limited(&bytes, 20_000) else {
                self.set_status("That image could not be read, or is too large");
                return;
            };
            // Store PNG/JPEG as-is; convert anything else to PNG.
            let stored = if bytes.starts_with(&[0x89, b'P']) || bytes.starts_with(&[0xFF, 0xD8]) {
                bytes
            } else {
                let mut out = std::io::Cursor::new(Vec::new());
                if img.write_to(&mut out, image::ImageFormat::Png).is_err() {
                    return;
                }
                out.into_inner()
            };
            self.push_undo();
            let id = self.doc.alloc_id();
            let mut s = make_shape("internal.image", id, at[0], at[1]);
            let (iw, ih) = (img.width() as f32, img.height() as f32);
            let scale = (400.0 / iw.max(ih)).min(1.0);
            s.w = iw * scale;
            s.h = ih * scale;
            s.x = at[0] - s.w / 2.0;
            s.y = at[1] - s.h / 2.0;
            s.text.clear();
            s.image = Some(base64::engine::general_purpose::STANDARD.encode(stored));
            s.layer = self.pg().active_layer;
            self.pg_mut().shapes.push(s);
            self.sel = vec![id];
        }
    }

    // ---------- editing commands ----------

    /// Expand a selection so whole groups are included.
    pub fn expand_groups(&self, ids: &[u64]) -> Vec<u64> {
        let groups: HashSet<u64> = ids.iter().filter_map(|id| self.pg().shape(*id).and_then(|s| s.group)).collect();
        let mut out: Vec<u64> = ids.to_vec();
        for s in &self.pg().shapes {
            if let Some(g) = s.group {
                if groups.contains(&g) && !out.contains(&s.id) {
                    out.push(s.id);
                }
            }
        }
        out
    }

    pub fn add_shape_from_master(&mut self, key: &str, at: P) {
        self.push_undo();
        let id = self.doc.alloc_id();
        let mut s = make_shape(key, id, at[0], at[1]);
        s.layer = self.pg().active_layer;
        if self.snap {
            let g = self.grid();
            s.x = (s.x / g).round() * g;
            s.y = (s.y / g).round() * g;
        }
        self.pg_mut().shapes.push(s);
        self.sel = vec![id];
        self.tool = Tool::Pointer;
    }

    pub fn add_user_master(&mut self, stencil: usize, master: usize, at: P) {
        let Some(m) = self.user_stencils.get(stencil).and_then(|s| s.masters.get(master)).cloned() else { return };
        self.push_undo();
        let id = self.doc.alloc_id();
        let mut s = m.instantiate(id, at[0], at[1]);
        s.layer = self.pg().active_layer;
        self.pg_mut().shapes.push(s);
        self.sel = vec![id];
    }

    pub fn delete_selection(&mut self) {
        if self.sel.is_empty() {
            return;
        }
        self.push_undo();
        let del: HashSet<u64> = self.expand_groups(&self.sel.clone()).into_iter().collect();
        self.pg_mut().shapes.retain(|s| !del.contains(&s.id));
        route::refresh(self.pg_mut());
        self.sel.clear();
    }

    pub fn copy(&mut self) {
        let ids: HashSet<u64> = self.expand_groups(&self.sel.clone()).into_iter().collect();
        self.clipboard = self.pg().shapes.iter().filter(|s| ids.contains(&s.id)).cloned().collect();
        let text: Vec<String> = self.clipboard.iter().filter(|s| !s.text.is_empty()).map(|s| s.text.clone()).collect();
        let _ = text;
    }

    pub fn cut(&mut self) {
        self.copy();
        self.delete_selection();
    }

    pub fn paste(&mut self, offset: f32) {
        if self.clipboard.is_empty() {
            return;
        }
        self.push_undo();
        let mut map: HashMap<u64, u64> = HashMap::new();
        let mut gmap: HashMap<u64, u64> = HashMap::new();
        for s in &self.clipboard {
            map.insert(s.id, self.doc.alloc_id());
        }
        let mut new = Vec::new();
        for s in self.clipboard.clone() {
            let mut n = s.clone();
            n.id = map[&s.id];
            n.x += offset;
            n.y += offset;
            if let Some(g) = s.group {
                let ng = *gmap.entry(g).or_insert_with(|| self.doc.alloc_id());
                n.group = Some(ng);
            }
            if let Some(c) = &mut n.connector {
                for e in [&mut c.start, &mut c.end] {
                    e.x += offset;
                    e.y += offset;
                    e.glue = e.glue.and_then(|g| map.get(&g.shape).map(|ns| Glue { shape: *ns, point: g.point }));
                }
            }
            new.push(n);
        }
        self.sel = new.iter().map(|s| s.id).collect();
        self.pg_mut().shapes.extend(new);
        route::refresh(self.pg_mut());
        // Next paste lands a little further on.
        for s in &mut self.clipboard {
            s.x += offset;
            s.y += offset;
            if let Some(c) = &mut s.connector {
                c.start.x += offset;
                c.start.y += offset;
                c.end.x += offset;
                c.end.y += offset;
            }
        }
    }

    pub fn duplicate(&mut self) {
        let saved = std::mem::take(&mut self.clipboard);
        self.copy();
        self.paste(20.0);
        self.clipboard = saved;
    }

    pub fn select_all(&mut self) {
        let pg = self.pg();
        self.sel = pg.shapes.iter().filter(|s| pg.layer_visible(s.layer) && !pg.layer_locked(s.layer)).map(|s| s.id).collect();
    }

    pub fn z_order(&mut self, op: i32) {
        if self.sel.is_empty() {
            return;
        }
        self.push_undo();
        let ids: HashSet<u64> = self.expand_groups(&self.sel.clone()).into_iter().collect();
        let shapes = &mut self.doc.pages[self.page].shapes;
        match op {
            2 => {
                let (mut a, b): (Vec<Shape>, Vec<Shape>) = shapes.drain(..).partition(|s| !ids.contains(&s.id));
                a.extend(b);
                *shapes = a;
            }
            -2 => {
                let (a, mut b): (Vec<Shape>, Vec<Shape>) = shapes.drain(..).partition(|s| ids.contains(&s.id));
                let mut a = a;
                a.append(&mut b);
                *shapes = a;
            }
            1 => {
                for i in (0..shapes.len().saturating_sub(1)).rev() {
                    if ids.contains(&shapes[i].id) && !ids.contains(&shapes[i + 1].id) {
                        shapes.swap(i, i + 1);
                    }
                }
            }
            _ => {
                for i in 1..shapes.len() {
                    if ids.contains(&shapes[i].id) && !ids.contains(&shapes[i - 1].id) {
                        shapes.swap(i, i - 1);
                    }
                }
            }
        }
    }

    pub fn group(&mut self) {
        let ids = self.expand_groups(&self.sel.clone());
        if ids.len() < 2 {
            return;
        }
        self.push_undo();
        let g = self.doc.alloc_id();
        for id in &ids {
            if let Some(s) = self.pg_mut().shape_mut(*id) {
                s.group = Some(g);
            }
        }
        self.sel = ids;
        self.set_status("Grouped");
    }

    pub fn ungroup(&mut self) {
        let ids = self.expand_groups(&self.sel.clone());
        self.push_undo();
        for id in &ids {
            if let Some(s) = self.pg_mut().shape_mut(*id) {
                s.group = None;
            }
        }
    }

    pub fn align(&mut self, mode: u8) {
        let shapes: Vec<(u64, [f32; 4])> = self.selected_shapes().iter().filter(|s| !s.is_connector()).map(|s| (s.id, geometry::page_bounds(s))).collect();
        if shapes.len() < 2 {
            return;
        }
        self.push_undo();
        let anchor = shapes[0].1;
        for (id, b) in &shapes[1..] {
            let (dx, dy) = match mode {
                0 => (anchor[0] - b[0], 0.0),
                1 => ((anchor[0] + anchor[2]) / 2.0 - (b[0] + b[2]) / 2.0, 0.0),
                2 => (anchor[2] - b[2], 0.0),
                3 => (0.0, anchor[1] - b[1]),
                4 => (0.0, (anchor[1] + anchor[3]) / 2.0 - (b[1] + b[3]) / 2.0),
                _ => (0.0, anchor[3] - b[3]),
            };
            if let Some(s) = self.pg_mut().shape_mut(*id) {
                s.x += dx;
                s.y += dy;
            }
        }
        route::refresh(self.pg_mut());
    }

    pub fn distribute(&mut self, horizontal: bool) {
        let mut shapes: Vec<(u64, [f32; 4])> = self.selected_shapes().iter().filter(|s| !s.is_connector()).map(|s| (s.id, geometry::page_bounds(s))).collect();
        if shapes.len() < 3 {
            return;
        }
        self.push_undo();
        let k = if horizontal { 0 } else { 1 };
        shapes.sort_by(|a, b| a.1[k].partial_cmp(&b.1[k]).unwrap());
        let total: f32 = shapes.iter().map(|(_, b)| b[k + 2] - b[k]).sum();
        let span = shapes.last().unwrap().1[k + 2] - shapes[0].1[k];
        let gap = (span - total) / (shapes.len() - 1) as f32;
        let mut pos = shapes[0].1[k];
        for (id, b) in &shapes {
            let d = pos - b[k];
            if let Some(s) = self.pg_mut().shape_mut(*id) {
                if horizontal {
                    s.x += d;
                } else {
                    s.y += d;
                }
            }
            pos += b[k + 2] - b[k] + gap;
        }
        route::refresh(self.pg_mut());
    }

    pub fn same_size(&mut self) {
        let Some(first) = self.first_selected().filter(|s| !s.is_connector()).map(|s| (s.w, s.h)) else { return };
        self.push_undo();
        for id in self.sel.clone() {
            if let Some(s) = self.pg_mut().shape_mut(id) {
                if !s.is_connector() {
                    let (cx, cy) = s.center();
                    s.w = first.0;
                    s.h = first.1;
                    s.x = cx - s.w / 2.0;
                    s.y = cy - s.h / 2.0;
                }
            }
        }
        route::refresh(self.pg_mut());
    }

    pub fn transform_sel(&mut self, f: impl Fn(&mut Shape)) {
        if self.sel.is_empty() {
            return;
        }
        self.push_undo();
        for id in self.expand_groups(&self.sel.clone()) {
            if let Some(s) = self.pg_mut().shape_mut(id) {
                if !s.is_connector() && !s.locked {
                    f(s);
                }
            }
        }
        route::refresh(self.pg_mut());
    }

    /// Change every selected shape with a closure (used by the format panel).
    pub fn edit_sel(&mut self, f: impl Fn(&mut Shape)) {
        self.push_undo();
        for id in self.expand_groups(&self.sel.clone()) {
            if let Some(s) = self.pg_mut().shape_mut(id) {
                f(s);
            }
        }
        route::refresh(self.pg_mut());
    }

    pub fn container_around_selection(&mut self) {
        let shapes: Vec<[f32; 4]> = self.selected_shapes().iter().map(|s| geometry::page_bounds(s)).collect();
        if shapes.is_empty() {
            return;
        }
        let mut b = [f32::MAX, f32::MAX, f32::MIN, f32::MIN];
        for s in shapes {
            b = [b[0].min(s[0]), b[1].min(s[1]), b[2].max(s[2]), b[3].max(s[3])];
        }
        self.push_undo();
        let id = self.doc.alloc_id();
        let mut c = make_shape("container.plain", id, 0.0, 0.0);
        c.x = b[0] - 20.0;
        c.y = b[1] - 48.0;
        c.w = b[2] - b[0] + 40.0;
        c.h = b[3] - b[1] + 68.0;
        c.layer = self.pg().active_layer;
        let first = self.sel.iter().filter_map(|id| self.pg().index_of(*id)).min().unwrap_or(0);
        self.pg_mut().shapes.insert(first, c);
        self.sel = vec![id];
    }

    pub fn apply_theme(&mut self, idx: usize) {
        let (_, fill, line, text, conn) = THEMES[idx];
        self.push_undo();
        let only_sel = !self.sel.is_empty();
        let sel: HashSet<u64> = self.sel.iter().copied().collect();
        for s in self.pg_mut().shapes.iter_mut() {
            if only_sel && !sel.contains(&s.id) {
                continue;
            }
            if s.is_connector() {
                s.style.line = Rgba::rgb(conn[0], conn[1], conn[2]);
                continue;
            }
            if s.image.is_some() {
                continue;
            }
            if !s.style.fill.is_none() {
                s.style.fill = Rgba::rgb(fill[0], fill[1], fill[2]);
                s.text_style.color = Rgba::rgb(text[0], text[1], text[2]);
            }
            if !s.style.line.is_none() {
                s.style.line = Rgba::rgb(line[0], line[1], line[2]);
            }
            if let Some(ps) = &mut s.paths {
                for p in ps {
                    p.fill_color = None;
                    p.line_color = None;
                }
            }
        }
    }

    pub fn find_next(&mut self) {
        let needle = if self.dlg.match_case { self.dlg.find_text.clone() } else { self.dlg.find_text.to_lowercase() };
        if needle.is_empty() {
            return;
        }
        let matches = |t: &str, mc: bool| if mc { t.contains(&needle) } else { t.to_lowercase().contains(&needle) };
        let mut order: Vec<(usize, u64)> = Vec::new();
        for (pi, p) in self.doc.pages.iter().enumerate() {
            for s in &p.shapes {
                if matches(&s.text, self.dlg.match_case) || s.data.iter().any(|d| matches(&d.value, self.dlg.match_case)) {
                    order.push((pi, s.id));
                }
            }
        }
        if order.is_empty() {
            self.set_status("No matches");
            return;
        }
        let cur = self.sel.first().map(|id| (self.page, *id));
        let idx = cur.and_then(|c| order.iter().position(|o| *o == c)).map(|i| (i + 1) % order.len()).unwrap_or(0);
        let (pi, id) = order[idx];
        self.page = pi;
        self.sel = vec![id];
        self.set_status(format!("Match {} of {}", idx + 1, order.len()));
        self.scroll_to_selection = true;
    }

    pub fn replace_all(&mut self) {
        if self.dlg.find_text.is_empty() {
            return;
        }
        self.push_undo();
        let (f, r, mc) = (self.dlg.find_text.clone(), self.dlg.replace_text.clone(), self.dlg.match_case);
        let mut n = 0;
        let rep = |t: &mut String, n: &mut usize| {
            if mc {
                *n += t.matches(&f).count();
                *t = t.replace(&f, &r);
            } else {
                let lower = t.to_lowercase();
                let lf = f.to_lowercase();
                let mut out = String::new();
                let mut i = 0;
                while let Some(pos) = lower[i..].find(&lf) {
                    out.push_str(&t[i..i + pos]);
                    out.push_str(&r);
                    i += pos + lf.len();
                    *n += 1;
                }
                out.push_str(&t[i..]);
                *t = out;
            }
        };
        for p in &mut self.doc.pages {
            for s in &mut p.shapes {
                rep(&mut s.text, &mut n);
            }
        }
        self.set_status(format!("Replaced {n} occurrence(s)"));
    }

    pub fn grid(&self) -> f32 {
        if self.units_mm {
            5.0 * UNITS_PER_MM
        } else {
            UNITS_PER_INCH / 8.0
        }
    }

    pub fn fmt_len(&self, v: f32) -> String {
        if self.units_mm {
            format!("{:.1} mm", v / UNITS_PER_MM)
        } else {
            format!("{:.2} in", v / UNITS_PER_INCH)
        }
    }

    pub fn unit_factor(&self) -> f32 {
        if self.units_mm {
            UNITS_PER_MM
        } else {
            UNITS_PER_INCH
        }
    }

    pub fn unit_name(&self) -> &'static str {
        if self.units_mm {
            "mm"
        } else {
            "in"
        }
    }

    pub fn add_page(&mut self) {
        self.push_undo();
        let n = self.doc.pages.len() + 1;
        let mut p = Page::new(&format!("Page-{n}"));
        p.width = self.pg().width;
        p.height = self.pg().height;
        self.doc.pages.push(p);
        self.page = self.doc.pages.len() - 1;
        self.sel.clear();
    }

    pub fn duplicate_page(&mut self) {
        self.push_undo();
        let mut p = self.pg().clone();
        p.name = format!("{} (copy)", p.name);
        let mut map = HashMap::new();
        for s in &p.shapes {
            map.insert(s.id, self.doc.alloc_id());
        }
        for s in &mut p.shapes {
            s.id = map[&s.id];
            if let Some(c) = &mut s.connector {
                for e in [&mut c.start, &mut c.end] {
                    e.glue = e.glue.map(|g| Glue { shape: *map.get(&g.shape).unwrap_or(&g.shape), point: g.point });
                }
            }
        }
        self.doc.pages.insert(self.page + 1, p);
        self.page += 1;
        self.sel.clear();
    }

    pub fn delete_page(&mut self) {
        if self.doc.pages.len() <= 1 {
            return;
        }
        self.push_undo();
        self.doc.pages.remove(self.page);
        self.page = self.page.min(self.doc.pages.len() - 1);
        self.sel.clear();
    }

    pub fn move_page(&mut self, delta: i32) {
        let to = self.page as i32 + delta;
        if to < 0 || to >= self.doc.pages.len() as i32 {
            return;
        }
        self.push_undo();
        self.doc.pages.swap(self.page, to as usize);
        self.page = to as usize;
    }
}

/// Only web and email links may be opened from a drawing. Anything else (file paths,
/// UNC shares, custom protocol handlers) could launch programs on this computer.
pub fn safe_link(url: &str) -> Option<String> {
    let u = url.trim();
    if u.is_empty() || u.len() > 2048 || u.chars().any(|c| c.is_control() || c.is_whitespace()) {
        return None;
    }
    let lower = u.to_ascii_lowercase();
    if lower.starts_with("https://") || lower.starts_with("http://") {
        let host = &u[u.find("://").unwrap() + 3..];
        if host.is_empty() || host.starts_with('/') || host.starts_with('\\') {
            return None;
        }
        return Some(u.to_string());
    }
    if let Some(addr) = lower.strip_prefix("mailto:") {
        return if addr.contains('@') { Some(u.to_string()) } else { None };
    }
    if lower.starts_with("www.") && !lower.contains(':') {
        return Some(format!("https://{u}"));
    }
    None
}

/// Decode an image with hard limits on dimensions and memory, and scale it down
/// for on-screen use if it is very large.
pub fn decode_image_limited(bytes: &[u8], max_side: u32) -> Option<image::DynamicImage> {
    let mut reader = image::ImageReader::new(std::io::Cursor::new(bytes)).with_guessed_format().ok()?;
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(20_000);
    limits.max_image_height = Some(20_000);
    limits.max_alloc = Some(256 << 20);
    reader.limits(limits);
    let img = reader.decode().ok()?;
    if img.width() > max_side || img.height() > max_side {
        Some(img.thumbnail(max_side, max_side))
    } else {
        Some(img)
    }
}

/// Neutralise spreadsheet formulas in exported CSV cells (CSV injection).
pub fn csv_cell(s: &str) -> String {
    let s = if s.starts_with(['=', '+', '-', '@', '\t', '\r']) { format!("'{s}") } else { s.to_string() };
    format!("\"{}\"", s.replace('"', "\"\""))
}

/// Read a file, refusing anything larger than the import limit before loading it.
pub fn read_limited(p: &std::path::Path) -> Result<Vec<u8>, String> {
    let len = std::fs::metadata(p).map_err(|e| e.to_string())?.len();
    if len as usize > vsdx::MAX_FILE {
        return Err("This file is too large to open (over 256 MB).".into());
    }
    std::fs::read(p).map_err(|e| e.to_string())
}

pub fn open_with_system(p: &std::path::Path) {
    #[cfg(target_os = "windows")]
    let _ = std::process::Command::new("cmd").args(["/C", "start", ""]).arg(p).spawn();
    #[cfg(target_os = "macos")]
    let _ = std::process::Command::new("open").arg(p).spawn();
    #[cfg(all(unix, not(target_os = "macos")))]
    let _ = std::process::Command::new("xdg-open").arg(p).spawn();
}

pub fn small_heading(ui: &mut egui::Ui, s: &str) {
    ui.add_space(4.0);
    ui.label(RichText::new(s).strong().size(12.5));
}
