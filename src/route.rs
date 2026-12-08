//! Connector routing and glue resolution.

use crate::geometry::{self, dist, P};
use crate::model::*;
use crate::stencils::geom_of;

/// Connection points of a shape, in page space.
pub fn page_conn_points(s: &Shape) -> Vec<P> {
    if s.is_connector() {
        return Vec::new();
    }
    geometry::conn_points(geom_of(s), s).into_iter().map(|p| geometry::to_page(s, p)).collect()
}

fn dominant(v: P) -> P {
    if v[0].abs() >= v[1].abs() {
        [v[0].signum(), 0.0]
    } else {
        [0.0, v[1].signum()]
    }
}

fn raw_pos(page: &Page, e: &End) -> P {
    if let Some(g) = e.glue {
        if let Some(s) = page.shape(g.shape) {
            let (cx, cy) = s.center();
            return [cx, cy];
        }
    }
    [e.x, e.y]
}

/// Resolve an end to a point and an outward direction (if glued).
pub fn resolve_end(page: &Page, e: &End, toward: P) -> (P, Option<P>) {
    if let Some(g) = e.glue {
        if let Some(s) = page.shape(g.shape) {
            let cps = page_conn_points(s);
            if !cps.is_empty() {
                let i = match g.point {
                    Some(i) if i < cps.len() => i,
                    _ if cps.len() >= 4 && s.angle.abs() < 0.01 => {
                        // Dynamic glue: use the side facing the other end (top, right, bottom, left).
                        let (cx, cy) = s.center();
                        let dx = (toward[0] - cx) / s.w.max(1.0);
                        let dy = (toward[1] - cy) / s.h.max(1.0);
                        if dx.abs() >= dy.abs() {
                            if dx >= 0.0 { 1 } else { 3 }
                        } else if dy >= 0.0 {
                            2
                        } else {
                            0
                        }
                    }
                    _ => {
                        let mut best = 0;
                        let mut bd = f32::MAX;
                        for (i, p) in cps.iter().enumerate() {
                            let d = dist(*p, toward);
                            if d < bd {
                                bd = d;
                                best = i;
                            }
                        }
                        best
                    }
                };
                let p = cps[i];
                let (cx, cy) = s.center();
                let v = [p[0] - cx, p[1] - cy];
                let dir = if v[0].abs() + v[1].abs() < 1e-3 { dominant([toward[0] - p[0], toward[1] - p[1]]) } else { dominant(v) };
                return (p, Some(dir));
            }
        }
    }
    ([e.x, e.y], None)
}

pub fn endpoints(page: &Page, c: &ConnectorData) -> ((P, Option<P>), (P, Option<P>)) {
    let rs = raw_pos(page, &c.start);
    let re = raw_pos(page, &c.end);
    let a = resolve_end(page, &c.start, re);
    let b = resolve_end(page, &c.end, a.0);
    // Second pass so dynamic glue on the start sees the resolved end.
    let a = if c.start.glue.is_some() && c.start.glue.unwrap().point.is_none() { resolve_end(page, &c.start, b.0) } else { a };
    let _ = rs;
    (a, b)
}

fn simplify(mut pts: Vec<P>) -> Vec<P> {
    pts.dedup_by(|a, b| dist(*a, *b) < 0.01);
    let mut out: Vec<P> = Vec::with_capacity(pts.len());
    for p in pts {
        if out.len() >= 2 {
            let a = out[out.len() - 2];
            let b = out[out.len() - 1];
            let cr = (b[0] - a[0]) * (p[1] - a[1]) - (b[1] - a[1]) * (p[0] - a[0]);
            if cr.abs() < 0.01 {
                out.pop();
            }
        }
        out.push(p);
    }
    out
}

fn orth(p0: P, d0: Option<P>, p1: P, d1: Option<P>, bend: f32) -> Vec<P> {
    let mg = 18.0;
    let d0 = d0.unwrap_or_else(|| dominant([p1[0] - p0[0], p1[1] - p0[1]]));
    let d1 = d1.unwrap_or_else(|| dominant([p0[0] - p1[0], p0[1] - p1[1]]));
    let a = [p0[0] + d0[0] * mg, p0[1] + d0[1] * mg];
    let b = [p1[0] + d1[0] * mg, p1[1] + d1[1] * mg];
    let h0 = d0[1] == 0.0;
    let h1 = d1[1] == 0.0;
    let pts = if h0 && h1 {
        let mx = (a[0] + b[0]) / 2.0 + bend;
        let fwd0 = (mx - p0[0]) * d0[0] >= 0.0;
        let fwd1 = (mx - p1[0]) * d1[0] >= 0.0;
        if fwd0 && fwd1 {
            vec![p0, [mx, p0[1]], [mx, p1[1]], p1]
        } else {
            let my = (p0[1] + p1[1]) / 2.0 + bend;
            let ax = if fwd0 { mx } else { a[0] };
            let bx = if fwd1 { mx } else { b[0] };
            vec![p0, [ax, p0[1]], [ax, my], [bx, my], [bx, p1[1]], p1]
        }
    } else if !h0 && !h1 {
        let my = (a[1] + b[1]) / 2.0 + bend;
        let fwd0 = (my - p0[1]) * d0[1] >= 0.0;
        let fwd1 = (my - p1[1]) * d1[1] >= 0.0;
        if fwd0 && fwd1 {
            vec![p0, [p0[0], my], [p1[0], my], p1]
        } else {
            let mx = (p0[0] + p1[0]) / 2.0 + bend;
            let ay = if fwd0 { my } else { a[1] };
            let by = if fwd1 { my } else { b[1] };
            vec![p0, [p0[0], ay], [mx, ay], [mx, by], [p1[0], by], p1]
        }
    } else if h0 {
        // Horizontal out of start, vertical into end.
        let corner = [p1[0], p0[1]];
        let ok0 = (corner[0] - p0[0]) * d0[0] >= 0.0;
        let ok1 = (corner[1] - p1[1]) * d1[1] >= 0.0;
        if ok0 && ok1 {
            vec![p0, corner, p1]
        } else {
            vec![p0, a, [a[0], b[1]], b, p1]
        }
    } else {
        let corner = [p0[0], p1[1]];
        let ok0 = (corner[1] - p0[1]) * d0[1] >= 0.0;
        let ok1 = (corner[0] - p1[0]) * d1[0] >= 0.0;
        if ok0 && ok1 {
            vec![p0, corner, p1]
        } else {
            vec![p0, a, [b[0], a[1]], b, p1]
        }
    };
    simplify(pts)
}

fn curve(p0: P, d0: Option<P>, p1: P, d1: Option<P>) -> Vec<P> {
    let k = dist(p0, p1) * 0.4;
    let d0 = d0.unwrap_or_else(|| dominant([p1[0] - p0[0], p1[1] - p0[1]]));
    let d1 = d1.unwrap_or_else(|| dominant([p0[0] - p1[0], p0[1] - p1[1]]));
    let c0 = [p0[0] + d0[0] * k, p0[1] + d0[1] * k];
    let c1 = [p1[0] + d1[0] * k, p1[1] + d1[1] * k];
    let n = 32;
    (0..=n).map(|i| {
        let t = i as f32 / n as f32;
        let u = 1.0 - t;
        let (a, b, c, d) = (u * u * u, 3.0 * u * u * t, 3.0 * u * t * t, t * t * t);
        [a * p0[0] + b * c0[0] + c * c1[0] + d * p1[0], a * p0[1] + b * c0[1] + c * c1[1] + d * p1[1]]
    }).collect()
}

/// Full polyline of a connector in page space.
pub fn route(page: &Page, s: &Shape) -> Vec<P> {
    let Some(c) = &s.connector else { return Vec::new() };
    let ((p0, d0), (p1, d1)) = endpoints(page, c);
    match c.routing {
        Routing::Straight => vec![p0, p1],
        Routing::RightAngle => orth(p0, d0, p1, d1, c.bend),
        Routing::Curved => curve(p0, d0, p1, d1),
    }
}

/// Write resolved end positions back into connectors, and drop glue to shapes
/// that no longer exist. Also refresh the connector's bounding box.
pub fn refresh(page: &mut Page) {
    let mut updates = Vec::new();
    for s in &page.shapes {
        if let Some(c) = &s.connector {
            let ((p0, _), (p1, _)) = endpoints(page, c);
            let pts = route(page, s);
            let g0 = c.start.glue.filter(|g| page.shape(g.shape).is_some());
            let g1 = c.end.glue.filter(|g| page.shape(g.shape).is_some());
            updates.push((s.id, p0, p1, g0, g1, pts));
        }
    }
    for (id, p0, p1, g0, g1, pts) in updates {
        if let Some(s) = page.shape_mut(id) {
            if let Some(c) = &mut s.connector {
                c.start = End { x: p0[0], y: p0[1], glue: g0 };
                c.end = End { x: p1[0], y: p1[1], glue: g1 };
            }
            let mut b = [f32::MAX, f32::MAX, f32::MIN, f32::MIN];
            for p in pts {
                b = [b[0].min(p[0]), b[1].min(p[1]), b[2].max(p[0]), b[3].max(p[1])];
            }
            s.x = b[0];
            s.y = b[1];
            s.w = (b[2] - b[0]).max(0.0);
            s.h = (b[3] - b[1]).max(0.0);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::stencils::{make_connector, make_shape};
    #[test]
    fn glued_connector_follows_shape() {
        let mut p = Page::new("t");
        p.shapes.push(make_shape("basic.rectangle", 1, 100.0, 100.0));
        p.shapes.push(make_shape("basic.rectangle", 2, 400.0, 100.0));
        let c = make_connector(3, End { x: 0.0, y: 0.0, glue: Some(Glue { shape: 1, point: None }) }, End { x: 0.0, y: 0.0, glue: Some(Glue { shape: 2, point: None }) }, Routing::RightAngle);
        p.shapes.push(c);
        refresh(&mut p);
        let pts = route(&p, p.shape(3).unwrap());
        assert_eq!(pts.first().unwrap(), &[160.0, 100.0]);
        assert_eq!(pts.last().unwrap(), &[340.0, 100.0]);
        p.shape_mut(2).unwrap().y += 200.0;
        refresh(&mut p);
        let pts = route(&p, p.shape(3).unwrap());
        assert!(pts.len() >= 3);
        for w in pts.windows(2) {
            assert!(w[0][0] == w[1][0] || w[0][1] == w[1][1], "segments must be orthogonal");
        }
    }
}

/// Arrowhead geometry: list of (points, closed, filled) and the point where the
/// line should stop so it does not poke through a solid head.
pub fn arrow_head(tip: P, from: P, kind: Arrow, line_w: f32, size: f32) -> (Vec<(Vec<P>, bool, bool)>, P) {
    let len = (8.0 + line_w * 2.5) * size;
    let d = dist(tip, from).max(1e-3);
    let u = [(tip[0] - from[0]) / d, (tip[1] - from[1]) / d];
    let n = [-u[1], u[0]];
    let at = |back: f32, side: f32| [tip[0] - u[0] * back + n[0] * side, tip[1] - u[1] * back + n[1] * side];
    let hw = len * 0.42;
    match kind {
        Arrow::None => (vec![], tip),
        Arrow::Filled => (vec![(vec![tip, at(len, hw), at(len, -hw)], true, true)], at(len * 0.8, 0.0)),
        Arrow::Hollow => (vec![(vec![tip, at(len, hw), at(len, -hw)], true, false)], at(len, 0.0)),
        Arrow::Open => (vec![(vec![at(len, hw), tip, at(len, -hw)], false, false)], tip),
        Arrow::DiamondFilled | Arrow::DiamondHollow => {
            let filled = kind == Arrow::DiamondFilled;
            (vec![(vec![tip, at(len, hw * 0.8), at(len * 2.0, 0.0), at(len, -hw * 0.8)], true, filled)], at(len * 2.0, 0.0))
        }
        Arrow::Circle => {
            let r = len * 0.4;
            let c = at(r, 0.0);
            (vec![(crate::geometry::ellipse_pts(c[0], c[1], r, r, 20), true, false)], at(2.0 * r, 0.0))
        }
        Arrow::CrowsFoot => (vec![
            (vec![at(len, 0.0), [tip[0] + n[0] * hw, tip[1] + n[1] * hw]], false, false),
            (vec![at(len, 0.0), tip], false, false),
            (vec![at(len, 0.0), [tip[0] - n[0] * hw, tip[1] - n[1] * hw]], false, false),
        ], tip),
        Arrow::Bar => (vec![(vec![at(len * 0.5, hw), at(len * 0.5, -hw)], false, false)], tip),
    }
}

/// Polyline of a connector with its arrowheads, trimmed for solid heads.
pub fn connector_drawing(page: &Page, s: &Shape) -> (Vec<P>, Vec<(Vec<P>, bool, bool)>) {
    let mut pts = route(page, s);
    let mut heads = Vec::new();
    let Some(c) = &s.connector else { return (pts, heads) };
    if pts.len() < 2 {
        return (pts, heads);
    }
    let n = pts.len();
    if c.arrow_end != Arrow::None {
        let (h, stop) = arrow_head(pts[n - 1], pts[n - 2], c.arrow_end, s.style.line_width, c.arrow_size);
        heads.extend(h);
        pts[n - 1] = stop;
    }
    if c.arrow_start != Arrow::None {
        let (h, stop) = arrow_head(pts[0], pts[1], c.arrow_start, s.style.line_width, c.arrow_size);
        heads.extend(h);
        pts[0] = stop;
    }
    (pts, heads)
}
