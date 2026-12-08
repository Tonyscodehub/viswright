//! Built-in stencil catalogue (masters) and imported user stencils.

use crate::geometry::Geom;
use crate::model::*;
use serde::{Deserialize, Serialize};

pub struct Master {
    pub key: &'static str,
    pub name: &'static str,
    pub category: &'static str,
    pub geom: Geom,
    pub w: f32,
    pub h: f32,
    pub text: &'static str,
    pub fill: Option<Rgba>,
    pub line: Option<Rgba>,
}

const fn m(key: &'static str, name: &'static str, category: &'static str, geom: Geom, w: f32, h: f32) -> Master {
    Master { key, name, category, geom, w, h, text: "", fill: None, line: None }
}

const fn mt(key: &'static str, name: &'static str, category: &'static str, geom: Geom, w: f32, h: f32, text: &'static str) -> Master {
    Master { key, name, category, geom, w, h, text, fill: None, line: None }
}

pub const CATEGORIES: &[&str] = &[
    "Basic Shapes",
    "Flowchart",
    "Arrows & Callouts",
    "Containers & Swimlanes",
    "UML",
    "Network & IT",
    "BPMN",
    "Org Chart",
    "Entity Relationship",
];

use Geom::*;

static MASTERS: &[Master] = &[
    // Basic
    m("basic.rectangle", "Rectangle", "Basic Shapes", Rect, 120.0, 72.0),
    m("basic.square", "Square", "Basic Shapes", Rect, 80.0, 80.0),
    m("basic.roundrect", "Rounded rectangle", "Basic Shapes", RoundRect, 120.0, 72.0),
    m("basic.ellipse", "Ellipse", "Basic Shapes", Ellipse, 120.0, 72.0),
    m("basic.circle", "Circle", "Basic Shapes", Ellipse, 80.0, 80.0),
    m("basic.diamond", "Diamond", "Basic Shapes", Diamond, 96.0, 96.0),
    m("basic.triangle", "Triangle", "Basic Shapes", Triangle, 96.0, 84.0),
    m("basic.righttriangle", "Right triangle", "Basic Shapes", RightTriangle, 96.0, 84.0),
    m("basic.pentagon", "Pentagon", "Basic Shapes", Pentagon, 96.0, 92.0),
    m("basic.hexagon", "Hexagon", "Basic Shapes", Hexagon, 110.0, 80.0),
    m("basic.octagon", "Octagon", "Basic Shapes", Octagon, 90.0, 90.0),
    m("basic.parallelogram", "Parallelogram", "Basic Shapes", Parallelogram, 120.0, 64.0),
    m("basic.trapezoid", "Trapezoid", "Basic Shapes", Trapezoid, 120.0, 72.0),
    m("basic.star", "Star", "Basic Shapes", Star, 96.0, 92.0),
    m("basic.cross", "Cross", "Basic Shapes", Cross, 84.0, 84.0),
    m("basic.can", "Cylinder", "Basic Shapes", Can, 84.0, 100.0),
    m("basic.cube", "Cube", "Basic Shapes", Cube, 96.0, 96.0),
    m("basic.cloud", "Cloud", "Basic Shapes", Cloud, 140.0, 90.0),
    m("basic.heart", "Heart", "Basic Shapes", Heart, 90.0, 84.0),
    m("basic.note", "Note", "Basic Shapes", Note, 110.0, 90.0),
    mt("basic.text", "Text block", "Basic Shapes", Text, 140.0, 30.0, "Text"),
    // Flowchart
    mt("flow.process", "Process", "Flowchart", Rect, 120.0, 64.0, ""),
    m("flow.decision", "Decision", "Flowchart", Diamond, 120.0, 84.0),
    mt("flow.terminator", "Start/End", "Flowchart", Terminator, 120.0, 52.0, ""),
    m("flow.data", "Data", "Flowchart", Parallelogram, 120.0, 64.0),
    m("flow.document", "Document", "Flowchart", Document, 120.0, 72.0),
    m("flow.multidocument", "Multiple documents", "Flowchart", MultiDocument, 120.0, 80.0),
    m("flow.subprocess", "Subprocess", "Flowchart", PredefinedProcess, 120.0, 64.0),
    m("flow.manualinput", "Manual input", "Flowchart", ManualInput, 120.0, 64.0),
    m("flow.manualop", "Manual operation", "Flowchart", ManualOperation, 120.0, 64.0),
    m("flow.preparation", "Preparation", "Flowchart", Hexagon, 120.0, 64.0),
    m("flow.database", "Database", "Flowchart", Can, 90.0, 96.0),
    m("flow.storeddata", "Stored data", "Flowchart", StoredData, 120.0, 64.0),
    m("flow.internalstorage", "Internal storage", "Flowchart", InternalStorage, 96.0, 80.0),
    m("flow.offpage", "Off-page reference", "Flowchart", OffPage, 64.0, 64.0),
    m("flow.onpage", "On-page reference", "Flowchart", Ellipse, 44.0, 44.0),
    m("flow.delay", "Delay", "Flowchart", Delay, 110.0, 64.0),
    m("flow.display", "Display", "Flowchart", Display, 120.0, 64.0),
    m("flow.card", "Card", "Flowchart", Card, 110.0, 64.0),
    m("flow.tape", "Paper tape", "Flowchart", PunchedTape, 120.0, 72.0),
    m("flow.merge", "Merge", "Flowchart", Merge, 80.0, 64.0),
    m("flow.extract", "Extract", "Flowchart", Extract, 80.0, 64.0),
    m("flow.or", "Or", "Flowchart", Or, 48.0, 48.0),
    m("flow.summing", "Summing junction", "Flowchart", SummingJunction, 48.0, 48.0),
    m("flow.collate", "Collate", "Flowchart", Collate, 64.0, 72.0),
    m("flow.sort", "Sort", "Flowchart", Sort, 72.0, 72.0),
    // Arrows & callouts
    m("arrow.right", "Right arrow", "Arrows & Callouts", ArrowRight, 120.0, 56.0),
    m("arrow.left", "Left arrow", "Arrows & Callouts", ArrowLeft, 120.0, 56.0),
    m("arrow.up", "Up arrow", "Arrows & Callouts", ArrowUp, 56.0, 120.0),
    m("arrow.down", "Down arrow", "Arrows & Callouts", ArrowDown, 56.0, 120.0),
    m("arrow.leftright", "Double arrow", "Arrows & Callouts", ArrowLeftRight, 140.0, 56.0),
    m("arrow.chevron", "Chevron", "Arrows & Callouts", Chevron, 120.0, 60.0),
    mt("callout.speech", "Callout", "Arrows & Callouts", Callout, 140.0, 90.0, "Callout"),
    m("callout.brace", "Brace", "Arrows & Callouts", Brace, 24.0, 120.0),
    // Containers
    mt("container.plain", "Container", "Containers & Swimlanes", Container, 320.0, 220.0, "Container"),
    mt("container.swimlane", "Swimlane", "Containers & Swimlanes", Swimlane, 640.0, 150.0, "Function"),
    mt("container.group", "Group box", "Containers & Swimlanes", RoundRect, 300.0, 200.0, ""),
    // UML
    mt("uml.class", "Class", "UML", Rect, 160.0, 120.0, "ClassName\n---\n+ attribute: Type\n---\n+ operation(): Type"),
    mt("uml.interface", "Interface", "UML", Rect, 160.0, 90.0, "<<interface>>\nName\n---\n+ operation()"),
    mt("uml.actor", "Actor", "UML", Actor, 40.0, 80.0, "Actor"),
    mt("uml.usecase", "Use case", "UML", Ellipse, 140.0, 70.0, "Use case"),
    mt("uml.package", "Package", "UML", Package, 160.0, 110.0, "Package"),
    mt("uml.component", "Component", "UML", Component, 150.0, 80.0, "Component"),
    mt("uml.note", "Comment", "UML", Note, 130.0, 80.0, "Comment"),
    mt("uml.node", "Node", "UML", Cube, 140.0, 100.0, "Node"),
    mt("uml.state", "State", "UML", RoundRect, 130.0, 64.0, "State"),
    m("uml.initial", "Initial state", "UML", EventEnd, 30.0, 30.0),
    m("uml.final", "Final state", "UML", EventIntermediate, 34.0, 34.0),
    m("uml.lifeline", "Lifeline", "UML", Rect, 110.0, 40.0),
    // Network
    mt("net.server", "Server", "Network & IT", Server, 56.0, 84.0, "Server"),
    mt("net.desktop", "Desktop", "Network & IT", Desktop, 80.0, 70.0, "PC"),
    mt("net.laptop", "Laptop", "Network & IT", Laptop, 86.0, 60.0, "Laptop"),
    mt("net.mobile", "Mobile device", "Network & IT", Mobile, 44.0, 76.0, "Mobile"),
    mt("net.printer", "Printer", "Network & IT", Printer, 76.0, 64.0, "Printer"),
    mt("net.firewall", "Firewall", "Network & IT", Firewall, 80.0, 64.0, "Firewall"),
    mt("net.router", "Router", "Network & IT", Router, 70.0, 70.0, "Router"),
    mt("net.switch", "Switch", "Network & IT", Switch, 100.0, 50.0, "Switch"),
    mt("net.cloud", "Cloud / Internet", "Network & IT", Cloud, 150.0, 96.0, "Internet"),
    mt("net.database", "Database", "Network & IT", Can, 70.0, 84.0, "Database"),
    mt("net.user", "User", "Network & IT", User, 60.0, 70.0, "User"),
    mt("net.app", "Application", "Network & IT", RoundRect, 130.0, 70.0, "Application"),
    // BPMN
    mt("bpmn.task", "Task", "BPMN", RoundRect, 120.0, 80.0, "Task"),
    mt("bpmn.subprocess", "Sub-process", "BPMN", RoundRect, 140.0, 90.0, "Sub-process"),
    m("bpmn.start", "Start event", "BPMN", EventStart, 40.0, 40.0),
    m("bpmn.intermediate", "Intermediate event", "BPMN", EventIntermediate, 40.0, 40.0),
    m("bpmn.end", "End event", "BPMN", EventEnd, 40.0, 40.0),
    m("bpmn.xor", "Exclusive gateway", "BPMN", GatewayExclusive, 52.0, 52.0),
    m("bpmn.and", "Parallel gateway", "BPMN", GatewayParallel, 52.0, 52.0),
    m("bpmn.or", "Inclusive gateway", "BPMN", GatewayInclusive, 52.0, 52.0),
    mt("bpmn.dataobject", "Data object", "BPMN", Note, 44.0, 56.0, ""),
    mt("bpmn.datastore", "Data store", "BPMN", Can, 60.0, 56.0, ""),
    mt("bpmn.pool", "Pool / lane", "BPMN", Swimlane, 640.0, 160.0, "Pool"),
    // Org chart
    mt("org.executive", "Executive", "Org Chart", Rect, 150.0, 64.0, "Name\nTitle"),
    mt("org.manager", "Manager", "Org Chart", Rect, 150.0, 64.0, "Name\nTitle"),
    mt("org.position", "Position", "Org Chart", Rect, 150.0, 64.0, "Name\nTitle"),
    mt("org.vacancy", "Vacancy", "Org Chart", Rect, 150.0, 64.0, "Vacant"),
    mt("org.assistant", "Assistant", "Org Chart", RoundRect, 140.0, 56.0, "Name\nAssistant"),
    // ER
    mt("er.entity", "Entity", "Entity Relationship", Container, 170.0, 140.0, "Entity"),
    mt("er.relationship", "Relationship", "Entity Relationship", Diamond, 120.0, 70.0, "relates"),
    mt("er.attribute", "Attribute", "Entity Relationship", Ellipse, 110.0, 50.0, "attribute"),
    mt("er.weakentity", "Weak entity", "Entity Relationship", Rect, 140.0, 64.0, "Weak entity"),
    // Internal (not shown in the panel)
    m("internal.image", "Picture", "", Image, 160.0, 120.0),
    m("internal.custom", "Custom", "", Custom, 100.0, 100.0),
    m("internal.connector", "Connector", "", Rect, 0.0, 0.0),
];

pub fn masters() -> &'static [Master] {
    MASTERS
}

pub fn master(key: &str) -> Option<&'static Master> {
    MASTERS.iter().find(|m| m.key == key)
}

pub fn geom_of(s: &Shape) -> Geom {
    if s.paths.is_some() {
        return Geom::Custom;
    }
    master(&s.kind).map(|m| m.geom).unwrap_or(Geom::Rect)
}

fn category_style(key: &str) -> (Style, TextStyle) {
    let mut st = Style::default();
    let mut ts = TextStyle::default();
    let cat = key.split('.').next().unwrap_or("");
    match cat {
        "flow" => {
            st.fill = Rgba::rgb(0xDD, 0xEB, 0xF7);
            st.line = Rgba::rgb(0x2E, 0x5C, 0x8A);
        }
        "net" => {
            st.fill = Rgba::rgb(0xE8, 0xF1, 0xFA);
            st.line = Rgba::rgb(0x33, 0x4E, 0x6B);
        }
        "bpmn" => {
            st.fill = Rgba::rgb(0xFF, 0xF8, 0xE1);
            st.line = Rgba::rgb(0x7A, 0x5C, 0x00);
        }
        "uml" => {
            st.fill = Rgba::rgb(0xFF, 0xFD, 0xE7);
            st.line = Rgba::rgb(0x55, 0x4E, 0x2A);
        }
        "org" => {
            st.fill = Rgba::rgb(0xE3, 0xF2, 0xE8);
            st.line = Rgba::rgb(0x2E, 0x6B, 0x45);
        }
        "er" => {
            st.fill = Rgba::rgb(0xF3, 0xE8, 0xF8);
            st.line = Rgba::rgb(0x5E, 0x35, 0x7A);
        }
        "container" => {
            st.fill = Rgba::rgb(0xF7, 0xF9, 0xFB);
            st.line = Rgba::rgb(0x8A, 0x9B, 0xAD);
            ts.valign = VAlign::Middle;
        }
        _ => {}
    }
    match key {
        "basic.text" => {
            st.fill = Rgba::NONE;
            st.line = Rgba::NONE;
        }
        "basic.note" | "uml.note" => st.fill = Rgba::rgb(0xFF, 0xF4, 0xB3),
        "bpmn.start" => {
            st.fill = Rgba::rgb(0xE8, 0xF5, 0xE9);
            st.line = Rgba::rgb(0x2E, 0x7D, 0x32);
        }
        "bpmn.end" => {
            st.fill = Rgba::rgb(0xFF, 0xEB, 0xEE);
            st.line = Rgba::rgb(0xC6, 0x28, 0x28);
            st.line_width = 3.5;
        }
        "uml.initial" => {
            st.fill = Rgba::rgb(0x20, 0x20, 0x20);
            st.line = Rgba::rgb(0x20, 0x20, 0x20);
        }
        "uml.class" | "uml.interface" => ts.valign = VAlign::Top,
        "uml.actor" | "callout.brace" => st.fill = Rgba::NONE,
        "org.vacancy" => st.dash = Dash::Dash,
        "org.executive" => {
            st.fill = Rgba::rgb(0x2E, 0x6B, 0x45);
            ts.color = Rgba::WHITE;
            ts.bold = true;
        }
        "container.group" => {
            st.dash = Dash::Dash;
            st.fill = Rgba::NONE;
        }
        "er.weakentity" => st.line_width = 3.0,
        "internal.image" => {
            st.fill = Rgba::NONE;
            st.line = Rgba::NONE;
        }
        _ => {}
    }
    (st, ts)
}

/// Create a shape from a master, centred on (cx, cy).
pub fn make_shape(key: &str, id: u64, cx: f32, cy: f32) -> Shape {
    let mm = master(key).unwrap_or(&MASTERS[0]);
    let (mut style, text_style) = category_style(mm.key);
    if let Some(f) = mm.fill {
        style.fill = f;
    }
    if let Some(l) = mm.line {
        style.line = l;
    }
    let data = match mm.category {
        "Org Chart" => vec![
            DataField { label: "Name".into(), value: String::new() },
            DataField { label: "Title".into(), value: String::new() },
            DataField { label: "Department".into(), value: String::new() },
            DataField { label: "Email".into(), value: String::new() },
        ],
        "Network & IT" => vec![
            DataField { label: "Hostname".into(), value: String::new() },
            DataField { label: "IP address".into(), value: String::new() },
            DataField { label: "Owner".into(), value: String::new() },
        ],
        "Flowchart" | "BPMN" => vec![
            DataField { label: "Owner".into(), value: String::new() },
            DataField { label: "Duration".into(), value: String::new() },
            DataField { label: "Cost".into(), value: String::new() },
        ],
        _ => Vec::new(),
    };
    Shape {
        id,
        kind: mm.key.to_string(),
        x: cx - mm.w / 2.0,
        y: cy - mm.h / 2.0,
        w: mm.w,
        h: mm.h,
        angle: 0.0,
        flip_x: false,
        flip_y: false,
        text: mm.text.to_string(),
        style,
        text_style,
        data,
        layer: 0,
        group: None,
        locked: false,
        hyperlink: String::new(),
        comment: String::new(),
        image: None,
        paths: None,
        connector: None,
    }
}

pub fn make_connector(id: u64, start: End, end: End, routing: Routing) -> Shape {
    let mut s = make_shape("internal.connector", id, 0.0, 0.0);
    s.style.fill = Rgba::NONE;
    s.style.line = Rgba::rgb(0x40, 0x40, 0x40);
    s.style.line_width = 1.5;
    s.text_style.size = 10.0;
    s.connector = Some(ConnectorData { start, end, routing, arrow_start: Arrow::None, arrow_end: Arrow::Filled, bend: 0.0, arrow_size: 1.0 });
    s
}

// ---------- imported (user) stencils ----------

/// A master imported from a Visio stencil (.vssx/.vssm) or drawing (.vsdx).
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct UserMaster {
    pub name: String,
    pub w: f32,
    pub h: f32,
    pub text: String,
    pub style: Style,
    pub text_style: TextStyle,
    pub paths: Vec<CustomPath>,
    #[serde(default)]
    pub data: Vec<DataField>,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct UserStencil {
    pub name: String,
    pub masters: Vec<UserMaster>,
}

impl UserMaster {
    pub fn instantiate(&self, id: u64, cx: f32, cy: f32) -> Shape {
        let mut s = make_shape("internal.custom", id, cx, cy);
        s.x = cx - self.w / 2.0;
        s.y = cy - self.h / 2.0;
        s.w = self.w;
        s.h = self.h;
        s.text = self.text.clone();
        s.style = self.style.clone();
        s.text_style = self.text_style.clone();
        s.paths = Some(self.paths.clone());
        s.data = self.data.clone();
        s
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn keys_unique() {
        let mut k: Vec<_> = super::masters().iter().map(|m| m.key).collect();
        let n = k.len();
        k.sort();
        k.dedup();
        assert_eq!(n, k.len());
    }
}
