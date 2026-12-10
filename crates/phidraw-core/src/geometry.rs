use std::f32::consts::PI;

use phidraw_math::{layout_rich_text_with_fonts, FontSet, MacroTable, RichTextLayout};

use crate::model::{
    ArcMode, ArrowKind, BezierNodeMode, BezierPoint, Document, FillKind, Node, NodeKind,
    StrokeDecoKind,
};

#[derive(Clone, Copy, Debug, Default)]
pub struct BBox {
    pub min_x: f32,
    pub min_y: f32,
    pub max_x: f32,
    pub max_y: f32,
}

impl BBox {
    pub fn width(self) -> f32 {
        (self.max_x - self.min_x).max(0.0)
    }

    pub fn height(self) -> f32 {
        (self.max_y - self.min_y).max(0.0)
    }

    pub fn center(self) -> (f32, f32) {
        ((self.min_x + self.max_x) * 0.5, (self.min_y + self.max_y) * 0.5)
    }

    pub fn expand(self, pad: f32) -> Self {
        Self {
            min_x: self.min_x - pad,
            min_y: self.min_y - pad,
            max_x: self.max_x + pad,
            max_y: self.max_y + pad,
        }
    }

    pub fn contains(self, x: f32, y: f32) -> bool {
        x >= self.min_x && x <= self.max_x && y >= self.min_y && y <= self.max_y
    }

    pub fn intersects(self, other: Self) -> bool {
        self.min_x <= other.max_x
            && self.max_x >= other.min_x
            && self.min_y <= other.max_y
            && self.max_y >= other.min_y
    }

    pub fn union(self, other: Self) -> Self {
        Self {
            min_x: self.min_x.min(other.min_x),
            min_y: self.min_y.min(other.min_y),
            max_x: self.max_x.max(other.max_x),
            max_y: self.max_y.max(other.max_y),
        }
    }

    pub fn translated(self, dx: f32, dy: f32) -> Self {
        Self {
            min_x: self.min_x + dx,
            min_y: self.min_y + dy,
            max_x: self.max_x + dx,
            max_y: self.max_y + dy,
        }
    }

    pub fn rotated_aabb(self, rotation_deg: f32) -> Self {
        if rotation_deg.abs() < 1e-3 {
            return self;
        }
        let (cx, cy) = self.center();
        let rad = rotation_deg * PI / 180.0;
        let c = rad.cos();
        let s = rad.sin();
        let corners = [
            (self.min_x, self.min_y),
            (self.max_x, self.min_y),
            (self.max_x, self.max_y),
            (self.min_x, self.max_y),
        ];
        let mut rotated = [(0.0f32, 0.0f32); 4];
        for (i, (x, y)) in corners.iter().enumerate() {
            let dx = x - cx;
            let dy = y - cy;
            rotated[i] = (cx + dx * c - dy * s, cy + dx * s + dy * c);
        }
        Self::from_points(&rotated)
    }

    pub fn from_points(pts: &[(f32, f32)]) -> Self {
        if pts.is_empty() {
            return Self::default();
        }
        let mut min_x = pts[0].0;
        let mut min_y = pts[0].1;
        let mut max_x = pts[0].0;
        let mut max_y = pts[0].1;
        for &(x, y) in &pts[1..] {
            min_x = min_x.min(x);
            min_y = min_y.min(y);
            max_x = max_x.max(x);
            max_y = max_y.max(y);
        }
        Self {
            min_x,
            min_y,
            max_x,
            max_y,
        }
    }
}

#[derive(Clone, Debug)]
pub struct ArrowPrimitive {
    pub d: String,
    pub filled: bool,
    pub stroke_width: f32,
}

#[derive(Clone, Debug)]
pub struct RenderedGeometry {
    pub main_path: Option<String>,
    pub closed: bool,
    pub arrows: Vec<ArrowPrimitive>,
    pub text_layout: Option<RichTextLayout>,
    pub bbox: BBox,
    pub polyline: Vec<(f32, f32)>,
}

#[derive(Clone, Debug)]
pub struct SnapGuide {
    pub kind: &'static str, // "line-x", "line-y", "point"
    pub x1: f32,
    pub y1: f32,
    pub x2: f32,
    pub y2: f32,
    pub label: &'static str,
}

pub fn render_node_geometry(node: &Node, macros: &MacroTable) -> RenderedGeometry {
    render_node_geometry_with_fonts(node, macros, None)
}

pub fn render_node_geometry_with_fonts(
    node: &Node,
    macros: &MacroTable,
    fonts: Option<&FontSet>,
) -> RenderedGeometry {
    match &node.kind {
        NodeKind::Rect { x, y, w, h, rx } => {
            let x0 = x.min(x + w);
            let y0 = y.min(y + h);
            let ww = w.abs();
            let hh = h.abs();
            let r = rx.clamp(0.0, ww.min(hh) * 0.5);
            let d = if r <= 0.1 {
                format!(
                    "M {:.2} {:.2} L {:.2} {:.2} L {:.2} {:.2} L {:.2} {:.2} Z",
                    x0,
                    y0,
                    x0 + ww,
                    y0,
                    x0 + ww,
                    y0 + hh,
                    x0,
                    y0 + hh
                )
            } else {
                format!(
                    "M {:.2} {:.2} L {:.2} {:.2} A {:.2} {:.2} 0 0 1 {:.2} {:.2} L {:.2} {:.2} A {:.2} {:.2} 0 0 1 {:.2} {:.2} L {:.2} {:.2} A {:.2} {:.2} 0 0 1 {:.2} {:.2} L {:.2} {:.2} A {:.2} {:.2} 0 0 1 {:.2} {:.2} Z",
                    x0 + r, y0,
                    x0 + ww - r, y0, r, r, x0 + ww, y0 + r,
                    x0 + ww, y0 + hh - r, r, r, x0 + ww - r, y0 + hh,
                    x0 + r, y0 + hh, r, r, x0, y0 + hh - r,
                    x0, y0 + r, r, r, x0 + r, y0
                )
            };
            let poly = sample_rect_poly(x0, y0, ww, hh, r);
            RenderedGeometry {
                main_path: Some(d),
                closed: true,
                arrows: Vec::new(),
                text_layout: None,
                bbox: BBox {
                    min_x: x0,
                    min_y: y0,
                    max_x: x0 + ww,
                    max_y: y0 + hh,
                },
                polyline: poly,
            }
        }
        NodeKind::Ellipse { cx, cy, rx, ry } => {
            let rx = rx.abs().max(0.5);
            let ry = ry.abs().max(0.5);
            let kx = rx * 0.5522848;
            let ky = ry * 0.5522848;
            let d = format!(
                "M {:.2} {:.2} C {:.2} {:.2} {:.2} {:.2} {:.2} {:.2} C {:.2} {:.2} {:.2} {:.2} {:.2} {:.2} C {:.2} {:.2} {:.2} {:.2} {:.2} {:.2} C {:.2} {:.2} {:.2} {:.2} {:.2} {:.2} Z",
                cx, cy - ry,
                cx + kx, cy - ry, cx + rx, cy - ky, cx + rx, cy,
                cx + rx, cy + ky, cx + kx, cy + ry, cx, cy + ry,
                cx - kx, cy + ry, cx - rx, cy + ky, cx - rx, cy,
                cx - rx, cy - ky, cx - kx, cy - ry, cx, cy - ry
            );
            let mut poly = Vec::with_capacity(49);
            for i in 0..=48 {
                let t = (i as f32 / 48.0) * 2.0 * PI;
                poly.push((cx + rx * t.cos(), cy + ry * t.sin()));
            }
            RenderedGeometry {
                main_path: Some(d),
                closed: true,
                arrows: Vec::new(),
                text_layout: None,
                bbox: BBox {
                    min_x: cx - rx,
                    min_y: cy - ry,
                    max_x: cx + rx,
                    max_y: cy + ry,
                },
                polyline: poly,
            }
        }
        NodeKind::Arc {
            cx,
            cy,
            r,
            start_deg,
            end_deg,
            mode,
        } => {
            let r = r.abs().max(1.0);
            let a0 = start_deg * PI / 180.0;
            let a1 = end_deg * PI / 180.0;
            let steps = 56usize;
            let mut base_poly = Vec::with_capacity(steps + 3);
            for i in 0..=steps {
                let t = a0 + (a1 - a0) * (i as f32 / steps as f32);
                base_poly.push((cx + r * t.cos(), cy + r * t.sin()));
            }
            let closed = !matches!(mode, ArcMode::Open);
            if !closed && node.style.deco_kind != StrokeDecoKind::None {
                let poly = decorate_spine_polyline(
                    &base_poly,
                    node.style.deco_kind,
                    node.style.deco_count,
                    node.style.deco_amplitude,
                    0.0,
                );
                let d = polyline_to_svg_path(&poly, false);
                let arrows = build_polyline_arrows(&base_poly, &node.style);
                let bbox = BBox::from_points(&poly).expand(node.style.stroke_width);
                return RenderedGeometry {
                    main_path: Some(d),
                    closed: false,
                    arrows,
                    text_layout: None,
                    bbox,
                    polyline: poly,
                };
            }
            let mut d = polyline_to_svg_path(&base_poly, false);
            match mode {
                ArcMode::Open => {}
                ArcMode::Pie => {
                    d.push_str(&format!(" L {:.2} {:.2} Z", cx, cy));
                    base_poly.push((*cx, *cy));
                    base_poly.push(base_poly[0]);
                }
                ArcMode::Chord => {
                    d.push_str(" Z");
                    base_poly.push(base_poly[0]);
                }
            }
            let arrows = if !closed {
                build_polyline_arrows(&base_poly, &node.style)
            } else {
                Vec::new()
            };
            let bbox = BBox::from_points(&base_poly);
            RenderedGeometry {
                main_path: Some(d),
                closed,
                arrows,
                text_layout: None,
                bbox,
                polyline: base_poly,
            }
        }
        NodeKind::Line { x1, y1, x2, y2 } => {
            let poly = vec![(*x1, *y1), (*x2, *y2)];
            let sw = node.style.stroke_width;
            if node.style.deco_kind != StrokeDecoKind::None {
                let dec = decorate_spine_polyline(
                    &poly,
                    node.style.deco_kind,
                    node.style.deco_count,
                    node.style.deco_amplitude,
                    6.0,
                );
                let d = polyline_to_svg_path(&dec, false);
                let arrows = build_polyline_arrows(&poly, &node.style);
                let bbox = BBox::from_points(&dec).expand(sw * 1.5);
                return RenderedGeometry {
                    main_path: Some(d),
                    closed: false,
                    arrows,
                    text_layout: None,
                    bbox,
                    polyline: dec,
                };
            }
            let (sx, sy, ex, ey) = trim_line_for_arrows(*x1, *y1, *x2, *y2, &node.style, sw);
            let d = format!("M {:.2} {:.2} L {:.2} {:.2}", sx, sy, ex, ey);
            let arrows = build_polyline_arrows(&poly, &node.style);
            let bbox = BBox::from_points(&poly).expand(sw * 2.0);
            RenderedGeometry {
                main_path: Some(d),
                closed: false,
                arrows,
                text_layout: None,
                bbox,
                polyline: poly,
            }
        }
        NodeKind::Spring {
            x1,
            y1,
            x2,
            y2,
            coils,
            amplitude,
            lead,
            helical,
            curve,
        } => {
            let spine = sample_quadratic_spine(*x1, *y1, *x2, *y2, *curve);
            let poly = generate_spring_along_spine(&spine, *coils, *amplitude, *lead, *helical);
            let d = polyline_to_svg_path(&poly, false);
            let arrows = build_polyline_arrows(&spine, &node.style);
            let bbox = BBox::from_points(&poly).expand(node.style.stroke_width);
            RenderedGeometry {
                main_path: Some(d),
                closed: false,
                arrows,
                text_layout: None,
                bbox,
                polyline: poly,
            }
        }
        NodeKind::Wave {
            x1,
            y1,
            x2,
            y2,
            wavelengths,
            amplitude,
            curve,
        } => {
            let spine = sample_quadratic_spine(*x1, *y1, *x2, *y2, *curve);
            let poly = generate_wave_along_spine(&spine, *wavelengths, *amplitude);
            let d = polyline_to_svg_path(&poly, false);
            let arrows = build_polyline_arrows(&spine, &node.style);
            let bbox = BBox::from_points(&poly).expand(node.style.stroke_width);
            RenderedGeometry {
                main_path: Some(d),
                closed: false,
                arrows,
                text_layout: None,
                bbox,
                polyline: poly,
            }
        }
        NodeKind::Path { points, closed } => {
            if points.is_empty() {
                return RenderedGeometry {
                    main_path: None,
                    closed: *closed,
                    arrows: Vec::new(),
                    text_layout: None,
                    bbox: BBox::default(),
                    polyline: Vec::new(),
                };
            }
            if node.style.deco_kind != StrokeDecoKind::None && points.len() >= 2 {
                let base_poly = flatten_bezier_points(points, *closed, 24);
                let lead = if *closed { 0.0 } else { 4.0 };
                let dec = decorate_spine_polyline(
                    &base_poly,
                    node.style.deco_kind,
                    node.style.deco_count,
                    node.style.deco_amplitude,
                    lead,
                );
                let d = polyline_to_svg_path(&dec, *closed);
                let arrows = if !*closed {
                    build_polyline_arrows(&base_poly, &node.style)
                } else {
                    Vec::new()
                };
                let bbox = BBox::from_points(&dec).expand(node.style.stroke_width);
                return RenderedGeometry {
                    main_path: Some(d),
                    closed: *closed,
                    arrows,
                    text_layout: None,
                    bbox,
                    polyline: dec,
                };
            }
            let d = bezier_points_to_svg(points, *closed);
            let poly = flatten_bezier_points(points, *closed, 16);
            let arrows = if !*closed {
                build_polyline_arrows(&poly, &node.style)
            } else {
                Vec::new()
            };
            let bbox = BBox::from_points(&poly);
            RenderedGeometry {
                main_path: Some(d),
                closed: *closed,
                arrows,
                text_layout: None,
                bbox,
                polyline: poly,
            }
        }
        NodeKind::RichText {
            x,
            y,
            source,
            font_size,
            ..
        } => {
            let layout = layout_rich_text_with_fonts(source, *font_size, macros, fonts);
            let w = layout.width.max(*font_size * 0.6);
            let h = layout.height.max(*font_size);
            let bbox = BBox {
                min_x: *x,
                min_y: *y,
                max_x: *x + w,
                max_y: *y + h,
            };
            let poly = vec![
                (bbox.min_x, bbox.min_y),
                (bbox.max_x, bbox.min_y),
                (bbox.max_x, bbox.max_y),
                (bbox.min_x, bbox.max_y),
                (bbox.min_x, bbox.min_y),
            ];
            RenderedGeometry {
                main_path: None,
                closed: false,
                arrows: Vec::new(),
                text_layout: Some(layout),
                bbox,
                polyline: poly,
            }
        }
    }
}

fn trim_line_for_arrows(
    x1: f32,
    y1: f32,
    x2: f32,
    y2: f32,
    style: &crate::model::ShapeStyle,
    sw: f32,
) -> (f32, f32, f32, f32) {
    let dx = x2 - x1;
    let dy = y2 - y1;
    let len = (dx * dx + dy * dy).sqrt();
    if len < 1e-3 {
        return (x1, y1, x2, y2);
    }
    let ux = dx / len;
    let uy = dy / len;
    let trim_start = match style.arrow_start {
        ArrowKind::Stealth | ArrowKind::Triangle => (sw * 2.4).min(len * 0.35),
        _ => 0.0,
    };
    let trim_end = match style.arrow_end {
        ArrowKind::Stealth | ArrowKind::Triangle => (sw * 2.4).min(len * 0.35),
        _ => 0.0,
    };
    (
        x1 + ux * trim_start,
        y1 + uy * trim_start,
        x2 - ux * trim_end,
        y2 - uy * trim_end,
    )
}

pub fn build_polyline_arrows(
    poly: &[(f32, f32)],
    style: &crate::model::ShapeStyle,
) -> Vec<ArrowPrimitive> {
    if poly.len() < 2 {
        return Vec::new();
    }
    let sw = style.stroke_width.max(1.0);
    let mut out = Vec::new();

    if style.arrow_start != ArrowKind::None {
        if let Some((tip, angle)) = endpoint_tangent(poly, true) {
            if let Some(a) = make_arrow_primitive(style.arrow_start, tip.0, tip.1, angle, sw) {
                out.push(a);
            }
        }
    }

    if style.arrow_mid != ArrowKind::None {
        if let Some((mid, angle)) = midpoint_tangent(poly) {
            // Offset tip slightly forward so the visual center of the arrowhead sits right on the curve midpoint
            let size = (sw * 3.8).max(7.5);
            let tip_x = mid.0 + angle.cos() * size * 0.45;
            let tip_y = mid.1 + angle.sin() * size * 0.45;
            if let Some(a) = make_arrow_primitive(style.arrow_mid, tip_x, tip_y, angle, sw) {
                out.push(a);
            }
        }
    }

    if style.arrow_end != ArrowKind::None {
        if let Some((tip, angle)) = endpoint_tangent(poly, false) {
            if let Some(a) = make_arrow_primitive(style.arrow_end, tip.0, tip.1, angle, sw) {
                out.push(a);
            }
        }
    }

    out
}

fn endpoint_tangent(poly: &[(f32, f32)], start: bool) -> Option<((f32, f32), f32)> {
    if start {
        let p0 = poly[0];
        for p in &poly[1..] {
            let dx = p0.0 - p.0;
            let dy = p0.1 - p.1;
            if dx * dx + dy * dy > 1e-4 {
                return Some((p0, dy.atan2(dx)));
            }
        }
    } else {
        let pn = *poly.last()?;
        for p in poly[..poly.len() - 1].iter().rev() {
            let dx = pn.0 - p.0;
            let dy = pn.1 - p.1;
            if dx * dx + dy * dy > 1e-4 {
                return Some((pn, dy.atan2(dx)));
            }
        }
    }
    None
}

fn midpoint_tangent(poly: &[(f32, f32)]) -> Option<((f32, f32), f32)> {
    let mut total_len = 0.0f32;
    for w in poly.windows(2) {
        let dx = w[1].0 - w[0].0;
        let dy = w[1].1 - w[0].1;
        total_len += (dx * dx + dy * dy).sqrt();
    }
    if total_len < 1e-3 {
        return None;
    }
    let half = total_len * 0.5;
    let mut acc = 0.0f32;
    for w in poly.windows(2) {
        let dx = w[1].0 - w[0].0;
        let dy = w[1].1 - w[0].1;
        let seg = (dx * dx + dy * dy).sqrt();
        if acc + seg >= half && seg > 1e-5 {
            let t = (half - acc) / seg;
            let mx = w[0].0 + dx * t;
            let my = w[0].1 + dy * t;
            return Some(((mx, my), dy.atan2(dx)));
        }
        acc += seg;
    }
    None
}

fn make_arrow_primitive(
    kind: ArrowKind,
    tip_x: f32,
    tip_y: f32,
    angle: f32,
    sw: f32,
) -> Option<ArrowPrimitive> {
    let len = (sw * 4.4).max(8.5);
    let wing = len * 0.42;
    let cos = angle.cos();
    let sin = angle.sin();

    // Local coords -> world coords where tip is (0, 0) pointing toward +x
    let to_world = |lx: f32, ly: f32| -> (f32, f32) {
        (tip_x + lx * cos - ly * sin, tip_y + lx * sin + ly * cos)
    };

    match kind {
        ArrowKind::None => None,
        ArrowKind::Stealth => {
            let (x1, y1) = to_world(-len, -wing);
            let (xm, ym) = to_world(-len * 0.72, 0.0);
            let (x2, y2) = to_world(-len, wing);
            Some(ArrowPrimitive {
                d: format!(
                    "M {:.2} {:.2} L {:.2} {:.2} L {:.2} {:.2} L {:.2} {:.2} Z",
                    tip_x, tip_y, x1, y1, xm, ym, x2, y2
                ),
                filled: true,
                stroke_width: 0.0,
            })
        }
        ArrowKind::Triangle => {
            let (x1, y1) = to_world(-len * 0.95, -wing * 1.05);
            let (x2, y2) = to_world(-len * 0.95, wing * 1.05);
            Some(ArrowPrimitive {
                d: format!(
                    "M {:.2} {:.2} L {:.2} {:.2} L {:.2} {:.2} Z",
                    tip_x, tip_y, x1, y1, x2, y2
                ),
                filled: true,
                stroke_width: 0.0,
            })
        }
        ArrowKind::Open => {
            let (x1, y1) = to_world(-len * 0.9, -wing);
            let (x2, y2) = to_world(-len * 0.9, wing);
            Some(ArrowPrimitive {
                d: format!(
                    "M {:.2} {:.2} L {:.2} {:.2} L {:.2} {:.2}",
                    x1, y1, tip_x, tip_y, x2, y2
                ),
                filled: false,
                stroke_width: sw,
            })
        }
        ArrowKind::Bar => {
            let bar_h = (sw * 3.0).max(5.5);
            let (x1, y1) = to_world(0.0, -bar_h);
            let (x2, y2) = to_world(0.0, bar_h);
            Some(ArrowPrimitive {
                d: format!("M {:.2} {:.2} L {:.2} {:.2}", x1, y1, x2, y2),
                filled: false,
                stroke_width: sw,
            })
        }
        ArrowKind::Circle => {
            let r = (sw * 1.6).max(2.8);
            let d = format!(
                "M {:.2} {:.2} A {:.2} {:.2} 0 1 0 {:.2} {:.2} A {:.2} {:.2} 0 1 0 {:.2} {:.2} Z",
                tip_x - r,
                tip_y,
                r,
                r,
                tip_x + r,
                tip_y,
                r,
                r,
                tip_x - r,
                tip_y
            );
            Some(ArrowPrimitive {
                d,
                filled: true,
                stroke_width: 0.0,
            })
        }
    }
}

/// Samples a quadratic Bézier arch between `(x1, y1)` and `(x2, y2)` whose midpoint
/// sits at perpendicular sagitta offset `curve` px from the straight chord midpoint.
pub fn sample_quadratic_spine(x1: f32, y1: f32, x2: f32, y2: f32, curve: f32) -> Vec<(f32, f32)> {
    let dx = x2 - x1;
    let dy = y2 - y1;
    let chord = (dx * dx + dy * dy).sqrt();
    if chord < 1.0 || curve.abs() < 0.25 {
        return vec![(x1, y1), (x2, y2)];
    }
    let nx = -dy / chord;
    let ny = dx / chord;
    let mx = (x1 + x2) * 0.5;
    let my = (y1 + y2) * 0.5;
    // Control point C = M + 2 * curve * N places B(0.5) exactly at M + curve * N
    let cx = mx + nx * (2.0 * curve);
    let cy = my + ny * (2.0 * curve);
    let steps = 48usize;
    let mut pts = Vec::with_capacity(steps + 1);
    for i in 0..=steps {
        let t = i as f32 / steps as f32;
        let mt = 1.0 - t;
        let px = mt * mt * x1 + 2.0 * mt * t * cx + t * t * x2;
        let py = mt * mt * y1 + 2.0 * mt * t * cy + t * t * y2;
        pts.push((px, py));
    }
    pts
}

struct ArcLengthSpine {
    pts: Vec<(f32, f32)>,
    cum: Vec<f32>,
    tangents: Vec<(f32, f32)>,
    total_len: f32,
}

impl ArcLengthSpine {
    fn from_points(raw: &[(f32, f32)]) -> Option<Self> {
        let mut pts: Vec<(f32, f32)> = Vec::with_capacity(raw.len());
        for &p in raw {
            if let Some(&last) = pts.last() {
                if (p.0 - last.0).hypot(p.1 - last.1) < 1e-4 {
                    continue;
                }
            }
            pts.push(p);
        }
        if pts.len() < 2 {
            return None;
        }
        let mut cum = Vec::with_capacity(pts.len());
        cum.push(0.0);
        let mut acc = 0.0f32;
        for w in pts.windows(2) {
            acc += (w[1].0 - w[0].0).hypot(w[1].1 - w[0].1);
            cum.push(acc);
        }
        if acc < 1.0 {
            return None;
        }

        // Smooth per-vertex unit tangents so normal frames remain continuous along curves
        let n = pts.len();
        let mut tangents = Vec::with_capacity(n);
        for i in 0..n {
            let (tx, ty) = if i == 0 {
                (pts[1].0 - pts[0].0, pts[1].1 - pts[0].1)
            } else if i == n - 1 {
                (pts[n - 1].0 - pts[n - 2].0, pts[n - 1].1 - pts[n - 2].1)
            } else {
                (pts[i + 1].0 - pts[i - 1].0, pts[i + 1].1 - pts[i - 1].1)
            };
            let l = tx.hypot(ty).max(1e-5);
            tangents.push((tx / l, ty / l));
        }

        Some(Self {
            pts,
            cum,
            tangents,
            total_len: acc,
        })
    }

    /// Samples `(position, unit_tangent, unit_normal)` at arc length `s` in `[0, total_len]`.
    fn sample(&self, s: f32) -> ((f32, f32), (f32, f32), (f32, f32)) {
        let s = s.clamp(0.0, self.total_len);
        let idx = match self.cum.binary_search_by(|v| {
            v.partial_cmp(&s).unwrap_or(std::cmp::Ordering::Equal)
        }) {
            Ok(i) => i.min(self.pts.len() - 2),
            Err(i) => i.saturating_sub(1).min(self.pts.len() - 2),
        };
        let s0 = self.cum[idx];
        let s1 = self.cum[idx + 1];
        let t = if (s1 - s0) > 1e-5 {
            ((s - s0) / (s1 - s0)).clamp(0.0, 1.0)
        } else {
            0.0
        };
        let p0 = self.pts[idx];
        let p1 = self.pts[idx + 1];
        let pos = (p0.0 + (p1.0 - p0.0) * t, p0.1 + (p1.1 - p0.1) * t);

        let t0 = self.tangents[idx];
        let t1 = self.tangents[idx + 1];
        let tx = t0.0 + (t1.0 - t0.0) * t;
        let ty = t0.1 + (t1.1 - t0.1) * t;
        let tl = tx.hypot(ty).max(1e-5);
        let tangent = (tx / tl, ty / tl);
        let normal = (-tangent.1, tangent.0);
        (pos, tangent, normal)
    }
}

pub fn decorate_spine_polyline(
    spine: &[(f32, f32)],
    deco: StrokeDecoKind,
    count: f32,
    amplitude: f32,
    lead: f32,
) -> Vec<(f32, f32)> {
    match deco {
        StrokeDecoKind::None => spine.to_vec(),
        StrokeDecoKind::Wave => generate_wave_along_spine(spine, count, amplitude),
        StrokeDecoKind::Spring => {
            generate_spring_along_spine(spine, count.round().max(1.0) as u32, amplitude, lead, false)
        }
        StrokeDecoKind::Gluon => {
            generate_spring_along_spine(spine, count.round().max(1.0) as u32, amplitude, lead, true)
        }
    }
}

/// Generates a mechanical zigzag spring or helical QCD gluon coil along an arbitrary smooth 2D spine.
pub fn generate_spring_along_spine(
    spine_pts: &[(f32, f32)],
    coils: u32,
    amplitude: f32,
    lead: f32,
    helical: bool,
) -> Vec<(f32, f32)> {
    let Some(spine) = ArcLengthSpine::from_points(spine_pts) else {
        return spine_pts.to_vec();
    };
    let len = spine.total_len;
    if len < 2.0 {
        return spine_pts.to_vec();
    }

    let eff_lead = lead.min(len * 0.25).max(0.0);
    let body_len = (len - 2.0 * eff_lead).max(1.0);
    let n_coils = coils.clamp(1, 64);

    let mut pts = Vec::new();
    let (p_start, _, _) = spine.sample(0.0);
    pts.push(p_start);

    if eff_lead > 0.5 {
        let lead_steps = 4usize;
        for i in 1..=lead_steps {
            let (p, _, _) = spine.sample(eff_lead * (i as f32 / lead_steps as f32));
            pts.push(p);
        }
    }

    if helical {
        let samples = (n_coils * 20) as usize;
        let lobe_back = (body_len / (n_coils as f32)) * 0.42;
        for i in 0..=samples {
            let u = i as f32 / samples as f32;
            let phase = u * (n_coils as f32) * 2.0 * PI;
            let s_eval = eff_lead + u * body_len
                - lobe_back * phase.sin() * (1.0 - (2.0 * u - 1.0).powi(8));
            let perp = amplitude * (1.0 - phase.cos()) * 0.5 - amplitude * 0.5;
            let (pos, _, nrm) = spine.sample(s_eval);
            pts.push((pos.0 + nrm.0 * perp, pos.1 + nrm.1 * perp));
        }
    } else {
        let half_turns = n_coils * 2;
        for k in 0..half_turns {
            let u = (k as f32 + 0.5) / (half_turns as f32);
            let sign = if k % 2 == 0 { 1.0 } else { -1.0 };
            let s_k = eff_lead + u * body_len;
            let (pos, _, nrm) = spine.sample(s_k);
            pts.push((pos.0 + nrm.0 * (sign * amplitude), pos.1 + nrm.1 * (sign * amplitude)));
        }
        let (p_body_end, _, _) = spine.sample(eff_lead + body_len);
        pts.push(p_body_end);
    }

    if eff_lead > 0.5 {
        let lead_steps = 4usize;
        for i in 1..=lead_steps {
            let s = eff_lead + body_len + eff_lead * (i as f32 / lead_steps as f32);
            let (p, _, _) = spine.sample(s);
            pts.push(p);
        }
    } else if let Some(last) = pts.last_mut() {
        let (p_end, _, _) = spine.sample(len);
        *last = p_end;
    }
    pts
}

/// Generates a smooth sinusoidal photon wave along an arbitrary 2D spine curve.
pub fn generate_wave_along_spine(
    spine_pts: &[(f32, f32)],
    wavelengths: f32,
    amplitude: f32,
) -> Vec<(f32, f32)> {
    let Some(spine) = ArcLengthSpine::from_points(spine_pts) else {
        return spine_pts.to_vec();
    };
    let len = spine.total_len;
    if len < 2.0 {
        return spine_pts.to_vec();
    }
    let wl = wavelengths.clamp(0.5, 64.0);
    let samples = ((wl * 24.0) as usize).clamp(32, 900);
    let mut pts = Vec::with_capacity(samples + 1);
    for i in 0..=samples {
        let u = i as f32 / samples as f32;
        let s = u * len;
        let perp = -amplitude * (u * wl * 2.0 * PI).sin();
        let (pos, _, nrm) = spine.sample(s);
        pts.push((pos.0 + nrm.0 * perp, pos.1 + nrm.1 * perp));
    }
    pts
}

pub fn generate_spring_polyline(
    x1: f32,
    y1: f32,
    x2: f32,
    y2: f32,
    coils: u32,
    amplitude: f32,
    lead: f32,
    helical: bool,
) -> Vec<(f32, f32)> {
    generate_spring_along_spine(&[(x1, y1), (x2, y2)], coils, amplitude, lead, helical)
}

pub fn generate_wave_polyline(
    x1: f32,
    y1: f32,
    x2: f32,
    y2: f32,
    wavelengths: f32,
    amplitude: f32,
) -> Vec<(f32, f32)> {
    generate_wave_along_spine(&[(x1, y1), (x2, y2)], wavelengths, amplitude)
}

pub fn polyline_to_svg_path(pts: &[(f32, f32)], closed: bool) -> String {
    let mut out = String::with_capacity(pts.len() * 16);
    for (idx, &(x, y)) in pts.iter().enumerate() {
        if idx == 0 {
            out.push_str(&format!("M {:.2} {:.2}", x, y));
        } else {
            out.push_str(&format!(" L {:.2} {:.2}", x, y));
        }
    }
    if closed && !pts.is_empty() {
        out.push_str(" Z");
    }
    out
}

pub fn bezier_points_to_svg(points: &[BezierPoint], closed: bool) -> String {
    if points.is_empty() {
        return String::new();
    }
    let mut d = format!("M {:.2} {:.2}", points[0].x, points[0].y);
    for i in 0..points.len().saturating_sub(1) {
        let p0 = &points[i];
        let p1 = &points[i + 1];
        d.push_str(&format!(
            " C {:.2} {:.2} {:.2} {:.2} {:.2} {:.2}",
            p0.out_x, p0.out_y, p1.in_x, p1.in_y, p1.x, p1.y
        ));
    }
    if closed && points.len() > 1 {
        let p_last = points.last().unwrap();
        let p_first = &points[0];
        d.push_str(&format!(
            " C {:.2} {:.2} {:.2} {:.2} {:.2} {:.2} Z",
            p_last.out_x, p_last.out_y, p_first.in_x, p_first.in_y, p_first.x, p_first.y
        ));
    }
    d
}

pub fn flatten_bezier_points(
    points: &[BezierPoint],
    closed: bool,
    steps_per_seg: usize,
) -> Vec<(f32, f32)> {
    if points.is_empty() {
        return Vec::new();
    }
    if points.len() == 1 {
        return vec![(points[0].x, points[0].y)];
    }
    let steps = steps_per_seg.max(4);
    let mut out = Vec::new();
    let seg_count = if closed { points.len() } else { points.len() - 1 };

    for i in 0..seg_count {
        let p0 = &points[i];
        let p1 = &points[(i + 1) % points.len()];
        let start_s = if i == 0 { 0 } else { 1 };
        for s in start_s..=steps {
            let t = s as f32 / steps as f32;
            let mt = 1.0 - t;
            let x = mt * mt * mt * p0.x
                + 3.0 * mt * mt * t * p0.out_x
                + 3.0 * mt * t * t * p1.in_x
                + t * t * t * p1.x;
            let y = mt * mt * mt * p0.y
                + 3.0 * mt * mt * t * p0.out_y
                + 3.0 * mt * t * t * p1.in_y
                + t * t * t * p1.y;
            out.push((x, y));
        }
    }
    out
}

fn sample_rect_poly(x0: f32, y0: f32, w: f32, h: f32, r: f32) -> Vec<(f32, f32)> {
    if r <= 0.2 {
        return vec![
            (x0, y0),
            (x0 + w, y0),
            (x0 + w, y0 + h),
            (x0, y0 + h),
            (x0, y0),
        ];
    }
    let mut pts = Vec::new();
    let corners = [
        (x0 + w - r, y0 + r, -PI * 0.5, 0.0),
        (x0 + w - r, y0 + h - r, 0.0, PI * 0.5),
        (x0 + r, y0 + h - r, PI * 0.5, PI),
        (x0 + r, y0 + r, PI, PI * 1.5),
    ];
    for (cx, cy, a0, a1) in corners {
        for s in 0..=6 {
            let t = a0 + (a1 - a0) * (s as f32 / 6.0);
            pts.push((cx + r * t.cos(), cy + r * t.sin()));
        }
    }
    if let Some(&first) = pts.first() {
        pts.push(first);
    }
    pts
}

pub fn hit_test_node(node: &Node, px: f32, py: f32, tolerance: f32, macros: &MacroTable) -> bool {
    if !node.visible {
        return false;
    }
    let geom = render_node_geometry(node, macros);
    let (cx, cy) = geom.bbox.center();
    let (qx, qy) = if node.rotation_deg.abs() > 1e-3 {
        let rad = -node.rotation_deg * PI / 180.0;
        let dx = px - cx;
        let dy = py - cy;
        (
            cx + dx * rad.cos() - dy * rad.sin(),
            cy + dx * rad.sin() + dy * rad.cos(),
        )
    } else {
        (px, py)
    };

    let stroke_tol = node.style.stroke_width * 0.5 + tolerance;
    if !geom.bbox.expand(stroke_tol + 4.0).contains(qx, qy) {
        return false;
    }

    if matches!(node.kind, NodeKind::RichText { .. }) {
        return geom.bbox.expand(tolerance).contains(qx, qy);
    }

    if geom.closed && node.style.fill_kind != FillKind::None && point_in_polygon(qx, qy, &geom.polyline)
    {
        return true;
    }

    // Check distance to polyline stroke (or closed outline even when unfilled!)
    for w in geom.polyline.windows(2) {
        if dist_point_to_segment(qx, qy, w[0].0, w[0].1, w[1].0, w[1].1) <= stroke_tol {
            return true;
        }
    }
    false
}

pub fn point_in_polygon(px: f32, py: f32, poly: &[(f32, f32)]) -> bool {
    if poly.len() < 3 {
        return false;
    }
    let mut inside = false;
    let mut j = poly.len() - 1;
    for i in 0..poly.len() {
        let (xi, yi) = poly[i];
        let (xj, yj) = poly[j];
        let intersect = ((yi > py) != (yj > py))
            && (px < (xj - xi) * (py - yi) / ((yj - yi) + 1e-12) + xi);
        if intersect {
            inside = !inside;
        }
        j = i;
    }
    inside
}

fn dist_point_to_segment(px: f32, py: f32, x1: f32, y1: f32, x2: f32, y2: f32) -> f32 {
    let dx = x2 - x1;
    let dy = y2 - y1;
    let l2 = dx * dx + dy * dy;
    if l2 < 1e-6 {
        return ((px - x1).powi(2) + (py - y1).powi(2)).sqrt();
    }
    let t = (((px - x1) * dx + (py - y1) * dy) / l2).clamp(0.0, 1.0);
    let proj_x = x1 + t * dx;
    let proj_y = y1 + t * dy;
    ((px - proj_x).powi(2) + (py - proj_y).powi(2)).sqrt()
}

pub fn node_world_bbox(node: &Node, geom: &RenderedGeometry) -> BBox {
    geom.bbox.rotated_aabb(node.rotation_deg)
}

/// Computes the tight visual bounding box across all visible nodes (or a selected subset),
/// accounting for rotation, stroke half-width, and arrow tips.
pub fn compute_content_bbox(
    doc: &Document,
    selected_only: Option<&[u64]>,
    macros: &MacroTable,
    fonts: Option<&FontSet>,
) -> Option<BBox> {
    let mut total: Option<BBox> = None;
    for node in &doc.nodes {
        if !node.visible {
            continue;
        }
        if let Some(sel) = selected_only {
            if !sel.contains(&node.id) {
                continue;
            }
        }
        let geom = render_node_geometry_with_fonts(node, macros, fonts);
        let mut wb = node_world_bbox(node, &geom);
        let pad = if matches!(node.kind, NodeKind::RichText { .. }) {
            2.0
        } else {
            let sw = if node.style.stroke_enabled {
                node.style.stroke_width * 0.65
            } else {
                0.0
            };
            let arrow_pad = if !geom.arrows.is_empty() {
                (node.style.stroke_width * 3.0).max(5.0)
            } else {
                0.0
            };
            sw.max(arrow_pad)
        };
        wb = wb.expand(pad);
        total = Some(match total {
            Some(t) => t.union(wb),
            None => wb,
        });
    }
    total
}

/// Computes smart object snapping + grid snapping, returning snapped `(x, y)` and visual guides.
pub fn compute_snap(
    doc: &Document,
    raw_x: f32,
    raw_y: f32,
    exclude_ids: &[u64],
    threshold: f32,
    macros: &MacroTable,
) -> (f32, f32, Vec<SnapGuide>) {
    if !doc.snap_enabled {
        return (raw_x, raw_y, Vec::new());
    }

    let mut point_targets: Vec<(f32, f32, &'static str)> = Vec::new();
    let mut x_lines: Vec<(f32, f32)> = Vec::new(); // (x, ref_y)
    let mut y_lines: Vec<(f32, f32)> = Vec::new(); // (y, ref_x)

    x_lines.push((doc.width * 0.5, doc.height * 0.5));
    y_lines.push((doc.height * 0.5, doc.width * 0.5));

    for node in &doc.nodes {
        if !node.visible || exclude_ids.contains(&node.id) {
            continue;
        }
        let geom = render_node_geometry(node, macros);
        let wb = node_world_bbox(node, &geom);
        let (cx, cy) = wb.center();
        point_targets.push((cx, cy, "center"));
        x_lines.push((cx, cy));
        x_lines.push((wb.min_x, cy));
        x_lines.push((wb.max_x, cy));
        y_lines.push((cy, cx));
        y_lines.push((wb.min_y, cx));
        y_lines.push((wb.max_y, cx));

        match &node.kind {
            NodeKind::Line { x1, y1, x2, y2 }
            | NodeKind::Spring { x1, y1, x2, y2, .. }
            | NodeKind::Wave { x1, y1, x2, y2, .. } => {
                point_targets.push((*x1, *y1, "endpoint"));
                point_targets.push((*x2, *y2, "endpoint"));
                point_targets.push(((*x1 + *x2) * 0.5, (*y1 + *y2) * 0.5, "midpoint"));
            }
            NodeKind::Rect { x, y, w, h, .. } => {
                point_targets.push((*x, *y, "corner"));
                point_targets.push((*x + *w, *y, "corner"));
                point_targets.push((*x + *w, *y + *h, "corner"));
                point_targets.push((*x, *y + *h, "corner"));
            }
            NodeKind::Ellipse { cx, cy, rx, ry } => {
                point_targets.push((*cx + *rx, *cy, "quadrant"));
                point_targets.push((*cx - *rx, *cy, "quadrant"));
                point_targets.push((*cx, *cy + *ry, "quadrant"));
                point_targets.push((*cx, *cy - *ry, "quadrant"));
            }
            NodeKind::Path { points, .. } => {
                for p in points {
                    point_targets.push((p.x, p.y, "node"));
                }
            }
            NodeKind::RichText { x, y, .. } => {
                if let Some(ref tl) = geom.text_layout {
                    let base_y = *y + tl.first_baseline_y;
                    point_targets.push((*x, base_y, "baseline"));
                    y_lines.push((base_y, *x));
                }
            }
            NodeKind::Arc { cx, cy, .. } => {
                point_targets.push((*cx, *cy, "center"));
                if let Some(&first) = geom.polyline.first() {
                    point_targets.push((first.0, first.1, "endpoint"));
                }
                if let Some(&last) = geom.polyline.last() {
                    point_targets.push((last.0, last.1, "endpoint"));
                }
            }
        }
    }

    // 1. Priority: exact point snap (endpoint / node / center / midpoint)
    let mut best_pt: Option<(f32, f32, f32, &'static str)> = None;
    for (tx, ty, label) in point_targets {
        let d = ((tx - raw_x).powi(2) + (ty - raw_y).powi(2)).sqrt();
        if d <= threshold && best_pt.map(|b| d < b.2).unwrap_or(true) {
            best_pt = Some((tx, ty, d, label));
        }
    }
    if let Some((sx, sy, _, label)) = best_pt {
        return (
            sx,
            sy,
            vec![SnapGuide {
                kind: "point",
                x1: sx,
                y1: sy,
                x2: sx,
                y2: sy,
                label,
            }],
        );
    }

    // 2. Alignment guide lines (X and/or Y)
    let mut out_x = raw_x;
    let mut out_y = raw_y;
    let mut guides = Vec::new();

    let mut best_x: Option<(f32, f32, f32)> = None;
    for (lx, ref_y) in x_lines {
        let d = (lx - raw_x).abs();
        if d <= threshold * 0.75 && best_x.map(|b| d < b.2).unwrap_or(true) {
            best_x = Some((lx, ref_y, d));
        }
    }
    if let Some((lx, ref_y, _)) = best_x {
        out_x = lx;
        guides.push(SnapGuide {
            kind: "line-x",
            x1: lx,
            y1: ref_y.min(raw_y) - 24.0,
            x2: lx,
            y2: ref_y.max(raw_y) + 24.0,
            label: "align",
        });
    }

    let mut best_y: Option<(f32, f32, f32)> = None;
    for (ly, ref_x) in y_lines {
        let d = (ly - raw_y).abs();
        if d <= threshold * 0.75 && best_y.map(|b| d < b.2).unwrap_or(true) {
            best_y = Some((ly, ref_x, d));
        }
    }
    if let Some((ly, ref_x, _)) = best_y {
        out_y = ly;
        guides.push(SnapGuide {
            kind: "line-y",
            x1: ref_x.min(raw_x) - 24.0,
            y1: ly,
            x2: ref_x.max(raw_x) + 24.0,
            y2: ly,
            label: "align",
        });
    }

    // 3. Fallback: Grid snap on unsnapped axes
    if doc.grid_size >= 2.0 {
        let g = doc.grid_size;
        if best_x.is_none() {
            let gx = (raw_x / g).round() * g;
            if (gx - raw_x).abs() <= threshold * 0.6 {
                out_x = gx;
            }
        }
        if best_y.is_none() {
            let gy = (raw_y / g).round() * g;
            if (gy - raw_y).abs() <= threshold * 0.6 {
                out_y = gy;
            }
        }
    }

    (out_x, out_y, guides)
}

/// Computes object-based smart snapping for a moving selection's bounding box (edges, center,
/// optional RichText baseline, and optional line/spring/wave endpoints), returning `(snap_dx, snap_dy, guides)`.
#[allow(clippy::too_many_arguments)]
pub fn compute_snap_bbox(
    doc: &Document,
    moving_bbox: BBox,
    moving_baseline_y: Option<f32>,
    moving_endpoints: &[(f32, f32)],
    exclude_ids: &[u64],
    threshold: f32,
    lock_x: bool,
    lock_y: bool,
    macros: &MacroTable,
) -> (f32, f32, Vec<SnapGuide>) {
    if !doc.snap_enabled || (lock_x && lock_y) {
        return (0.0, 0.0, Vec::new());
    }

    let mut point_targets: Vec<(f32, f32, &'static str)> = Vec::new();
    // (coord, span_min, span_max, label)
    let mut x_targets: Vec<(f32, f32, f32, &'static str)> = Vec::new();
    let mut y_targets: Vec<(f32, f32, f32, &'static str)> = Vec::new();

    // Canvas center guides
    x_targets.push((doc.width * 0.5, 0.0, doc.height, "canvas-center"));
    y_targets.push((doc.height * 0.5, 0.0, doc.width, "canvas-center"));

    for node in &doc.nodes {
        if !node.visible || exclude_ids.contains(&node.id) {
            continue;
        }
        let geom = render_node_geometry(node, macros);
        let wb = node_world_bbox(node, &geom);
        let (cx, cy) = wb.center();
        x_targets.push((wb.min_x, wb.min_y, wb.max_y, "edge"));
        x_targets.push((cx, wb.min_y, wb.max_y, "center"));
        x_targets.push((wb.max_x, wb.min_y, wb.max_y, "edge"));
        y_targets.push((wb.min_y, wb.min_x, wb.max_x, "edge"));
        y_targets.push((cy, wb.min_x, wb.max_x, "center"));
        y_targets.push((wb.max_y, wb.min_x, wb.max_x, "edge"));

        if !moving_endpoints.is_empty() && !lock_x && !lock_y {
            point_targets.push((cx, cy, "center"));
            match &node.kind {
                NodeKind::Line { x1, y1, x2, y2 }
                | NodeKind::Spring { x1, y1, x2, y2, .. }
                | NodeKind::Wave { x1, y1, x2, y2, .. } => {
                    point_targets.push((*x1, *y1, "endpoint"));
                    point_targets.push((*x2, *y2, "endpoint"));
                    point_targets.push(((*x1 + *x2) * 0.5, (*y1 + *y2) * 0.5, "midpoint"));
                }
                NodeKind::Rect { x, y, w, h, .. } if node.rotation_deg.abs() < 1e-3 => {
                    point_targets.push((*x, *y, "corner"));
                    point_targets.push((*x + *w, *y, "corner"));
                    point_targets.push((*x + *w, *y + *h, "corner"));
                    point_targets.push((*x, *y + *h, "corner"));
                }
                NodeKind::Ellipse { cx, cy, rx, ry } if node.rotation_deg.abs() < 1e-3 => {
                    point_targets.push((*cx + *rx, *cy, "quadrant"));
                    point_targets.push((*cx - *rx, *cy, "quadrant"));
                    point_targets.push((*cx, *cy + *ry, "quadrant"));
                    point_targets.push((*cx, *cy - *ry, "quadrant"));
                }
                NodeKind::Path { points, .. } if node.rotation_deg.abs() < 1e-3 => {
                    for p in points {
                        point_targets.push((p.x, p.y, "node"));
                    }
                }
                NodeKind::Arc { .. } => {
                    if let Some(&first) = geom.polyline.first() {
                        point_targets.push((first.0, first.1, "endpoint"));
                    }
                    if let Some(&last) = geom.polyline.last() {
                        point_targets.push((last.0, last.1, "endpoint"));
                    }
                }
                _ => {}
            }
        }

        if let NodeKind::RichText { y, .. } = &node.kind {
            if node.rotation_deg.abs() < 1e-3 {
                if let Some(ref tl) = geom.text_layout {
                    let base_y = *y + tl.first_baseline_y;
                    y_targets.push((base_y, wb.min_x, wb.max_x, "baseline"));
                }
            }
        }
    }

    // 1. Endpoint-to-point snap when dragging a single 2-point primitive (Line / Spring / Wave)
    if !moving_endpoints.is_empty() && !lock_x && !lock_y {
        let mut best_ep: Option<(f32, f32, f32, f32, f32, &'static str)> = None;
        for &(ex, ey) in moving_endpoints {
            for &(tx, ty, label) in &point_targets {
                let d = ((tx - ex).powi(2) + (ty - ey).powi(2)).sqrt();
                if d <= threshold && best_ep.map(|b| d < b.4).unwrap_or(true) {
                    best_ep = Some((tx - ex, ty - ey, tx, ty, d, label));
                }
            }
        }
        if let Some((dx, dy, sx, sy, _, label)) = best_ep {
            return (
                dx,
                dy,
                vec![SnapGuide {
                    kind: "point",
                    x1: sx,
                    y1: sy,
                    x2: sx,
                    y2: sy,
                    label,
                }],
            );
        }
    }

    let (mcx, mcy) = moving_bbox.center();
    let moving_xs = [moving_bbox.min_x, mcx, moving_bbox.max_x];
    let mut moving_ys = vec![moving_bbox.min_y, mcy, moving_bbox.max_y];
    if let Some(by) = moving_baseline_y {
        moving_ys.push(by);
    }

    let mut snap_dx = 0.0f32;
    let mut snap_dy = 0.0f32;
    let mut guides = Vec::new();
    let mut snapped_x = false;
    let mut snapped_y = false;

    // 2. X-axis edge/center alignment
    if !lock_x {
        let mut best_x: Option<(f32, f32, f32, f32, f32, &'static str)> = None;
        for &mx in &moving_xs {
            for &(tx, span_y0, span_y1, label) in &x_targets {
                let dist = (tx - mx).abs();
                if dist <= threshold && best_x.map(|b| dist < b.4).unwrap_or(true) {
                    best_x = Some((tx - mx, tx, span_y0, span_y1, dist, label));
                }
            }
        }
        if let Some((dx, tx, sy0, sy1, _, label)) = best_x {
            snap_dx = dx;
            snapped_x = true;
            guides.push(SnapGuide {
                kind: "line-x",
                x1: tx,
                y1: sy0.min(moving_bbox.min_y) - 18.0,
                x2: tx,
                y2: sy1.max(moving_bbox.max_y) + 18.0,
                label,
            });
        }
    }

    // 3. Y-axis edge/center/baseline alignment
    if !lock_y {
        let mut best_y: Option<(f32, f32, f32, f32, f32, &'static str)> = None;
        for &my in &moving_ys {
            for &(ty, span_x0, span_x1, label) in &y_targets {
                let dist = (ty - my).abs();
                if dist <= threshold && best_y.map(|b| dist < b.4).unwrap_or(true) {
                    best_y = Some((ty - my, ty, span_x0, span_x1, dist, label));
                }
            }
        }
        if let Some((dy, ty, sx0, sx1, _, label)) = best_y {
            snap_dy = dy;
            snapped_y = true;
            guides.push(SnapGuide {
                kind: "line-y",
                x1: sx0.min(moving_bbox.min_x + snap_dx) - 18.0,
                y1: ty,
                x2: sx1.max(moving_bbox.max_x + snap_dx) + 18.0,
                y2: ty,
                label,
            });
        }
    }

    // Also update X guide Y-extents if Y snapped
    if snapped_x && snapped_y {
        for g in &mut guides {
            if g.kind == "line-x" {
                g.y1 = g.y1.min(moving_bbox.min_y + snap_dy - 18.0);
                g.y2 = g.y2.max(moving_bbox.max_y + snap_dy + 18.0);
            }
        }
    }

    // 4. Grid fallback on unsnapped, unlocked axes (prefer closer of min edge or center)
    if doc.grid_size >= 2.0 {
        let g = doc.grid_size;
        let grid_thresh = threshold * 0.6;
        if !lock_x && !snapped_x {
            let d_min = (moving_bbox.min_x / g).round() * g - moving_bbox.min_x;
            let d_ctr = (mcx / g).round() * g - mcx;
            let best = if d_min.abs() <= d_ctr.abs() { d_min } else { d_ctr };
            if best.abs() <= grid_thresh {
                snap_dx = best;
            }
        }
        if !lock_y && !snapped_y {
            let d_min = (moving_bbox.min_y / g).round() * g - moving_bbox.min_y;
            let d_ctr = (mcy / g).round() * g - mcy;
            let best = if d_min.abs() <= d_ctr.abs() { d_min } else { d_ctr };
            if best.abs() <= grid_thresh {
                snap_dy = best;
            }
        }
    }

    (snap_dx, snap_dy, guides)
}

/// Converts any parametric geometric node into an editable cubic Bézier `NodeKind::Path`.
pub fn convert_node_to_path(node: &Node, macros: &MacroTable) -> Option<NodeKind> {
    match &node.kind {
        NodeKind::Path { .. } => Some(node.kind.clone()),
        NodeKind::RichText { .. } => None,
        NodeKind::Rect { x, y, w, h, .. } => {
            let x0 = x.min(x + w);
            let y0 = y.min(y + h);
            let ww = w.abs();
            let hh = h.abs();
            Some(NodeKind::Path {
                points: vec![
                    BezierPoint::corner(x0, y0),
                    BezierPoint::corner(x0 + ww, y0),
                    BezierPoint::corner(x0 + ww, y0 + hh),
                    BezierPoint::corner(x0, y0 + hh),
                ],
                closed: true,
            })
        }
        NodeKind::Ellipse { cx, cy, rx, ry } => {
            let rx = rx.abs().max(1.0);
            let ry = ry.abs().max(1.0);
            let kx = rx * 0.5522848;
            let ky = ry * 0.5522848;
            Some(NodeKind::Path {
                points: vec![
                    BezierPoint {
                        x: *cx,
                        y: *cy - ry,
                        in_x: *cx - kx,
                        in_y: *cy - ry,
                        out_x: *cx + kx,
                        out_y: *cy - ry,
                        mode: BezierNodeMode::Symmetric,
                    },
                    BezierPoint {
                        x: *cx + rx,
                        y: *cy,
                        in_x: *cx + rx,
                        in_y: *cy - ky,
                        out_x: *cx + rx,
                        out_y: *cy + ky,
                        mode: BezierNodeMode::Symmetric,
                    },
                    BezierPoint {
                        x: *cx,
                        y: *cy + ry,
                        in_x: *cx + kx,
                        in_y: *cy + ry,
                        out_x: *cx - kx,
                        out_y: *cy + ry,
                        mode: BezierNodeMode::Symmetric,
                    },
                    BezierPoint {
                        x: *cx - rx,
                        y: *cy,
                        in_x: *cx - rx,
                        in_y: *cy + ky,
                        out_x: *cx - rx,
                        out_y: *cy - ky,
                        mode: BezierNodeMode::Symmetric,
                    },
                ],
                closed: true,
            })
        }
        NodeKind::Line { x1, y1, x2, y2 } => Some(NodeKind::Path {
            points: vec![BezierPoint::corner(*x1, *y1), BezierPoint::corner(*x2, *y2)],
            closed: false,
        }),
        _ => {
            let geom = render_node_geometry(node, macros);
            if geom.polyline.is_empty() {
                return None;
            }
            let mut pts: Vec<BezierPoint> = geom
                .polyline
                .iter()
                .map(|&(px, py)| BezierPoint::corner(px, py))
                .collect();
            if geom.closed && pts.len() > 2 {
                pts.pop();
            }
            Some(NodeKind::Path {
                points: pts,
                closed: geom.closed,
            })
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BoolOp {
    Union,
    Difference,
    Intersection,
}

/// Performs 2D closed-contour boolean operations (Union, Difference, Intersection) by splitting
/// intersecting polygon edges and tracing boundary segments classified against the other polygon.
pub fn boolean_combine(a: &Node, b: &Node, op: BoolOp, macros: &MacroTable) -> Option<NodeKind> {
    let ga = render_node_geometry(a, macros);
    let gb = render_node_geometry(b, macros);
    if !ga.closed || !gb.closed || ga.polyline.len() < 3 || gb.polyline.len() < 3 {
        return None;
    }

    let poly_a = ensure_ccw(clean_closed_poly(&ga.polyline));
    let poly_b = ensure_ccw(clean_closed_poly(&gb.polyline));
    if poly_a.len() < 3 || poly_b.len() < 3 {
        return None;
    }

    let segs_a = split_poly_against(&poly_a, &poly_b);
    let segs_b = split_poly_against(&poly_b, &poly_a);

    let mut kept: Vec<((f32, f32), (f32, f32))> = Vec::new();

    for (p0, p1) in segs_a {
        let mid = ((p0.0 + p1.0) * 0.5, (p0.1 + p1.1) * 0.5);
        let in_b = point_in_polygon(mid.0, mid.1, &poly_b);
        let keep = match op {
            BoolOp::Union => !in_b,
            BoolOp::Difference => !in_b,
            BoolOp::Intersection => in_b,
        };
        if keep {
            kept.push((p0, p1));
        }
    }

    for (p0, p1) in segs_b {
        let mid = ((p0.0 + p1.0) * 0.5, (p0.1 + p1.1) * 0.5);
        let in_a = point_in_polygon(mid.0, mid.1, &poly_a);
        match op {
            BoolOp::Union => {
                if !in_a {
                    kept.push((p0, p1));
                }
            }
            BoolOp::Intersection => {
                if in_a {
                    kept.push((p0, p1));
                }
            }
            BoolOp::Difference => {
                if in_a {
                    // Reverse winding of B's interior cutout segment
                    kept.push((p1, p0));
                }
            }
        }
    }

    if kept.len() < 3 {
        return None;
    }

    // Chain directed segments into a single contour loop
    let mut loop_pts: Vec<(f32, f32)> = Vec::new();
    let mut used = vec![false; kept.len()];
    used[0] = true;
    loop_pts.push(kept[0].0);
    let mut curr = kept[0].1;

    for _ in 0..kept.len() {
        loop_pts.push(curr);
        let mut next_idx = None;
        let mut best_d = 2.5f32;
        for (idx, seg) in kept.iter().enumerate() {
            if used[idx] {
                continue;
            }
            let d = ((seg.0 .0 - curr.0).powi(2) + (seg.0 .1 - curr.1).powi(2)).sqrt();
            if d < best_d {
                best_d = d;
                next_idx = Some(idx);
            }
        }
        if let Some(idx) = next_idx {
            used[idx] = true;
            curr = kept[idx].1;
        } else {
            break;
        }
    }

    let simplified = simplify_polyline(&loop_pts, 0.75);
    if simplified.len() < 3 {
        return None;
    }

    Some(NodeKind::Path {
        points: simplified
            .into_iter()
            .map(|(x, y)| BezierPoint::corner(x, y))
            .collect(),
        closed: true,
    })
}

fn clean_closed_poly(pts: &[(f32, f32)]) -> Vec<(f32, f32)> {
    let mut out: Vec<(f32, f32)> = Vec::new();
    for &p in pts {
        if let Some(&last) = out.last() {
            if (last.0 - p.0).powi(2) + (last.1 - p.1).powi(2) < 1e-3 {
                continue;
            }
        }
        out.push(p);
    }
    if out.len() > 2 {
        let first = out[0];
        let last = *out.last().unwrap();
        if (first.0 - last.0).powi(2) + (first.1 - last.1).powi(2) < 1e-2 {
            out.pop();
        }
    }
    out
}

fn ensure_ccw(mut poly: Vec<(f32, f32)>) -> Vec<(f32, f32)> {
    let mut area2 = 0.0f32;
    for i in 0..poly.len() {
        let p0 = poly[i];
        let p1 = poly[(i + 1) % poly.len()];
        area2 += p0.0 * p1.1 - p1.0 * p0.1;
    }
    if area2 < 0.0 {
        poly.reverse();
    }
    poly
}

fn split_poly_against(
    subject: &[(f32, f32)],
    clip: &[(f32, f32)],
) -> Vec<((f32, f32), (f32, f32))> {
    let mut out = Vec::new();
    for i in 0..subject.len() {
        let a0 = subject[i];
        let a1 = subject[(i + 1) % subject.len()];
        let mut ts = vec![0.0f32, 1.0f32];
        for j in 0..clip.len() {
            let b0 = clip[j];
            let b1 = clip[(j + 1) % clip.len()];
            if let Some(t) = segment_intersection_t(a0, a1, b0, b1) {
                ts.push(t);
            }
        }
        ts.sort_by(|x, y| x.partial_cmp(y).unwrap_or(std::cmp::Ordering::Equal));
        for w in ts.windows(2) {
            if w[1] - w[0] > 1e-4 {
                let p0 = (a0.0 + (a1.0 - a0.0) * w[0], a0.1 + (a1.1 - a0.1) * w[0]);
                let p1 = (a0.0 + (a1.0 - a0.0) * w[1], a0.1 + (a1.1 - a0.1) * w[1]);
                out.push((p0, p1));
            }
        }
    }
    out
}

fn segment_intersection_t(
    a0: (f32, f32),
    a1: (f32, f32),
    b0: (f32, f32),
    b1: (f32, f32),
) -> Option<f32> {
    let r = (a1.0 - a0.0, a1.1 - a0.1);
    let s = (b1.0 - b0.0, b1.1 - b0.1);
    let rxs = r.0 * s.1 - r.1 * s.0;
    if rxs.abs() < 1e-7 {
        return None;
    }
    let qp = (b0.0 - a0.0, b0.1 - a0.1);
    let t = (qp.0 * s.1 - qp.1 * s.0) / rxs;
    let u = (qp.0 * r.1 - qp.1 * r.0) / rxs;
    if (0.0..=1.0).contains(&t) && (0.0..=1.0).contains(&u) {
        Some(t)
    } else {
        None
    }
}

fn simplify_polyline(pts: &[(f32, f32)], eps: f32) -> Vec<(f32, f32)> {
    let cleaned = clean_closed_poly(pts);
    if cleaned.len() <= 6 {
        return cleaned;
    }
    let mut out = Vec::with_capacity(cleaned.len());
    for i in 0..cleaned.len() {
        let prev = *out.last().unwrap_or(&cleaned[(i + cleaned.len() - 1) % cleaned.len()]);
        let curr = cleaned[i];
        let next = cleaned[(i + 1) % cleaned.len()];
        if dist_point_to_segment(curr.0, curr.1, prev.0, prev.1, next.0, next.1) > eps {
            out.push(curr);
        }
    }
    if out.len() < 3 {
        cleaned
    } else {
        out
    }
}
