use crate::json::JsonVal;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FillKind {
    None,
    Solid,
    Hatch,
    LinearGradient,
}

impl FillKind {
    pub fn as_str(self) -> &'static str {
        match self {
            FillKind::None => "none",
            FillKind::Solid => "solid",
            FillKind::Hatch => "hatch",
            FillKind::LinearGradient => "gradient",
        }
    }

    pub fn from_str(s: &str) -> Self {
        match s {
            "solid" => FillKind::Solid,
            "hatch" => FillKind::Hatch,
            "gradient" => FillKind::LinearGradient,
            _ => FillKind::None,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DashKind {
    Solid,
    Dashed,
    Dotted,
    DashDot,
}

impl DashKind {
    pub fn as_str(self) -> &'static str {
        match self {
            DashKind::Solid => "solid",
            DashKind::Dashed => "dashed",
            DashKind::Dotted => "dotted",
            DashKind::DashDot => "dashdot",
        }
    }

    pub fn from_str(s: &str) -> Self {
        match s {
            "dashed" => DashKind::Dashed,
            "dotted" => DashKind::Dotted,
            "dashdot" => DashKind::DashDot,
            _ => DashKind::Solid,
        }
    }

    pub fn svg_dasharray(self, stroke_width: f32) -> Option<String> {
        let sw = stroke_width.max(1.0);
        match self {
            DashKind::Solid => None,
            DashKind::Dashed => Some(format!("{:.1},{:.1}", sw * 3.8, sw * 2.4)),
            DashKind::Dotted => Some(format!("{:.1},{:.1}", sw * 1.0, sw * 2.2)),
            DashKind::DashDot => Some(format!(
                "{:.1},{:.1},{:.1},{:.1}",
                sw * 4.0,
                sw * 2.0,
                sw * 1.0,
                sw * 2.0
            )),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ArrowKind {
    None,
    Stealth,
    Triangle,
    Open,
    Bar,
    Circle,
}

impl ArrowKind {
    pub fn as_str(self) -> &'static str {
        match self {
            ArrowKind::None => "none",
            ArrowKind::Stealth => "stealth",
            ArrowKind::Triangle => "triangle",
            ArrowKind::Open => "open",
            ArrowKind::Bar => "bar",
            ArrowKind::Circle => "circle",
        }
    }

    pub fn from_str(s: &str) -> Self {
        match s {
            "stealth" => ArrowKind::Stealth,
            "triangle" => ArrowKind::Triangle,
            "open" => ArrowKind::Open,
            "bar" => ArrowKind::Bar,
            "circle" => ArrowKind::Circle,
            _ => ArrowKind::None,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct ShapeStyle {
    pub fill_kind: FillKind,
    pub fill_color: String,
    pub fill_color2: String,
    pub hatch_angle: f32,
    pub hatch_spacing: f32,
    pub stroke_enabled: bool,
    pub stroke_color: String,
    pub stroke_width: f32,
    pub dash: DashKind,
    pub arrow_start: ArrowKind,
    pub arrow_mid: ArrowKind,
    pub arrow_end: ArrowKind,
    pub opacity: f32,
}

impl Default for ShapeStyle {
    fn default() -> Self {
        Self {
            fill_kind: FillKind::None,
            fill_color: "#e2e8f0".to_string(),
            fill_color2: "#94a3b8".to_string(),
            hatch_angle: 45.0,
            hatch_spacing: 8.0,
            stroke_enabled: true,
            stroke_color: "#0f172a".to_string(),
            stroke_width: 1.8,
            dash: DashKind::Solid,
            arrow_start: ArrowKind::None,
            arrow_mid: ArrowKind::None,
            arrow_end: ArrowKind::None,
            opacity: 1.0,
        }
    }
}

impl ShapeStyle {
    pub fn to_json(&self) -> JsonVal {
        let mut o = JsonVal::obj();
        o.insert("fillKind", JsonVal::Str(self.fill_kind.as_str().to_string()));
        o.insert("fillColor", JsonVal::Str(self.fill_color.clone()));
        o.insert("fillColor2", JsonVal::Str(self.fill_color2.clone()));
        o.insert("hatchAngle", JsonVal::Num(self.hatch_angle as f64));
        o.insert("hatchSpacing", JsonVal::Num(self.hatch_spacing as f64));
        o.insert("strokeEnabled", JsonVal::Bool(self.stroke_enabled));
        o.insert("strokeColor", JsonVal::Str(self.stroke_color.clone()));
        o.insert("strokeWidth", JsonVal::Num(self.stroke_width as f64));
        o.insert("dash", JsonVal::Str(self.dash.as_str().to_string()));
        o.insert("arrowStart", JsonVal::Str(self.arrow_start.as_str().to_string()));
        o.insert("arrowMid", JsonVal::Str(self.arrow_mid.as_str().to_string()));
        o.insert("arrowEnd", JsonVal::Str(self.arrow_end.as_str().to_string()));
        o.insert("opacity", JsonVal::Num(self.opacity as f64));
        o
    }

    pub fn apply_patch(&mut self, patch: &JsonVal) {
        if let Some(s) = patch.get_str("fillKind") {
            self.fill_kind = FillKind::from_str(s);
        }
        if let Some(s) = patch.get_str("fillColor") {
            self.fill_color = s.to_string();
        }
        if let Some(s) = patch.get_str("fillColor2") {
            self.fill_color2 = s.to_string();
        }
        if let Some(v) = patch.get_f32("hatchAngle") {
            self.hatch_angle = v;
        }
        if let Some(v) = patch.get_f32("hatchSpacing") {
            self.hatch_spacing = v.max(3.0);
        }
        if let Some(b) = patch.get_bool("strokeEnabled") {
            self.stroke_enabled = b;
        }
        if let Some(s) = patch.get_str("strokeColor") {
            self.stroke_color = s.to_string();
        }
        if let Some(v) = patch.get_f32("strokeWidth") {
            self.stroke_width = v.clamp(0.2, 40.0);
        }
        if let Some(s) = patch.get_str("dash") {
            self.dash = DashKind::from_str(s);
        }
        if let Some(s) = patch.get_str("arrowStart") {
            self.arrow_start = ArrowKind::from_str(s);
        }
        if let Some(s) = patch.get_str("arrowMid") {
            self.arrow_mid = ArrowKind::from_str(s);
        }
        if let Some(s) = patch.get_str("arrowEnd") {
            self.arrow_end = ArrowKind::from_str(s);
        }
        if let Some(v) = patch.get_f32("opacity") {
            self.opacity = v.clamp(0.05, 1.0);
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ArcMode {
    Open,
    Pie,
    Chord,
}

impl ArcMode {
    pub fn as_str(self) -> &'static str {
        match self {
            ArcMode::Open => "open",
            ArcMode::Pie => "pie",
            ArcMode::Chord => "chord",
        }
    }

    pub fn from_str(s: &str) -> Self {
        match s {
            "pie" => ArcMode::Pie,
            "chord" => ArcMode::Chord,
            _ => ArcMode::Open,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BezierNodeMode {
    Corner,
    Smooth,
    Symmetric,
}

impl BezierNodeMode {
    pub fn as_str(self) -> &'static str {
        match self {
            BezierNodeMode::Corner => "corner",
            BezierNodeMode::Smooth => "smooth",
            BezierNodeMode::Symmetric => "symmetric",
        }
    }

    pub fn from_str(s: &str) -> Self {
        match s {
            "smooth" => BezierNodeMode::Smooth,
            "symmetric" => BezierNodeMode::Symmetric,
            _ => BezierNodeMode::Corner,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct BezierPoint {
    pub x: f32,
    pub y: f32,
    pub in_x: f32,
    pub in_y: f32,
    pub out_x: f32,
    pub out_y: f32,
    pub mode: BezierNodeMode,
}

impl BezierPoint {
    pub fn corner(x: f32, y: f32) -> Self {
        Self {
            x,
            y,
            in_x: x,
            in_y: y,
            out_x: x,
            out_y: y,
            mode: BezierNodeMode::Corner,
        }
    }

    pub fn to_json(&self) -> JsonVal {
        let mut o = JsonVal::obj();
        o.insert("x", JsonVal::Num(self.x as f64));
        o.insert("y", JsonVal::Num(self.y as f64));
        o.insert("inX", JsonVal::Num(self.in_x as f64));
        o.insert("inY", JsonVal::Num(self.in_y as f64));
        o.insert("outX", JsonVal::Num(self.out_x as f64));
        o.insert("outY", JsonVal::Num(self.out_y as f64));
        o.insert("mode", JsonVal::Str(self.mode.as_str().to_string()));
        o
    }

    pub fn from_json(v: &JsonVal) -> Option<Self> {
        let x = v.get_f32("x")?;
        let y = v.get_f32("y")?;
        Some(Self {
            x,
            y,
            in_x: v.get_f32("inX").unwrap_or(x),
            in_y: v.get_f32("inY").unwrap_or(y),
            out_x: v.get_f32("outX").unwrap_or(x),
            out_y: v.get_f32("outY").unwrap_or(y),
            mode: v
                .get_str("mode")
                .map(BezierNodeMode::from_str)
                .unwrap_or(BezierNodeMode::Corner),
        })
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum NodeKind {
    Rect {
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        rx: f32,
    },
    Ellipse {
        cx: f32,
        cy: f32,
        rx: f32,
        ry: f32,
    },
    Arc {
        cx: f32,
        cy: f32,
        r: f32,
        start_deg: f32,
        end_deg: f32,
        mode: ArcMode,
    },
    Line {
        x1: f32,
        y1: f32,
        x2: f32,
        y2: f32,
    },
    Spring {
        x1: f32,
        y1: f32,
        x2: f32,
        y2: f32,
        coils: u32,
        amplitude: f32,
        lead: f32,
        helical: bool,
    },
    Wave {
        x1: f32,
        y1: f32,
        x2: f32,
        y2: f32,
        wavelengths: f32,
        amplitude: f32,
    },
    Path {
        points: Vec<BezierPoint>,
        closed: bool,
    },
    RichText {
        x: f32,
        y: f32,
        source: String,
        font_size: f32,
        color: String,
    },
}

impl NodeKind {
    pub fn type_name(&self) -> &'static str {
        match self {
            NodeKind::Rect { .. } => "rect",
            NodeKind::Ellipse { .. } => "ellipse",
            NodeKind::Arc { .. } => "arc",
            NodeKind::Line { .. } => "line",
            NodeKind::Spring { .. } => "spring",
            NodeKind::Wave { .. } => "wave",
            NodeKind::Path { .. } => "path",
            NodeKind::RichText { .. } => "richtext",
        }
    }

    pub fn translate(&mut self, dx: f32, dy: f32) {
        match self {
            NodeKind::Rect { x, y, .. } => {
                *x += dx;
                *y += dy;
            }
            NodeKind::Ellipse { cx, cy, .. } => {
                *cx += dx;
                *cy += dy;
            }
            NodeKind::Arc { cx, cy, .. } => {
                *cx += dx;
                *cy += dy;
            }
            NodeKind::Line { x1, y1, x2, y2 }
            | NodeKind::Spring { x1, y1, x2, y2, .. }
            | NodeKind::Wave { x1, y1, x2, y2, .. } => {
                *x1 += dx;
                *y1 += dy;
                *x2 += dx;
                *y2 += dy;
            }
            NodeKind::Path { points, .. } => {
                for p in points {
                    p.x += dx;
                    p.y += dy;
                    p.in_x += dx;
                    p.in_y += dy;
                    p.out_x += dx;
                    p.out_y += dy;
                }
            }
            NodeKind::RichText { x, y, .. } => {
                *x += dx;
                *y += dy;
            }
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Node {
    pub id: u64,
    pub name: String,
    pub layer: String,
    /// Outermost-to-innermost group IDs containing this node (empty = top-level).
    pub group_path: Vec<u64>,
    pub visible: bool,
    pub locked: bool,
    pub rotation_deg: f32,
    pub style: ShapeStyle,
    pub kind: NodeKind,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Document {
    pub width: f32,
    pub height: f32,
    pub background: String,
    pub grid_size: f32,
    pub show_grid: bool,
    pub snap_enabled: bool,
    pub latex_preamble: String,
    pub nodes: Vec<Node>,
    pub group_names: Vec<(u64, String)>,
    pub next_id: u64,
}

impl Default for Document {
    fn default() -> Self {
        Self {
            width: 880.0,
            height: 540.0,
            background: "#ffffff".to_string(),
            grid_size: 20.0,
            show_grid: true,
            snap_enabled: true,
            latex_preamble: "\\newcommand{\\Hilb}{\\mathcal{H}}\n\\newcommand{\\Lag}{\\mathcal{L}}".to_string(),
            nodes: Vec::new(),
            group_names: Vec::new(),
            next_id: 1,
        }
    }
}

impl Document {
    pub fn alloc_id(&mut self) -> u64 {
        let id = self.next_id;
        self.next_id += 1;
        id
    }

    pub fn set_group_name(&mut self, gid: u64, name: String) {
        if let Some((_, existing)) = self.group_names.iter_mut().find(|(id, _)| *id == gid) {
            *existing = name;
        } else {
            self.group_names.push((gid, name));
        }
    }

    pub fn get_group_name(&self, gid: u64) -> Option<&str> {
        self.group_names
            .iter()
            .find(|(id, _)| *id == gid)
            .map(|(_, s)| s.as_str())
    }

    /// Removes any group IDs that have fewer than 2 remaining member nodes.
    pub fn prune_empty_or_singleton_groups(&mut self) {
        loop {
            let mut counts: Vec<(u64, usize)> = Vec::new();
            for node in &self.nodes {
                for &gid in &node.group_path {
                    if let Some(entry) = counts.iter_mut().find(|(id, _)| *id == gid) {
                        entry.1 += 1;
                    } else {
                        counts.push((gid, 1));
                    }
                }
            }
            let to_remove: Vec<u64> = counts
                .into_iter()
                .filter(|(_, c)| *c < 2)
                .map(|(id, _)| id)
                .collect();
            if to_remove.is_empty() {
                break;
            }
            for node in &mut self.nodes {
                node.group_path.retain(|gid| !to_remove.contains(gid));
            }
            self.group_names.retain(|(id, _)| !to_remove.contains(id));
        }
        // Also prune orphaned group_names with 0 members
        let active_gids: Vec<u64> = self
            .nodes
            .iter()
            .flat_map(|n| n.group_path.iter().copied())
            .collect();
        self.group_names.retain(|(id, _)| active_gids.contains(id));
    }
}
