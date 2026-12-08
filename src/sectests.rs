//! Hostile-input regression tests (security review).
#![cfg(test)]

use crate::vsdx;
use std::io::{Cursor, Write};

pub fn pkg(page_shapes: &str, masters: Option<&str>) -> Vec<u8> {
    let rel = |id: &str, ty: &str, t: &str| format!("<?xml version=\"1.0\"?><Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\"><Relationship Id=\"{id}\" Type=\"{ty}\" Target=\"{t}\"/></Relationships>");
    let mut zw = zip::ZipWriter::new(Cursor::new(Vec::new()));
    let o = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);
    let docrels = "<?xml version=\"1.0\"?><Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\"><Relationship Id=\"rId1\" Type=\"http://schemas.microsoft.com/visio/2010/relationships/masters\" Target=\"masters/masters.xml\"/><Relationship Id=\"rId2\" Type=\"http://schemas.microsoft.com/visio/2010/relationships/pages\" Target=\"pages/pages.xml\"/></Relationships>".to_string();
    let mut parts: Vec<(String, String)> = vec![
        ("_rels/.rels".into(), rel("rId1", "http://schemas.microsoft.com/visio/2010/relationships/document", "visio/document.xml")),
        ("visio/document.xml".into(), "<VisioDocument/>".into()),
        ("visio/_rels/document.xml.rels".into(), docrels),
        ("visio/pages/pages.xml".into(), "<Pages xmlns:r=\"r\"><Page ID=\"0\" NameU=\"P\"><Rel r:id=\"rId1\"/></Page></Pages>".into()),
        ("visio/pages/_rels/pages.xml.rels".into(), rel("rId1", "http://schemas.microsoft.com/visio/2010/relationships/page", "page1.xml")),
        ("visio/pages/page1.xml".into(), format!("<PageContents><Shapes>{page_shapes}</Shapes></PageContents>")),
    ];
    if let Some(m) = masters {
        parts.push(("visio/masters/masters.xml".into(), "<Masters xmlns:r=\"r\"><Master ID=\"2\" NameU=\"M\"><Rel r:id=\"rId1\"/></Master></Masters>".into()));
        parts.push(("visio/masters/_rels/masters.xml.rels".into(), rel("rId1", "http://schemas.microsoft.com/visio/2010/relationships/master", "master1.xml")));
        parts.push(("visio/masters/master1.xml".into(), format!("<MasterContents><Shapes>{m}</Shapes></MasterContents>")));
    }
    for (n, c) in parts {
        zw.start_file(n, o).unwrap();
        zw.write_all(c.as_bytes()).unwrap();
    }
    zw.finish().unwrap().into_inner()
}

const RECT: &str = "<Section N=\"Geometry\" IX=\"0\"><Row T=\"RelMoveTo\" IX=\"1\"><Cell N=\"X\" V=\"0\"/><Cell N=\"Y\" V=\"0\"/></Row><Row T=\"RelLineTo\" IX=\"2\"><Cell N=\"X\" V=\"1\"/><Cell N=\"Y\" V=\"1\"/></Row></Section>";

#[test]
fn deep_group_nesting() {
    let depth = 50_000;
    let mut s = String::new();
    for i in 0..depth {
        s.push_str(&format!("<Shape ID=\"{i}\" Type=\"Group\"><Cell N=\"Width\" V=\"1\"/><Cell N=\"Height\" V=\"1\"/><Shapes>"));
    }
    for _ in 0..depth {
        s.push_str("</Shapes></Shape>");
    }
    let _ = vsdx::import_vsdx(pkg(&s, None));
}

#[test]
fn self_referencing_master_child() {
    // A master group whose child names its own parent as MasterShape.
    let m = format!("<Shape ID=\"5\" Type=\"Group\"><Cell N=\"Width\" V=\"1\"/><Cell N=\"Height\" V=\"1\"/>{RECT}<Shapes><Shape ID=\"6\" MasterShape=\"5\"><Cell N=\"Width\" V=\"1\"/><Cell N=\"Height\" V=\"1\"/></Shape></Shapes></Shape>");
    let page = "<Shape ID=\"1\" Master=\"2\"><Cell N=\"PinX\" V=\"1\"/><Cell N=\"PinY\" V=\"1\"/></Shape>";
    let _ = vsdx::import_vsdx(pkg(page, Some(&m)));
    let _ = vsdx::import_stencil(pkg(page, Some(&m)), "x");
}

#[test]
fn non_finite_and_huge_values() {
    let page = format!("<Shape ID=\"1\"><Cell N=\"PinX\" V=\"NaN\"/><Cell N=\"PinY\" V=\"inf\"/><Cell N=\"Width\" V=\"1e30\"/><Cell N=\"Height\" V=\"-inf\"/><Cell N=\"Angle\" V=\"NaN\"/>{RECT}</Shape><Shape ID=\"2\"><Cell N=\"BeginX\" V=\"NaN\"/><Cell N=\"BeginY\" V=\"0\"/><Cell N=\"EndX\" V=\"1e38\"/><Cell N=\"EndY\" V=\"0\"/></Shape>");
    let d = vsdx::import_vsdx(pkg(&page, None)).unwrap();
    for s in &d.pages[0].shapes {
        assert!(s.x.is_finite() && s.y.is_finite() && s.w.is_finite() && s.h.is_finite() && s.angle.is_finite(), "{s:?}");
    }
    // Everything downstream must cope.
    let mut d = d;
    crate::route::refresh(&mut d.pages[0]);
    crate::layout::layout(&mut d.pages[0], crate::layout::LayoutKind::TopToBottom, &Default::default());
    let _ = crate::export::page_svg(&d.pages[0], &crate::export::SvgOptions { background: true, printable_only: true });
}

#[test]
fn non_ascii_colour_does_not_panic() {
    let page = format!("<Shape ID=\"1\"><Cell N=\"Width\" V=\"1\"/><Cell N=\"Height\" V=\"1\"/><Cell N=\"FillForegnd\" V=\"#ééé\"/><Cell N=\"LineColor\" V=\"#€€\"/>{RECT}</Shape>");
    let _ = vsdx::import_vsdx(pkg(&page, None));
}

#[test]
fn zip_bomb_part_is_refused() {
    // 600 MB of zeros compresses to well under 1 MB.
    let mut zw = zip::ZipWriter::new(Cursor::new(Vec::new()));
    let o = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated).large_file(true);
    zw.start_file("_rels/.rels", o).unwrap();
    let chunk = vec![b' '; 1 << 20];
    for _ in 0..600 {
        zw.write_all(&chunk).unwrap();
    }
    let bytes = zw.finish().unwrap().into_inner();
    assert!(bytes.len() < 4 << 20);
    let r = vsdx::import_vsdx(bytes);
    assert!(r.is_err());
}

#[test]
fn json_with_huge_numbers_is_sanitised() {
    let mut d = crate::model::Document::default();
    d.pages[0].shapes.push(crate::stencils::make_shape("basic.rectangle", 1, 10.0, 10.0));
    let s = d.to_json().unwrap().replacen("\"w\": 120.0", "\"w\": 1e300", 1);
    let d2 = crate::model::Document::from_json(&s).unwrap();
    assert!(d2.pages[0].shapes[0].w.is_finite());
}

#[test]
fn only_web_and_mail_links_open() {
    use crate::app::safe_link;
    assert_eq!(safe_link("https://example.com/a").as_deref(), Some("https://example.com/a"));
    assert_eq!(safe_link("www.example.com").as_deref(), Some("https://www.example.com"));
    assert!(safe_link("mailto:tony@example.com").is_some());
    for bad in ["file:///C:/Windows/System32/calc.exe", "C:\\Windows\\System32\\calc.exe", "\\\\attacker\\share\\x.exe", "ms-msdt:/id PCWDiagnostic", "javascript:alert(1)", "smb://host/share", "/usr/bin/xterm", "https:///etc/passwd", "http://exa mple.com", "vscode://x", "mailto:", "https://\\\\host"] {
        assert!(safe_link(bad).is_none(), "{bad}");
    }
}

#[test]
fn csv_export_neutralises_formulas() {
    use crate::app::csv_cell;
    assert_eq!(csv_cell("=HYPERLINK(\"http://x\")"), "\"'=HYPERLINK(\"\"http://x\"\")\"");
    assert_eq!(csv_cell("@SUM(A1)"), "\"'@SUM(A1)\"");
    assert_eq!(csv_cell("plain"), "\"plain\"");
}

#[test]
fn image_bomb_is_refused() {
    // A PNG header claiming 100000 x 100000 pixels.
    let mut png = Vec::new();
    {
        let mut enc = image::codecs::png::PngEncoder::new(&mut png);
        let _ = &mut enc;
    }
    let img = image::RgbaImage::new(1, 1);
    let mut cur = Cursor::new(Vec::new());
    img.write_to(&mut cur, image::ImageFormat::Png).unwrap();
    let mut bytes = cur.into_inner();
    // Patch IHDR width/height (bytes 16..24) to 100000 and fix the CRC.
    bytes[16..20].copy_from_slice(&100_000u32.to_be_bytes());
    bytes[20..24].copy_from_slice(&100_000u32.to_be_bytes());
    let crc = crc32(&bytes[12..29]);
    bytes[29..33].copy_from_slice(&crc.to_be_bytes());
    assert!(crate::app::decode_image_limited(&bytes, 4096).is_none());
    let _ = png;
}

fn crc32(data: &[u8]) -> u32 {
    let mut c = 0xFFFF_FFFFu32;
    for b in data {
        c ^= *b as u32;
        for _ in 0..8 {
            c = if c & 1 != 0 { 0xEDB8_8320 ^ (c >> 1) } else { c >> 1 };
        }
    }
    !c
}

#[test]
fn zip_bomb_memory_is_bounded() {
    // Same bomb as above but as a real part name: must be refused without inflating it.
    let mut zw = zip::ZipWriter::new(Cursor::new(Vec::new()));
    let o = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated).large_file(true);
    zw.start_file("visio/pages/page1.xml", o).unwrap();
    let chunk = vec![b' '; 1 << 20];
    for _ in 0..300 {
        zw.write_all(&chunk).unwrap();
    }
    let bytes = zw.finish().unwrap().into_inner();
    let mut z = zip::ZipArchive::new(Cursor::new(bytes.clone())).unwrap();
    assert_eq!(z.by_index(0).unwrap().size(), 300 << 20);
    assert!(vsdx::import_vsdx(bytes).is_err());
}
