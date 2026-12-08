//! Automatic layout and data-driven diagram generation (CSV -> org chart / flowchart).

use crate::model::*;
use crate::route;
use crate::stencils::{make_connector, make_shape};
use std::collections::{HashMap, HashSet, VecDeque};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum LayoutKind {
    TopToBottom,
    LeftToRight,
    Circular,
    Grid,
}

impl LayoutKind {
    pub const ALL: [LayoutKind; 4] = [LayoutKind::TopToBottom, LayoutKind::LeftToRight, LayoutKind::Circular, LayoutKind::Grid];
    pub fn label(&self) -> &'static str {
        match self {
            LayoutKind::TopToBottom => "Hierarchy: top to bottom",
            LayoutKind::LeftToRight => "Hierarchy: left to right",
            LayoutKind::Circular => "Circular",
            LayoutKind::Grid => "Grid",
        }
    }
}

const MARGIN: f32 = 48.0;

/// Lay out the given shapes (or every 2-D shape when `only` is empty).
pub fn layout(page: &mut Page, kind: LayoutKind, only: &HashSet<u64>) {
    let nodes: Vec<u64> = page
        .shapes
        .iter()
        .filter(|s| !s.is_connector() && !s.locked && (only.is_empty() || only.contains(&s.id)))
        .filter(|s| !s.kind.starts_with("container."))
        .map(|s| s.id)
        .collect();
    if nodes.is_empty() {
        return;
    }
    let set: HashSet<u64> = nodes.iter().copied().collect();
    let mut edges = Vec::new();
    for s in &page.shapes {
        if let Some(c) = &s.connector {
            if let (Some(a), Some(b)) = (c.start.glue, c.end.glue) {
                if set.contains(&a.shape) && set.contains(&b.shape) && a.shape != b.shape {
                    edges.push((a.shape, b.shape));
                }
            }
        }
    }
    let size: HashMap<u64, (f32, f32)> = page.shapes.iter().filter(|s| set.contains(&s.id)).map(|s| (s.id, (s.w, s.h))).collect();
    let pos: HashMap<u64, (f32, f32)> = match kind {
        LayoutKind::TopToBottom | LayoutKind::LeftToRight => hierarchical(&nodes, &edges, &size, kind == LayoutKind::LeftToRight),
        LayoutKind::Circular => {
            let n = nodes.len() as f32;
            let maxd = size.values().map(|(w, h)| w.max(*h)).fold(0.0, f32::max);
            let r = ((maxd + 40.0) * n / std::f32::consts::TAU).max(120.0);
            nodes.iter().enumerate().map(|(i, id)| {
                let a = i as f32 / n * std::f32::consts::TAU - std::f32::consts::FRAC_PI_2;
                (*id, (MARGIN + r + maxd / 2.0 + r * a.cos(), MARGIN + r + maxd / 2.0 + r * a.sin()))
            }).collect()
        }
        LayoutKind::Grid => {
            let cols = (nodes.len() as f32).sqrt().ceil() as usize;
            let cw = size.values().map(|s| s.0).fold(0.0, f32::max) + 50.0;
            let ch = size.values().map(|s| s.1).fold(0.0, f32::max) + 50.0;
            nodes.iter().enumerate().map(|(i, id)| (*id, (MARGIN + cw / 2.0 + (i % cols) as f32 * cw, MARGIN + ch / 2.0 + (i / cols) as f32 * ch))).collect()
        }
    };
    let mut maxx: f32 = 0.0;
    let mut maxy: f32 = 0.0;
    for s in page.shapes.iter_mut() {
        if let Some((cx, cy)) = pos.get(&s.id) {
            s.x = cx - s.w / 2.0;
            s.y = cy - s.h / 2.0;
            maxx = maxx.max(s.x + s.w);
            maxy = maxy.max(s.y + s.h + 30.0);
        }
    }
    // Re-route connectors between laid-out shapes using dynamic glue.
    for s in page.shapes.iter_mut() {
        if let Some(c) = &mut s.connector {
            for e in [&mut c.start, &mut c.end] {
                if let Some(g) = &mut e.glue {
                    if set.contains(&g.shape) {
                        g.point = None;
                    }
                }
            }
            c.bend = 0.0;
        }
    }
    if maxx + MARGIN > page.width {
        page.width = maxx + MARGIN;
    }
    if maxy + MARGIN > page.height {
        page.height = maxy + MARGIN;
    }
    route::refresh(page);
}

fn hierarchical(nodes: &[u64], edges: &[(u64, u64)], size: &HashMap<u64, (f32, f32)>, lr: bool) -> HashMap<u64, (f32, f32)> {
    let mut children: HashMap<u64, Vec<u64>> = HashMap::new();
    let mut indeg: HashMap<u64, usize> = nodes.iter().map(|n| (*n, 0)).collect();
    let mut parents: HashMap<u64, Vec<u64>> = HashMap::new();
    for &(a, b) in edges {
        children.entry(a).or_default().push(b);
        parents.entry(b).or_default().push(a);
        *indeg.get_mut(&b).unwrap() += 1;
    }
    // Ranks by BFS from roots (nodes without incoming edges); cycles fall back to BFS order.
    let mut rank: HashMap<u64, usize> = HashMap::new();
    let mut q: VecDeque<u64> = nodes.iter().copied().filter(|n| indeg[n] == 0).collect();
    if q.is_empty() {
        q.push_back(nodes[0]);
    }
    for r in q.iter() {
        rank.insert(*r, 0);
    }
    let mut visits: HashMap<u64, usize> = HashMap::new();
    while let Some(n) = q.pop_front() {
        let rn = rank[&n];
        for &c in children.get(&n).map(|v| v.as_slice()).unwrap_or(&[]) {
            let v = visits.entry(c).or_insert(0);
            *v += 1;
            if *v > nodes.len() {
                continue; // cycle guard
            }
            let cur = rank.get(&c).copied();
            if cur.map(|r| r < rn + 1).unwrap_or(true) && *v <= parents.get(&c).map(|p| p.len()).unwrap_or(1) {
                rank.insert(c, rn + 1);
                q.push_back(c);
            }
        }
    }
    for n in nodes {
        rank.entry(*n).or_insert(0);
    }
    let max_rank = rank.values().copied().max().unwrap_or(0);
    let mut layers: Vec<Vec<u64>> = vec![Vec::new(); max_rank + 1];
    for n in nodes {
        layers[rank[n]].push(*n);
    }
    // Barycentre ordering, a few downward sweeps.
    for _ in 0..4 {
        for r in 1..layers.len() {
            let prev: HashMap<u64, usize> = layers[r - 1].iter().enumerate().map(|(i, n)| (*n, i)).collect();
            let mut keyed: Vec<(f32, u64)> = layers[r].iter().enumerate().map(|(i, n)| {
                let ps: Vec<f32> = parents.get(n).map(|v| v.iter().filter_map(|p| prev.get(p).map(|i| *i as f32)).collect()).unwrap_or_default();
                let k = if ps.is_empty() { i as f32 } else { ps.iter().sum::<f32>() / ps.len() as f32 };
                (k, *n)
            }).collect();
            keyed.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap_or(std::cmp::Ordering::Equal));
            layers[r] = keyed.into_iter().map(|(_, n)| n).collect();
        }
    }
    let (gap_main, gap_cross) = (70.0, 36.0);
    let along = |id: &u64| if lr { size[id].0 } else { size[id].1 };
    let across = |id: &u64| if lr { size[id].1 } else { size[id].0 };
    let layer_depth: Vec<f32> = layers.iter().map(|l| l.iter().map(along).fold(0.0, f32::max)).collect();
    let layer_span: Vec<f32> = layers.iter().map(|l| l.iter().map(|n| across(n) + gap_cross).sum::<f32>() - gap_cross).collect();
    let widest = layer_span.iter().copied().fold(0.0, f32::max);
    let mut out = HashMap::new();
    let mut main = MARGIN;
    for (li, l) in layers.iter().enumerate() {
        let mut cross = MARGIN + (widest - layer_span[li]) / 2.0;
        let mid_main = main + layer_depth[li] / 2.0;
        for n in l {
            let c = cross + across(n) / 2.0;
            out.insert(*n, if lr { (mid_main, c) } else { (c, mid_main) });
            cross += across(n) + gap_cross;
        }
        main += layer_depth[li] + gap_main;
    }
    out
}

// ---------------- CSV ----------------

pub fn parse_csv(src: &str) -> Vec<Vec<String>> {
    let mut rows = Vec::new();
    let mut row = Vec::new();
    let mut field = String::new();
    let mut inq = false;
    let mut chars = src.trim_start_matches('\u{feff}').chars().peekable();
    let delim = if src.lines().next().map(|l| l.matches(';').count() > l.matches(',').count()).unwrap_or(false) { ';' } else if src.lines().next().map(|l| l.contains('\t')).unwrap_or(false) { '\t' } else { ',' };
    while let Some(c) = chars.next() {
        if inq {
            if c == '"' {
                if chars.peek() == Some(&'"') {
                    field.push('"');
                    chars.next();
                } else {
                    inq = false;
                }
            } else {
                field.push(c);
            }
        } else if c == '"' {
            inq = true;
        } else if c == delim {
            row.push(std::mem::take(&mut field));
        } else if c == '\n' || c == '\r' {
            if c == '\r' && chars.peek() == Some(&'\n') {
                chars.next();
            }
            row.push(std::mem::take(&mut field));
            if row.iter().any(|f| !f.trim().is_empty()) {
                rows.push(std::mem::take(&mut row));
            }
            row.clear();
        } else {
            field.push(c);
        }
    }
    if !field.is_empty() || !row.is_empty() {
        row.push(field);
        if row.iter().any(|f| !f.trim().is_empty()) {
            rows.push(row);
        }
    }
    rows
}

fn find_col(header: &[String], keys: &[&str]) -> Option<usize> {
    for k in keys {
        if let Some(i) = header.iter().position(|h| h.trim().to_lowercase() == *k) {
            return Some(i);
        }
    }
    for k in keys {
        if let Some(i) = header.iter().position(|h| h.trim().to_lowercase().contains(k)) {
            return Some(i);
        }
    }
    None
}

/// Org chart from CSV with columns like: ID, Name, Title, Reports To / Manager, Department, Email.
pub fn org_chart_from_csv(doc: &mut Document, page_idx: usize, csv: &str) -> Result<usize, String> {
    let rows = parse_csv(csv);
    if rows.len() < 2 {
        return Err("The CSV needs a header row and at least one person.".into());
    }
    let header = &rows[0];
    let name_c = find_col(header, &["name", "full name", "employee"]).ok_or("No 'Name' column found.")?;
    let id_c = find_col(header, &["id", "employee id", "unique id"]).filter(|c| *c != name_c);
    let title_c = find_col(header, &["title", "job title", "role", "position"]);
    let mgr_c = find_col(header, &["reports to", "manager", "reports_to", "parent", "manager id", "supervisor"]).ok_or("No 'Reports To' / 'Manager' column found.")?;
    let mut people = Vec::new();
    for r in &rows[1..] {
        let get = |c: Option<usize>| c.and_then(|c| r.get(c)).map(|s| s.trim().to_string()).unwrap_or_default();
        let name = get(Some(name_c));
        if name.is_empty() {
            continue;
        }
        let key = id_c.map(|c| get(Some(c))).filter(|k| !k.is_empty()).unwrap_or_else(|| name.clone());
        people.push((key, name, get(title_c), get(Some(mgr_c)), r.clone()));
    }
    let keys: HashSet<String> = people.iter().map(|p| p.0.clone()).collect();
    let names: HashMap<String, String> = people.iter().map(|p| (p.1.clone(), p.0.clone())).collect();
    let page = &mut doc.pages[page_idx];
    let _ = page;
    let mut ids: HashMap<String, u64> = HashMap::new();
    let mut new_shapes = Vec::new();
    let mut created = HashSet::new();
    for (key, name, title, mgr, row) in &people {
        let id = doc.alloc_id();
        let is_root = mgr.is_empty() || (!keys.contains(mgr) && !names.contains_key(mgr));
        let mut s = make_shape(if is_root { "org.executive" } else { "org.position" }, id, 0.0, 0.0);
        s.text = if title.is_empty() { name.clone() } else { format!("{name}\n{title}") };
        s.data.clear();
        for (i, h) in header.iter().enumerate() {
            if let Some(v) = row.get(i) {
                s.data.push(DataField { label: h.trim().to_string(), value: v.trim().to_string() });
            }
        }
        ids.insert(key.clone(), id);
        created.insert(id);
        new_shapes.push(s);
    }
    let mut conns = Vec::new();
    for (key, _, _, mgr, _) in &people {
        let mk = if keys.contains(mgr) { Some(mgr.clone()) } else { names.get(mgr).cloned() };
        if let Some(mk) = mk {
            if let (Some(&a), Some(&b)) = (ids.get(&mk), ids.get(key)) {
                let cid = doc.alloc_id();
                let mut c = make_connector(cid, End { x: 0.0, y: 0.0, glue: Some(Glue { shape: a, point: None }) }, End { x: 0.0, y: 0.0, glue: Some(Glue { shape: b, point: None }) }, Routing::RightAngle);
                if let Some(cd) = &mut c.connector {
                    cd.arrow_end = Arrow::None;
                }
                conns.push(c);
            }
        }
    }
    let n = new_shapes.len();
    let page = &mut doc.pages[page_idx];
    page.shapes.extend(new_shapes);
    page.shapes.extend(conns);
    layout(page, LayoutKind::TopToBottom, &created);
    Ok(n)
}

fn flow_kind(t: &str) -> &'static str {
    let t = t.trim().to_lowercase();
    match t.as_str() {
        x if x.contains("decision") => "flow.decision",
        x if x.contains("start") || x.contains("end") || x.contains("terminator") => "flow.terminator",
        x if x.contains("subprocess") || x.contains("sub-process") || x.contains("predefined") => "flow.subprocess",
        x if x.contains("multiple doc") => "flow.multidocument",
        x if x.contains("document") => "flow.document",
        x if x.contains("database") => "flow.database",
        x if x.contains("data") => "flow.data",
        x if x.contains("manual input") => "flow.manualinput",
        x if x.contains("manual") => "flow.manualop",
        x if x.contains("preparation") => "flow.preparation",
        x if x.contains("delay") => "flow.delay",
        x if x.contains("off-page") || x.contains("off page") => "flow.offpage",
        x if x.contains("on-page") || x.contains("connector") => "flow.onpage",
        _ => "flow.process",
    }
}

/// Flowchart from CSV with columns: Process Step ID, Process Step Description,
/// Next Step ID (comma separated), Connector Label, Shape Type, plus any extra columns as shape data.
pub fn flowchart_from_csv(doc: &mut Document, page_idx: usize, csv: &str) -> Result<usize, String> {
    let rows = parse_csv(csv);
    if rows.len() < 2 {
        return Err("The CSV needs a header row and at least one step.".into());
    }
    let header = &rows[0];
    let id_c = find_col(header, &["process step id", "step id", "id"]).ok_or("No 'Process Step ID' column found.")?;
    let desc_c = find_col(header, &["process step description", "description", "step", "name"]);
    let next_c = find_col(header, &["next step id", "next step", "next"]);
    let label_c = find_col(header, &["connector label", "label"]);
    let type_c = find_col(header, &["shape type", "type", "shape"]);
    let mut ids: HashMap<String, u64> = HashMap::new();
    let mut created = HashSet::new();
    let mut shapes = Vec::new();
    let mut links = Vec::new();
    for r in &rows[1..] {
        let get = |c: Option<usize>| c.and_then(|c| r.get(c)).map(|s| s.trim().to_string()).unwrap_or_default();
        let key = get(Some(id_c));
        if key.is_empty() {
            continue;
        }
        let id = doc.alloc_id();
        let mut s = make_shape(flow_kind(&get(type_c)), id, 0.0, 0.0);
        s.text = get(desc_c);
        s.data.clear();
        for (i, h) in header.iter().enumerate() {
            if Some(i) == next_c || Some(i) == label_c {
                continue;
            }
            if let Some(v) = r.get(i) {
                s.data.push(DataField { label: h.trim().to_string(), value: v.trim().to_string() });
            }
        }
        let nexts: Vec<String> = get(next_c).split([',', ';']).map(|x| x.trim().to_string()).filter(|x| !x.is_empty()).collect();
        let labels: Vec<String> = get(label_c).split([',', ';']).map(|x| x.trim().to_string()).collect();
        for (i, nx) in nexts.iter().enumerate() {
            links.push((key.clone(), nx.clone(), labels.get(i).cloned().unwrap_or_default()));
        }
        ids.insert(key, id);
        created.insert(id);
        shapes.push(s);
    }
    let mut conns = Vec::new();
    for (a, b, label) in links {
        if let (Some(&sa), Some(&sb)) = (ids.get(&a), ids.get(&b)) {
            let cid = doc.alloc_id();
            let mut c = make_connector(cid, End { x: 0.0, y: 0.0, glue: Some(Glue { shape: sa, point: None }) }, End { x: 0.0, y: 0.0, glue: Some(Glue { shape: sb, point: None }) }, Routing::RightAngle);
            c.text = label;
            conns.push(c);
        }
    }
    let n = shapes.len();
    let page = &mut doc.pages[page_idx];
    page.shapes.extend(shapes);
    page.shapes.extend(conns);
    layout(page, LayoutKind::TopToBottom, &created);
    Ok(n)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn org_chart() {
        let mut d = Document::default();
        let csv = "Name,Title,Reports To\nAnn,CEO,\nBob,CTO,Ann\nCat,CFO,Ann\n\"Dan, Jr\",Engineer,Bob\n";
        let n = org_chart_from_csv(&mut d, 0, csv).unwrap();
        assert_eq!(n, 4);
        let p = &d.pages[0];
        assert_eq!(p.shapes.iter().filter(|s| s.is_connector()).count(), 3);
        let ann = p.shapes.iter().find(|s| s.text.starts_with("Ann")).unwrap();
        let dan = p.shapes.iter().find(|s| s.text.starts_with("Dan, Jr")).unwrap();
        assert!(dan.y > ann.y + 100.0);
    }
    #[test]
    fn flowchart() {
        let mut d = Document::default();
        let csv = "Process Step ID,Process Step Description,Next Step ID,Connector Label,Shape Type\n1,Start,2,,Start\n2,Check,\"3,4\",\"Yes,No\",Decision\n3,Do it,4,,Process\n4,End,,,End\n";
        assert_eq!(flowchart_from_csv(&mut d, 0, csv).unwrap(), 4);
        let p = &d.pages[0];
        assert!(p.shapes.iter().any(|s| s.kind == "flow.decision"));
        assert!(p.shapes.iter().any(|s| s.text == "Yes"));
    }
}
