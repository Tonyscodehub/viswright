//! Drawing canvas: rendering the page and all pointer interaction.

use crate::app::*;
use crate::geometry::{self, P};
use crate::model::*;
use crate::route;
use crate::stencils::{self, geom_of, make_connector, make_shape};
use egui::epaint::{Mesh, PathStroke, TextShape};
use egui::text::{LayoutJob, TextFormat};
use egui::{Align, Color32, CornerRadius, FontFamily, FontId, Pos2, Rect, Sense, Stroke, StrokeKind, Vec2};

#[derive(Clone, Debug)]
pub enum StencilItem {
    Builtin(&'static str),
    User(usize, usize),
}

const SEL: Color32 = Color32::from_rgb(0x1E, 0x88, 0xE5);
const GLUE: Color32 = Color32::from_rgb(0x2E, 0xA0, 0x43);
const RULER: f32 = 18.0;

enum Handle {
    Resize(usize),
    Rotate,
    ConnEnd(u8),
    Bend,
}

impl App {
    pub fn w2s(&self, p: P) -> Pos2 {
        Pos2::new(self.canvas_rect.min.x + self.pan.x + p[0] * self.zoom, self.canvas_rect.min.y + self.pan.y + p[1] * self.zoom)
    }
    pub fn s2w(&self, p: Pos2) -> P {
        [(p.x - self.canvas_rect.min.x - self.pan.x) / self.zoom, (p.y - self.canvas_rect.min.y - self.pan.y) / self.zoom]
    }

    pub fn fit_page(&mut self) {
        let r = self.canvas_rect;
        let (pw, ph) = (self.pg().width, self.pg().height);
        self.zoom = ((r.width() - 40.0) / pw).min((r.height() - 40.0) / ph).clamp(0.05, 8.0);
        self.pan = Vec2::new((r.width() - pw * self.zoom) / 2.0, (r.height() - ph * self.zoom) / 2.0);
    }

    pub fn fit_width(&mut self) {
        let r = self.canvas_rect;
        let pw = self.pg().width;
        self.zoom = ((r.width() - 40.0) / pw).clamp(0.05, 8.0);
        self.pan = Vec2::new(20.0, 20.0);
    }

    pub fn set_zoom_about(&mut self, z: f32, screen: Pos2) {
        let z = z.clamp(0.05, 16.0);
        let w = self.s2w(screen);
        self.zoom = z;
        self.pan = Vec2::new(screen.x - self.canvas_rect.min.x - w[0] * z, screen.y - self.canvas_rect.min.y - w[1] * z);
    }

    pub fn zoom_step(&mut self, factor: f32) {
        let c = self.canvas_rect.center();
        self.set_zoom_about(self.zoom * factor, c);
    }

    // ------------------------------------------------------------------
    // Hit testing
    // ------------------------------------------------------------------

    fn selectable(&self, s: &Shape) -> bool {
        let pg = self.pg();
        pg.layer_visible(s.layer) && !pg.layer_locked(s.layer)
    }

    pub fn shape_at(&self, p: P, exclude: Option<u64>, skip_connectors: bool) -> Option<u64> {
        let tol = 5.0 / self.zoom;
        let pg = self.pg();
        for s in pg.shapes.iter().rev() {
            if Some(s.id) == exclude || !self.selectable(s) {
                continue;
            }
            if s.is_connector() {
                if skip_connectors {
                    continue;
                }
                let pts = route::route(pg, s);
                if geometry::dist_to_polyline(p, &pts) <= tol.max(s.style.line_width / 2.0) {
                    return Some(s.id);
                }
                continue;
            }
            let l = geometry::to_local(s, p);
            if l[0] >= -tol && l[1] >= -tol && l[0] <= s.w + tol && l[1] <= s.h + tol {
                // Containers are only picked up by their border or header, so shapes inside stay reachable.
                if s.kind.starts_with("container.") || s.kind == "bpmn.pool" {
                    let header = if s.kind == "container.swimlane" || s.kind == "bpmn.pool" { l[0] < 34.0 } else { l[1] < 30.0 };
                    let edge = l[0] < 6.0 / self.zoom || l[1] < 6.0 / self.zoom || l[0] > s.w - 6.0 / self.zoom || l[1] > s.h - 6.0 / self.zoom;
                    if !(header || edge) {
                        continue;
                    }
                }
                return Some(s.id);
            }
            // Labels drawn under icons.
            if geometry::label_below(geom_of(s)) && !s.text.is_empty() {
                let tb = geometry::text_box(geom_of(s), s);
                if l[0] >= 0.0 && l[0] <= s.w && l[1] >= tb.y && l[1] <= tb.y + s.text_style.size * 2.6 {
                    return Some(s.id);
                }
            }
        }
        None
    }

    fn conn_point_near(&self, p: P, exclude: Option<u64>, radius_px: f32) -> Option<(u64, usize, P)> {
        let tol = radius_px / self.zoom;
        let pg = self.pg();
        let mut best: Option<(u64, usize, P, f32)> = None;
        for s in pg.shapes.iter().rev() {
            if Some(s.id) == exclude || s.is_connector() || !self.selectable(s) {
                continue;
            }
            for (i, cp) in route::page_conn_points(s).into_iter().enumerate() {
                let d = geometry::dist(cp, p);
                if d <= tol && best.map(|b| d < b.3).unwrap_or(true) {
                    best = Some((s.id, i, cp, d));
                }
            }
        }
        best.map(|b| (b.0, b.1, b.2))
    }

    fn handle_positions(&self) -> Vec<(Handle, Pos2)> {
        let mut out = Vec::new();
        if self.sel.len() != 1 {
            return out;
        }
        let Some(s) = self.first_selected() else { return out };
        if !self.selectable(s) {
            return out;
        }
        if let Some(c) = &s.connector {
            let pts = route::route(self.pg(), s);
            if pts.len() >= 2 {
                out.push((Handle::ConnEnd(0), self.w2s(pts[0])));
                out.push((Handle::ConnEnd(1), self.w2s(*pts.last().unwrap())));
                if c.routing == Routing::RightAngle && pts.len() >= 4 {
                    let i = (pts.len() - 1) / 2;
                    let m = [(pts[i][0] + pts[i + 1][0]) / 2.0, (pts[i][1] + pts[i + 1][1]) / 2.0];
                    out.push((Handle::Bend, self.w2s(m)));
                }
            }
            return out;
        }
        if s.locked {
            return out;
        }
        let (w, h) = (s.w, s.h);
        let locs = [[0.0, 0.0], [w / 2.0, 0.0], [w, 0.0], [w, h / 2.0], [w, h], [w / 2.0, h], [0.0, h], [0.0, h / 2.0]];
        for (i, l) in locs.iter().enumerate() {
            out.push((Handle::Resize(i), self.w2s(geometry::to_page(s, *l))));
        }
        let top = self.w2s(geometry::to_page(s, [w / 2.0, 0.0]));
        let c = self.w2s(geometry::to_page(s, [w / 2.0, h / 2.0]));
        let dir = (top - c).normalized();
        let dir = if dir.length() < 0.5 { Vec2::new(0.0, -1.0) } else { dir };
        out.push((Handle::Rotate, top + dir * 22.0));
        out
    }

    fn quick_arrows(&self) -> Vec<(usize, Pos2)> {
        let Some(id) = self.hover else { return vec![] };
        if self.tool != Tool::Pointer || !matches!(self.drag, Drag::None) || self.editing.is_some() {
            return vec![];
        }
        let Some(s) = self.pg().shape(id) else { return vec![] };
        if s.is_connector() || s.kind.starts_with("container.") || s.locked || s.w * self.zoom < 24.0 {
            return vec![];
        }
        let b = geometry::page_bounds(s);
        let (tl, br) = (self.w2s([b[0], b[1]]), self.w2s([b[2], b[3]]));
        let c = Pos2::new((tl.x + br.x) / 2.0, (tl.y + br.y) / 2.0);
        let off = 16.0;
        vec![(0, Pos2::new(c.x, tl.y - off)), (1, Pos2::new(br.x + off, c.y)), (2, Pos2::new(c.x, br.y + off)), (3, Pos2::new(tl.x - off, c.y))]
    }

    fn quick_connect(&mut self, from: u64, dir: usize) {
        let Some(src) = self.pg().shape(from).cloned() else { return };
        self.push_undo();
        let gap = 70.0;
        let (dx, dy) = match dir {
            0 => (0.0, -(src.h + gap)),
            1 => (src.w + gap, 0.0),
            2 => (0.0, src.h + gap),
            _ => (-(src.w + gap), 0.0),
        };
        let id = self.doc.alloc_id();
        let mut n = src.clone();
        n.id = id;
        n.x += dx;
        n.y += dy;
        n.group = None;
        n.text = String::new();
        n.comment.clear();
        for d in &mut n.data {
            d.value.clear();
        }
        let cid = self.doc.alloc_id();
        let c = make_connector(cid, End { x: 0.0, y: 0.0, glue: Some(Glue { shape: from, point: None }) }, End { x: 0.0, y: 0.0, glue: Some(Glue { shape: id, point: None }) }, self.default_routing);
        self.pg_mut().shapes.push(n);
        self.pg_mut().shapes.push(c);
        route::refresh(self.pg_mut());
        self.sel = vec![id];
    }

    // ------------------------------------------------------------------
    // Painting
    // ------------------------------------------------------------------

    fn stroke_poly(&self, painter: &egui::Painter, pts: &[Pos2], closed: bool, color: Color32, width: f32, dash: Dash) {
        if pts.len() < 2 || color.a() == 0 {
            return;
        }
        let w = (width * self.zoom).max(0.6);
        if dash == Dash::Solid {
            if closed {
                painter.add(egui::Shape::closed_line(pts.to_vec(), PathStroke::new(w, color)));
            } else {
                painter.add(egui::Shape::line(pts.to_vec(), PathStroke::new(w, color)));
            }
            return;
        }
        let mut v: Vec<P> = pts.iter().map(|p| [p.x, p.y]).collect();
        if closed {
            v.push(v[0]);
        }
        for seg in geometry::dash_polyline(&v, dash.pattern(), w) {
            painter.add(egui::Shape::line(seg.iter().map(|p| Pos2::new(p[0], p[1])).collect(), PathStroke::new(w, color)));
        }
    }

    fn fill_poly(&self, painter: &egui::Painter, pts: &[Pos2], color: Color32) {
        if pts.len() < 3 || color.a() == 0 {
            return;
        }
        let v: Vec<P> = pts.iter().map(|p| [p.x, p.y]).collect();
        let tris = geometry::triangulate(&v);
        let mut mesh = Mesh::default();
        for p in pts {
            mesh.colored_vertex(*p, color);
        }
        for t in tris {
            mesh.add_triangle(t[0], t[1], t[2]);
        }
        painter.add(egui::Shape::mesh(mesh));
    }

    fn texture_for(&mut self, ctx: &egui::Context, s: &Shape) -> Option<egui::TextureId> {
        let data = s.image.as_ref()?;
        let key = data.len() ^ (data.as_bytes().iter().take(64).map(|b| *b as usize).sum::<usize>() << 20);
        if let Some((k, t)) = self.textures.get(&s.id) {
            if *k == key {
                return Some(t.id());
            }
        }
        use base64::Engine;
        let bytes = base64::engine::general_purpose::STANDARD.decode(data).ok()?;
        let img = decode_image_limited(&bytes, 4096)?.to_rgba8();
        let ci = egui::ColorImage::from_rgba_unmultiplied([img.width() as usize, img.height() as usize], img.as_raw());
        let tex = ctx.load_texture(format!("img{}", s.id), ci, egui::TextureOptions::LINEAR);
        let id = tex.id();
        self.textures.insert(s.id, (key, tex));
        Some(id)
    }

    fn paint_text(&self, painter: &egui::Painter, s: &Shape, tb: geometry::TextBox, text: &str, ts: &TextStyle) {
        let size = ts.size * self.zoom;
        if text.trim().is_empty() || size < 2.5 {
            return;
        }
        let font = FontId::new(size, if ts.monospace { FontFamily::Monospace } else { FontFamily::Proportional });
        let color = c32(ts.color);
        let segments: Vec<String> = {
            let mut v = vec![String::new()];
            for l in text.split('\n') {
                if l.trim() == "---" {
                    v.push(String::new());
                } else {
                    let last = v.last_mut().unwrap();
                    if !last.is_empty() {
                        last.push('\n');
                    }
                    last.push_str(l);
                }
            }
            v
        };
        let halign = match ts.halign {
            HAlign::Left => Align::LEFT,
            HAlign::Center => Align::Center,
            HAlign::Right => Align::RIGHT,
        };
        let galleys: Vec<_> = segments
            .iter()
            .map(|seg| {
                let mut job = LayoutJob::default();
                job.halign = halign;
                job.wrap.max_width = (tb.w * self.zoom).max(8.0);
                let fmt = TextFormat {
                    font_id: font.clone(),
                    color,
                    italics: ts.italic,
                    underline: if ts.underline { Stroke::new((size / 14.0).max(0.6), color) } else { Stroke::NONE },
                    ..Default::default()
                };
                job.append(if seg.is_empty() { " " } else { seg }, 0.0, fmt);
                painter.layout_job(job)
            })
            .collect();
        let gap = 6.0 * self.zoom;
        let total: f32 = galleys.iter().map(|g| g.size().y).sum::<f32>() + gap * (galleys.len().saturating_sub(1)) as f32 * 2.0;
        let total_w = total / self.zoom;
        let y0 = match ts.valign {
            VAlign::Top => 2.0,
            VAlign::Middle => (tb.h - total_w) / 2.0,
            VAlign::Bottom => tb.h - total_w - 2.0,
        };
        let ax = match ts.halign {
            HAlign::Left => 0.0,
            HAlign::Center => tb.w / 2.0,
            HAlign::Right => tb.w,
        };
        let tba = tb.angle.to_radians();
        let to_local = |fx: f32, fy: f32| -> P {
            let (dx, dy) = (fx - tb.w / 2.0, fy - tb.h / 2.0);
            let (sn, cs) = tba.sin_cos();
            [tb.x + tb.w / 2.0 + dx * cs - dy * sn, tb.y + tb.h / 2.0 + dx * sn + dy * cs]
        };
        let angle = (s.angle + tb.angle).to_radians();
        let mut y = y0;
        let n = galleys.len();
        for (i, g) in galleys.into_iter().enumerate() {
            let h = g.size().y / self.zoom;
            let local = to_local(ax, y);
            let pos = self.w2s(geometry::to_page(s, local));
            if ts.bold {
                let off = Vec2::new(angle.cos(), angle.sin()) * (size * 0.05).max(0.5);
                painter.add(TextShape::new(pos + off, g.clone(), color).with_angle(angle));
            }
            painter.add(TextShape::new(pos, g, color).with_angle(angle));
            y += h;
            if i + 1 < n {
                y += gap / self.zoom;
                let a = self.w2s(geometry::to_page(s, [0.0, tb.y + y]));
                let b = self.w2s(geometry::to_page(s, [s.w, tb.y + y]));
                painter.line_segment([a, b], Stroke::new((s.style.line_width * self.zoom).max(0.6), c32(s.style.line)));
                y += gap / self.zoom;
            }
        }
    }

    fn paint_shape(&mut self, ctx: &egui::Context, painter: &egui::Painter, idx: usize) {
        let s = self.pg().shapes[idx].clone();
        let st = &s.style;
        if let Some(_c) = &s.connector {
            let (pts, heads) = route::connector_drawing(self.pg(), &s);
            let sp: Vec<Pos2> = pts.iter().map(|p| self.w2s(*p)).collect();
            let col = c32(st.line);
            self.stroke_poly(painter, &sp, false, col, st.line_width, st.dash);
            for (hp, closed, filled) in heads {
                let hs: Vec<Pos2> = hp.iter().map(|p| self.w2s(*p)).collect();
                if closed {
                    self.fill_poly(painter, &hs, if filled { col } else { c32(self.pg().background) });
                }
                self.stroke_poly(painter, &hs, closed, col, st.line_width, Dash::Solid);
            }
            if !s.text.trim().is_empty() {
                let full = route::route(self.pg(), &s);
                let mid = self.w2s(geometry::polyline_midpoint(&full));
                let size = s.text_style.size * self.zoom;
                if size >= 2.5 {
                    let font = FontId::new(size, if s.text_style.monospace { FontFamily::Monospace } else { FontFamily::Proportional });
                    let g = painter.layout(s.text.clone(), font, c32(s.text_style.color), 220.0 * self.zoom);
                    let r = Rect::from_center_size(mid, g.size() + Vec2::splat(4.0));
                    painter.rect_filled(r, CornerRadius::same(2), c32(self.pg().background));
                    painter.galley(r.min + Vec2::splat(2.0), g, c32(s.text_style.color));
                }
            }
            return;
        }
        let geom = geom_of(&s);
        let subs = geometry::outline(geom, &s);
        let tex = if s.image.is_some() { self.texture_for(ctx, &s) } else { None };
        let to_s = |pts: &[P]| -> Vec<Pos2> { pts.iter().map(|p| self.w2s(geometry::to_page(&s, *p))).collect() };
        if st.shadow {
            for sp in subs.iter().filter(|sp| sp.fill && sp.closed) {
                let pts: Vec<Pos2> = to_s(&sp.pts).into_iter().map(|p| p + Vec2::splat(4.0 * self.zoom)).collect();
                self.fill_poly(painter, &pts, Color32::from_black_alpha(55));
            }
        }
        {
            if let Some(tex) = tex {
                let mut mesh = Mesh::with_texture(tex);
                let corners = [[0.0, 0.0], [s.w, 0.0], [s.w, s.h], [0.0, s.h]];
                let uvs = [[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]];
                for (c, uv) in corners.iter().zip(uvs) {
                    mesh.vertices.push(egui::epaint::Vertex { pos: self.w2s(geometry::to_page(&s, *c)), uv: Pos2::new(uv[0], uv[1]), color: Color32::WHITE });
                }
                mesh.add_triangle(0, 1, 2);
                mesh.add_triangle(0, 2, 3);
                painter.add(egui::Shape::mesh(mesh));
            }
        }
        for sp in &subs {
            let pts = to_s(&sp.pts);
            if sp.fill && sp.closed {
                let fill = if sp.shade { crate::export::shade(st.fill) } else { sp.fill_c.unwrap_or(st.fill) };
                self.fill_poly(painter, &pts, c32(fill));
            }
            if sp.stroke {
                self.stroke_poly(painter, &pts, sp.closed, c32(sp.line_c.unwrap_or(st.line)), st.line_width, st.dash);
            }
        }
        let tb = geometry::text_box(geom, &s);
        let editing_this = self.editing.as_ref().map(|e| e.0 == s.id).unwrap_or(false);
        if !editing_this {
            self.paint_text(painter, &s, tb, &s.text, &s.text_style);
        }
        // Shape data shown under the shape.
        if self.pg().show_data {
            let lines: Vec<String> = s.data.iter().filter(|d| !d.value.is_empty()).map(|d| format!("{}: {}", d.label, d.value)).collect();
            if !lines.is_empty() && self.zoom > 0.3 {
                let b = geometry::page_bounds(&s);
                let below = if geometry::label_below(geom) { s.text_style.size * 2.6 } else { 0.0 };
                let p = self.w2s([(b[0] + b[2]) / 2.0, b[3] + below + 2.0]);
                painter.text(p, egui::Align2::CENTER_TOP, lines.join("\n"), FontId::proportional(9.0 * self.zoom), Color32::from_gray(90));
            }
        }
        // Hyperlink and comment markers.
        let tr = self.w2s(geometry::to_page(&s, [s.w, 0.0]));
        let mut mx = tr.x + 2.0;
        if !s.hyperlink.is_empty() {
            painter.text(Pos2::new(mx, tr.y - 2.0), egui::Align2::LEFT_BOTTOM, "🔗", FontId::proportional(11.0), SEL);
            mx += 14.0;
        }
        if !s.comment.is_empty() {
            painter.text(Pos2::new(mx, tr.y - 2.0), egui::Align2::LEFT_BOTTOM, "💬", FontId::proportional(11.0), Color32::from_rgb(0xE6, 0x9A, 0x00));
        }
    }

    fn paint_grid(&self, painter: &egui::Painter, page_rect: Rect) {
        let mut g = self.grid();
        while g * self.zoom < 8.0 {
            g *= 2.0;
        }
        let major = g * 4.0;
        let (pw, ph) = (self.pg().width, self.pg().height);
        let minor_c = Color32::from_rgba_unmultiplied(0, 0, 0, 14);
        let major_c = Color32::from_rgba_unmultiplied(0, 0, 0, 30);
        let clip = page_rect.intersect(painter.clip_rect());
        let w0 = self.s2w(clip.min);
        let w1 = self.s2w(clip.max);
        let mut x = (w0[0] / g).floor().max(0.0) * g;
        while x <= w1[0].min(pw) {
            let sx = self.w2s([x, 0.0]).x;
            let is_major = (x / major).round() * major - x == 0.0 || ((x / major) - (x / major).round()).abs() < 1e-3;
            painter.line_segment([Pos2::new(sx, clip.min.y), Pos2::new(sx, clip.max.y)], Stroke::new(1.0, if is_major { major_c } else { minor_c }));
            x += g;
        }
        let mut y = (w0[1] / g).floor().max(0.0) * g;
        while y <= w1[1].min(ph) {
            let sy = self.w2s([0.0, y]).y;
            let is_major = ((y / major) - (y / major).round()).abs() < 1e-3;
            painter.line_segment([Pos2::new(clip.min.x, sy), Pos2::new(clip.max.x, sy)], Stroke::new(1.0, if is_major { major_c } else { minor_c }));
            y += g;
        }
    }

    fn paint_rulers(&self, painter: &egui::Painter, full: Rect, mouse: Option<Pos2>) {
        let bg = if self.dark { Color32::from_gray(45) } else { Color32::from_gray(238) };
        let fg = if self.dark { Color32::from_gray(190) } else { Color32::from_gray(80) };
        let top = Rect::from_min_max(full.min, Pos2::new(full.max.x, full.min.y + RULER));
        let left = Rect::from_min_max(full.min, Pos2::new(full.min.x + RULER, full.max.y));
        painter.rect_filled(top, CornerRadius::ZERO, bg);
        painter.rect_filled(left, CornerRadius::ZERO, bg);
        let unit = self.unit_factor();
        let steps: &[f32] = if self.units_mm { &[1.0, 2.0, 5.0, 10.0, 20.0, 50.0, 100.0, 200.0, 500.0, 1000.0] } else { &[0.125, 0.25, 0.5, 1.0, 2.0, 5.0, 10.0, 20.0] };
        let label_step = steps.iter().copied().find(|s| s * unit * self.zoom >= 60.0).unwrap_or(1000.0);
        let tick = steps.iter().copied().find(|s| s * unit * self.zoom >= 7.0).unwrap_or(label_step);
        let font = FontId::proportional(9.0);
        // Horizontal.
        let w0 = self.s2w(Pos2::new(self.canvas_rect.min.x, 0.0))[0] / unit;
        let w1 = self.s2w(Pos2::new(full.max.x, 0.0))[0] / unit;
        let mut v = (w0 / tick).floor() * tick;
        while v <= w1 {
            let x = self.w2s([v * unit, 0.0]).x;
            if x > self.canvas_rect.min.x {
                let major = ((v / label_step) - (v / label_step).round()).abs() < 1e-4;
                let len = if major { RULER } else if ((v / (label_step / 2.0)) - (v / (label_step / 2.0)).round()).abs() < 1e-4 { 8.0 } else { 4.0 };
                painter.line_segment([Pos2::new(x, top.max.y - len), Pos2::new(x, top.max.y)], Stroke::new(1.0, fg));
                if major {
                    painter.text(Pos2::new(x + 2.0, top.min.y + 1.0), egui::Align2::LEFT_TOP, format!("{}", v.round() as i64), font.clone(), fg);
                }
            }
            v += tick;
        }
        // Vertical.
        let h0 = self.s2w(Pos2::new(0.0, self.canvas_rect.min.y))[1] / unit;
        let h1 = self.s2w(Pos2::new(0.0, full.max.y))[1] / unit;
        let mut v = (h0 / tick).floor() * tick;
        while v <= h1 {
            let y = self.w2s([0.0, v * unit]).y;
            if y > self.canvas_rect.min.y {
                let major = ((v / label_step) - (v / label_step).round()).abs() < 1e-4;
                let len = if major { RULER } else if ((v / (label_step / 2.0)) - (v / (label_step / 2.0)).round()).abs() < 1e-4 { 8.0 } else { 4.0 };
                painter.line_segment([Pos2::new(left.max.x - len, y), Pos2::new(left.max.x, y)], Stroke::new(1.0, fg));
                if major {
                    painter.text(Pos2::new(left.min.x + 1.0, y + 2.0), egui::Align2::LEFT_TOP, format!("{}", v.round() as i64), font.clone(), fg);
                }
            }
            v += tick;
        }
        if let Some(m) = mouse {
            painter.line_segment([Pos2::new(m.x, top.min.y), Pos2::new(m.x, top.max.y)], Stroke::new(1.0, SEL));
            painter.line_segment([Pos2::new(left.min.x, m.y), Pos2::new(left.max.x, m.y)], Stroke::new(1.0, SEL));
        }
        painter.rect_filled(Rect::from_min_size(full.min, Vec2::splat(RULER)), CornerRadius::ZERO, bg);
        painter.text(full.min + Vec2::new(3.0, 4.0), egui::Align2::LEFT_TOP, self.unit_name(), font, fg);
    }

    // ------------------------------------------------------------------
    // Main canvas
    // ------------------------------------------------------------------

    pub fn canvas(&mut self, ui: &mut egui::Ui) {
        let ctx = ui.ctx().clone();
        let (full, resp) = ui.allocate_exact_size(ui.available_size(), Sense::click_and_drag());
        let ruler = if self.show_rulers { RULER } else { 0.0 };
        let area = Rect::from_min_max(full.min + Vec2::splat(ruler), full.max);
        self.canvas_rect = area;
        if self.fit_pending && area.width() > 50.0 {
            self.fit_page();
            self.fit_pending = false;
        }
        if self.scroll_to_selection {
            self.scroll_to_selection = false;
            if let Some(s) = self.first_selected() {
                let (cx, cy) = s.center();
                let c = area.center();
                self.pan = Vec2::new(c.x - area.min.x - cx * self.zoom, c.y - area.min.y - cy * self.zoom);
            }
        }
        route::refresh(self.pg_mut());
        let painter = ui.painter_at(full);
        let mouse = ui.input(|i| i.pointer.hover_pos()).filter(|p| area.contains(*p));
        let mw = mouse.map(|m| self.s2w(m));

        // ---- zoom / scroll ----
        if resp.hovered() || mouse.is_some() {
            let (zd, scroll, mods) = ui.input(|i| (i.zoom_delta(), i.smooth_scroll_delta, i.modifiers));
            if (zd - 1.0).abs() > 1e-4 {
                if let Some(m) = mouse {
                    self.set_zoom_about(self.zoom * zd, m);
                }
            } else if scroll != Vec2::ZERO {
                if mods.shift && scroll.x == 0.0 {
                    self.pan.x += scroll.y;
                } else {
                    self.pan += scroll;
                }
            }
        }

        // ---- background, page, grid ----
        painter.rect_filled(area, CornerRadius::ZERO, if self.dark { Color32::from_gray(32) } else { Color32::from_rgb(0xD9, 0xDD, 0xE3) });
        let page_rect = Rect::from_min_max(self.w2s([0.0, 0.0]), self.w2s([self.pg().width, self.pg().height]));
        painter.rect_filled(page_rect.translate(Vec2::splat(4.0)), CornerRadius::ZERO, Color32::from_black_alpha(40));
        let bg = self.pg().background;
        painter.rect_filled(page_rect, CornerRadius::ZERO, if bg.is_none() { Color32::WHITE } else { c32(bg) });
        if self.show_grid {
            self.paint_grid(&painter, page_rect);
        }

        // ---- shapes ----
        let n = self.pg().shapes.len();
        for i in 0..n {
            let (visible, id) = {
                let s = &self.pg().shapes[i];
                (self.pg().layer_visible(s.layer), s.id)
            };
            if visible {
                self.paint_shape(&ctx, &painter, i);
            }
            let _ = id;
        }

        // ---- hover state ----
        if matches!(self.drag, Drag::None) {
            let new = mw.and_then(|p| self.shape_at(p, None, true));
            // Keep the previous hover while the pointer is in the quick-connect margin around it.
            let keep = match (new, self.hover, mouse) {
                (None, Some(old), Some(m)) => self.pg().shape(old).map(|s| {
                    let b = geometry::page_bounds(s);
                    Rect::from_min_max(self.w2s([b[0], b[1]]), self.w2s([b[2], b[3]])).expand(26.0).contains(m)
                }).unwrap_or(false),
                _ => false,
            };
            if !keep {
                self.hover = new;
            }
        }

        // ---- overlays ----
        // Connection points of the hovered shape / drop target.
        let show_cp_for: Vec<u64> = match (&self.drag, self.tool) {
            (Drag::ConnEnd { .. }, _) => self.drop_target.map(|d| vec![d.0]).unwrap_or_default(),
            (Drag::None, Tool::Pointer | Tool::Connector) => self.hover.into_iter().collect(),
            _ => vec![],
        };
        for id in show_cp_for {
            if let Some(s) = self.pg().shape(id) {
                let highlight = matches!(self.drag, Drag::ConnEnd { .. });
                if highlight {
                    let b = geometry::page_bounds(s);
                    painter.rect_stroke(Rect::from_min_max(self.w2s([b[0], b[1]]), self.w2s([b[2], b[3]])).expand(3.0), CornerRadius::same(2), Stroke::new(2.0, GLUE), StrokeKind::Outside);
                }
                for (i, cp) in route::page_conn_points(s).into_iter().enumerate() {
                    let p = self.w2s(cp);
                    let active = self.drop_target == Some((id, Some(i)));
                    let col = if active { GLUE } else { SEL };
                    let r = if active { 5.0 } else { 3.5 };
                    painter.line_segment([p - Vec2::splat(r), p + Vec2::splat(r)], Stroke::new(1.6, col));
                    painter.line_segment([p + Vec2::new(-r, r), p + Vec2::new(r, -r)], Stroke::new(1.6, col));
                }
            }
        }
        // Selection outlines.
        let selected: Vec<Shape> = self.expand_groups(&self.sel.clone()).iter().filter_map(|id| self.pg().shape(*id).cloned()).collect();
        for s in &selected {
            if s.is_connector() {
                let pts: Vec<Pos2> = route::route(self.pg(), s).iter().map(|p| self.w2s(*p)).collect();
                self.stroke_poly(&painter, &pts, false, Color32::from_rgba_unmultiplied(0x1E, 0x88, 0xE5, 90), s.style.line_width + 4.0 / self.zoom, Dash::Solid);
            } else {
                let c: Vec<Pos2> = [[0.0, 0.0], [s.w, 0.0], [s.w, s.h], [0.0, s.h]].iter().map(|p| self.w2s(geometry::to_page(s, *p))).collect();
                let v: Vec<P> = c.iter().chain(std::iter::once(&c[0])).map(|p| [p.x, p.y]).collect();
                for seg in geometry::dash_polyline(&v, &[4.0, 3.0], 1.0) {
                    painter.add(egui::Shape::line(seg.iter().map(|p| Pos2::new(p[0], p[1])).collect(), Stroke::new(1.0, SEL)));
                }
                if s.locked {
                    painter.text(c[0] + Vec2::new(-2.0, -2.0), egui::Align2::RIGHT_BOTTOM, "🔒", FontId::proportional(11.0), SEL);
                }
            }
        }
        // Group outline.
        if selected.len() > 1 {
            let mut b = [f32::MAX, f32::MAX, f32::MIN, f32::MIN];
            for s in &selected {
                let sb = geometry::page_bounds(s);
                b = [b[0].min(sb[0]), b[1].min(sb[1]), b[2].max(sb[2]), b[3].max(sb[3])];
            }
            painter.rect_stroke(Rect::from_min_max(self.w2s([b[0], b[1]]), self.w2s([b[2], b[3]])).expand(4.0), CornerRadius::ZERO, Stroke::new(1.0, SEL), StrokeKind::Outside);
        }
        let handles = self.handle_positions();
        for (h, p) in &handles {
            match h {
                Handle::Resize(_) => {
                    let r = Rect::from_center_size(*p, Vec2::splat(8.0));
                    painter.rect_filled(r, CornerRadius::same(1), Color32::WHITE);
                    painter.rect_stroke(r, CornerRadius::same(1), Stroke::new(1.2, SEL), StrokeKind::Middle);
                }
                Handle::Rotate => {
                    painter.circle_filled(*p, 5.0, Color32::WHITE);
                    painter.circle_stroke(*p, 5.0, Stroke::new(1.2, SEL));
                    painter.text(*p, egui::Align2::CENTER_CENTER, "↻", FontId::proportional(9.0), SEL);
                }
                Handle::ConnEnd(which) => {
                    let glued = self.first_selected().and_then(|s| s.connector.as_ref()).map(|c| if *which == 0 { c.start.glue.is_some() } else { c.end.glue.is_some() }).unwrap_or(false);
                    let r = Rect::from_center_size(*p, Vec2::splat(9.0));
                    painter.rect_filled(r, CornerRadius::same(1), if glued { GLUE } else { Color32::WHITE });
                    painter.rect_stroke(r, CornerRadius::same(1), Stroke::new(1.2, if glued { Color32::from_rgb(0x1B, 0x5E, 0x20) } else { SEL }), StrokeKind::Middle);
                }
                Handle::Bend => {
                    painter.circle_filled(*p, 4.5, Color32::from_rgb(0xFF, 0xC1, 0x07));
                    painter.circle_stroke(*p, 4.5, Stroke::new(1.0, Color32::from_rgb(0x8D, 0x6E, 0x00)));
                }
            }
        }
        let arrows = self.quick_arrows();
        for (dir, p) in &arrows {
            let (a, b, c) = match dir {
                0 => (Vec2::new(0.0, -6.0), Vec2::new(-6.0, 4.0), Vec2::new(6.0, 4.0)),
                1 => (Vec2::new(6.0, 0.0), Vec2::new(-4.0, -6.0), Vec2::new(-4.0, 6.0)),
                2 => (Vec2::new(0.0, 6.0), Vec2::new(-6.0, -4.0), Vec2::new(6.0, -4.0)),
                _ => (Vec2::new(-6.0, 0.0), Vec2::new(4.0, -6.0), Vec2::new(4.0, 6.0)),
            };
            let hot = mouse.map(|m| m.distance(*p) < 9.0).unwrap_or(false);
            painter.add(egui::Shape::convex_polygon(vec![*p + a, *p + b, *p + c], if hot { SEL } else { Color32::from_rgba_unmultiplied(0x1E, 0x88, 0xE5, 110) }, Stroke::NONE));
        }
        // Alignment guides, rubber band, drawing preview.
        for (vertical, v) in &self.guide_lines {
            if *vertical {
                let x = self.w2s([*v, 0.0]).x;
                painter.line_segment([Pos2::new(x, area.min.y), Pos2::new(x, area.max.y)], Stroke::new(1.0, Color32::from_rgb(0xE9, 0x1E, 0x63)));
            } else {
                let y = self.w2s([0.0, *v]).y;
                painter.line_segment([Pos2::new(area.min.x, y), Pos2::new(area.max.x, y)], Stroke::new(1.0, Color32::from_rgb(0xE9, 0x1E, 0x63)));
            }
        }
        if let Some([a, b]) = self.rubber {
            let r = Rect::from_two_pos(self.w2s(a), self.w2s(b));
            painter.rect_filled(r, CornerRadius::ZERO, Color32::from_rgba_unmultiplied(0x1E, 0x88, 0xE5, 25));
            painter.rect_stroke(r, CornerRadius::ZERO, Stroke::new(1.0, SEL), StrokeKind::Middle);
            if self.tool == Tool::Ellipse {
                painter.add(egui::Shape::ellipse_stroke(r.center(), r.size() / 2.0, Stroke::new(1.0, SEL)));
            }
        }
        if let Drag::Pencil { pts } = &self.drag {
            let sp: Vec<Pos2> = pts.iter().map(|p| self.w2s(*p)).collect();
            painter.add(egui::Shape::line(sp, Stroke::new(1.5, SEL)));
        }
        if self.show_rulers {
            self.paint_rulers(&painter, full, mouse);
        }

        // ---- interaction ----
        self.interact(&ctx, &resp, area, &handles, &arrows);

        // ---- drops from the shapes panel ----
        if let Some(item) = resp.dnd_release_payload::<StencilItem>() {
            if let Some(m) = ui.input(|i| i.pointer.interact_pos()) {
                let p = self.s2w(m);
                match &*item {
                    StencilItem::Builtin(k) => self.add_shape_from_master(k, p),
                    StencilItem::User(a, b) => self.add_user_master(*a, *b, p),
                }
            }
        }
        if let Some(item) = resp.dnd_hover_payload::<StencilItem>() {
            if let (Some(m), StencilItem::Builtin(k)) = (mouse, &*item) {
                if let Some(mm) = stencils::master(k) {
                    let r = Rect::from_center_size(m, Vec2::new(mm.w, mm.h) * self.zoom);
                    painter.rect_stroke(r, CornerRadius::ZERO, Stroke::new(1.0, SEL), StrokeKind::Middle);
                }
            }
        }

        // ---- context menu ----
        if resp.secondary_clicked() {
            if let Some(p) = mw {
                if let Some(id) = self.shape_at(p, None, false) {
                    if !self.sel.contains(&id) {
                        self.sel = self.expand_groups(&[id]);
                    }
                } else {
                    self.sel.clear();
                }
            }
        }
        let ctx_pos = mw.unwrap_or([0.0, 0.0]);
        resp.context_menu(|ui| self.context_menu(ui, ctx_pos));

        // ---- tooltip for comments / hyperlinks ----
        if let Some(id) = self.hover {
            if let Some(s) = self.pg().shape(id) {
                let mut tip = String::new();
                if !s.comment.is_empty() {
                    tip.push_str(&format!("Comment: {}", s.comment));
                }
                if !s.hyperlink.is_empty() {
                    if !tip.is_empty() {
                        tip.push('\n');
                    }
                    tip.push_str(&format!("Ctrl+click to open {}", s.hyperlink));
                }
                if !tip.is_empty() && matches!(self.drag, Drag::None) {
                    resp.clone().on_hover_text_at_pointer(tip);
                }
            }
        }

        // ---- inline text editor ----
        self.text_editor(&ctx);

        // Cursor feedback.
        if mouse.is_some() {
            let icon = match (&self.drag, self.tool) {
                (Drag::Pan { .. }, _) => egui::CursorIcon::Grabbing,
                (Drag::Move { .. }, _) => egui::CursorIcon::Move,
                (_, Tool::Pointer) => {
                    if handles.iter().any(|(_, p)| mouse.map(|m| m.distance(*p) < 7.0).unwrap_or(false)) {
                        egui::CursorIcon::Crosshair
                    } else if self.hover.is_some() {
                        egui::CursorIcon::Move
                    } else {
                        egui::CursorIcon::Default
                    }
                }
                (_, Tool::Text) => egui::CursorIcon::Text,
                _ => egui::CursorIcon::Crosshair,
            };
            ctx.set_cursor_icon(icon);
        }
    }

    fn snap_p(&self, p: P) -> P {
        if !self.snap {
            return p;
        }
        let g = self.grid();
        [(p[0] / g).round() * g, (p[1] / g).round() * g]
    }

    fn interact(&mut self, ctx: &egui::Context, resp: &egui::Response, area: Rect, handles: &[(Handle, Pos2)], arrows: &[(usize, Pos2)]) {
        let mods = ctx.input(|i| i.modifiers);
        let pointer = ctx.input(|i| i.pointer.clone());
        let Some(cur) = pointer.interact_pos().or(pointer.hover_pos()) else { return };
        let mw = self.s2w(cur);
        let space = ctx.input(|i| i.key_down(egui::Key::Space)) && !ctx.text_edit_focused();

        // Commit text editing when clicking elsewhere on the canvas.
        if self.editing.is_some() && (resp.clicked() || resp.drag_started()) {
            self.commit_text();
        }

        // ---------- drag start ----------
        if resp.drag_started() {
            let origin = pointer.press_origin().unwrap_or(cur);
            let ow = self.s2w(origin);
            if pointer.middle_down() || pointer.secondary_down() || space {
                self.drag = Drag::Pan { start_pan: self.pan };
            } else if area.contains(origin) {
                self.start_drag(ow, origin, mods, handles);
            }
        }

        // ---------- dragging ----------
        if resp.dragged() {
            let delta_screen = pointer.press_origin().map(|o| cur - o).unwrap_or_default();
            self.update_drag(mw, cur, delta_screen, mods);
        }

        // ---------- drag end ----------
        if resp.drag_stopped() {
            self.end_drag(mw, mods);
        }

        // ---------- clicks ----------
        if resp.clicked() {
            if let Some((dir, _)) = arrows.iter().find(|(_, p)| p.distance(cur) < 9.0) {
                if let Some(h) = self.hover {
                    self.quick_connect(h, *dir);
                    return;
                }
            }
            let hit = self.shape_at(mw, None, false);
            match self.tool {
                Tool::Text => {
                    if let Some(id) = hit {
                        self.sel = vec![id];
                        self.begin_edit(id, false);
                    } else {
                        self.push_undo();
                        let id = self.doc.alloc_id();
                        let mut s = make_shape("basic.text", id, mw[0], mw[1]);
                        s.text.clear();
                        s.layer = self.pg().active_layer;
                        self.pg_mut().shapes.push(s);
                        self.sel = vec![id];
                        self.begin_edit(id, true);
                    }
                }
                _ => {
                    if let Some(id) = hit {
                        if mods.command {
                            if let Some(link) = self.pg().shape(id).map(|s| s.hyperlink.clone()).filter(|l| !l.is_empty()) {
                                match safe_link(&link) {
                                    Some(url) => self.pending_link = Some(url),
                                    None => self.set_status("Only web (http/https) and email links can be opened from a drawing"),
                                }
                                return;
                            }
                        }
                        if let Some((st, ts)) = self.format_painter.take() {
                            self.push_undo();
                            for gid in self.expand_groups(&[id]) {
                                if let Some(s) = self.pg_mut().shape_mut(gid) {
                                    s.style = st.clone();
                                    s.text_style = ts.clone();
                                }
                            }
                            self.set_status("Format applied");
                            return;
                        }
                        let ids = self.expand_groups(&[id]);
                        if mods.shift || mods.command {
                            if self.sel.contains(&id) {
                                self.sel.retain(|x| !ids.contains(x));
                            } else {
                                self.sel.extend(ids);
                            }
                        } else {
                            self.sel = ids;
                        }
                    } else if !(mods.shift || mods.command) {
                        self.sel.clear();
                        self.format_painter = None;
                    }
                }
            }
        }
        if resp.double_clicked() {
            if let Some(id) = self.shape_at(mw, None, false) {
                self.sel = vec![id];
                self.begin_edit(id, false);
            }
        }
    }

    fn start_drag(&mut self, ow: P, origin: Pos2, mods: egui::Modifiers, handles: &[(Handle, Pos2)]) {
        // Handles first.
        if self.tool == Tool::Pointer {
            if let Some((h, _)) = handles.iter().find(|(_, p)| p.distance(origin) < 7.0) {
                let id = self.sel[0];
                self.push_undo();
                self.drag = match h {
                    Handle::Resize(i) => Drag::Resize { id, handle: *i, orig: Box::new(self.pg().shape(id).unwrap().clone()) },
                    Handle::Rotate => Drag::Rotate { id },
                    Handle::ConnEnd(w) => Drag::ConnEnd { id, which: *w },
                    Handle::Bend => Drag::Bend { id, start: ow, orig: self.pg().shape(id).and_then(|s| s.connector.as_ref()).map(|c| c.bend).unwrap_or(0.0) },
                };
                return;
            }
        }
        match self.tool {
            Tool::Pointer | Tool::Connector => {
                // Drag from a connection point creates a connector.
                let cp = if self.glue { self.conn_point_near(ow, None, 5.0) } else { None };
                let hit = self.shape_at(ow, None, false);
                if self.tool == Tool::Connector || cp.is_some() {
                    {
                        self.push_undo();
                        let start = match cp {
                            Some((sid, i, p)) => End { x: p[0], y: p[1], glue: Some(Glue { shape: sid, point: Some(i) }) },
                            None => match self.shape_at(ow, None, true) {
                                Some(sid) if self.glue => End { x: ow[0], y: ow[1], glue: Some(Glue { shape: sid, point: None }) },
                                _ => {
                                    let p = self.snap_p(ow);
                                    End::free(p[0], p[1])
                                }
                            },
                        };
                        let id = self.doc.alloc_id();
                        let mut c = make_connector(id, start, End::free(ow[0], ow[1]), self.default_routing);
                        c.layer = self.pg().active_layer;
                        self.pg_mut().shapes.push(c);
                        self.sel = vec![id];
                        self.drag = Drag::ConnEnd { id, which: 1 };
                        return;
                    }
                }
                if self.tool == Tool::Connector {
                    return;
                }
                match hit {
                    Some(id) => {
                        if !self.sel.contains(&id) {
                            let ids = self.expand_groups(&[id]);
                            if mods.shift || mods.command {
                                self.sel.extend(ids);
                            } else {
                                self.sel = ids;
                            }
                        }
                        self.begin_move(ow);
                    }
                    None => {
                        if !(mods.shift || mods.command) {
                            self.sel.clear();
                        }
                        self.drag = Drag::Rubber { start: ow };
                    }
                }
            }
            Tool::Rect | Tool::Ellipse | Tool::Text => {
                let p = self.snap_p(ow);
                self.drag = Drag::Draw { start: p };
            }
            Tool::Line => {
                self.push_undo();
                let p = self.snap_p(ow);
                let id = self.doc.alloc_id();
                let mut c = make_connector(id, End::free(p[0], p[1]), End::free(p[0], p[1]), Routing::Straight);
                if let Some(cd) = &mut c.connector {
                    cd.arrow_end = Arrow::None;
                }
                c.layer = self.pg().active_layer;
                self.pg_mut().shapes.push(c);
                self.sel = vec![id];
                self.drag = Drag::ConnEnd { id, which: 1 };
            }
            Tool::Pencil => self.drag = Drag::Pencil { pts: vec![ow] },
        }
    }

    fn begin_move(&mut self, ow: P) {
        let mut ids = self.expand_groups(&self.sel.clone());
        // Containers carry the shapes inside them.
        let containers: Vec<[f32; 4]> = ids.iter().filter_map(|id| self.pg().shape(*id)).filter(|s| s.kind.starts_with("container.") || s.kind == "bpmn.pool").map(geometry::page_bounds).collect();
        if !containers.is_empty() {
            for s in &self.pg().shapes {
                if s.is_connector() || ids.contains(&s.id) {
                    continue;
                }
                let b = geometry::page_bounds(s);
                if containers.iter().any(|c| b[0] >= c[0] && b[1] >= c[1] && b[2] <= c[2] && b[3] <= c[3]) {
                    ids.push(s.id);
                }
            }
        }
        let pg = self.pg();
        let orig: Vec<(u64, f32, f32)> = ids.iter().filter_map(|id| pg.shape(*id)).filter(|s| !s.locked && !s.is_connector()).map(|s| (s.id, s.x, s.y)).collect();
        let ends: Vec<(u64, End, End)> = ids.iter().filter_map(|id| pg.shape(*id)).filter_map(|s| s.connector.as_ref().map(|c| (s.id, c.start, c.end))).collect();
        if orig.is_empty() && ends.is_empty() {
            return;
        }
        self.push_undo();
        self.drag = Drag::Move { start: ow, orig, ends };
    }

    fn update_drag(&mut self, mw: P, cur: Pos2, delta_screen: Vec2, mods: egui::Modifiers) {
        let drag = self.drag.clone();
        match drag {
            Drag::None => {}
            Drag::Pan { start_pan } => self.pan = start_pan + delta_screen,
            Drag::Move { start, orig, ends } => {
                let mut dx = mw[0] - start[0];
                let mut dy = mw[1] - start[1];
                if mods.shift {
                    if dx.abs() > dy.abs() {
                        dy = 0.0;
                    } else {
                        dx = 0.0;
                    }
                }
                // Bounds of what is moving, at its original position.
                let moving: std::collections::HashSet<u64> = orig.iter().map(|o| o.0).collect();
                let mut b = [f32::MAX, f32::MAX, f32::MIN, f32::MIN];
                for (id, ox, oy) in &orig {
                    if let Some(s) = self.pg().shape(*id) {
                        let mut t = s.clone();
                        t.x = *ox;
                        t.y = *oy;
                        let sb = geometry::page_bounds(&t);
                        b = [b[0].min(sb[0]), b[1].min(sb[1]), b[2].max(sb[2]), b[3].max(sb[3])];
                    }
                }
                self.guide_lines.clear();
                if !orig.is_empty() && !mods.alt {
                    let tol = 6.0 / self.zoom;
                    let mut snapped_x = false;
                    let mut snapped_y = false;
                    if self.guides {
                        let others: Vec<[f32; 4]> = self.pg().shapes.iter().filter(|s| !moving.contains(&s.id) && !s.is_connector() && self.pg().layer_visible(s.layer)).map(geometry::page_bounds).collect();
                        let xs = [b[0] + dx, (b[0] + b[2]) / 2.0 + dx, b[2] + dx];
                        let ys = [b[1] + dy, (b[1] + b[3]) / 2.0 + dy, b[3] + dy];
                        let mut bestx: Option<(f32, f32)> = None;
                        let mut besty: Option<(f32, f32)> = None;
                        for o in &others {
                            for ox in [o[0], (o[0] + o[2]) / 2.0, o[2]] {
                                for x in xs {
                                    let d = ox - x;
                                    if d.abs() < tol && bestx.map(|bx| d.abs() < bx.0.abs()).unwrap_or(true) {
                                        bestx = Some((d, ox));
                                    }
                                }
                            }
                            for oy in [o[1], (o[1] + o[3]) / 2.0, o[3]] {
                                for y in ys {
                                    let d = oy - y;
                                    if d.abs() < tol && besty.map(|by| d.abs() < by.0.abs()).unwrap_or(true) {
                                        besty = Some((d, oy));
                                    }
                                }
                            }
                        }
                        if let Some((d, line)) = bestx {
                            dx += d;
                            snapped_x = true;
                            self.guide_lines.push((true, line));
                        }
                        if let Some((d, line)) = besty {
                            dy += d;
                            snapped_y = true;
                            self.guide_lines.push((false, line));
                        }
                    }
                    if self.snap {
                        let g = self.grid();
                        if !snapped_x {
                            dx = ((b[0] + dx) / g).round() * g - b[0];
                        }
                        if !snapped_y {
                            dy = ((b[1] + dy) / g).round() * g - b[1];
                        }
                    }
                }
                for (id, ox, oy) in &orig {
                    if let Some(s) = self.pg_mut().shape_mut(*id) {
                        s.x = ox + dx;
                        s.y = oy + dy;
                    }
                }
                for (id, s0, e0) in &ends {
                    if let Some(c) = self.pg_mut().shape_mut(*id).and_then(|s| s.connector.as_mut()) {
                        if s0.glue.is_none() {
                            c.start.x = s0.x + dx;
                            c.start.y = s0.y + dy;
                        }
                        if e0.glue.is_none() {
                            c.end.x = e0.x + dx;
                            c.end.y = e0.y + dy;
                        }
                    }
                }
            }
            Drag::Resize { id, handle, orig } => {
                let l = geometry::to_local(&orig, mw);
                let (mut x0, mut y0, mut x1, mut y1) = (0.0f32, 0.0f32, orig.w, orig.h);
                match handle {
                    0 => {
                        x0 = l[0];
                        y0 = l[1];
                    }
                    1 => y0 = l[1],
                    2 => {
                        x1 = l[0];
                        y0 = l[1];
                    }
                    3 => x1 = l[0],
                    4 => {
                        x1 = l[0];
                        y1 = l[1];
                    }
                    5 => y1 = l[1],
                    6 => {
                        x0 = l[0];
                        y1 = l[1];
                    }
                    _ => x0 = l[0],
                }
                if self.snap && orig.angle == 0.0 && !mods.alt {
                    let g = self.grid();
                    let sn = |v: f32, base: f32| ((v + base) / g).round() * g - base;
                    if matches!(handle, 0 | 6 | 7) {
                        x0 = sn(x0, orig.x);
                    }
                    if matches!(handle, 2 | 3 | 4) {
                        x1 = sn(x1, orig.x);
                    }
                    if matches!(handle, 0 | 1 | 2) {
                        y0 = sn(y0, orig.y);
                    }
                    if matches!(handle, 4 | 5 | 6) {
                        y1 = sn(y1, orig.y);
                    }
                }
                let min = 4.0;
                if x1 - x0 < min {
                    if matches!(handle, 0 | 6 | 7) {
                        x0 = x1 - min;
                    } else {
                        x1 = x0 + min;
                    }
                }
                if y1 - y0 < min {
                    if matches!(handle, 0 | 1 | 2) {
                        y0 = y1 - min;
                    } else {
                        y1 = y0 + min;
                    }
                }
                // Keep proportions with Shift on corner handles.
                if mods.shift && matches!(handle, 0 | 2 | 4 | 6) {
                    let ratio = orig.w / orig.h.max(0.01);
                    let (w, h) = (x1 - x0, y1 - y0);
                    let (nw, nh) = if w / h > ratio { (h * ratio, h) } else { (w, w / ratio) };
                    if matches!(handle, 0 | 6) {
                        x0 = x1 - nw;
                    } else {
                        x1 = x0 + nw;
                    }
                    if matches!(handle, 0 | 2) {
                        y0 = y1 - nh;
                    } else {
                        y1 = y0 + nh;
                    }
                }
                let nc = geometry::to_page(&orig, [(x0 + x1) / 2.0, (y0 + y1) / 2.0]);
                if let Some(s) = self.pg_mut().shape_mut(id) {
                    s.w = x1 - x0;
                    s.h = y1 - y0;
                    s.x = nc[0] - s.w / 2.0;
                    s.y = nc[1] - s.h / 2.0;
                }
            }
            Drag::Rotate { id } => {
                if let Some(s) = self.pg_mut().shape_mut(id) {
                    let (cx, cy) = s.center();
                    let mut a = (mw[1] - cy).atan2(mw[0] - cx).to_degrees() + 90.0;
                    if mods.shift || !mods.alt {
                        let step = if mods.shift { 15.0 } else { 1.0 };
                        a = (a / step).round() * step;
                    }
                    a = ((a % 360.0) + 360.0) % 360.0;
                    s.angle = if a > 180.0 { a - 360.0 } else { a };
                }
            }
            Drag::ConnEnd { id, which } => {
                let cp = if self.glue && !mods.alt { self.conn_point_near(mw, Some(id), 10.0) } else { None };
                let end = match cp {
                    Some((sid, i, p)) => {
                        self.drop_target = Some((sid, Some(i)));
                        End { x: p[0], y: p[1], glue: Some(Glue { shape: sid, point: Some(i) }) }
                    }
                    None => match self.shape_at(mw, Some(id), true).filter(|_| self.glue && !mods.alt) {
                        Some(sid) => {
                            self.drop_target = Some((sid, None));
                            End { x: mw[0], y: mw[1], glue: Some(Glue { shape: sid, point: None }) }
                        }
                        None => {
                            self.drop_target = None;
                            let p = self.snap_p(mw);
                            End::free(p[0], p[1])
                        }
                    },
                };
                // Do not glue both ends to the same point of the same shape.
                if let Some(c) = self.pg_mut().shape_mut(id).and_then(|s| s.connector.as_mut()) {
                    if which == 0 {
                        c.start = end;
                    } else {
                        c.end = end;
                    }
                }
                let _ = cur;
            }
            Drag::Bend { id, start, orig } => {
                let pts = self.pg().shape(id).map(|s| route::route(self.pg(), s)).unwrap_or_default();
                if pts.len() >= 4 {
                    let i = (pts.len() - 1) / 2;
                    let vertical = (pts[i][0] - pts[i + 1][0]).abs() < 0.01;
                    let d = if vertical { mw[0] - start[0] } else { mw[1] - start[1] };
                    if let Some(c) = self.pg_mut().shape_mut(id).and_then(|s| s.connector.as_mut()) {
                        c.bend = orig + d;
                    }
                }
            }
            Drag::Rubber { start } => self.rubber = Some([start, mw]),
            Drag::Draw { start } => self.rubber = Some([start, self.snap_p(mw)]),
            Drag::Pencil { mut pts } => {
                if pts.last().map(|l| geometry::dist(*l, mw) > 2.0 / self.zoom).unwrap_or(true) {
                    pts.push(mw);
                }
                self.drag = Drag::Pencil { pts };
            }
        }
    }

    fn end_drag(&mut self, mw: P, mods: egui::Modifiers) {
        let drag = std::mem::replace(&mut self.drag, Drag::None);
        match drag {
            Drag::Rubber { start } => {
                let (x0, y0, x1, y1) = (start[0].min(mw[0]), start[1].min(mw[1]), start[0].max(mw[0]), start[1].max(mw[1]));
                let hits: Vec<u64> = self
                    .pg()
                    .shapes
                    .iter()
                    .filter(|s| self.selectable(s))
                    .filter(|s| {
                        let b = geometry::page_bounds(s);
                        b[0] >= x0 && b[1] >= y0 && b[2] <= x1 && b[3] <= y1
                    })
                    .map(|s| s.id)
                    .collect();
                let hits = self.expand_groups(&hits);
                if mods.shift || mods.command {
                    for h in hits {
                        if !self.sel.contains(&h) {
                            self.sel.push(h);
                        }
                    }
                } else {
                    self.sel = hits;
                }
            }
            Drag::Draw { start } => {
                let end = self.snap_p(mw);
                let (x0, y0, x1, y1) = (start[0].min(end[0]), start[1].min(end[1]), start[0].max(end[0]), start[1].max(end[1]));
                let key = match self.tool {
                    Tool::Ellipse => "basic.ellipse",
                    Tool::Text => "basic.text",
                    _ => "basic.rectangle",
                };
                self.push_undo();
                let id = self.doc.alloc_id();
                let mut s = make_shape(key, id, (x0 + x1) / 2.0, (y0 + y1) / 2.0);
                if x1 - x0 > 4.0 && y1 - y0 > 4.0 {
                    s.x = x0;
                    s.y = y0;
                    s.w = x1 - x0;
                    s.h = y1 - y0;
                }
                s.layer = self.pg().active_layer;
                let is_text = self.tool == Tool::Text;
                if is_text {
                    s.text.clear();
                }
                self.pg_mut().shapes.push(s);
                self.sel = vec![id];
                if is_text {
                    self.begin_edit(id, true);
                }
            }
            Drag::Pencil { pts } => {
                if pts.len() >= 3 {
                    let mut b = [f32::MAX, f32::MAX, f32::MIN, f32::MIN];
                    for p in &pts {
                        b = [b[0].min(p[0]), b[1].min(p[1]), b[2].max(p[0]), b[3].max(p[1])];
                    }
                    let (w, h) = ((b[2] - b[0]).max(1.0), (b[3] - b[1]).max(1.0));
                    let closed = geometry::dist(pts[0], *pts.last().unwrap()) < 12.0 / self.zoom;
                    self.push_undo();
                    let id = self.doc.alloc_id();
                    let mut s = make_shape("internal.custom", id, 0.0, 0.0);
                    s.x = b[0];
                    s.y = b[1];
                    s.w = w;
                    s.h = h;
                    s.text.clear();
                    if !closed {
                        s.style.fill = Rgba::NONE;
                    }
                    s.paths = Some(vec![CustomPath { points: pts.iter().map(|p| [(p[0] - b[0]) / w, (p[1] - b[1]) / h]).collect(), closed, filled: closed, stroked: true, fill_color: None, line_color: None }]);
                    s.layer = self.pg().active_layer;
                    self.pg_mut().shapes.push(s);
                    self.sel = vec![id];
                }
            }
            Drag::ConnEnd { id, .. } => {
                // Remove degenerate new connectors.
                if let Some(s) = self.pg().shape(id) {
                    let pts = route::route(self.pg(), s);
                    if pts.len() >= 2 && geometry::dist(pts[0], *pts.last().unwrap()) < 3.0 {
                        self.pg_mut().shapes.retain(|x| x.id != id);
                        self.sel.clear();
                        self.undo.pop();
                    }
                }
            }
            _ => {}
        }
        self.rubber = None;
        self.drop_target = None;
        self.guide_lines.clear();
        route::refresh(self.pg_mut());
    }

    // ------------------------------------------------------------------
    // Text editing
    // ------------------------------------------------------------------

    pub fn begin_edit(&mut self, id: u64, is_new: bool) {
        if let Some(s) = self.pg().shape(id) {
            if s.locked {
                return;
            }
            self.editing = Some((id, s.text.clone(), is_new));
            self.edit_focus = true;
            self.tool = Tool::Pointer;
        }
    }

    pub fn commit_text(&mut self) {
        let Some((id, text, is_new)) = self.editing.take() else { return };
        let old = self.pg().shape(id).map(|s| s.text.clone());
        if let Some(old) = old {
            if is_new && text.trim().is_empty() {
                self.pg_mut().shapes.retain(|s| s.id != id);
                self.sel.retain(|x| *x != id);
                return;
            }
            if old != text {
                if !is_new {
                    self.push_undo();
                }
                if let Some(s) = self.pg_mut().shape_mut(id) {
                    s.text = text;
                }
                self.dirty = true;
            }
        }
    }

    fn text_editor(&mut self, ctx: &egui::Context) {
        let Some((id, _, _)) = self.editing.clone() else { return };
        let Some(s) = self.pg().shape(id).cloned() else {
            self.editing = None;
            return;
        };
        let (rect, size) = if s.is_connector() {
            let mid = geometry::polyline_midpoint(&route::route(self.pg(), &s));
            (Rect::from_center_size(self.w2s(mid), Vec2::new(180.0, 48.0)), s.text_style.size)
        } else {
            let tb = geometry::text_box(geom_of(&s), &s);
            let c = self.w2s(geometry::to_page(&s, [tb.x + tb.w / 2.0, tb.y + tb.h / 2.0]));
            let (w, h) = if tb.angle.abs() > 45.0 { (tb.h, tb.w) } else { (tb.w, tb.h) };
            (Rect::from_center_size(c, Vec2::new((w * self.zoom).max(120.0), (h * self.zoom).max(44.0))), s.text_style.size)
        };
        let font = FontId::new((size * self.zoom).clamp(9.0, 48.0), if s.text_style.monospace { FontFamily::Monospace } else { FontFamily::Proportional });
        let mut done = false;
        egui::Area::new(egui::Id::unique(("text_edit", id)))
            .fixed_pos(rect.min)
            .order(egui::Order::Foreground)
            .show(ctx, |ui| {
                egui::Frame::popup(ui.style()).inner_margin(2.0).show(ui, |ui| {
                    if let Some((_, buf, _)) = &mut self.editing {
                        let align = match s.text_style.halign {
                            HAlign::Left => Align::LEFT,
                            HAlign::Center => Align::Center,
                            HAlign::Right => Align::RIGHT,
                        };
                        let r = ui.add(egui::TextEdit::multiline(buf).font(font).desired_width(rect.width()).desired_rows(((rect.height() / 18.0) as usize).max(2)).align(egui::Align2([align, Align::Min])).hint_text("Type text"));
                        if self.edit_focus {
                            r.request_focus();
                            self.edit_focus = false;
                        } else if r.lost_focus() || (r.has_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter) && i.modifiers.command)) {
                            done = true;
                        }
                    }
                    ui.label(egui::RichText::new("Esc or click outside to finish").small().weak());
                });
            });
        if done {
            self.commit_text();
        }
    }

    // ------------------------------------------------------------------
    // Context menu
    // ------------------------------------------------------------------

    fn context_menu(&mut self, ui: &mut egui::Ui, at: P) {
        let has = !self.sel.is_empty();
        if has {
            if ui.button("Edit text\tF2").clicked() {
                let id = self.sel[0];
                self.begin_edit(id, false);
            }
            ui.separator();
            if ui.button("Cut\tCtrl+X").clicked() {
                self.cut();
            }
            if ui.button("Copy\tCtrl+C").clicked() {
                self.copy();
            }
        }
        if ui.add_enabled(!self.clipboard.is_empty(), egui::Button::new("Paste\tCtrl+V")).clicked() {
            self.paste(20.0);
        }
        if has {
            if ui.button("Duplicate\tCtrl+D").clicked() {
                self.duplicate();
            }
            if ui.button("Delete\tDel").clicked() {
                self.delete_selection();
            }
            ui.separator();
            ui.menu_button("Order", |ui| {
                if ui.button("Bring to front").clicked() {
                    self.z_order(2);
                }
                if ui.button("Bring forward").clicked() {
                    self.z_order(1);
                }
                if ui.button("Send backward").clicked() {
                    self.z_order(-1);
                }
                if ui.button("Send to back").clicked() {
                    self.z_order(-2);
                }
            });
            ui.menu_button("Group", |ui| {
                if ui.button("Group\tCtrl+G").clicked() {
                    self.group();
                }
                if ui.button("Ungroup\tCtrl+Shift+G").clicked() {
                    self.ungroup();
                }
            });
            if ui.button("Add container around").clicked() {
                self.container_around_selection();
            }
            if ui.button("Copy format (Format Painter)").clicked() {
                if let Some(s) = self.first_selected() {
                    self.format_painter = Some((s.style.clone(), s.text_style.clone()));
                    self.set_status("Click a shape to apply the format");
                }
            }
            let locked = self.first_selected().map(|s| s.locked).unwrap_or(false);
            if ui.button(if locked { "Unlock" } else { "Lock position and size" }).clicked() {
                self.edit_sel(|s| s.locked = !locked);
            }
            if ui.button("Shape data…").clicked() {
                self.right_tab = RightTab::Data;
            }
        } else {
            if ui.button("Insert picture…").clicked() {
                self.insert_image_dialog(at);
            }
            if ui.button("Select all\tCtrl+A").clicked() {
                self.select_all();
            }
            if ui.button("Page setup…").clicked() {
                self.dlg.page_setup = true;
            }
        }
    }
}
