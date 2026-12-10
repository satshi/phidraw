use phidraw_math::{FontRole, FontSet, MacroTable};

use crate::geometry::{compute_content_bbox, render_node_geometry_with_fonts};
use crate::json::JsonVal;
use crate::model::{
    ArcMode, ArrowKind, BezierPoint, DashKind, Document, FillKind, MathFontPreset, Node, NodeKind,
    ShapeStyle,
};

#[derive(Clone, Debug)]
pub struct SvgExportOptions {
    pub include_metadata: bool,
    pub outline_text: bool,
    pub crop_margin_px: Option<f32>,
    pub physical_mm: bool,
}

impl Default for SvgExportOptions {
    fn default() -> Self {
        Self {
            include_metadata: true,
            outline_text: false,
            crop_margin_px: None,
            physical_mm: false,
        }
    }
}

/// Exports the document as a standards-compliant SVG 1.1 string.
/// When `include_metadata` is true, embeds `xmlns:phi="https://phidraw.app/ns/1.0"` attributes
/// so reopening the `.svg` in PhiDraw restores 100% live-editable LaTeX math and physics primitives.
pub fn export_svg(doc: &Document, include_metadata: bool) -> String {
    export_svg_with_options(
        doc,
        None,
        &SvgExportOptions {
            include_metadata,
            ..SvgExportOptions::default()
        },
    )
}

/// Exports SVG with optional font-based vector text outlining, tight content cropping, and physical `mm` units.
pub fn export_svg_with_options(
    doc: &Document,
    fonts: Option<&FontSet>,
    opts: &SvgExportOptions,
) -> String {
    let mut macros = MacroTable::with_physics_defaults();
    macros.parse_preamble(&doc.latex_preamble);
    let resolved_fonts = doc.resolve_fonts(fonts);
    let fonts = resolved_fonts.as_ref();

    let (crop_ox, crop_oy, out_w, out_h) = if let Some(margin) = opts.crop_margin_px {
        if let Some(cb) = compute_content_bbox(doc, None, &macros, fonts) {
            let m = margin.max(0.0);
            (
                cb.min_x - m,
                cb.min_y - m,
                (cb.width() + m * 2.0).max(20.0),
                (cb.height() + m * 2.0).max(20.0),
            )
        } else {
            (0.0, 0.0, doc.width.max(40.0), doc.height.max(40.0))
        }
    } else {
        (0.0, 0.0, doc.width.max(40.0), doc.height.max(40.0))
    };

    let mut defs = String::new();
    let mut body = String::new();

    for node in &doc.nodes {
        if !node.visible {
            continue;
        }
        let geom = render_node_geometry_with_fonts(node, &macros, fonts);
        let (cx, cy) = geom.bbox.center();

        // Generate fill paint reference (<pattern> for diagonal hatching or <linearGradient>)
        let fill_attr = match node.style.fill_kind {
            FillKind::None => "none".to_string(),
            FillKind::Solid => node.style.fill_color.clone(),
            FillKind::Hatch => {
                let pat_id = format!("phi-hatch-{}", node.id);
                let sp = node.style.hatch_spacing.max(3.0);
                defs.push_str(&format!(
                    "    <pattern id=\"{pat_id}\" width=\"{sp:.1}\" height=\"{sp:.1}\" patternUnits=\"userSpaceOnUse\" patternTransform=\"rotate({:.1})\">\n",
                    node.style.hatch_angle
                ));
                if !node.style.fill_color2.is_empty() && node.style.fill_color2 != "transparent" {
                    defs.push_str(&format!(
                        "      <rect width=\"{sp:.1}\" height=\"{sp:.1}\" fill=\"{}\" />\n",
                        xml_escape(&node.style.fill_color2)
                    ));
                }
                defs.push_str(&format!(
                    "      <line x1=\"0\" y1=\"0\" x2=\"0\" y2=\"{sp:.1}\" stroke=\"{}\" stroke-width=\"1.3\" />\n    </pattern>\n",
                    xml_escape(&node.style.fill_color)
                ));
                format!("url(#{pat_id})")
            }
            FillKind::LinearGradient => {
                let grad_id = format!("phi-grad-{}", node.id);
                let (x1, y1, x2, y2) = node.style.linear_gradient_coords();
                let stops = node.style.effective_gradient_stops();
                defs.push_str(&format!(
                    "    <linearGradient id=\"{grad_id}\" x1=\"{:.2}%\" y1=\"{:.2}%\" x2=\"{:.2}%\" y2=\"{:.2}%\">\n",
                    x1 * 100.0,
                    y1 * 100.0,
                    x2 * 100.0,
                    y2 * 100.0
                ));
                for st in &stops {
                    let op_attr = if (st.opacity - 1.0).abs() > 1e-3 {
                        format!(" stop-opacity=\"{:.3}\"", st.opacity)
                    } else {
                        String::new()
                    };
                    defs.push_str(&format!(
                        "      <stop offset=\"{:.2}%\" stop-color=\"{}\"{op_attr} />\n",
                        st.offset * 100.0,
                        xml_escape(&st.color)
                    ));
                }
                defs.push_str("    </linearGradient>\n");
                format!("url(#{grad_id})")
            }
            FillKind::RadialGradient => {
                let grad_id = format!("phi-rgrad-{}", node.id);
                let stops = node.style.effective_gradient_stops();
                let cx_p = node.style.grad_center_x * 100.0;
                let cy_p = node.style.grad_center_y * 100.0;
                let fx_p = node.style.grad_focal_x * 100.0;
                let fy_p = node.style.grad_focal_y * 100.0;
                let r_p = node.style.grad_radius.clamp(0.05, 2.0) * 100.0;
                defs.push_str(&format!(
                    "    <radialGradient id=\"{grad_id}\" cx=\"{cx_p:.2}%\" cy=\"{cy_p:.2}%\" fx=\"{fx_p:.2}%\" fy=\"{fy_p:.2}%\" r=\"{r_p:.2}%\">\n"
                ));
                for st in &stops {
                    let op_attr = if (st.opacity - 1.0).abs() > 1e-3 {
                        format!(" stop-opacity=\"{:.3}\"", st.opacity)
                    } else {
                        String::new()
                    };
                    defs.push_str(&format!(
                        "      <stop offset=\"{:.2}%\" stop-color=\"{}\"{op_attr} />\n",
                        st.offset * 100.0,
                        xml_escape(&st.color)
                    ));
                }
                defs.push_str("    </radialGradient>\n");
                format!("url(#{grad_id})")
            }
        };

        let mut g_attrs = format!("id=\"node-{}\"", node.id);
        if node.rotation_deg.abs() > 1e-3 {
            g_attrs.push_str(&format!(
                " transform=\"rotate({:.2} {:.2} {:.2})\"",
                node.rotation_deg, cx, cy
            ));
        }
        if (node.style.opacity - 1.0).abs() > 1e-3 {
            g_attrs.push_str(&format!(" opacity=\"{:.3}\"", node.style.opacity));
        }
        if opts.include_metadata {
            let meta_json = serialize_node_for_roundtrip(node).to_json_string();
            g_attrs.push_str(&format!(
                " phi:kind=\"{}\" phi:data=\"{}\"",
                node.kind.type_name(),
                xml_escape(&meta_json)
            ));
            if let NodeKind::RichText { ref source, .. } = node.kind {
                g_attrs.push_str(&format!(" phi:source=\"{}\"", xml_escape(source)));
            }
        }

        body.push_str(&format!("  <g {g_attrs}>\n"));

        if let Some(ref d) = geom.main_path {
            let stroke_attr = if node.style.stroke_enabled {
                xml_escape(&node.style.stroke_color)
            } else {
                "none".to_string()
            };
            let dash_attr = node
                .style
                .dash
                .svg_dasharray(node.style.stroke_width)
                .map(|da| format!(" stroke-dasharray=\"{da}\""))
                .unwrap_or_default();
            let eff_fill = if geom.closed { &fill_attr } else { "none" };
            body.push_str(&format!(
                "    <path d=\"{d}\" fill=\"{eff_fill}\" stroke=\"{stroke_attr}\" stroke-width=\"{:.2}\" stroke-linecap=\"round\" stroke-linejoin=\"round\"{dash_attr} />\n",
                node.style.stroke_width
            ));
        }

        if node.style.stroke_enabled {
            for arrow in &geom.arrows {
                if arrow.filled {
                    body.push_str(&format!(
                        "    <path d=\"{}\" fill=\"{}\" stroke=\"none\" />\n",
                        arrow.d,
                        xml_escape(&node.style.stroke_color)
                    ));
                } else {
                    body.push_str(&format!(
                        "    <path d=\"{}\" fill=\"none\" stroke=\"{}\" stroke-width=\"{:.2}\" stroke-linecap=\"round\" stroke-linejoin=\"round\" />\n",
                        arrow.d,
                        xml_escape(&node.style.stroke_color),
                        arrow.stroke_width
                    ));
                }
            }
        }

        if let (
            NodeKind::RichText {
                x,
                y,
                ref color,
                ..
            },
            Some(ref tl),
        ) = (&node.kind, &geom.text_layout)
        {
            for g in &tl.glyphs {
                let family = match (doc.math_font, g.role) {
                    (MathFontPreset::Times, FontRole::MathSerif) => {
                        "'TeX Gyre Termes', 'TeX Gyre Termes Math', 'STIX Two Math', 'Times New Roman', serif"
                    }
                    (MathFontPreset::Times, FontRole::Body) => {
                        "'TeX Gyre Termes', 'Hiragino Mincho ProN', 'Yu Mincho', 'Noto Serif JP', 'Times New Roman', serif"
                    }
                    (MathFontPreset::ComputerModern, FontRole::MathSerif) => {
                        "'Latin Modern Roman', 'NewComputerModern Math', 'Latin Modern Math', 'STIX Two Math', 'Cambria Math', 'Times New Roman', serif"
                    }
                    (MathFontPreset::ComputerModern, FontRole::Body) => {
                        "'Latin Modern Roman', 'Hiragino Mincho ProN', 'Yu Mincho', 'Noto Serif JP', 'STIX Two Text', serif"
                    }
                };
                let f_style = if g.italic { "italic" } else { "normal" };
                let f_weight = if g.bold { "700" } else { "400" };
                let fill_c = g.color.as_deref().unwrap_or(color.as_str());

                if opts.outline_text {
                    if let Some(fset) = fonts {
                        let mut cur_x = *x + g.x;
                        let baseline_y = *y + g.y;
                        for ch in g.text.chars() {
                            if ch == ' ' || ch == '\u{00A0}' {
                                let sp = fset
                                    .measure_char_em(' ', g.role, g.italic, g.bold)
                                    .unwrap_or(0.28);
                                cur_x += sp * g.font_size;
                                continue;
                            }
                            if let Some((font, gid)) =
                                fset.resolve_glyph(ch, g.role, g.italic, g.bold)
                            {
                                let adv = font.advance_em(gid) * g.font_size;
                                if let Some(d) =
                                    font.glyph_outline_svg(gid, cur_x, baseline_y, g.font_size)
                                {
                                    if !d.is_empty() {
                                        body.push_str(&format!(
                                            "    <path d=\"{d}\" fill=\"{}\" stroke=\"none\" />\n",
                                            xml_escape(fill_c)
                                        ));
                                    }
                                }
                                cur_x += adv;
                            } else {
                                let (w, _) = phidraw_math::symbols::char_metrics(ch, g.italic);
                                let mut single = String::new();
                                single.push(ch);
                                body.push_str(&format!(
                                    "    <text x=\"{:.2}\" y=\"{:.2}\" fill=\"{}\" font-family=\"{}\" font-size=\"{:.2}\" font-style=\"{}\" font-weight=\"{}\" xml:space=\"preserve\">{}</text>\n",
                                    cur_x,
                                    baseline_y,
                                    xml_escape(fill_c),
                                    family,
                                    g.font_size,
                                    f_style,
                                    f_weight,
                                    xml_escape(&single)
                                ));
                                cur_x += w * g.font_size;
                            }
                        }
                        continue;
                    }
                }

                body.push_str(&format!(
                    "    <text x=\"{:.2}\" y=\"{:.2}\" fill=\"{}\" font-family=\"{}\" font-size=\"{:.2}\" font-style=\"{}\" font-weight=\"{}\" xml:space=\"preserve\">{}</text>\n",
                    x + g.x,
                    y + g.y,
                    xml_escape(fill_c),
                    family,
                    g.font_size,
                    f_style,
                    f_weight,
                    xml_escape(&g.text)
                ));
            }
            for p in &tl.paths {
                let col = p.color.as_deref().unwrap_or(color.as_str());
                let translated = phidraw_math::translate_svg_path(&p.d, *x, *y);
                if p.fill {
                    body.push_str(&format!(
                        "    <path d=\"{translated}\" fill=\"{}\" stroke=\"none\" />\n",
                        xml_escape(col)
                    ));
                } else {
                    body.push_str(&format!(
                        "    <path d=\"{translated}\" fill=\"none\" stroke=\"{}\" stroke-width=\"{:.2}\" stroke-linecap=\"round\" stroke-linejoin=\"round\" />\n",
                        xml_escape(col),
                        p.stroke_width
                    ));
                }
            }
        }

        body.push_str("  </g>\n");
    }

    let mut out = String::with_capacity(body.len() + defs.len() + 512);
    out.push_str("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n");
    let (w_attr, h_attr) = if opts.physical_mm {
        let px_to_mm = 25.4 / 96.0;
        (
            format!("{:.2}mm", out_w * px_to_mm),
            format!("{:.2}mm", out_h * px_to_mm),
        )
    } else {
        (format!("{:.2}", out_w), format!("{:.2}", out_h))
    };

    if opts.include_metadata {
        let doc_meta = serialize_doc_meta(doc).to_json_string();
        out.push_str(&format!(
            "<svg xmlns=\"http://www.w3.org/2000/svg\" xmlns:phi=\"https://phidraw.app/ns/1.0\" width=\"{w_attr}\" height=\"{h_attr}\" viewBox=\"0 0 {:.2} {:.2}\" phi:doc=\"{}\">\n",
            out_w,
            out_h,
            xml_escape(&doc_meta)
        ));
    } else {
        out.push_str(&format!(
            "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"{w_attr}\" height=\"{h_attr}\" viewBox=\"0 0 {:.2} {:.2}\">\n",
            out_w, out_h
        ));
    }

    if !defs.is_empty() {
        out.push_str("  <defs>\n");
        out.push_str(&defs);
        out.push_str("  </defs>\n");
    }

    if !doc.background.is_empty() && doc.background != "transparent" {
        out.push_str(&format!(
            "  <rect width=\"100%\" height=\"100%\" fill=\"{}\" phi:role=\"background\" />\n",
            xml_escape(&doc.background)
        ));
    }

    let has_crop = crop_ox.abs() > 1e-3 || crop_oy.abs() > 1e-3;
    if has_crop {
        out.push_str(&format!(
            "  <g transform=\"translate({:.2} {:.2})\">\n",
            -crop_ox, -crop_oy
        ));
    }
    out.push_str(&body);
    if has_crop {
        out.push_str("  </g>\n");
    }
    out.push_str("</svg>\n");
    out
}

pub fn import_svg(svg_text: &str) -> Result<Document, String> {
    let mut doc = Document::default();

    // 1. Check root <svg ... phi:doc="...">
    if let Some(svg_tag) = find_opening_tag(svg_text, "svg") {
        if let Some(w) = extract_xml_attr(svg_tag, "width").and_then(|s| parse_svg_len(&s)) {
            doc.width = w.max(100.0);
        }
        if let Some(h) = extract_xml_attr(svg_tag, "height").and_then(|s| parse_svg_len(&s)) {
            doc.height = h.max(100.0);
        }
        if let Some(doc_json_raw) = extract_xml_attr(svg_tag, "phi:doc") {
            let unescaped = xml_unescape(&doc_json_raw);
            if let Ok(val) = JsonVal::parse(&unescaped) {
                if let Some(bg) = val.get_str("background") {
                    doc.background = bg.to_string();
                }
                if let Some(gs) = val.get_f32("gridSize") {
                    doc.grid_size = gs;
                }
                if let Some(pre) = val.get_str("latexPreamble") {
                    doc.latex_preamble = pre.to_string();
                }
                if let Some(mf) = val.get_str("mathFont") {
                    doc.math_font = MathFontPreset::from_str(mf);
                }
                if let Some(JsonVal::Obj(gn_map)) = val.get("groupNames") {
                    for (k, v) in gn_map {
                        if let (Ok(gid), Some(name)) = (k.parse::<u64>(), v.as_str()) {
                            doc.set_group_name(gid, name.to_string());
                            doc.next_id = doc.next_id.max(gid + 1);
                        }
                    }
                }
            }
        }
    }

    // 2. First pass: restore lossless PhiDraw nodes from `phi:data="..."`
    let mut pos = 0usize;
    let mut restored_any_phi = false;
    while let Some(rel) = svg_text[pos..].find("phi:data=\"") {
        let attr_start = pos + rel + "phi:data=\"".len();
        if let Some(end_rel) = svg_text[attr_start..].find('"') {
            let raw_attr = &svg_text[attr_start..attr_start + end_rel];
            let unescaped = xml_unescape(raw_attr);
            if let Ok(val) = JsonVal::parse(&unescaped) {
                if let Some(mut node) = deserialize_node_from_roundtrip(&val) {
                    if node.id == 0 {
                        node.id = doc.alloc_id();
                    } else {
                        doc.next_id = doc.next_id.max(node.id + 1);
                    }
                    for &gid in &node.group_path {
                        doc.next_id = doc.next_id.max(gid + 1);
                    }
                    doc.nodes.push(node);
                    restored_any_phi = true;
                }
            }
            pos = attr_start + end_rel + 1;
        } else {
            break;
        }
    }

    if restored_any_phi {
        return Ok(doc);
    }

    // 3. Fallback importer for plain external SVG elements (<rect>, <ellipse>, <circle>, <line>, <text>)
    let mut scan = 0usize;
    while let Some(lt) = svg_text[scan..].find('<') {
        let tag_start = scan + lt;
        let Some(gt_rel) = svg_text[tag_start..].find('>') else {
            break;
        };
        let tag = &svg_text[tag_start..=tag_start + gt_rel];
        scan = tag_start + gt_rel + 1;

        if tag.starts_with("<?") || tag.starts_with("<!") || tag.starts_with("</") {
            continue;
        }
        if tag.contains("phi:role=\"background\"") {
            continue;
        }
        let tag_name = tag[1..]
            .split(|c: char| c.is_whitespace() || c == '/' || c == '>')
            .next()
            .unwrap_or("");

        let mut style = ShapeStyle::default();
        if let Some(f) = extract_xml_attr(tag, "fill") {
            if f == "none" {
                style.fill_kind = FillKind::None;
            } else if !f.starts_with("url(") {
                style.fill_kind = FillKind::Solid;
                style.fill_color = f;
            }
        }
        if let Some(st) = extract_xml_attr(tag, "stroke") {
            if st == "none" {
                style.stroke_enabled = false;
            } else {
                style.stroke_enabled = true;
                style.stroke_color = st;
            }
        }
        if let Some(sw) = extract_xml_attr(tag, "stroke-width").and_then(|s| parse_svg_len(&s)) {
            style.stroke_width = sw;
        }

        match tag_name {
            "rect" => {
                let x = extract_xml_attr(tag, "x").and_then(|s| parse_svg_len(&s)).unwrap_or(0.0);
                let y = extract_xml_attr(tag, "y").and_then(|s| parse_svg_len(&s)).unwrap_or(0.0);
                let w = extract_xml_attr(tag, "width").and_then(|s| parse_svg_len(&s)).unwrap_or(0.0);
                let h = extract_xml_attr(tag, "height").and_then(|s| parse_svg_len(&s)).unwrap_or(0.0);
                let rx = extract_xml_attr(tag, "rx").and_then(|s| parse_svg_len(&s)).unwrap_or(0.0);
                if w > 0.0 && h > 0.0 {
                    let id = doc.alloc_id();
                    doc.nodes.push(Node {
                        id,
                        name: format!("Rect {id}"),
                        layer: "Layer 1".to_string(),
                        group_path: Vec::new(),
                        visible: true,
                        locked: false,
                        rotation_deg: 0.0,
                        style,
                        kind: NodeKind::Rect { x, y, w, h, rx },
                    });
                }
            }
            "circle" => {
                let cx = extract_xml_attr(tag, "cx").and_then(|s| parse_svg_len(&s)).unwrap_or(0.0);
                let cy = extract_xml_attr(tag, "cy").and_then(|s| parse_svg_len(&s)).unwrap_or(0.0);
                let r = extract_xml_attr(tag, "r").and_then(|s| parse_svg_len(&s)).unwrap_or(0.0);
                if r > 0.0 {
                    let id = doc.alloc_id();
                    doc.nodes.push(Node {
                        id,
                        name: format!("Circle {id}"),
                        layer: "Layer 1".to_string(),
                        group_path: Vec::new(),
                        visible: true,
                        locked: false,
                        rotation_deg: 0.0,
                        style,
                        kind: NodeKind::Ellipse { cx, cy, rx: r, ry: r },
                    });
                }
            }
            "ellipse" => {
                let cx = extract_xml_attr(tag, "cx").and_then(|s| parse_svg_len(&s)).unwrap_or(0.0);
                let cy = extract_xml_attr(tag, "cy").and_then(|s| parse_svg_len(&s)).unwrap_or(0.0);
                let rx = extract_xml_attr(tag, "rx").and_then(|s| parse_svg_len(&s)).unwrap_or(0.0);
                let ry = extract_xml_attr(tag, "ry").and_then(|s| parse_svg_len(&s)).unwrap_or(0.0);
                if rx > 0.0 && ry > 0.0 {
                    let id = doc.alloc_id();
                    doc.nodes.push(Node {
                        id,
                        name: format!("Ellipse {id}"),
                        layer: "Layer 1".to_string(),
                        group_path: Vec::new(),
                        visible: true,
                        locked: false,
                        rotation_deg: 0.0,
                        style,
                        kind: NodeKind::Ellipse { cx, cy, rx, ry },
                    });
                }
            }
            "line" => {
                let x1 = extract_xml_attr(tag, "x1").and_then(|s| parse_svg_len(&s)).unwrap_or(0.0);
                let y1 = extract_xml_attr(tag, "y1").and_then(|s| parse_svg_len(&s)).unwrap_or(0.0);
                let x2 = extract_xml_attr(tag, "x2").and_then(|s| parse_svg_len(&s)).unwrap_or(0.0);
                let y2 = extract_xml_attr(tag, "y2").and_then(|s| parse_svg_len(&s)).unwrap_or(0.0);
                let id = doc.alloc_id();
                doc.nodes.push(Node {
                    id,
                    name: format!("Line {id}"),
                    layer: "Layer 1".to_string(),
                    group_path: Vec::new(),
                    visible: true,
                    locked: false,
                    rotation_deg: 0.0,
                    style,
                    kind: NodeKind::Line { x1, y1, x2, y2 },
                });
            }
            "path" => {
                if let Some(d_attr) = extract_xml_attr(tag, "d") {
                    let (points, closed) = parse_svg_path_to_beziers(&d_attr);
                    if points.len() >= 2 {
                        let id = doc.alloc_id();
                        doc.nodes.push(Node {
                            id,
                            name: format!("Path {id}"),
                            layer: "Layer 1".to_string(),
                            group_path: Vec::new(),
                            visible: true,
                            locked: false,
                            rotation_deg: 0.0,
                            style,
                            kind: NodeKind::Path { points, closed },
                        });
                    }
                }
            }
            "text" if !tag.ends_with("/>") => {
                if let Some(close_rel) = svg_text[scan..].find("</text>") {
                    let inner = xml_unescape(svg_text[scan..scan + close_rel].trim());
                    scan += close_rel + "</text>".len();
                    if !inner.is_empty() {
                        let x = extract_xml_attr(tag, "x").and_then(|s| parse_svg_len(&s)).unwrap_or(40.0);
                        let y = extract_xml_attr(tag, "y").and_then(|s| parse_svg_len(&s)).unwrap_or(40.0);
                        let fs = extract_xml_attr(tag, "font-size")
                            .and_then(|s| parse_svg_len(&s))
                            .unwrap_or(16.0);
                        let col = extract_xml_attr(tag, "fill").unwrap_or_else(|| "#0f172a".to_string());
                        let id = doc.alloc_id();
                        doc.nodes.push(Node {
                            id,
                            name: format!("Text {id}"),
                            layer: "Layer 1".to_string(),
                            group_path: Vec::new(),
                            visible: true,
                            locked: false,
                            rotation_deg: 0.0,
                            style: ShapeStyle::default(),
                            kind: NodeKind::RichText {
                                x,
                                y: (y - fs * 0.8).max(0.0),
                                source: inner,
                                font_size: fs,
                                color: col,
                            },
                        });
                    }
                }
            }
            _ => {}
        }
    }

    Ok(doc)
}

fn serialize_doc_meta(doc: &Document) -> JsonVal {
    let mut o = JsonVal::obj();
    o.insert("background", JsonVal::Str(doc.background.clone()));
    o.insert("gridSize", JsonVal::Num(doc.grid_size as f64));
    o.insert("latexPreamble", JsonVal::Str(doc.latex_preamble.clone()));
    o.insert("mathFont", JsonVal::Str(doc.math_font.as_str().to_string()));
    if !doc.group_names.is_empty() {
        let mut gn = JsonVal::obj();
        for (gid, name) in &doc.group_names {
            gn.insert(&gid.to_string(), JsonVal::Str(name.clone()));
        }
        o.insert("groupNames", gn);
    }
    o
}

pub fn serialize_node_for_roundtrip(node: &Node) -> JsonVal {
    let mut o = JsonVal::obj();
    o.insert("id", JsonVal::Num(node.id as f64));
    o.insert("name", JsonVal::Str(node.name.clone()));
    o.insert("layer", JsonVal::Str(node.layer.clone()));
    o.insert(
        "groupPath",
        JsonVal::Arr(
            node.group_path
                .iter()
                .map(|&gid| JsonVal::Num(gid as f64))
                .collect(),
        ),
    );
    o.insert("visible", JsonVal::Bool(node.visible));
    o.insert("locked", JsonVal::Bool(node.locked));
    o.insert("rotationDeg", JsonVal::Num(node.rotation_deg as f64));
    o.insert("style", node.style.to_json());
    o.insert("kind", JsonVal::Str(node.kind.type_name().to_string()));

    match &node.kind {
        NodeKind::Rect { x, y, w, h, rx } => {
            o.insert("x", JsonVal::Num(*x as f64));
            o.insert("y", JsonVal::Num(*y as f64));
            o.insert("w", JsonVal::Num(*w as f64));
            o.insert("h", JsonVal::Num(*h as f64));
            o.insert("rx", JsonVal::Num(*rx as f64));
        }
        NodeKind::Ellipse { cx, cy, rx, ry } => {
            o.insert("cx", JsonVal::Num(*cx as f64));
            o.insert("cy", JsonVal::Num(*cy as f64));
            o.insert("rx", JsonVal::Num(*rx as f64));
            o.insert("ry", JsonVal::Num(*ry as f64));
        }
        NodeKind::Arc {
            cx,
            cy,
            r,
            start_deg,
            end_deg,
            mode,
        } => {
            o.insert("cx", JsonVal::Num(*cx as f64));
            o.insert("cy", JsonVal::Num(*cy as f64));
            o.insert("r", JsonVal::Num(*r as f64));
            o.insert("startDeg", JsonVal::Num(*start_deg as f64));
            o.insert("endDeg", JsonVal::Num(*end_deg as f64));
            o.insert("arcMode", JsonVal::Str(mode.as_str().to_string()));
        }
        NodeKind::Line { x1, y1, x2, y2 } => {
            o.insert("x1", JsonVal::Num(*x1 as f64));
            o.insert("y1", JsonVal::Num(*y1 as f64));
            o.insert("x2", JsonVal::Num(*x2 as f64));
            o.insert("y2", JsonVal::Num(*y2 as f64));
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
            o.insert("x1", JsonVal::Num(*x1 as f64));
            o.insert("y1", JsonVal::Num(*y1 as f64));
            o.insert("x2", JsonVal::Num(*x2 as f64));
            o.insert("y2", JsonVal::Num(*y2 as f64));
            o.insert("coils", JsonVal::Num(*coils as f64));
            o.insert("amplitude", JsonVal::Num(*amplitude as f64));
            o.insert("lead", JsonVal::Num(*lead as f64));
            o.insert("helical", JsonVal::Bool(*helical));
            o.insert("curve", JsonVal::Num(*curve as f64));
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
            o.insert("x1", JsonVal::Num(*x1 as f64));
            o.insert("y1", JsonVal::Num(*y1 as f64));
            o.insert("x2", JsonVal::Num(*x2 as f64));
            o.insert("y2", JsonVal::Num(*y2 as f64));
            o.insert("wavelengths", JsonVal::Num(*wavelengths as f64));
            o.insert("amplitude", JsonVal::Num(*amplitude as f64));
            o.insert("curve", JsonVal::Num(*curve as f64));
        }
        NodeKind::Path { points, closed } => {
            o.insert(
                "points",
                JsonVal::Arr(points.iter().map(|p| p.to_json()).collect()),
            );
            o.insert("closed", JsonVal::Bool(*closed));
        }
        NodeKind::RichText {
            x,
            y,
            source,
            font_size,
            color,
        } => {
            o.insert("x", JsonVal::Num(*x as f64));
            o.insert("y", JsonVal::Num(*y as f64));
            o.insert("source", JsonVal::Str(source.clone()));
            o.insert("fontSize", JsonVal::Num(*font_size as f64));
            o.insert("color", JsonVal::Str(color.clone()));
        }
    }
    o
}

pub fn deserialize_node_from_roundtrip(v: &JsonVal) -> Option<Node> {
    let kind_s = v.get_str("kind")?;
    let mut style = ShapeStyle::default();
    if let Some(st) = v.get("style") {
        style.apply_patch(st);
    }

    let kind = match kind_s {
        "rect" => NodeKind::Rect {
            x: v.get_f32("x").unwrap_or(0.0),
            y: v.get_f32("y").unwrap_or(0.0),
            w: v.get_f32("w").unwrap_or(60.0),
            h: v.get_f32("h").unwrap_or(40.0),
            rx: v.get_f32("rx").unwrap_or(0.0),
        },
        "ellipse" => NodeKind::Ellipse {
            cx: v.get_f32("cx").unwrap_or(50.0),
            cy: v.get_f32("cy").unwrap_or(50.0),
            rx: v.get_f32("rx").unwrap_or(30.0),
            ry: v.get_f32("ry").unwrap_or(30.0),
        },
        "arc" => NodeKind::Arc {
            cx: v.get_f32("cx").unwrap_or(50.0),
            cy: v.get_f32("cy").unwrap_or(50.0),
            r: v.get_f32("r").unwrap_or(40.0),
            start_deg: v.get_f32("startDeg").unwrap_or(-45.0),
            end_deg: v.get_f32("endDeg").unwrap_or(0.0),
            mode: v
                .get_str("arcMode")
                .map(ArcMode::from_str)
                .unwrap_or(ArcMode::Open),
        },
        "line" => NodeKind::Line {
            x1: v.get_f32("x1").unwrap_or(0.0),
            y1: v.get_f32("y1").unwrap_or(0.0),
            x2: v.get_f32("x2").unwrap_or(100.0),
            y2: v.get_f32("y2").unwrap_or(0.0),
        },
        "spring" => NodeKind::Spring {
            x1: v.get_f32("x1").unwrap_or(0.0),
            y1: v.get_f32("y1").unwrap_or(0.0),
            x2: v.get_f32("x2").unwrap_or(140.0),
            y2: v.get_f32("y2").unwrap_or(0.0),
            coils: v.get_u64("coils").unwrap_or(7) as u32,
            amplitude: v.get_f32("amplitude").unwrap_or(12.0),
            lead: v.get_f32("lead").unwrap_or(14.0),
            helical: v.get_bool("helical").unwrap_or(false),
            curve: v.get_f32("curve").unwrap_or(0.0),
        },
        "wave" => NodeKind::Wave {
            x1: v.get_f32("x1").unwrap_or(0.0),
            y1: v.get_f32("y1").unwrap_or(0.0),
            x2: v.get_f32("x2").unwrap_or(140.0),
            y2: v.get_f32("y2").unwrap_or(0.0),
            wavelengths: v.get_f32("wavelengths").unwrap_or(4.0),
            amplitude: v.get_f32("amplitude").unwrap_or(10.0),
            curve: v.get_f32("curve").unwrap_or(0.0),
        },
        "path" => {
            let pts = v
                .get("points")
                .and_then(|a| a.as_arr())
                .map(|arr| arr.iter().filter_map(BezierPoint::from_json).collect())
                .unwrap_or_default();
            NodeKind::Path {
                points: pts,
                closed: v.get_bool("closed").unwrap_or(false),
            }
        }
        "richtext" => NodeKind::RichText {
            x: v.get_f32("x").unwrap_or(0.0),
            y: v.get_f32("y").unwrap_or(0.0),
            source: v.get_str("source").unwrap_or("").to_string(),
            font_size: v.get_f32("fontSize").unwrap_or(18.0),
            color: v.get_str("color").unwrap_or("#0f172a").to_string(),
        },
        _ => return None,
    };

    let _ = (ArrowKind::None, DashKind::Solid);
    let group_path: Vec<u64> = v
        .get("groupPath")
        .and_then(|g| g.as_arr())
        .map(|arr| arr.iter().filter_map(|x| x.as_u64()).collect())
        .unwrap_or_default();
    Some(Node {
        id: v.get_u64("id").unwrap_or(0),
        name: v.get_str("name").unwrap_or("Object").to_string(),
        layer: v.get_str("layer").unwrap_or("Layer 1").to_string(),
        group_path,
        visible: v.get_bool("visible").unwrap_or(true),
        locked: v.get_bool("locked").unwrap_or(false),
        rotation_deg: v.get_f32("rotationDeg").unwrap_or(0.0),
        style,
        kind,
    })
}

fn find_opening_tag<'a>(xml: &'a str, tag_name: &str) -> Option<&'a str> {
    let pat = format!("<{tag_name}");
    let idx = xml.find(&pat)?;
    let end = xml[idx..].find('>')?;
    Some(&xml[idx..=idx + end])
}

fn extract_xml_attr(tag: &str, attr_name: &str) -> Option<String> {
    let needle = format!("{attr_name}=\"");
    let mut search_from = 0usize;
    while let Some(rel) = tag[search_from..].find(&needle) {
        let abs = search_from + rel;
        let valid_boundary = abs == 0
            || tag.as_bytes()[abs - 1].is_ascii_whitespace()
            || tag.as_bytes()[abs - 1] == b'<';
        if valid_boundary {
            let val_start = abs + needle.len();
            let val_end = tag[val_start..].find('"')?;
            return Some(tag[val_start..val_start + val_end].to_string());
        }
        search_from = abs + needle.len();
    }
    None
}

fn parse_svg_len(s: &str) -> Option<f32> {
    let trimmed = s
        .trim()
        .trim_end_matches("px")
        .trim_end_matches("pt")
        .trim_end_matches("mm")
        .trim();
    trimmed.parse::<f32>().ok()
}

pub fn xml_escape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&apos;"),
            other => out.push(other),
        }
    }
    out
}

pub fn xml_unescape(s: &str) -> String {
    s.replace("&quot;", "\"")
        .replace("&apos;", "'")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&amp;", "&")
}

/// Parses standard SVG path `d` commands (`M/m`, `L/l`, `H/h`, `V/v`, `C/c`, `Q/q`, `Z/z`)
/// into editable cubic `BezierPoint` nodes.
pub fn parse_svg_path_to_beziers(d: &str) -> (Vec<BezierPoint>, bool) {
    let mut tokens: Vec<String> = Vec::new();
    let mut num_buf = String::new();
    let chars: Vec<char> = d.chars().collect();
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        if c.is_ascii_alphabetic() {
            if !num_buf.is_empty() {
                tokens.push(std::mem::take(&mut num_buf));
            }
            tokens.push(c.to_string());
            i += 1;
        } else if c == ',' || c.is_whitespace() {
            if !num_buf.is_empty() {
                tokens.push(std::mem::take(&mut num_buf));
            }
            i += 1;
        } else if (c == '-' || c == '+') && !num_buf.is_empty() && !num_buf.ends_with('e') && !num_buf.ends_with('E') {
            tokens.push(std::mem::take(&mut num_buf));
            num_buf.push(c);
            i += 1;
        } else {
            num_buf.push(c);
            i += 1;
        }
    }
    if !num_buf.is_empty() {
        tokens.push(num_buf);
    }

    let mut pts: Vec<BezierPoint> = Vec::new();
    let mut closed = false;
    let mut idx = 0usize;
    let mut cmd = 'M';
    let mut cx = 0.0f32;
    let mut cy = 0.0f32;

    let next_f = |idx: &mut usize, toks: &[String]| -> Option<f32> {
        let s = toks.get(*idx)?;
        if s.len() == 1 && s.chars().next().unwrap().is_ascii_alphabetic() {
            return None;
        }
        *idx += 1;
        s.parse::<f32>().ok()
    };

    while idx < tokens.len() {
        if tokens[idx].len() == 1 && tokens[idx].chars().next().unwrap().is_ascii_alphabetic() {
            cmd = tokens[idx].chars().next().unwrap();
            idx += 1;
        }
        match cmd {
            'M' | 'm' => {
                let Some(mut x) = next_f(&mut idx, &tokens) else { break };
                let Some(mut y) = next_f(&mut idx, &tokens) else { break };
                if cmd == 'm' {
                    x += cx;
                    y += cy;
                }
                cx = x;
                cy = y;
                pts.push(BezierPoint::corner(x, y));
                cmd = if cmd == 'm' { 'l' } else { 'L' };
            }
            'L' | 'l' => {
                let Some(mut x) = next_f(&mut idx, &tokens) else { break };
                let Some(mut y) = next_f(&mut idx, &tokens) else { break };
                if cmd == 'l' {
                    x += cx;
                    y += cy;
                }
                cx = x;
                cy = y;
                pts.push(BezierPoint::corner(x, y));
            }
            'H' | 'h' => {
                let Some(mut x) = next_f(&mut idx, &tokens) else { break };
                if cmd == 'h' {
                    x += cx;
                }
                cx = x;
                pts.push(BezierPoint::corner(cx, cy));
            }
            'V' | 'v' => {
                let Some(mut y) = next_f(&mut idx, &tokens) else { break };
                if cmd == 'v' {
                    y += cy;
                }
                cy = y;
                pts.push(BezierPoint::corner(cx, cy));
            }
            'C' | 'c' => {
                let Some(mut x1) = next_f(&mut idx, &tokens) else { break };
                let Some(mut y1) = next_f(&mut idx, &tokens) else { break };
                let Some(mut x2) = next_f(&mut idx, &tokens) else { break };
                let Some(mut y2) = next_f(&mut idx, &tokens) else { break };
                let Some(mut x) = next_f(&mut idx, &tokens) else { break };
                let Some(mut y) = next_f(&mut idx, &tokens) else { break };
                if cmd == 'c' {
                    x1 += cx;
                    y1 += cy;
                    x2 += cx;
                    y2 += cy;
                    x += cx;
                    y += cy;
                }
                if let Some(prev) = pts.last_mut() {
                    prev.out_x = x1;
                    prev.out_y = y1;
                    prev.mode = crate::model::BezierNodeMode::Smooth;
                }
                let mut next_pt = BezierPoint::corner(x, y);
                next_pt.in_x = x2;
                next_pt.in_y = y2;
                next_pt.mode = crate::model::BezierNodeMode::Smooth;
                pts.push(next_pt);
                cx = x;
                cy = y;
            }
            'Q' | 'q' => {
                let Some(mut qx) = next_f(&mut idx, &tokens) else { break };
                let Some(mut qy) = next_f(&mut idx, &tokens) else { break };
                let Some(mut x) = next_f(&mut idx, &tokens) else { break };
                let Some(mut y) = next_f(&mut idx, &tokens) else { break };
                if cmd == 'q' {
                    qx += cx;
                    qy += cy;
                    x += cx;
                    y += cy;
                }
                let c1x = cx + (2.0 / 3.0) * (qx - cx);
                let c1y = cy + (2.0 / 3.0) * (qy - cy);
                let c2x = x + (2.0 / 3.0) * (qx - x);
                let c2y = y + (2.0 / 3.0) * (qy - y);
                if let Some(prev) = pts.last_mut() {
                    prev.out_x = c1x;
                    prev.out_y = c1y;
                }
                let mut next_pt = BezierPoint::corner(x, y);
                next_pt.in_x = c2x;
                next_pt.in_y = c2y;
                pts.push(next_pt);
                cx = x;
                cy = y;
            }
            'Z' | 'z' => {
                closed = true;
            }
            _ => {
                idx += 1;
            }
        }
    }

    (pts, closed)
}
