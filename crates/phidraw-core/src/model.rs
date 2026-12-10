use phidraw_math::FontSet;

use crate::json::JsonVal;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MathFontPreset {
    ComputerModern,
    Times,
}

impl Default for MathFontPreset {
    fn default() -> Self {
        MathFontPreset::ComputerModern
    }
}

impl MathFontPreset {
    pub fn as_str(self) -> &'static str {
        match self {
            MathFontPreset::ComputerModern => "cm",
            MathFontPreset::Times => "times",
        }
    }

    pub fn from_str(s: &str) -> Self {
        match s {
            "times" | "termes" | "tx" => MathFontPreset::Times,
            _ => MathFontPreset::ComputerModern,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FillKind {
    None,
    Solid,
    Hatch,
    LinearGradient,
    RadialGradient,
}

impl FillKind {
    pub fn as_str(self) -> &'static str {
        match self {
            FillKind::None => "none",
            FillKind::Solid => "solid",
            FillKind::Hatch => "hatch",
            FillKind::LinearGradient => "gradient",
            FillKind::RadialGradient => "radial",
        }
    }

    pub fn from_str(s: &str) -> Self {
        match s {
            "solid" => FillKind::Solid,
            "hatch" => FillKind::Hatch,
            "gradient" | "linear" => FillKind::LinearGradient,
            "radial" => FillKind::RadialGradient,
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

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StrokeDecoKind {
    None,
    Wave,
    Spring,
    Gluon,
}

impl StrokeDecoKind {
    pub fn as_str(self) -> &'static str {
        match self {
            StrokeDecoKind::None => "none",
            StrokeDecoKind::Wave => "wave",
            StrokeDecoKind::Spring => "spring",
            StrokeDecoKind::Gluon => "gluon",
        }
    }

    pub fn from_str(s: &str) -> Self {
        match s {
            "wave" => StrokeDecoKind::Wave,
            "spring" => StrokeDecoKind::Spring,
            "gluon" => StrokeDecoKind::Gluon,
            _ => StrokeDecoKind::None,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct GradientStop {
    /// Normalized stop offset (`0.0..=1.0`).
    pub offset: f32,
    /// Stop color hex string (e.g. `"#3b82f6"`).
    pub color: String,
    /// Stop opacity (`0.0..=1.0`).
    pub opacity: f32,
}

impl GradientStop {
    pub fn to_json(&self) -> JsonVal {
        let mut o = JsonVal::obj();
        o.insert("offset", JsonVal::Num(self.offset as f64));
        o.insert("color", JsonVal::Str(self.color.clone()));
        o.insert("opacity", JsonVal::Num(self.opacity as f64));
        o
    }

    pub fn from_json(v: &JsonVal) -> Option<Self> {
        let color = v.get_str("color")?.to_string();
        let offset = v.get_f32("offset").unwrap_or(0.0).clamp(0.0, 1.0);
        let opacity = v.get_f32("opacity").unwrap_or(1.0).clamp(0.0, 1.0);
        Some(Self {
            offset,
            color,
            opacity,
        })
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct ShapeStyle {
    pub fill_kind: FillKind,
    pub fill_color: String,
    pub fill_color2: String,
    pub hatch_angle: f32,
    pub hatch_spacing: f32,
    /// Linear gradient angle in degrees (`0` = left-to-right, `90` = top-to-bottom).
    pub grad_angle: f32,
    /// Normalized gradient center X (`0.0..=1.0`, default `0.5`).
    pub grad_center_x: f32,
    /// Normalized gradient center Y (`0.0..=1.0`, default `0.5`).
    pub grad_center_y: f32,
    /// Normalized radial focal / highlight point X (`0.0..=1.0`, default `0.5`).
    pub grad_focal_x: f32,
    /// Normalized radial focal / highlight point Y (`0.0..=1.0`, default `0.5`).
    pub grad_focal_y: f32,
    /// Normalized gradient half-span (linear) or radius (radial), default `0.5`.
    pub grad_radius: f32,
    /// Multi-stop colors for gradients. If `< 2` stops, falls back to `[fill_color, fill_color2]`.
    pub grad_stops: Vec<GradientStop>,
    pub stroke_enabled: bool,
    pub stroke_color: String,
    pub stroke_width: f32,
    pub dash: DashKind,
    pub arrow_start: ArrowKind,
    pub arrow_mid: ArrowKind,
    pub arrow_end: ArrowKind,
    pub deco_kind: StrokeDecoKind,
    pub deco_count: f32,
    pub deco_amplitude: f32,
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
            grad_angle: 45.0,
            grad_center_x: 0.5,
            grad_center_y: 0.5,
            grad_focal_x: 0.5,
            grad_focal_y: 0.5,
            grad_radius: 0.5,
            grad_stops: Vec::new(),
            stroke_enabled: true,
            stroke_color: "#0f172a".to_string(),
            stroke_width: 1.8,
            dash: DashKind::Solid,
            arrow_start: ArrowKind::None,
            arrow_mid: ArrowKind::None,
            arrow_end: ArrowKind::None,
            deco_kind: StrokeDecoKind::None,
            deco_count: 6.0,
            deco_amplitude: 9.0,
            opacity: 1.0,
        }
    }
}

impl ShapeStyle {
    /// Returns sorted effective gradient stops (`len >= 2`), falling back to `fill_color -> fill_color2`.
    pub fn effective_gradient_stops(&self) -> Vec<GradientStop> {
        let mut stops = if self.grad_stops.len() >= 2 {
            self.grad_stops
                .iter()
                .map(|s| GradientStop {
                    offset: s.offset.clamp(0.0, 1.0),
                    color: s.color.clone(),
                    opacity: s.opacity.clamp(0.0, 1.0),
                })
                .collect::<Vec<_>>()
        } else {
            vec![
                GradientStop {
                    offset: 0.0,
                    color: self.fill_color.clone(),
                    opacity: 1.0,
                },
                GradientStop {
                    offset: 1.0,
                    color: self.fill_color2.clone(),
                    opacity: 1.0,
                },
            ]
        };
        stops.sort_by(|a, b| a.offset.total_cmp(&b.offset));
        stops
    }

    /// Computes normalized `(x1, y1, x2, y2)` endpoints for a linear gradient in `objectBoundingBox` space.
    pub fn linear_gradient_coords(&self) -> (f32, f32, f32, f32) {
        let rad = self.grad_angle * std::f32::consts::PI / 180.0;
        let span = self.grad_radius.clamp(0.05, 2.0);
        let dx = rad.cos() * span;
        let dy = rad.sin() * span;
        (
            self.grad_center_x - dx,
            self.grad_center_y - dy,
            self.grad_center_x + dx,
            self.grad_center_y + dy,
        )
    }

    pub fn to_json(&self) -> JsonVal {
        let mut o = JsonVal::obj();
        o.insert("fillKind", JsonVal::Str(self.fill_kind.as_str().to_string()));
        o.insert("fillColor", JsonVal::Str(self.fill_color.clone()));
        o.insert("fillColor2", JsonVal::Str(self.fill_color2.clone()));
        o.insert("hatchAngle", JsonVal::Num(self.hatch_angle as f64));
        o.insert("hatchSpacing", JsonVal::Num(self.hatch_spacing as f64));
        o.insert("gradAngle", JsonVal::Num(self.grad_angle as f64));
        o.insert("gradCenterX", JsonVal::Num(self.grad_center_x as f64));
        o.insert("gradCenterY", JsonVal::Num(self.grad_center_y as f64));
        o.insert("gradFocalX", JsonVal::Num(self.grad_focal_x as f64));
        o.insert("gradFocalY", JsonVal::Num(self.grad_focal_y as f64));
        o.insert("gradRadius", JsonVal::Num(self.grad_radius as f64));
        let stops_out = if matches!(
            self.fill_kind,
            FillKind::LinearGradient | FillKind::RadialGradient
        ) || !self.grad_stops.is_empty()
        {
            self.effective_gradient_stops()
                .iter()
                .map(|s| s.to_json())
                .collect()
        } else {
            Vec::new()
        };
        o.insert("gradStops", JsonVal::Arr(stops_out));
        o.insert("strokeEnabled", JsonVal::Bool(self.stroke_enabled));
        o.insert("strokeColor", JsonVal::Str(self.stroke_color.clone()));
        o.insert("strokeWidth", JsonVal::Num(self.stroke_width as f64));
        o.insert("dash", JsonVal::Str(self.dash.as_str().to_string()));
        o.insert("arrowStart", JsonVal::Str(self.arrow_start.as_str().to_string()));
        o.insert("arrowMid", JsonVal::Str(self.arrow_mid.as_str().to_string()));
        o.insert("arrowEnd", JsonVal::Str(self.arrow_end.as_str().to_string()));
        o.insert("decoKind", JsonVal::Str(self.deco_kind.as_str().to_string()));
        o.insert("decoCount", JsonVal::Num(self.deco_count as f64));
        o.insert("decoAmplitude", JsonVal::Num(self.deco_amplitude as f64));
        o.insert("opacity", JsonVal::Num(self.opacity as f64));
        o
    }

    pub fn apply_patch(&mut self, patch: &JsonVal) {
        if let Some(s) = patch.get_str("fillKind") {
            self.fill_kind = FillKind::from_str(s);
            if matches!(
                self.fill_kind,
                FillKind::LinearGradient | FillKind::RadialGradient
            ) && self.grad_stops.len() < 2
            {
                self.grad_stops = self.effective_gradient_stops();
            }
        }
        let has_explicit_stops = patch
            .get("gradStops")
            .and_then(|v| v.as_arr())
            .map(|a| a.len() >= 2)
            .unwrap_or(false);
        if let Some(s) = patch.get_str("fillColor") {
            self.fill_color = s.to_string();
            if !has_explicit_stops
                && matches!(
                    self.fill_kind,
                    FillKind::LinearGradient | FillKind::RadialGradient
                )
                && self.grad_stops.len() >= 2
            {
                self.grad_stops[0].color = self.fill_color.clone();
            }
        }
        if let Some(s) = patch.get_str("fillColor2") {
            self.fill_color2 = s.to_string();
            if !has_explicit_stops
                && matches!(
                    self.fill_kind,
                    FillKind::LinearGradient | FillKind::RadialGradient
                )
                && self.grad_stops.len() >= 2
            {
                if let Some(last) = self.grad_stops.last_mut() {
                    last.color = self.fill_color2.clone();
                }
            }
        }
        if let Some(v) = patch.get_f32("hatchAngle") {
            self.hatch_angle = v;
        }
        if let Some(v) = patch.get_f32("hatchSpacing") {
            self.hatch_spacing = v.max(3.0);
        }
        if let Some(v) = patch.get_f32("gradAngle") {
            let norm = v.rem_euclid(360.0);
            self.grad_angle = if norm.is_finite() { norm } else { 45.0 };
        }
        if let Some(v) = patch.get_f32("gradCenterX") {
            self.grad_center_x = v.clamp(-0.5, 1.5);
        }
        if let Some(v) = patch.get_f32("gradCenterY") {
            self.grad_center_y = v.clamp(-0.5, 1.5);
        }
        if let Some(v) = patch.get_f32("gradFocalX") {
            self.grad_focal_x = v.clamp(-0.5, 1.5);
        }
        if let Some(v) = patch.get_f32("gradFocalY") {
            self.grad_focal_y = v.clamp(-0.5, 1.5);
        }
        if let Some(v) = patch.get_f32("gradRadius") {
            self.grad_radius = v.clamp(0.05, 2.0);
        }
        if let Some(arr) = patch.get("gradStops").and_then(|v| v.as_arr()) {
            let mut parsed: Vec<GradientStop> =
                arr.iter().filter_map(GradientStop::from_json).collect();
            if parsed.len() >= 2 {
                parsed.sort_by(|a, b| a.offset.total_cmp(&b.offset));
                self.fill_color = parsed[0].color.clone();
                self.fill_color2 = parsed.last().unwrap().color.clone();
                self.grad_stops = parsed;
            }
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
        if let Some(s) = patch.get_str("decoKind") {
            self.deco_kind = StrokeDecoKind::from_str(s);
        }
        if let Some(v) = patch.get_f32("decoCount") {
            self.deco_count = v.clamp(1.0, 64.0);
        }
        if let Some(v) = patch.get_f32("decoAmplitude") {
            self.deco_amplitude = v.clamp(1.5, 80.0);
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
        /// Signed perpendicular sagitta (px) for curving the spring/gluon into a smooth arch (`0.0` = straight).
        curve: f32,
    },
    Wave {
        x1: f32,
        y1: f32,
        x2: f32,
        y2: f32,
        wavelengths: f32,
        amplitude: f32,
        /// Signed perpendicular sagitta (px) for curving the photon wave into a smooth arch (`0.0` = straight).
        curve: f32,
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
    pub math_font: MathFontPreset,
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
            math_font: MathFontPreset::ComputerModern,
            nodes: Vec::new(),
            group_names: Vec::new(),
            next_id: 1,
        }
    }
}

impl Document {
    /// Returns a lightweight (`Arc`-cloned) `FontSet` configured for this document's `math_font`.
    pub fn resolve_fonts(&self, fonts: Option<&FontSet>) -> Option<FontSet> {
        let f = fonts?;
        if !f.has_any() {
            return None;
        }
        match self.math_font {
            MathFontPreset::ComputerModern => Some(f.clone()),
            MathFontPreset::Times => Some(f.for_times()),
        }
    }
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
