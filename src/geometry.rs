//! Shape geometry: outlines, text boxes, connection points and hit-testing.
//! All outlines are generated in the shape's local space (0..w, 0..h) and then
//! transformed to page space (flip, rotate about centre, translate).

use crate::model::Shape;
use std::f32::consts::{PI, TAU};

pub type P = [f32; 2];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Geom {
    Rect,
    RoundRect,
    Ellipse,
    Diamond,
    Triangle,
    RightTriangle,
    Pentagon,
    Hexagon,
    Octagon,
    Parallelogram,
    Trapezoid,
    Star,
    Cross,
    Can,
    Cube,
    Document,
    MultiDocument,
    Terminator,
    PredefinedProcess,
    ManualInput,
    ManualOperation,
    OffPage,
    Delay,
    Display,
    Card,
    PunchedTape,
    StoredData,
    InternalStorage,
    Merge,
    Extract,
    Or,
    SummingJunction,
    Collate,
    Sort,
    Cloud,
    Note,
    ArrowRight,
    ArrowLeft,
    ArrowUp,
    ArrowDown,
    ArrowLeftRight,
    Chevron,
    Callout,
    Heart,
    Brace,
    Text,
    Image,
    Container,
    Swimlane,
    Actor,
    Package,
    Component,
    Server,
    Desktop,
    Laptop,
    Firewall,
    Router,
    Switch,
    User,
    Mobile,
    Printer,
    EventStart,
    EventEnd,
    EventIntermediate,
    GatewayExclusive,
    GatewayParallel,
    GatewayInclusive,
    Custom,
}

#[derive(Clone, Debug)]
pub struct SubPath {
    pub pts: Vec<P>,
    pub closed: bool,
    pub fill: bool,
    pub stroke: bool,
    /// Fill darker than the main fill (used for header bands, details).
    pub shade: bool,
    pub fill_c: Option<crate::model::Rgba>,
    pub line_c: Option<crate::model::Rgba>,
}

impl SubPath {
    fn shape(pts: Vec<P>) -> Self {
        SubPath { pts, closed: true, fill: true, stroke: true, shade: false, fill_c: None, line_c: None }
    }
    fn line(pts: Vec<P>) -> Self {
        SubPath { pts, closed: false, fill: false, stroke: true, shade: false, fill_c: None, line_c: None }
    }
    fn outline(pts: Vec<P>) -> Self {
        SubPath { pts, closed: true, fill: false, stroke: true, shade: false, fill_c: None, line_c: None }
    }
    fn shaded(pts: Vec<P>) -> Self {
        SubPath { pts, closed: true, fill: true, stroke: true, shade: true, fill_c: None, line_c: None }
    }
}

/// Text placement in local coordinates plus a rotation (degrees) relative to the shape.
#[derive(Clone, Copy, Debug)]
pub struct TextBox {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
    pub angle: f32,
}

fn rectp(x0: f32, y0: f32, x1: f32, y1: f32) -> Vec<P> {
    vec![[x0, y0], [x1, y0], [x1, y1], [x0, y1]]
}

pub fn ellipse_pts(cx: f32, cy: f32, rx: f32, ry: f32, n: usize) -> Vec<P> {
    (0..n).map(|i| {
        let a = i as f32 / n as f32 * TAU;
        [cx + rx * a.cos(), cy + ry * a.sin()]
    }).collect()
}

/// Arc from angle a0 to a1 (radians), inclusive of both ends.
pub fn arc_pts(cx: f32, cy: f32, rx: f32, ry: f32, a0: f32, a1: f32, n: usize) -> Vec<P> {
    (0..=n).map(|i| {
        let a = a0 + (a1 - a0) * i as f32 / n as f32;
        [cx + rx * a.cos(), cy + ry * a.sin()]
    }).collect()
}

fn round_rect(x0: f32, y0: f32, x1: f32, y1: f32, r: f32) -> Vec<P> {
    let r = r.min((x1 - x0) / 2.0).min((y1 - y0) / 2.0).max(0.0);
    if r < 0.5 {
        return rectp(x0, y0, x1, y1);
    }
    let mut v = Vec::new();
    v.extend(arc_pts(x1 - r, y0 + r, r, r, -PI / 2.0, 0.0, 6));
    v.extend(arc_pts(x1 - r, y1 - r, r, r, 0.0, PI / 2.0, 6));
    v.extend(arc_pts(x0 + r, y1 - r, r, r, PI / 2.0, PI, 6));
    v.extend(arc_pts(x0 + r, y0 + r, r, r, PI, 1.5 * PI, 6));
    v
}

fn regular(n: usize, w: f32, h: f32, rot: f32) -> Vec<P> {
    (0..n).map(|i| {
        let a = rot + i as f32 / n as f32 * TAU;
        [w / 2.0 + w / 2.0 * a.cos(), h / 2.0 + h / 2.0 * a.sin()]
    }).collect()
}

fn scale(pts: &[P], w: f32, h: f32) -> Vec<P> {
    pts.iter().map(|p| [p[0] * w, p[1] * h]).collect()
}

fn wave_bottom(w: f32, h: f32, x0: f32, x1: f32, amp: f32) -> Vec<P> {
    // Sinusoidal bottom edge from right to left.
    let n = 16;
    (0..=n).map(|i| {
        let t = i as f32 / n as f32;
        let x = x1 - (x1 - x0) * t;
        [x, h - amp + amp * (t * TAU).sin() * 0.9]
    }).map(|p| [p[0], p[1].min(h)]).collect::<Vec<_>>()
        .into_iter().map(|p| [p[0].clamp(0.0, w), p[1]]).collect()
}

fn document_pts(x0: f32, y0: f32, x1: f32, y1: f32) -> Vec<P> {
    let h = y1 - y0;
    let amp = h * 0.08;
    let mut v = vec![[x0, y0], [x1, y0]];
    let wave = wave_bottom(x1 - x0, h, 0.0, x1 - x0, amp);
    v.extend(wave.iter().map(|p| [p[0] + x0, p[1] + y0 - amp * 0.2]));
    v
}

fn cloud(w: f32, h: f32) -> Vec<P> {
    let bumps = 9;
    let per = 8;
    let mut v = Vec::new();
    for b in 0..bumps {
        for i in 0..per {
            let t = i as f32 / per as f32;
            let a = (b as f32 + t) / bumps as f32 * TAU + 0.3;
            let bulge = 1.0 + 0.16 * (t * PI).sin();
            let rx = w / 2.0 * 0.86 * bulge;
            let ry = h / 2.0 * 0.80 * bulge;
            v.push([w / 2.0 + rx * a.cos(), h / 2.0 + ry * a.sin()]);
        }
    }
    v
}

fn heart(w: f32, h: f32) -> Vec<P> {
    let n = 64;
    (0..n).map(|i| {
        let t = i as f32 / n as f32 * TAU;
        let x = 16.0 * t.sin().powi(3);
        let y = 13.0 * t.cos() - 5.0 * (2.0 * t).cos() - 2.0 * (3.0 * t).cos() - (4.0 * t).cos();
        [w / 2.0 + x / 34.0 * w, h * 0.42 - y / 30.0 * h]
    }).collect()
}

pub fn outline(geom: Geom, s: &Shape) -> Vec<SubPath> {
    let (w, h) = (s.w.max(1.0), s.h.max(1.0));
    let m = w.min(h);
    use Geom::*;
    match geom {
        Rect | Image => vec![SubPath::shape(round_rect(0.0, 0.0, w, h, s.style.rounding))],
        RoundRect => vec![SubPath::shape(round_rect(0.0, 0.0, w, h, if s.style.rounding > 0.0 { s.style.rounding } else { m * 0.15 }))],
        Text => vec![SubPath { pts: rectp(0.0, 0.0, w, h), closed: true, fill: true, stroke: false, shade: false, fill_c: None, line_c: None }],
        Ellipse => vec![SubPath::shape(ellipse_pts(w / 2.0, h / 2.0, w / 2.0, h / 2.0, 64))],
        Diamond => vec![SubPath::shape(vec![[w / 2.0, 0.0], [w, h / 2.0], [w / 2.0, h], [0.0, h / 2.0]])],
        Triangle => vec![SubPath::shape(vec![[w / 2.0, 0.0], [w, h], [0.0, h]])],
        RightTriangle => vec![SubPath::shape(vec![[0.0, 0.0], [w, h], [0.0, h]])],
        Pentagon => vec![SubPath::shape(regular(5, w, h, -PI / 2.0))],
        Hexagon => {
            let d = (w * 0.25).min(h * 0.5);
            vec![SubPath::shape(vec![[d, 0.0], [w - d, 0.0], [w, h / 2.0], [w - d, h], [d, h], [0.0, h / 2.0]])]
        }
        Octagon => {
            let d = m * 0.29;
            vec![SubPath::shape(vec![[d, 0.0], [w - d, 0.0], [w, d], [w, h - d], [w - d, h], [d, h], [0.0, h - d], [0.0, d]])]
        }
        Parallelogram => {
            let d = (w * 0.2).min(h * 0.6);
            vec![SubPath::shape(vec![[d, 0.0], [w, 0.0], [w - d, h], [0.0, h]])]
        }
        Trapezoid => {
            let d = w * 0.2;
            vec![SubPath::shape(vec![[d, 0.0], [w - d, 0.0], [w, h], [0.0, h]])]
        }
        Star => {
            let mut v = Vec::new();
            for i in 0..10 {
                let a = -PI / 2.0 + i as f32 * PI / 5.0;
                let r = if i % 2 == 0 { 1.0 } else { 0.4 };
                v.push([w / 2.0 + w / 2.0 * r * a.cos(), h * 0.53 + h * 0.53 * r * a.sin()]);
            }
            vec![SubPath::shape(v)]
        }
        Cross => {
            let a = 0.3;
            vec![SubPath::shape(scale(&[[a, 0.0], [1.0 - a, 0.0], [1.0 - a, a], [1.0, a], [1.0, 1.0 - a], [1.0 - a, 1.0 - a], [1.0 - a, 1.0], [a, 1.0], [a, 1.0 - a], [0.0, 1.0 - a], [0.0, a], [a, a]], w, h))]
        }
        Can => {
            let ry = (h * 0.12).min(w * 0.25);
            let mut body = arc_pts(w / 2.0, ry, w / 2.0, ry, PI, TAU, 24);
            body.extend(arc_pts(w / 2.0, h - ry, w / 2.0, ry, 0.0, PI, 24));
            let top = arc_pts(w / 2.0, ry, w / 2.0, ry, 0.0, PI, 24);
            vec![SubPath::shape(body), SubPath::line(top)]
        }
        Cube => {
            let d = m * 0.2;
            vec![
                SubPath::shape(vec![[0.0, d], [d, 0.0], [w, 0.0], [w, h - d], [w - d, h], [0.0, h]]),
                SubPath::line(vec![[0.0, d], [w - d, d], [w, 0.0]]),
                SubPath::line(vec![[w - d, d], [w - d, h]]),
            ]
        }
        Document => vec![SubPath::shape(document_pts(0.0, 0.0, w, h))],
        MultiDocument => {
            let o = m * 0.08;
            vec![
                SubPath::shape(document_pts(2.0 * o, 0.0, w, h - 2.0 * o)),
                SubPath::shape(document_pts(o, o, w - o, h - o)),
                SubPath::shape(document_pts(0.0, 2.0 * o, w - 2.0 * o, h)),
            ]
        }
        Terminator => vec![SubPath::shape(round_rect(0.0, 0.0, w, h, h / 2.0))],
        PredefinedProcess => {
            let d = w * 0.1;
            vec![SubPath::shape(rectp(0.0, 0.0, w, h)), SubPath::line(vec![[d, 0.0], [d, h]]), SubPath::line(vec![[w - d, 0.0], [w - d, h]])]
        }
        ManualInput => vec![SubPath::shape(vec![[0.0, h * 0.25], [w, 0.0], [w, h], [0.0, h]])],
        ManualOperation => vec![SubPath::shape(scale(&[[0.0, 0.0], [1.0, 0.0], [0.8, 1.0], [0.2, 1.0]], w, h))],
        OffPage => vec![SubPath::shape(scale(&[[0.0, 0.0], [1.0, 0.0], [1.0, 0.65], [0.5, 1.0], [0.0, 0.65]], w, h))],
        Delay => {
            let r = (h / 2.0).min(w / 2.0);
            let mut v = vec![[0.0, 0.0]];
            v.extend(arc_pts(w - r, h / 2.0, r, h / 2.0, -PI / 2.0, PI / 2.0, 24));
            v.push([0.0, h]);
            vec![SubPath::shape(v)]
        }
        Display => {
            let mut v = vec![[w * 0.15, 0.0]];
            v.extend(arc_pts(w * 0.85, h / 2.0, w * 0.15, h / 2.0, -PI / 2.0, PI / 2.0, 20));
            v.extend([[w * 0.15, h], [0.0, h / 2.0]]);
            vec![SubPath::shape(v)]
        }
        Card => vec![SubPath::shape(scale(&[[0.2, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0], [0.0, 0.3]], w, h))],
        PunchedTape => {
            let n = 16;
            let amp = h * 0.1;
            let mut v: Vec<P> = (0..=n).map(|i| {
                let t = i as f32 / n as f32;
                [w * t, amp + amp * (t * TAU).sin()]
            }).collect();
            v.extend((0..=n).map(|i| {
                let t = 1.0 - i as f32 / n as f32;
                [w * t, h - amp + amp * (t * TAU).sin()]
            }));
            vec![SubPath::shape(v)]
        }
        StoredData => {
            let rx = w * 0.12;
            let mut v = arc_pts(rx, h / 2.0, rx, h / 2.0, PI / 2.0, 1.5 * PI, 20);
            v.extend(arc_pts(w, h / 2.0, rx, h / 2.0, 1.5 * PI, PI / 2.0, 20));
            vec![SubPath::shape(v)]
        }
        InternalStorage => {
            let d = m * 0.15;
            vec![SubPath::shape(rectp(0.0, 0.0, w, h)), SubPath::line(vec![[d, 0.0], [d, h]]), SubPath::line(vec![[0.0, d], [w, d]])]
        }
        Merge => vec![SubPath::shape(vec![[0.0, 0.0], [w, 0.0], [w / 2.0, h]])],
        Extract => vec![SubPath::shape(vec![[w / 2.0, 0.0], [w, h], [0.0, h]])],
        Or | SummingJunction => {
            let mut v = vec![SubPath::shape(ellipse_pts(w / 2.0, h / 2.0, w / 2.0, h / 2.0, 48))];
            if geom == Or {
                v.push(SubPath::line(vec![[w / 2.0, 0.0], [w / 2.0, h]]));
                v.push(SubPath::line(vec![[0.0, h / 2.0], [w, h / 2.0]]));
            } else {
                let k = 0.354;
                v.push(SubPath::line(vec![[w * (0.5 - k), h * (0.5 - k)], [w * (0.5 + k), h * (0.5 + k)]]));
                v.push(SubPath::line(vec![[w * (0.5 + k), h * (0.5 - k)], [w * (0.5 - k), h * (0.5 + k)]]));
            }
            v
        }
        Collate => vec![SubPath::shape(vec![[0.0, 0.0], [w, 0.0], [0.0, h], [w, h]])],
        Sort => vec![SubPath::shape(vec![[w / 2.0, 0.0], [w, h / 2.0], [w / 2.0, h], [0.0, h / 2.0]]), SubPath::line(vec![[0.0, h / 2.0], [w, h / 2.0]])],
        Cloud => vec![SubPath::shape(cloud(w, h))],
        Note => {
            let f = m * 0.22;
            vec![SubPath::shape(vec![[0.0, 0.0], [w - f, 0.0], [w, f], [w, h], [0.0, h]]), SubPath::line(vec![[w - f, 0.0], [w - f, f], [w, f]])]
        }
        ArrowRight | ArrowLeft | ArrowUp | ArrowDown => {
            // Build a right arrow in a unit box then rotate/flip for the others.
            let (bw, bh) = if matches!(geom, ArrowUp | ArrowDown) { (h, w) } else { (w, h) };
            let head = (bh * 0.9).min(bw * 0.5);
            let base = vec![[0.0, bh * 0.28], [bw - head, bh * 0.28], [bw - head, 0.0], [bw, bh / 2.0], [bw - head, bh], [bw - head, bh * 0.72], [0.0, bh * 0.72]];
            let pts = match geom {
                ArrowRight => base,
                ArrowLeft => base.iter().map(|p| [w - p[0], p[1]]).collect(),
                ArrowDown => base.iter().map(|p| [p[1], p[0]]).collect(),
                _ => base.iter().map(|p| [p[1], h - p[0]]).collect(),
            };
            vec![SubPath::shape(pts)]
        }
        ArrowLeftRight => {
            let head = (h * 0.9).min(w * 0.3);
            vec![SubPath::shape(vec![[0.0, h / 2.0], [head, 0.0], [head, h * 0.28], [w - head, h * 0.28], [w - head, 0.0], [w, h / 2.0], [w - head, h], [w - head, h * 0.72], [head, h * 0.72], [head, h]])]
        }
        Chevron => {
            let d = (h * 0.5).min(w * 0.4);
            vec![SubPath::shape(vec![[0.0, 0.0], [w - d, 0.0], [w, h / 2.0], [w - d, h], [0.0, h], [d, h / 2.0]])]
        }
        Callout => {
            let bh = h * 0.75;
            vec![SubPath::shape(vec![[0.0, 0.0], [w, 0.0], [w, bh], [w * 0.45, bh], [w * 0.2, h], [w * 0.25, bh], [0.0, bh]])]
        }
        Heart => vec![SubPath::shape(heart(w, h))],
        Brace => {
            let mut v = arc_pts(w, h * 0.1, w / 2.0, h * 0.1, 1.5 * PI, PI, 8);
            v.push([w / 2.0, h * 0.4]);
            v.extend(arc_pts(0.0, h * 0.4, w / 2.0, h * 0.1, 0.0, PI / 2.0, 8));
            v.extend(arc_pts(0.0, h * 0.6, w / 2.0, h * 0.1, 1.5 * PI, TAU, 8));
            v.push([w / 2.0, h * 0.9]);
            v.extend(arc_pts(w, h * 0.9, w / 2.0, h * 0.1, PI, PI / 2.0, 8));
            vec![SubPath::line(v)]
        }
        Container => {
            let hh = 28.0f32.min(h * 0.4);
            vec![SubPath::shape(rectp(0.0, 0.0, w, h)), SubPath::shaded(rectp(0.0, 0.0, w, hh))]
        }
        Swimlane => {
            let hw = 32.0f32.min(w * 0.4);
            vec![SubPath::shape(rectp(0.0, 0.0, w, h)), SubPath::shaded(rectp(0.0, 0.0, hw, h))]
        }
        Actor => {
            let hr = m * 0.0 + w.min(h * 0.6) * 0.2;
            vec![
                SubPath::outline(ellipse_pts(w / 2.0, hr, hr, hr, 32)),
                SubPath::line(vec![[w / 2.0, 2.0 * hr], [w / 2.0, h * 0.65]]),
                SubPath::line(vec![[0.0, h * 0.35], [w, h * 0.35]]),
                SubPath::line(vec![[0.0, h], [w / 2.0, h * 0.65], [w, h]]),
            ]
        }
        Package => {
            let th = (h * 0.18).min(20.0);
            vec![SubPath::shape(rectp(0.0, th, w, h)), SubPath::shape(rectp(0.0, 0.0, w * 0.4, th))]
        }
        Component => {
            let bw = (w * 0.15).min(18.0);
            let bh = (h * 0.14).min(10.0);
            vec![
                SubPath::shape(rectp(bw / 2.0, 0.0, w, h)),
                SubPath::shape(rectp(0.0, h * 0.25, bw, h * 0.25 + bh)),
                SubPath::shape(rectp(0.0, h * 0.6, bw, h * 0.6 + bh)),
            ]
        }
        Server => {
            let mut v = vec![SubPath::shape(round_rect(w * 0.2, 0.0, w * 0.8, h, m * 0.05))];
            for i in 0..3 {
                let y = h * (0.15 + i as f32 * 0.15);
                v.push(SubPath::shaded(rectp(w * 0.28, y, w * 0.72, y + h * 0.08)));
            }
            v.push(SubPath::shaded(ellipse_pts(w / 2.0, h * 0.82, m * 0.05, m * 0.05, 16)));
            v
        }
        Desktop => vec![
            SubPath::shape(round_rect(0.0, 0.0, w, h * 0.72, m * 0.04)),
            SubPath::shaded(rectp(w * 0.06, h * 0.06, w * 0.94, h * 0.64)),
            SubPath::shape(vec![[w * 0.42, h * 0.72], [w * 0.58, h * 0.72], [w * 0.62, h * 0.9], [w * 0.38, h * 0.9]]),
            SubPath::shape(rectp(w * 0.25, h * 0.9, w * 0.75, h)),
        ],
        Laptop => vec![
            SubPath::shape(round_rect(w * 0.1, 0.0, w * 0.9, h * 0.75, m * 0.04)),
            SubPath::shaded(rectp(w * 0.15, h * 0.07, w * 0.85, h * 0.68)),
            SubPath::shape(vec![[w * 0.1, h * 0.78], [w * 0.9, h * 0.78], [w, h], [0.0, h]]),
        ],
        Firewall => {
            let mut v = vec![SubPath::shape(rectp(0.0, 0.0, w, h))];
            let rows = 4;
            for r in 1..rows {
                let y = h * r as f32 / rows as f32;
                v.push(SubPath::line(vec![[0.0, y], [w, y]]));
            }
            for r in 0..rows {
                let y0 = h * r as f32 / rows as f32;
                let y1 = h * (r + 1) as f32 / rows as f32;
                let off = if r % 2 == 0 { 0.25 } else { 0.0 };
                let mut x = off;
                while x < 1.0 {
                    if x > 0.0 {
                        v.push(SubPath::line(vec![[w * x, y0], [w * x, y1]]));
                    }
                    x += 0.5;
                }
            }
            v
        }
        Router | Switch => {
            let mut v = if geom == Router {
                vec![SubPath::shape(ellipse_pts(w / 2.0, h / 2.0, w / 2.0, h / 2.0, 48))]
            } else {
                vec![SubPath::shape(round_rect(0.0, h * 0.15, w, h * 0.85, m * 0.08))]
            };
            let c = [w / 2.0, h / 2.0];
            let len = m * 0.3;
            for (dx, dy) in [(1.0f32, 0.0f32), (-1.0, 0.0), (0.0, 1.0), (0.0, -1.0)] {
                if geom == Switch && dy != 0.0 {
                    continue;
                }
                let tip = [c[0] + dx * len * 1.3, c[1] + dy * len * 0.9];
                let from = [c[0] + dx * len * 0.2, c[1] + dy * len * 0.15];
                v.push(SubPath::line(vec![from, tip]));
                let (px, py) = (-dy, dx);
                let back = [tip[0] - dx * m * 0.1, tip[1] - dy * m * 0.1];
                v.push(SubPath::line(vec![[back[0] + px * m * 0.07, back[1] + py * m * 0.07], tip, [back[0] - px * m * 0.07, back[1] - py * m * 0.07]]));
            }
            v
        }
        User => {
            let r = w.min(h) * 0.22;
            let mut body = arc_pts(w / 2.0, h, w * 0.45, h * 0.45, PI, TAU, 24);
            body.push([w * 0.95, h]);
            vec![SubPath::shape(ellipse_pts(w / 2.0, h * 0.28, r, r, 32)), SubPath::shape(body)]
        }
        Mobile => vec![
            SubPath::shape(round_rect(w * 0.2, 0.0, w * 0.8, h, m * 0.1)),
            SubPath::shaded(rectp(w * 0.26, h * 0.1, w * 0.74, h * 0.82)),
            SubPath::outline(ellipse_pts(w / 2.0, h * 0.9, m * 0.04, m * 0.04, 12)),
        ],
        Printer => vec![
            SubPath::shape(rectp(w * 0.25, 0.0, w * 0.75, h * 0.35)),
            SubPath::shape(round_rect(0.0, h * 0.3, w, h * 0.78, m * 0.05)),
            SubPath::shape(rectp(w * 0.2, h * 0.65, w * 0.8, h)),
        ],
        EventStart | EventEnd => vec![SubPath::shape(ellipse_pts(w / 2.0, h / 2.0, w / 2.0, h / 2.0, 48))],
        EventIntermediate => vec![
            SubPath::shape(ellipse_pts(w / 2.0, h / 2.0, w / 2.0, h / 2.0, 48)),
            SubPath::outline(ellipse_pts(w / 2.0, h / 2.0, w / 2.0 - 4.0, h / 2.0 - 4.0, 48)),
        ],
        GatewayExclusive | GatewayParallel | GatewayInclusive => {
            let mut v = vec![SubPath::shape(vec![[w / 2.0, 0.0], [w, h / 2.0], [w / 2.0, h], [0.0, h / 2.0]])];
            match geom {
                GatewayExclusive => {
                    v.push(SubPath::line(vec![[w * 0.35, h * 0.35], [w * 0.65, h * 0.65]]));
                    v.push(SubPath::line(vec![[w * 0.65, h * 0.35], [w * 0.35, h * 0.65]]));
                }
                GatewayParallel => {
                    v.push(SubPath::line(vec![[w * 0.5, h * 0.27], [w * 0.5, h * 0.73]]));
                    v.push(SubPath::line(vec![[w * 0.27, h * 0.5], [w * 0.73, h * 0.5]]));
                }
                _ => v.push(SubPath::outline(ellipse_pts(w / 2.0, h / 2.0, w * 0.2, h * 0.2, 32))),
            }
            v
        }
        Custom => match &s.paths {
            Some(ps) => ps.iter().map(|cp| SubPath {
                pts: scale(&cp.points, w, h),
                closed: cp.closed,
                fill: cp.filled,
                stroke: cp.stroked,
                shade: false,
                fill_c: cp.fill_color,
                line_c: cp.line_color,
            }).collect(),
            None => vec![SubPath::shape(rectp(0.0, 0.0, w, h))],
        },
    }
}

/// Geometries whose label sits underneath the drawing (icons).
pub fn label_below(geom: Geom) -> bool {
    use Geom::*;
    matches!(geom, Actor | Server | Desktop | Laptop | Firewall | Router | Switch | User | Mobile | Printer | EventStart | EventEnd | EventIntermediate | GatewayExclusive | GatewayParallel | GatewayInclusive | Image)
}

pub fn text_box(geom: Geom, s: &Shape) -> TextBox {
    let (w, h) = (s.w, s.h);
    let pad = 4.0;
    use Geom::*;
    let tb = |x: f32, y: f32, ww: f32, hh: f32| TextBox { x, y, w: ww.max(4.0), h: hh.max(4.0), angle: 0.0 };
    if label_below(geom) {
        return tb(-w * 0.75, h + 2.0, w * 2.5, (s.text_style.size * 3.2).max(24.0));
    }
    match geom {
        Can => {
            let ry = (h * 0.12).min(w * 0.25);
            tb(pad, 2.0 * ry, w - 2.0 * pad, h - 3.0 * ry)
        }
        Container => tb(pad, 0.0, w - 2.0 * pad, 28.0f32.min(h * 0.4)),
        Swimlane => {
            let hw = 32.0f32.min(w * 0.4);
            TextBox { x: hw / 2.0 - h / 2.0, y: h / 2.0 - hw / 2.0, w: h, h: hw, angle: -90.0 }
        }
        Package => {
            let th = (h * 0.18).min(20.0);
            tb(pad, th, w - 2.0 * pad, h - th)
        }
        Diamond | Sort => tb(w * 0.2, h * 0.2, w * 0.6, h * 0.6),
        Triangle | Extract => tb(w * 0.2, h * 0.4, w * 0.6, h * 0.55),
        Merge => tb(w * 0.2, 0.0, w * 0.6, h * 0.55),
        Document | MultiDocument => tb(pad, 0.0, w - 2.0 * pad, h * 0.85),
        Callout => tb(pad, 0.0, w - 2.0 * pad, h * 0.75),
        PredefinedProcess => tb(w * 0.1 + pad, 0.0, w * 0.8 - 2.0 * pad, h),
        Brace => tb(w, 0.0, 120.0, h),
        _ => tb(pad, pad, w - 2.0 * pad, h - 2.0 * pad),
    }
}

/// Connection points in local coordinates.
pub fn conn_points(geom: Geom, s: &Shape) -> Vec<P> {
    let (w, h) = (s.w, s.h);
    use Geom::*;
    let mid4 = vec![[w / 2.0, 0.0], [w, h / 2.0], [w / 2.0, h], [0.0, h / 2.0]];
    match geom {
        Rect | RoundRect | Text | Image | Container | Swimlane | Note | Package | Component | Card | InternalStorage | PredefinedProcess | Firewall | Desktop | Laptop | Server | Printer | Mobile => {
            let mut v = mid4;
            v.extend([[0.0, 0.0], [w, 0.0], [w, h], [0.0, h]]);
            v
        }
        Triangle | Extract => vec![[w / 2.0, 0.0], [w * 0.75, h / 2.0], [w / 2.0, h], [w * 0.25, h / 2.0], [0.0, h], [w, h]],
        Merge => vec![[w / 2.0, 0.0], [w * 0.75, h / 2.0], [w / 2.0, h], [w * 0.25, h / 2.0], [0.0, 0.0], [w, 0.0]],
        Parallelogram => {
            let d = (w * 0.2).min(h * 0.6);
            vec![[w / 2.0, 0.0], [w - d / 2.0, h / 2.0], [w / 2.0, h], [d / 2.0, h / 2.0]]
        }
        _ => mid4,
    }
}

// ---------- transforms ----------

pub fn to_page(s: &Shape, p: P) -> P {
    let (cx, cy) = (s.w / 2.0, s.h / 2.0);
    let mut x = p[0] - cx;
    let mut y = p[1] - cy;
    if s.flip_x {
        x = -x;
    }
    if s.flip_y {
        y = -y;
    }
    let a = s.angle.to_radians();
    let (sn, cs) = a.sin_cos();
    let rx = x * cs - y * sn;
    let ry = x * sn + y * cs;
    [s.x + cx + rx, s.y + cy + ry]
}

pub fn to_local(s: &Shape, p: P) -> P {
    let (cx, cy) = (s.w / 2.0, s.h / 2.0);
    let x = p[0] - s.x - cx;
    let y = p[1] - s.y - cy;
    let a = -s.angle.to_radians();
    let (sn, cs) = a.sin_cos();
    let mut rx = x * cs - y * sn;
    let mut ry = x * sn + y * cs;
    if s.flip_x {
        rx = -rx;
    }
    if s.flip_y {
        ry = -ry;
    }
    [rx + cx, ry + cy]
}

/// Axis-aligned bounds of a (possibly rotated) shape in page space.
pub fn page_bounds(s: &Shape) -> [f32; 4] {
    if s.angle.abs() < 0.01 {
        return [s.x, s.y, s.x + s.w, s.y + s.h];
    }
    let c = [to_page(s, [0.0, 0.0]), to_page(s, [s.w, 0.0]), to_page(s, [s.w, s.h]), to_page(s, [0.0, s.h])];
    let mut b = [f32::MAX, f32::MAX, f32::MIN, f32::MIN];
    for p in c {
        b[0] = b[0].min(p[0]);
        b[1] = b[1].min(p[1]);
        b[2] = b[2].max(p[0]);
        b[3] = b[3].max(p[1]);
    }
    b
}

// ---------- hit testing ----------

pub fn point_in_poly(p: P, poly: &[P]) -> bool {
    let mut inside = false;
    let n = poly.len();
    if n < 3 {
        return false;
    }
    let mut j = n - 1;
    for i in 0..n {
        let (a, b) = (poly[i], poly[j]);
        if (a[1] > p[1]) != (b[1] > p[1]) && p[0] < (b[0] - a[0]) * (p[1] - a[1]) / (b[1] - a[1] + 1e-9) + a[0] {
            inside = !inside;
        }
        j = i;
    }
    inside
}

pub fn dist_to_segment(p: P, a: P, b: P) -> f32 {
    let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
    let l2 = dx * dx + dy * dy;
    let t = if l2 < 1e-9 { 0.0 } else { (((p[0] - a[0]) * dx + (p[1] - a[1]) * dy) / l2).clamp(0.0, 1.0) };
    let q = [a[0] + t * dx, a[1] + t * dy];
    ((p[0] - q[0]).powi(2) + (p[1] - q[1]).powi(2)).sqrt()
}

pub fn dist_to_polyline(p: P, pts: &[P]) -> f32 {
    pts.windows(2).map(|w| dist_to_segment(p, w[0], w[1])).fold(f32::MAX, f32::min)
}

pub fn polyline_midpoint(pts: &[P]) -> P {
    let total: f32 = pts.windows(2).map(|w| dist(w[0], w[1])).sum();
    let mut acc = 0.0;
    for w in pts.windows(2) {
        let d = dist(w[0], w[1]);
        if acc + d >= total / 2.0 && d > 0.0 {
            let t = (total / 2.0 - acc) / d;
            return [w[0][0] + (w[1][0] - w[0][0]) * t, w[0][1] + (w[1][1] - w[0][1]) * t];
        }
        acc += d;
    }
    pts.first().copied().unwrap_or([0.0, 0.0])
}

pub fn dist(a: P, b: P) -> f32 {
    ((a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2)).sqrt()
}

// ---------- triangulation (ear clipping) ----------

fn area(poly: &[P]) -> f32 {
    let mut a = 0.0;
    for i in 0..poly.len() {
        let (p, q) = (poly[i], poly[(i + 1) % poly.len()]);
        a += p[0] * q[1] - q[0] * p[1];
    }
    a / 2.0
}

fn cross(o: P, a: P, b: P) -> f32 {
    (a[0] - o[0]) * (b[1] - o[1]) - (a[1] - o[1]) * (b[0] - o[0])
}

fn in_tri(p: P, a: P, b: P, c: P) -> bool {
    let d1 = cross(a, b, p);
    let d2 = cross(b, c, p);
    let d3 = cross(c, a, p);
    let neg = d1 < 0.0 || d2 < 0.0 || d3 < 0.0;
    let pos = d1 > 0.0 || d2 > 0.0 || d3 > 0.0;
    !(neg && pos)
}

/// Triangulate a simple polygon; returns index triples.
pub fn triangulate(poly: &[P]) -> Vec<[u32; 3]> {
    let n = poly.len();
    let mut out = Vec::new();
    if n < 3 {
        return out;
    }
    let mut idx: Vec<usize> = (0..n).collect();
    if area(poly) < 0.0 {
        idx.reverse();
    }
    let mut guard = 0;
    while idx.len() > 3 && guard < n * n {
        guard += 1;
        let m = idx.len();
        let mut clipped = false;
        for i in 0..m {
            let (ia, ib, ic) = (idx[(i + m - 1) % m], idx[i], idx[(i + 1) % m]);
            let (a, b, c) = (poly[ia], poly[ib], poly[ic]);
            let cr = cross(a, b, c);
            if cr <= 1e-7 {
                if cr.abs() <= 1e-7 {
                    // Degenerate (collinear) vertex: drop it.
                    idx.remove(i);
                    clipped = true;
                    break;
                }
                continue;
            }
            let mut ok = true;
            for &j in &idx {
                if j == ia || j == ib || j == ic {
                    continue;
                }
                if in_tri(poly[j], a, b, c) {
                    ok = false;
                    break;
                }
            }
            if ok {
                out.push([ia as u32, ib as u32, ic as u32]);
                idx.remove(i);
                clipped = true;
                break;
            }
        }
        if !clipped {
            // Self-intersecting or numerically awkward: fan the rest.
            for i in 1..idx.len() - 1 {
                out.push([idx[0] as u32, idx[i] as u32, idx[i + 1] as u32]);
            }
            return out;
        }
    }
    if idx.len() == 3 {
        out.push([idx[0] as u32, idx[1] as u32, idx[2] as u32]);
    }
    out
}

/// Split a polyline into dash segments.
pub fn dash_polyline(pts: &[P], pattern: &[f32], width: f32) -> Vec<Vec<P>> {
    if pattern.is_empty() {
        return vec![pts.to_vec()];
    }
    let pat: Vec<f32> = pattern.iter().map(|v| v * width.max(1.0)).collect();
    let mut out = Vec::new();
    let mut cur: Vec<P> = Vec::new();
    let mut pi = 0;
    let mut left = pat[0];
    let mut on = true;
    for w in pts.windows(2) {
        let (mut a, b) = (w[0], w[1]);
        let mut seg = dist(a, b);
        while seg > 1e-6 {
            let step = left.min(seg);
            let t = step / seg;
            let np = [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t];
            if on {
                if cur.is_empty() {
                    cur.push(a);
                }
                cur.push(np);
            }
            seg -= step;
            left -= step;
            a = np;
            if left <= 1e-6 {
                if on && cur.len() > 1 {
                    out.push(std::mem::take(&mut cur));
                }
                cur.clear();
                on = !on;
                pi = (pi + 1) % pat.len();
                left = pat[pi];
            }
        }
    }
    if on && cur.len() > 1 {
        out.push(cur);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn triangulate_concave() {
        let poly = vec![[0.0, 0.0], [10.0, 0.0], [10.0, 10.0], [5.0, 4.0], [0.0, 10.0]];
        let t = triangulate(&poly);
        assert_eq!(t.len(), 3);
    }
    #[test]
    fn transform_roundtrip() {
        let mut s = crate::stencils::make_shape("basic.rectangle", 1, 50.0, 60.0);
        s.angle = 33.0;
        s.flip_x = true;
        let p = [12.0, 7.0];
        let q = to_local(&s, to_page(&s, p));
        assert!((p[0] - q[0]).abs() < 1e-3 && (p[1] - q[1]).abs() < 1e-3);
    }
    #[test]
    fn all_geoms_produce_paths() {
        for m in crate::stencils::masters() {
            let s = crate::stencils::make_shape(m.key, 1, 0.0, 0.0);
            let o = outline(m.geom, &s);
            assert!(!o.is_empty(), "{}", m.key);
            for sp in o {
                assert!(sp.pts.iter().all(|p| p[0].is_finite() && p[1].is_finite()), "{}", m.key);
            }
        }
    }
}
