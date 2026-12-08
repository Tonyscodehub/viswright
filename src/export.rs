//! SVG export, plus PNG and PDF rendered from the SVG (resvg / svg2pdf).

use crate::geometry::{self, P};
use crate::model::*;
use crate::route;
use crate::stencils::geom_of;
use base64::Engine;
use std::fmt::Write;

fn esc(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}

fn color_attr(c: Rgba) -> String {
    if c.is_none() {
        "none".into()
    } else {
        c.hex()
    }
}

fn opacity_attr(name: &str, c: Rgba) -> String {
    if c.3 < 255 && c.3 > 0 {
        format!(" {name}=\"{:.3}\"", c.alpha_f())
    } else {
        String::new()
    }
}

pub fn shade(c: Rgba) -> Rgba {
    if c.is_none() {
        return Rgba(0, 0, 0, 30);
    }
    Rgba((c.0 as f32 * 0.82) as u8, (c.1 as f32 * 0.82) as u8, (c.2 as f32 * 0.82) as u8, c.3.max(40))
}

fn path_d(pts: &[P], closed: bool) -> String {
    let mut d = String::new();
    for (i, p) in pts.iter().enumerate() {
        let _ = write!(d, "{}{:.2},{:.2} ", if i == 0 { "M" } else { "L" }, p[0], p[1]);
    }
    if closed {
        d.push('Z');
    }
    d
}

fn dash_attr(dash: Dash, w: f32) -> String {
    let p = dash.pattern();
    if p.is_empty() {
        String::new()
    } else {
        format!(" stroke-dasharray=\"{}\"", p.iter().map(|v| format!("{:.1}", v * w.max(1.0))).collect::<Vec<_>>().join(","))
    }
}

/// Approximate word wrapping used for vector export.
pub fn wrap_lines(text: &str, width: f32, size: f32, mono: bool) -> Vec<String> {
    let cw = size * if mono { 0.6 } else { 0.53 };
    let max_chars = ((width / cw).floor() as usize).max(1);
    let mut out = Vec::new();
    for para in text.split('\n') {
        if para.is_empty() {
            out.push(String::new());
            continue;
        }
        let mut line = String::new();
        for word in para.split(' ') {
            let candidate = if line.is_empty() { word.to_string() } else { format!("{line} {word}") };
            if candidate.chars().count() > max_chars && !line.is_empty() {
                out.push(std::mem::take(&mut line));
                line = word.to_string();
            } else {
                line = candidate;
            }
            while line.chars().count() > max_chars {
                let head: String = line.chars().take(max_chars).collect();
                let tail: String = line.chars().skip(max_chars).collect();
                out.push(head);
                line = tail;
            }
        }
        out.push(line);
    }
    out
}

pub fn mime_of(bytes: &[u8]) -> &'static str {
    if bytes.starts_with(&[0x89, b'P', b'N', b'G']) {
        "image/png"
    } else if bytes.starts_with(&[0xFF, 0xD8]) {
        "image/jpeg"
    } else if bytes.starts_with(b"GIF") {
        "image/gif"
    } else {
        "image/png"
    }
}

fn text_block(out: &mut String, text: &str, ts: &TextStyle, tb: geometry::TextBox, s: &Shape, total_angle: f32) {
    if text.trim().is_empty() {
        return;
    }
    let family = if ts.monospace { "Consolas, 'DejaVu Sans Mono', monospace" } else { "'Segoe UI', Arial, 'DejaVu Sans', sans-serif" };
    let line_h = ts.size * 1.25;
    // Compartment dividers ("---" lines) for class-like shapes.
    let mut lines: Vec<(String, bool)> = Vec::new();
    for l in text.split('\n') {
        if l.trim() == "---" {
            lines.push((String::new(), true));
        } else {
            for w in wrap_lines(l, tb.w, ts.size, ts.monospace) {
                lines.push((w, false));
            }
        }
    }
    let total_h = lines.len() as f32 * line_h;
    let y0 = match ts.valign {
        VAlign::Top => tb.y + 2.0,
        VAlign::Middle => tb.y + (tb.h - total_h) / 2.0,
        VAlign::Bottom => tb.y + tb.h - total_h - 2.0,
    };
    let (anchor, x) = match ts.halign {
        HAlign::Left => ("start", tb.x + 2.0),
        HAlign::Center => ("middle", tb.x + tb.w / 2.0),
        HAlign::Right => ("end", tb.x + tb.w - 2.0),
    };
    // Text is laid out in the shape's local frame, then rotated with it.
    let c = [s.x + s.w / 2.0, s.y + s.h / 2.0];
    let tbc = [tb.x + tb.w / 2.0, tb.y + tb.h / 2.0];
    let _ = write!(out, "<g transform=\"translate({:.2},{:.2}) rotate({:.2} {:.2} {:.2}) rotate({:.2} {:.2} {:.2})\">", s.x, s.y, s.angle, c[0] - s.x, c[1] - s.y, tb.angle, tbc[0], tbc[1]);
    let _ = total_angle;
    for (i, (l, divider)) in lines.iter().enumerate() {
        let y = y0 + i as f32 * line_h;
        if *divider {
            let _ = write!(out, "<line x1=\"0\" y1=\"{:.2}\" x2=\"{:.2}\" y2=\"{:.2}\" stroke=\"{}\" stroke-width=\"{:.2}\"/>", y + line_h / 2.0, s.w, y + line_h / 2.0, color_attr(s.style.line), s.style.line_width);
            continue;
        }
        let _ = write!(
            out,
            "<text x=\"{:.2}\" y=\"{:.2}\" font-family=\"{}\" font-size=\"{:.2}\" fill=\"{}\" text-anchor=\"{}\"{}{}{}>{}</text>",
            x,
            y + ts.size,
            family,
            ts.size,
            color_attr(ts.color),
            anchor,
            if ts.bold { " font-weight=\"bold\"" } else { "" },
            if ts.italic { " font-style=\"italic\"" } else { "" },
            if ts.underline { " text-decoration=\"underline\"" } else { "" },
            esc(l)
        );
    }
    out.push_str("</g>");
}

pub struct SvgOptions {
    pub background: bool,
    pub printable_only: bool,
}

pub fn page_svg(page: &Page, opts: &SvgOptions) -> String {
    let mut o = String::new();
    let _ = write!(
        o,
        "<svg xmlns=\"http://www.w3.org/2000/svg\" xmlns:xlink=\"http://www.w3.org/1999/xlink\" width=\"{w:.0}\" height=\"{h:.0}\" viewBox=\"0 0 {w:.2} {h:.2}\">",
        w = page.width,
        h = page.height
    );
    if opts.background && !page.background.is_none() {
        let _ = write!(o, "<rect x=\"0\" y=\"0\" width=\"{:.2}\" height=\"{:.2}\" fill=\"{}\"/>", page.width, page.height, page.background.hex());
    }
    for s in &page.shapes {
        let visible = if opts.printable_only { page.layer_prints(s.layer) } else { page.layer_visible(s.layer) };
        if !visible {
            continue;
        }
        shape_svg(&mut o, page, s);
    }
    o.push_str("</svg>");
    o
}

pub fn shape_svg(o: &mut String, page: &Page, s: &Shape) {
    let st = &s.style;
    if s.is_connector() {
        let (pts, heads) = route::connector_drawing(page, s);
        if pts.len() < 2 {
            return;
        }
        let _ = write!(o, "<path d=\"{}\" fill=\"none\" stroke=\"{}\" stroke-width=\"{:.2}\" stroke-linejoin=\"round\"{}{}/>", path_d(&pts, false), color_attr(st.line), st.line_width, dash_attr(st.dash, st.line_width), opacity_attr("stroke-opacity", st.line));
        for (hp, closed, filled) in heads {
            let fill = if filled { color_attr(st.line) } else if closed { "#FFFFFF".into() } else { "none".into() };
            let _ = write!(o, "<path d=\"{}\" fill=\"{}\" stroke=\"{}\" stroke-width=\"{:.2}\" stroke-linejoin=\"round\"/>", path_d(&hp, closed), fill, color_attr(st.line), st.line_width);
        }
        if !s.text.trim().is_empty() {
            let full = route::route(page, s);
            let mid = geometry::polyline_midpoint(&full);
            let lines = wrap_lines(&s.text, 200.0, s.text_style.size, s.text_style.monospace);
            let lh = s.text_style.size * 1.25;
            let width = lines.iter().map(|l| l.chars().count()).max().unwrap_or(0) as f32 * s.text_style.size * 0.55 + 6.0;
            let height = lines.len() as f32 * lh + 2.0;
            let _ = write!(o, "<rect x=\"{:.2}\" y=\"{:.2}\" width=\"{:.2}\" height=\"{:.2}\" fill=\"{}\"/>", mid[0] - width / 2.0, mid[1] - height / 2.0, width, height, color_attr(if page.background.is_none() { Rgba::WHITE } else { page.background }));
            for (i, l) in lines.iter().enumerate() {
                let _ = write!(o, "<text x=\"{:.2}\" y=\"{:.2}\" font-family=\"'Segoe UI', Arial, sans-serif\" font-size=\"{:.2}\" fill=\"{}\" text-anchor=\"middle\">{}</text>", mid[0], mid[1] - height / 2.0 + 1.0 + i as f32 * lh + s.text_style.size, s.text_style.size, color_attr(s.text_style.color), esc(l));
            }
        }
        return;
    }
    let geom = geom_of(s);
    let subs = geometry::outline(geom, s);
    let to_page = |pts: &[P]| pts.iter().map(|p| geometry::to_page(s, *p)).collect::<Vec<_>>();
    if st.shadow {
        for sp in subs.iter().filter(|sp| sp.fill && sp.closed) {
            let pts: Vec<P> = to_page(&sp.pts).iter().map(|p| [p[0] + 4.0, p[1] + 4.0]).collect();
            let _ = write!(o, "<path d=\"{}\" fill=\"#000000\" fill-opacity=\"0.22\"/>", path_d(&pts, true));
        }
    }
    if let Some(img) = &s.image {
        if let Ok(bytes) = base64::engine::general_purpose::STANDARD.decode(img) {
            let c = [s.x + s.w / 2.0, s.y + s.h / 2.0];
            let _ = write!(o, "<image x=\"{:.2}\" y=\"{:.2}\" width=\"{:.2}\" height=\"{:.2}\" preserveAspectRatio=\"none\" transform=\"rotate({:.2} {:.2} {:.2})\" xlink:href=\"data:{};base64,{}\"/>", s.x, s.y, s.w, s.h, s.angle, c[0], c[1], mime_of(&bytes), img);
        }
    }
    for sp in &subs {
        let pts = to_page(&sp.pts);
        let fill = if sp.fill && sp.closed {
            if sp.shade { shade(st.fill) } else { sp.fill_c.unwrap_or(st.fill) }
        } else {
            Rgba::NONE
        };
        let stroke = if sp.stroke { sp.line_c.unwrap_or(st.line) } else { Rgba::NONE };
        let _ = write!(
            o,
            "<path d=\"{}\" fill=\"{}\"{} stroke=\"{}\" stroke-width=\"{:.2}\" stroke-linejoin=\"round\"{}{}/>",
            path_d(&pts, sp.closed),
            color_attr(fill),
            opacity_attr("fill-opacity", fill),
            color_attr(stroke),
            st.line_width,
            dash_attr(st.dash, st.line_width),
            opacity_attr("stroke-opacity", stroke)
        );
    }
    let tb = geometry::text_box(geom, s);
    text_block(o, &s.text, &s.text_style, tb, s, s.angle);
    if page.show_data {
        let lines: Vec<String> = s.data.iter().filter(|d| !d.value.is_empty()).map(|d| format!("{}: {}", d.label, d.value)).collect();
        if !lines.is_empty() {
            let b = geometry::page_bounds(s);
            let below = if geometry::label_below(geom) { tb.y + tb.h - s.h } else { 0.0 };
            for (i, l) in lines.iter().enumerate() {
                let _ = write!(o, "<text x=\"{:.2}\" y=\"{:.2}\" font-family=\"'Segoe UI', Arial, sans-serif\" font-size=\"9\" fill=\"#555555\" text-anchor=\"middle\">{}</text>", (b[0] + b[2]) / 2.0, b[3] + below + 11.0 + i as f32 * 11.0, esc(l));
            }
        }
    }
}

fn usvg_options() -> resvg::usvg::Options<'static> {
    let mut opt = resvg::usvg::Options::default();
    opt.fontdb_mut().load_system_fonts();
    opt.font_family = "Arial".into();
    opt
}

pub fn page_png(page: &Page, scale: f32, transparent: bool) -> Result<Vec<u8>, String> {
    let svg = page_svg(page, &SvgOptions { background: !transparent, printable_only: true });
    let tree = resvg::usvg::Tree::from_str(&svg, &usvg_options()).map_err(|e| e.to_string())?;
    let size = tree.size();
    let w = (size.width() * scale).ceil().max(1.0) as u32;
    let h = (size.height() * scale).ceil().max(1.0) as u32;
    let mut pixmap = resvg::tiny_skia::Pixmap::new(w, h).ok_or("Image too large")?;
    resvg::render(&tree, resvg::tiny_skia::Transform::from_scale(scale, scale), &mut pixmap.as_mut());
    pixmap.encode_png().map_err(|e| e.to_string())
}

/// Multi-page PDF: each page's SVG becomes an XObject placed on its own PDF page.
pub fn document_pdf(doc: &Document) -> Result<Vec<u8>, String> {
    use pdf_writer::{Content, Finish, Name, Pdf, Rect, Ref, TextStr};
    use std::collections::HashMap;
    let opt = usvg_options();
    let mut alloc = Ref::new(1);
    let catalog = alloc.bump();
    let tree_id = alloc.bump();
    let info_id = alloc.bump();
    let mut pdf = Pdf::new();
    let mut page_ids = Vec::new();
    let mut chunks = Vec::new();
    for page in &doc.pages {
        let svg = page_svg(page, &SvgOptions { background: true, printable_only: true });
        let tree = resvg::usvg::Tree::from_str(&svg, &opt).map_err(|e| e.to_string())?;
        let (chunk, xref) = svg2pdf::to_chunk(&tree, svg2pdf::ConversionOptions::default()).map_err(|e| e.to_string())?;
        let mut map = HashMap::new();
        let chunk = chunk.renumber(|old| *map.entry(old).or_insert_with(|| alloc.bump()));
        let xref = *map.get(&xref).ok_or("PDF conversion failed")?;
        let page_id = alloc.bump();
        let content_id = alloc.bump();
        // 96 units per inch -> 72 points per inch.
        let (pw, ph) = (page.width * 0.75, page.height * 0.75);
        let mut p = pdf.page(page_id);
        p.media_box(Rect::new(0.0, 0.0, pw, ph));
        p.parent(tree_id);
        p.contents(content_id);
        p.resources().x_objects().pair(Name(b"S1"), xref);
        p.finish();
        let mut content = Content::new();
        content.transform([pw, 0.0, 0.0, ph, 0.0, 0.0]).x_object(Name(b"S1"));
        pdf.stream(content_id, &content.finish());
        page_ids.push(page_id);
        chunks.push(chunk);
    }
    pdf.catalog(catalog).pages(tree_id);
    pdf.pages(tree_id).count(page_ids.len() as i32).kids(page_ids);
    for c in &chunks {
        pdf.extend(c);
    }
    let mut info = pdf.document_info(info_id);
    info.producer(TextStr("Viswright"));
    if !doc.props.title.is_empty() {
        info.title(TextStr(&doc.props.title));
    }
    if !doc.props.author.is_empty() {
        info.author(TextStr(&doc.props.author));
    }
    info.finish();
    Ok(pdf.finish())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::stencils::*;
    fn sample() -> Document {
        let mut d = Document::default();
        for (i, m) in masters().iter().filter(|m| !m.category.is_empty()).enumerate() {
            let id = d.alloc_id();
            let mut s = make_shape(m.key, id, 80.0 + (i % 10) as f32 * 100.0, 80.0 + (i / 10) as f32 * 100.0);
            s.w = s.w.min(90.0);
            s.h = s.h.min(80.0);
            d.pages[0].shapes.push(s);
        }
        let id = d.alloc_id();
        d.pages[0].shapes.push(make_connector(id, End { x: 0.0, y: 0.0, glue: Some(Glue { shape: 1, point: None }) }, End { x: 0.0, y: 0.0, glue: Some(Glue { shape: 5, point: None }) }, Routing::RightAngle));
        crate::route::refresh(&mut d.pages[0]);
        d
    }
    #[test]
    fn svg_png_pdf() {
        let d = sample();
        let svg = page_svg(&d.pages[0], &SvgOptions { background: true, printable_only: false });
        assert!(svg.starts_with("<svg"));
        let png = page_png(&d.pages[0], 1.0, false).unwrap();
        assert!(png.starts_with(&[0x89, b'P']));
        let pdf = document_pdf(&d).unwrap();
        assert!(pdf.starts_with(b"%PDF"));
        std::fs::write(std::env::temp_dir().join("viswright_test.png"), png).unwrap();
        std::fs::write(std::env::temp_dir().join("viswright_test.pdf"), pdf).unwrap();
    }
    #[test]
    fn wrap() {
        let l = wrap_lines("the quick brown fox jumps", 60.0, 10.0, false);
        assert!(l.len() > 1);
    }
}
