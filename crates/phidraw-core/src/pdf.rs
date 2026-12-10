use std::f32::consts::PI;

use phidraw_math::{FontSet, MacroTable};

use crate::geometry::{compute_content_bbox, render_node_geometry_with_fonts};
use crate::model::{DashKind, Document, FillKind, GradientStop, NodeKind};

#[derive(Clone, Debug)]
pub struct PdfExportOptions {
    /// When `Some(margin_px)`, tightly crops the PDF page to visible content plus `margin_px` on each side.
    pub crop_margin_px: Option<f32>,
    /// Physical PDF points per SVG/CSS pixel (`0.75` = exact 72 pt/in at 96 dpi).
    pub pt_per_px: f32,
}

impl Default for PdfExportOptions {
    fn default() -> Self {
        Self {
            crop_margin_px: None,
            pt_per_px: 0.75,
        }
    }
}

/// Generates a standalone vector PDF 1.4 binary (`%PDF-1.4`) from the PhiDraw scene.
pub fn export_vector_pdf(doc: &Document) -> Vec<u8> {
    export_vector_pdf_with_options(doc, None, &PdfExportOptions::default())
}

/// Generates a publication-grade vector PDF 1.4 binary with optional real OpenType glyph outlines
/// (Latin Modern Math + Japanese CJK), transparency (`ExtGState`), physical `pt` sizing, and content auto-cropping.
pub fn export_vector_pdf_with_options(
    doc: &Document,
    fonts: Option<&FontSet>,
    opts: &PdfExportOptions,
) -> Vec<u8> {
    let mut macros = MacroTable::with_physics_defaults();
    macros.parse_preamble(&doc.latex_preamble);
    let resolved_fonts = doc.resolve_fonts(fonts);
    let fonts = resolved_fonts.as_ref();

    let (crop_ox, crop_oy, w, h) = if let Some(margin) = opts.crop_margin_px {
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

    let scale = opts.pt_per_px.clamp(0.1, 4.0);
    let page_w_pt = w * scale;
    let page_h_pt = h * scale;

    // Collect distinct non-opaque alpha states for PDF 1.4 ExtGState resources
    let mut alpha_states: Vec<u8> = Vec::new();
    for node in &doc.nodes {
        if node.visible && node.style.opacity < 0.995 {
            let pct = (node.style.opacity.clamp(0.05, 1.0) * 100.0).round() as u8;
            if pct < 100 && !alpha_states.contains(&pct) {
                alpha_states.push(pct);
            }
        }
    }

    let bg_blend_rgb = if !doc.background.is_empty() && doc.background != "transparent" {
        parse_hex_rgb(&doc.background)
    } else {
        (1.0, 1.0, 1.0)
    };
    let mut shading_dicts: Vec<String> = Vec::new();

    let mut stream = String::with_capacity(8192);

    // Global scale from CSS px -> physical PDF points (72pt / 96px = 0.75)
    stream.push_str(&format!("q {:.6} 0 0 {:.6} 0 0 cm\n", scale, scale));

    // Round caps & joins
    stream.push_str("1 J 1 j\n");

    // Page background
    if !doc.background.is_empty() && doc.background != "transparent" {
        let (r, g, b) = parse_hex_rgb(&doc.background);
        stream.push_str(&format!(
            "q {:.3} {:.3} {:.3} rg 0 0 {:.2} {:.2} re f Q\n",
            r, g, b, w, h
        ));
    }

    // Apply crop origin shift inside scaled pixel space
    let has_crop = crop_ox.abs() > 1e-3 || crop_oy.abs() > 1e-3;
    if has_crop {
        stream.push_str(&format!(
            "q 1 0 0 1 {:.3} {:.3} cm\n",
            -crop_ox, crop_oy
        ));
    }

    for node in &doc.nodes {
        if !node.visible {
            continue;
        }
        let geom = render_node_geometry_with_fonts(node, &macros, fonts);
        let (cx, cy) = geom.bbox.center();

        stream.push_str("q\n");
        if node.style.opacity < 0.995 {
            let pct = (node.style.opacity.clamp(0.05, 1.0) * 100.0).round() as u8;
            if let Some(gs_idx) = alpha_states.iter().position(|&p| p == pct) {
                stream.push_str(&format!("/GS{gs_idx} gs\n"));
            }
        }
        // Optional node rotation around bbox center (in PDF coords where y_pdf = h - y)
        if node.rotation_deg.abs() > 1e-3 {
            let pdf_cx = cx;
            let pdf_cy = h - cy;
            let rad = -node.rotation_deg * PI / 180.0;
            let c = rad.cos();
            let s = rad.sin();
            stream.push_str(&format!(
                "1 0 0 1 {:.2} {:.2} cm {:.5} {:.5} {:.5} {:.5} 0 0 cm 1 0 0 1 {:.2} {:.2} cm\n",
                pdf_cx, pdf_cy, c, s, -s, c, -pdf_cx, -pdf_cy
            ));
        }

        // Main vector shape / curve
        if geom.main_path.is_some() && !geom.polyline.is_empty() {
            let (sr, sg, sb) = parse_hex_rgb(&node.style.stroke_color);
            let (fr, fg, fb) = parse_hex_rgb(&node.style.fill_color);

            // Set dash pattern
            match node.style.dash {
                DashKind::Solid => stream.push_str("[] 0 d\n"),
                DashKind::Dashed => stream.push_str(&format!(
                    "[{:.1} {:.1}] 0 d\n",
                    node.style.stroke_width * 3.8,
                    node.style.stroke_width * 2.4
                )),
                DashKind::Dotted => stream.push_str(&format!(
                    "[{:.1} {:.1}] 0 d\n",
                    node.style.stroke_width,
                    node.style.stroke_width * 2.2
                )),
                DashKind::DashDot => stream.push_str(&format!(
                    "[{:.1} {:.1} {:.1} {:.1}] 0 d\n",
                    node.style.stroke_width * 4.0,
                    node.style.stroke_width * 2.0,
                    node.style.stroke_width,
                    node.style.stroke_width * 2.0
                )),
            }

            // Fill / Hatching / Native PDF Shading pass for closed shapes
            if geom.closed && node.style.fill_kind != FillKind::None {
                match node.style.fill_kind {
                    FillKind::Solid => {
                        stream.push_str(&format!("{:.3} {:.3} {:.3} rg\n", fr, fg, fb));
                        write_pdf_path_from_svg(geom.main_path.as_deref().unwrap_or(""), h, &mut stream);
                        stream.push_str("f\n");
                    }
                    FillKind::LinearGradient => {
                        let stops = node.style.effective_gradient_stops();
                        let fn_dict = build_pdf_gradient_function(&stops, bg_blend_rgb);
                        let (gx1, gy1, gx2, gy2) = node.style.linear_gradient_coords();
                        let sh_idx = shading_dicts.len();
                        shading_dicts.push(format!(
                            "<< /ShadingType 2 /ColorSpace /DeviceRGB /Coords [{gx1:.4} {gy1:.4} {gx2:.4} {gy2:.4}] /Extend [true true] /Function {fn_dict} >>"
                        ));
                        let bw = geom.bbox.width().max(1.0);
                        let bh = geom.bbox.height().max(1.0);
                        stream.push_str("q\n");
                        write_pdf_path_from_svg(geom.main_path.as_deref().unwrap_or(""), h, &mut stream);
                        stream.push_str("W n\n");
                        stream.push_str(&format!(
                            "{bw:.3} 0 0 {:.3} {:.3} {:.3} cm\n/SH{sh_idx} sh\nQ\n",
                            -bh,
                            geom.bbox.min_x,
                            h - geom.bbox.min_y
                        ));
                    }
                    FillKind::RadialGradient => {
                        let stops = node.style.effective_gradient_stops();
                        let fn_dict = build_pdf_gradient_function(&stops, bg_blend_rgb);
                        let gcx = node.style.grad_center_x;
                        let gcy = node.style.grad_center_y;
                        let gr = node.style.grad_radius.clamp(0.05, 2.0);
                        let mut gfx = node.style.grad_focal_x;
                        let mut gfy = node.style.grad_focal_y;
                        let fdx = gfx - gcx;
                        let fdy = gfy - gcy;
                        let fdist = fdx.hypot(fdy);
                        if fdist > gr * 0.98 && fdist > 1e-5 {
                            let k = (gr * 0.98) / fdist;
                            gfx = gcx + fdx * k;
                            gfy = gcy + fdy * k;
                        }
                        let sh_idx = shading_dicts.len();
                        shading_dicts.push(format!(
                            "<< /ShadingType 3 /ColorSpace /DeviceRGB /Coords [{gfx:.4} {gfy:.4} 0 {gcx:.4} {gcy:.4} {gr:.4}] /Extend [true true] /Function {fn_dict} >>"
                        ));
                        let bw = geom.bbox.width().max(1.0);
                        let bh = geom.bbox.height().max(1.0);
                        stream.push_str("q\n");
                        write_pdf_path_from_svg(geom.main_path.as_deref().unwrap_or(""), h, &mut stream);
                        stream.push_str("W n\n");
                        stream.push_str(&format!(
                            "{bw:.3} 0 0 {:.3} {:.3} {:.3} cm\n/SH{sh_idx} sh\nQ\n",
                            -bh,
                            geom.bbox.min_x,
                            h - geom.bbox.min_y
                        ));
                    }
                    FillKind::Hatch => {
                        stream.push_str("q\n");
                        write_pdf_path_from_svg(geom.main_path.as_deref().unwrap_or(""), h, &mut stream);
                        stream.push_str("W n\n");
                        if !node.style.fill_color2.is_empty() && node.style.fill_color2 != "transparent" {
                            let (br, bg, bb) = parse_hex_rgb(&node.style.fill_color2);
                            stream.push_str(&format!(
                                "{:.3} {:.3} {:.3} rg {:.2} {:.2} {:.2} {:.2} re f\n",
                                br,
                                bg,
                                bb,
                                geom.bbox.min_x - 4.0,
                                h - geom.bbox.max_y - 4.0,
                                geom.bbox.width() + 8.0,
                                geom.bbox.height() + 8.0
                            ));
                        }
                        stream.push_str(&format!("[] 0 d 1.2 w {:.3} {:.3} {:.3} RG\n", fr, fg, fb));
                        let sp = node.style.hatch_spacing.max(4.0);
                        let diag = (geom.bbox.width().hypot(geom.bbox.height())) + 40.0;
                        let ang = node.style.hatch_angle * PI / 180.0;
                        let ux = ang.cos();
                        let uy = ang.sin();
                        let nx = -uy;
                        let ny = ux;
                        let steps = ((diag * 2.0) / sp) as i32;
                        for k in -steps..=steps {
                            let off = k as f32 * sp;
                            let p0x = cx + nx * off - ux * diag;
                            let p0y = cy + ny * off - uy * diag;
                            let p1x = cx + nx * off + ux * diag;
                            let p1y = cy + ny * off + uy * diag;
                            stream.push_str(&format!(
                                "{:.2} {:.2} m {:.2} {:.2} l S\n",
                                p0x,
                                h - p0y,
                                p1x,
                                h - p1y
                            ));
                        }
                        stream.push_str("Q\n");
                    }
                    FillKind::None => {}
                }
            }

            // Stroke pass
            if node.style.stroke_enabled {
                stream.push_str(&format!(
                    "{:.2} w {:.3} {:.3} {:.3} RG\n",
                    node.style.stroke_width, sr, sg, sb
                ));
                write_pdf_path_from_svg(geom.main_path.as_deref().unwrap_or(""), h, &mut stream);
                stream.push_str("S\n");
            }
        }

        // Arrowheads
        if node.style.stroke_enabled {
            let (sr, sg, sb) = parse_hex_rgb(&node.style.stroke_color);
            stream.push_str("[] 0 d\n");
            for arrow in &geom.arrows {
                write_pdf_path_from_svg(&arrow.d, h, &mut stream);
                if arrow.filled {
                    stream.push_str(&format!("{:.3} {:.3} {:.3} rg f\n", sr, sg, sb));
                } else {
                    stream.push_str(&format!(
                        "{:.2} w {:.3} {:.3} {:.3} RG S\n",
                        arrow.stroke_width, sr, sg, sb
                    ));
                }
            }
        }

        // RichText + Math vector paths & glyphs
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
            for p in &tl.paths {
                let col = p.color.as_deref().unwrap_or(color.as_str());
                let (pr, pg, pb) = parse_hex_rgb(col);
                let translated = phidraw_math::translate_svg_path(&p.d, *x, *y);
                write_pdf_path_from_svg(&translated, h, &mut stream);
                if p.fill {
                    stream.push_str(&format!("{:.3} {:.3} {:.3} rg f\n", pr, pg, pb));
                } else {
                    stream.push_str(&format!(
                        "[] 0 d {:.2} w {:.3} {:.3} {:.3} RG S\n",
                        p.stroke_width, pr, pg, pb
                    ));
                }
            }

            for g in &tl.glyphs {
                let col = g.color.as_deref().unwrap_or(color.as_str());
                let (gr, gg, gb) = parse_hex_rgb(col);
                if let Some(fset) = fonts.filter(|f| f.has_any()) {
                    let mut cur_x = *x + g.x;
                    let baseline_y = *y + g.y;
                    stream.push_str(&format!("{:.3} {:.3} {:.3} rg\n", gr, gg, gb));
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
                                    write_pdf_path_from_svg(&d, h, &mut stream);
                                    stream.push_str("f\n");
                                }
                            }
                            cur_x += adv;
                        } else {
                            let mut single = String::new();
                            single.push(ch);
                            write_pdf_glyph_run(
                                cur_x,
                                h - baseline_y,
                                &single,
                                g.font_size,
                                g.italic,
                                g.bold,
                                (gr, gg, gb),
                                &mut stream,
                            );
                            let (cw, _) = phidraw_math::symbols::char_metrics(ch, g.italic);
                            cur_x += cw * g.font_size;
                        }
                    }
                } else {
                    write_pdf_glyph_run(
                        *x + g.x,
                        h - (*y + g.y),
                        &g.text,
                        g.font_size,
                        g.italic,
                        g.bold,
                        (gr, gg, gb),
                        &mut stream,
                    );
                }
            }
        }

        stream.push_str("Q\n");
    }

    if has_crop {
        stream.push_str("Q\n");
    }
    stream.push_str("Q\n");

    assemble_pdf_document(
        page_w_pt,
        page_h_pt,
        &alpha_states,
        &shading_dicts,
        stream.as_bytes(),
    )
}

fn build_pdf_gradient_function(stops: &[GradientStop], bg_rgb: (f32, f32, f32)) -> String {
    let blend = |stop: &GradientStop| -> (f32, f32, f32) {
        let (r, g, b) = parse_hex_rgb(&stop.color);
        let a = stop.opacity.clamp(0.0, 1.0);
        (
            r * a + bg_rgb.0 * (1.0 - a),
            g * a + bg_rgb.1 * (1.0 - a),
            b * a + bg_rgb.2 * (1.0 - a),
        )
    };

    let mut pts: Vec<(f32, (f32, f32, f32))> = stops
        .iter()
        .map(|s| (s.offset.clamp(0.0, 1.0), blend(s)))
        .collect();
    pts.sort_by(|a, b| a.0.total_cmp(&b.0));

    if pts.is_empty() {
        return "<< /FunctionType 2 /Domain [0 1] /C0 [0.88 0.91 0.94] /C1 [0.58 0.64 0.72] /N 1 >>"
            .to_string();
    }
    if pts[0].0 > 1e-4 {
        let c0 = pts[0].1;
        pts.insert(0, (0.0, c0));
    }
    if pts.last().unwrap().0 < 1.0 - 1e-4 {
        let cl = pts.last().unwrap().1;
        pts.push((1.0, cl));
    }

    let mut segs: Vec<(f32, f32, (f32, f32, f32), (f32, f32, f32))> = Vec::new();
    for pair in pts.windows(2) {
        let (t0, c0) = pair[0];
        let (t1, c1) = pair[1];
        if t1 - t0 > 1e-4 {
            segs.push((t0, t1, c0, c1));
        }
    }

    if segs.is_empty() {
        let c = pts[0].1;
        return format!(
            "<< /FunctionType 2 /Domain [0 1] /C0 [{:.4} {:.4} {:.4}] /C1 [{:.4} {:.4} {:.4}] /N 1 >>",
            c.0, c.1, c.2, c.0, c.1, c.2
        );
    }

    if segs.len() == 1 {
        let (_, _, c0, c1) = segs[0];
        return format!(
            "<< /FunctionType 2 /Domain [0 1] /C0 [{:.4} {:.4} {:.4}] /C1 [{:.4} {:.4} {:.4}] /N 1 >>",
            c0.0, c0.1, c0.2, c1.0, c1.1, c1.2
        );
    }

    let mut fns = String::new();
    let mut bounds = String::new();
    let mut encode = String::new();
    for (idx, &(_, t1, c0, c1)) in segs.iter().enumerate() {
        if idx > 0 {
            fns.push(' ');
            encode.push(' ');
        }
        fns.push_str(&format!(
            "<< /FunctionType 2 /Domain [0 1] /C0 [{:.4} {:.4} {:.4}] /C1 [{:.4} {:.4} {:.4}] /N 1 >>",
            c0.0, c0.1, c0.2, c1.0, c1.1, c1.2
        ));
        encode.push_str("0 1");
        if idx + 1 < segs.len() {
            if !bounds.is_empty() {
                bounds.push(' ');
            }
            bounds.push_str(&format!("{t1:.4}"));
        }
    }
    format!(
        "<< /FunctionType 3 /Domain [0 1] /Functions [{fns}] /Bounds [{bounds}] /Encode [{encode}] >>"
    )
}

fn write_pdf_glyph_run(
    mut px: f32,
    py: f32,
    text: &str,
    font_size: f32,
    italic: bool,
    bold: bool,
    rgb: (f32, f32, f32),
    out: &mut String,
) {
    let base_font = match (bold, italic) {
        (false, false) => "/F1",
        (false, true) => "/F2",
        (true, false) => "/F3",
        (true, true) => "/F4",
    };

    out.push_str(&format!("{:.3} {:.3} {:.3} rg\n", rgb.0, rgb.1, rgb.2));
    for ch in text.chars() {
        if let Some(sym_byte) = unicode_to_adobe_symbol(ch) {
            out.push_str(&format!(
                "BT /F5 {:.2} Tf {:.2} {:.2} Td <{:02X}> Tj ET\n",
                font_size, px, py, sym_byte
            ));
            px += font_size * 0.56;
        } else if ch.is_ascii() {
            let b = ch as u8;
            out.push_str(&format!(
                "BT {} {:.2} Tf {:.2} {:.2} Td <{:02X}> Tj ET\n",
                base_font, font_size, px, py, b
            ));
            let adv = if ch == ' ' { 0.28 } else { 0.50 };
            px += font_size * adv;
        } else if let Some(ascii_fallback) = unicode_math_to_ascii(ch) {
            for fb in ascii_fallback.bytes() {
                out.push_str(&format!(
                    "BT {} {:.2} Tf {:.2} {:.2} Td <{:02X}> Tj ET\n",
                    base_font, font_size, px, py, fb
                ));
                px += font_size * 0.50;
            }
        } else {
            // Non-ASCII CJK character placeholder advance in Type1 standalone mode
            // (Full CJK font embedding is available via the System Vector PDF print export)
            let r = font_size * 0.36;
            out.push_str(&format!(
                "0.6 w {:.3} {:.3} {:.3} RG {:.2} {:.2} {:.2} {:.2} re S\n",
                rgb.0,
                rgb.1,
                rgb.2,
                px + font_size * 0.08,
                py - font_size * 0.12,
                r * 2.1,
                font_size * 0.78
            ));
            px += font_size;
        }
    }
}

fn unicode_math_to_ascii(ch: char) -> Option<&'static str> {
    Some(match ch {
        '−' => "-",
        'ℏ' => "h",
        'ℓ' => "l",
        'ℝ' => "R",
        'ℂ' => "C",
        'ℤ' => "Z",
        'ℕ' => "N",
        'ℚ' => "Q",
        'ℍ' => "H",
        'ℋ' | 'ℌ' => "H",
        'ℒ' | '𝔏' => "L",
        'ℳ' => "M",
        '𝒪' => "O",
        '𝔤' => "g",
        '𝔰' => "s",
        '𝔲' => "u",
        '𝔬' => "o",
        _ => return None,
    })
}

fn unicode_to_adobe_symbol(ch: char) -> Option<u8> {
    Some(match ch {
        'α' => 0x61,
        'β' => 0x62,
        'γ' => 0x67,
        'δ' => 0x64,
        'ε' | 'ϵ' => 0x65,
        'ζ' => 0x7A,
        'η' => 0x68,
        'θ' => 0x71,
        'ϑ' => 0x4A,
        'ι' => 0x69,
        'κ' => 0x6B,
        'λ' => 0x6C,
        'μ' => 0x6D,
        'ν' => 0x6E,
        'ξ' => 0x78,
        'π' => 0x70,
        'ρ' => 0x72,
        'σ' => 0x73,
        'ς' => 0x56,
        'τ' => 0x74,
        'υ' => 0x75,
        'ϕ' => 0x66,
        'φ' => 0x6A,
        'χ' => 0x63,
        'ψ' => 0x79,
        'ω' => 0x77,
        'Γ' => 0x47,
        'Δ' => 0x44,
        'Θ' => 0x51,
        'Λ' => 0x4C,
        'Ξ' => 0x58,
        'Π' => 0x50,
        'Σ' => 0x53,
        'Φ' => 0x46,
        'Ψ' => 0x59,
        'Ω' => 0x57,
        '∀' => 0x22,
        '∃' => 0x24,
        '∂' => 0xB6,
        '∇' => 0xD1,
        '∞' => 0xA5,
        '±' => 0xB1,
        '×' => 0xB4,
        '÷' => 0xB8,
        '⋅' | '∙' => 0xD7,
        '≤' => 0xA3,
        '≥' => 0xB3,
        '≠' => 0xB9,
        '≡' => 0xBA,
        '≈' => 0xBB,
        '∝' => 0xB5,
        '∈' => 0xCE,
        '∉' => 0xCF,
        '⊂' => 0xCC,
        '⊆' => 0xCD,
        '∪' => 0xC8,
        '∩' => 0xC7,
        '⊕' => 0xC5,
        '⊗' => 0xC4,
        '⊥' => 0x5E,
        '→' | '⟶' => 0xAE,
        '←' | '⟵' => 0xAC,
        '↔' => 0xAB,
        '⇒' | '⟹' => 0xDE,
        '⇐' => 0xDC,
        '⇔' | '⟺' => 0xDB,
        '′' => 0xA2,
        '⟨' => 0xE1,
        '⟩' => 0xF1,
        _ => return None,
    })
}

fn write_pdf_path_from_svg(d: &str, page_h: f32, out: &mut String) {
    let mut tokens = d.split_whitespace();
    let mut cmd = 'M';
    let mut cur_x = 0.0f32;
    let mut cur_y = 0.0f32;

    while let Some(tok) = tokens.next() {
        if tok.len() == 1 && tok.chars().next().unwrap().is_ascii_alphabetic() {
            cmd = tok.chars().next().unwrap();
            if cmd == 'Z' || cmd == 'z' {
                out.push_str("h ");
            }
            continue;
        }
        let v0: f32 = tok.parse().unwrap_or(0.0);
        match cmd {
            'M' => {
                let y: f32 = tokens.next().and_then(|s| s.parse().ok()).unwrap_or(0.0);
                cur_x = v0;
                cur_y = y;
                out.push_str(&format!("{:.2} {:.2} m ", v0, page_h - y));
            }
            'L' => {
                let y: f32 = tokens.next().and_then(|s| s.parse().ok()).unwrap_or(0.0);
                cur_x = v0;
                cur_y = y;
                out.push_str(&format!("{:.2} {:.2} l ", v0, page_h - y));
            }
            'Q' => {
                let qy: f32 = tokens.next().and_then(|s| s.parse().ok()).unwrap_or(0.0);
                let x: f32 = tokens.next().and_then(|s| s.parse().ok()).unwrap_or(0.0);
                let y: f32 = tokens.next().and_then(|s| s.parse().ok()).unwrap_or(0.0);
                let c1x = cur_x + (2.0 / 3.0) * (v0 - cur_x);
                let c1y = cur_y + (2.0 / 3.0) * (qy - cur_y);
                let c2x = x + (2.0 / 3.0) * (v0 - x);
                let c2y = y + (2.0 / 3.0) * (qy - y);
                cur_x = x;
                cur_y = y;
                out.push_str(&format!(
                    "{:.2} {:.2} {:.2} {:.2} {:.2} {:.2} c ",
                    c1x,
                    page_h - c1y,
                    c2x,
                    page_h - c2y,
                    x,
                    page_h - y
                ));
            }
            'C' => {
                let y1: f32 = tokens.next().and_then(|s| s.parse().ok()).unwrap_or(0.0);
                let x2: f32 = tokens.next().and_then(|s| s.parse().ok()).unwrap_or(0.0);
                let y2: f32 = tokens.next().and_then(|s| s.parse().ok()).unwrap_or(0.0);
                let x: f32 = tokens.next().and_then(|s| s.parse().ok()).unwrap_or(0.0);
                let y: f32 = tokens.next().and_then(|s| s.parse().ok()).unwrap_or(0.0);
                cur_x = x;
                cur_y = y;
                out.push_str(&format!(
                    "{:.2} {:.2} {:.2} {:.2} {:.2} {:.2} c ",
                    v0,
                    page_h - y1,
                    x2,
                    page_h - y2,
                    x,
                    page_h - y
                ));
            }
            'A' => {
                // Approximate SVG arc endpoint or full circle dot
                let ry: f32 = tokens.next().and_then(|s| s.parse().ok()).unwrap_or(0.0);
                let _rot = tokens.next();
                let _laf = tokens.next();
                let _sf = tokens.next();
                let x: f32 = tokens.next().and_then(|s| s.parse().ok()).unwrap_or(0.0);
                let y: f32 = tokens.next().and_then(|s| s.parse().ok()).unwrap_or(0.0);
                let rx = v0;
                if (y - cur_y).abs() < 0.05 && ((x - cur_x).abs() - 2.0 * rx).abs() < 0.5 {
                    // Half-circle arc in dot/vertex paths
                    let mx = (cur_x + x) * 0.5;
                    let sign = if x > cur_x { 1.0 } else { -1.0 };
                    let k = 0.5523;
                    out.push_str(&format!(
                        "{:.2} {:.2} {:.2} {:.2} {:.2} {:.2} c {:.2} {:.2} {:.2} {:.2} {:.2} {:.2} c ",
                        cur_x,
                        page_h - (cur_y + sign * ry * k),
                        mx - sign * rx * k,
                        page_h - (cur_y + sign * ry),
                        mx,
                        page_h - (cur_y + sign * ry),
                        mx + sign * rx * k,
                        page_h - (cur_y + sign * ry),
                        x,
                        page_h - (y + sign * ry * k),
                        x,
                        page_h - y
                    ));
                } else {
                    out.push_str(&format!("{:.2} {:.2} l ", x, page_h - y));
                }
                cur_x = x;
                cur_y = y;
            }
            _ => {}
        }
    }
}

fn assemble_pdf_document(
    w: f32,
    h: f32,
    alpha_states: &[u8],
    shading_dicts: &[String],
    content_stream: &[u8],
) -> Vec<u8> {
    let mut pdf: Vec<u8> = Vec::with_capacity(content_stream.len() + 1024);
    pdf.extend_from_slice(b"%PDF-1.4\n%\xE2\xE3\xCF\xD3\n");

    let mut offsets = vec![0usize]; // index 0 is free object

    let write_obj = |pdf: &mut Vec<u8>, offsets: &mut Vec<usize>, id: usize, body: &[u8]| {
        offsets.push(pdf.len());
        pdf.extend_from_slice(format!("{id} 0 obj\n").as_bytes());
        pdf.extend_from_slice(body);
        pdf.extend_from_slice(b"\nendobj\n");
    };

    let mut ext_gstate_res = String::new();
    if !alpha_states.is_empty() {
        ext_gstate_res.push_str(" /ExtGState <<");
        for (i, &pct) in alpha_states.iter().enumerate() {
            let a = pct as f32 / 100.0;
            ext_gstate_res.push_str(&format!(
                " /GS{i} << /Type /ExtGState /ca {a:.2} /CA {a:.2} >>"
            ));
        }
        ext_gstate_res.push_str(" >>");
    }

    let mut shading_res = String::new();
    if !shading_dicts.is_empty() {
        shading_res.push_str(" /Shading <<");
        for i in 0..shading_dicts.len() {
            shading_res.push_str(&format!(" /SH{i} {} 0 R", 10 + i));
        }
        shading_res.push_str(" >>");
    }

    write_obj(&mut pdf, &mut offsets, 1, b"<< /Type /Catalog /Pages 2 0 R >>");
    write_obj(
        &mut pdf,
        &mut offsets,
        2,
        b"<< /Type /Pages /Kids [3 0 R] /Count 1 >>",
    );
    write_obj(
        &mut pdf,
        &mut offsets,
        3,
        format!(
            "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 {:.2} {:.2}] /Resources << /Font << /F1 5 0 R /F2 6 0 R /F3 7 0 R /F4 8 0 R /F5 9 0 R >>{}{} >> /Contents 4 0 R >>",
            w, h, ext_gstate_res, shading_res
        )
        .as_bytes(),
    );

    // Object 4: Page Contents stream
    offsets.push(pdf.len());
    pdf.extend_from_slice(format!("4 0 obj\n<< /Length {} >>\nstream\n", content_stream.len()).as_bytes());
    pdf.extend_from_slice(content_stream);
    pdf.extend_from_slice(b"\nendstream\nendobj\n");

    write_obj(
        &mut pdf,
        &mut offsets,
        5,
        b"<< /Type /Font /Subtype /Type1 /BaseFont /Times-Roman >>",
    );
    write_obj(
        &mut pdf,
        &mut offsets,
        6,
        b"<< /Type /Font /Subtype /Type1 /BaseFont /Times-Italic >>",
    );
    write_obj(
        &mut pdf,
        &mut offsets,
        7,
        b"<< /Type /Font /Subtype /Type1 /BaseFont /Times-Bold >>",
    );
    write_obj(
        &mut pdf,
        &mut offsets,
        8,
        b"<< /Type /Font /Subtype /Type1 /BaseFont /Times-BoldItalic >>",
    );
    write_obj(
        &mut pdf,
        &mut offsets,
        9,
        b"<< /Type /Font /Subtype /Type1 /BaseFont /Symbol >>",
    );

    for (i, dict) in shading_dicts.iter().enumerate() {
        write_obj(&mut pdf, &mut offsets, 10 + i, dict.as_bytes());
    }

    let xref_offset = pdf.len();
    pdf.extend_from_slice(format!("xref\n0 {}\n", offsets.len()).as_bytes());
    pdf.extend_from_slice(b"0000000000 65535 f \n");
    for &off in &offsets[1..] {
        pdf.extend_from_slice(format!("{off:010} 00000 n \n").as_bytes());
    }
    pdf.extend_from_slice(
        format!(
            "trailer\n<< /Size {} /Root 1 0 R >>\nstartxref\n{}\n%%EOF\n",
            offsets.len(),
            xref_offset
        )
        .as_bytes(),
    );
    pdf
}

fn parse_hex_rgb(hex: &str) -> (f32, f32, f32) {
    let s = hex.trim().trim_start_matches('#');
    if s.len() == 6 {
        let r = u8::from_str_radix(&s[0..2], 16).unwrap_or(15) as f32 / 255.0;
        let g = u8::from_str_radix(&s[2..4], 16).unwrap_or(23) as f32 / 255.0;
        let b = u8::from_str_radix(&s[4..6], 16).unwrap_or(42) as f32 / 255.0;
        (r, g, b)
    } else {
        (0.06, 0.09, 0.16)
    }
}

pub fn encode_base64(bytes: &[u8]) -> String {
    const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity((bytes.len() + 2) / 3 * 4);
    for chunk in bytes.chunks(3) {
        let b0 = chunk[0] as u32;
        let b1 = if chunk.len() > 1 { chunk[1] as u32 } else { 0 };
        let b2 = if chunk.len() > 2 { chunk[2] as u32 } else { 0 };
        let n = (b0 << 16) | (b1 << 8) | b2;
        out.push(TABLE[((n >> 18) & 0x3F) as usize] as char);
        out.push(TABLE[((n >> 12) & 0x3F) as usize] as char);
        if chunk.len() > 1 {
            out.push(TABLE[((n >> 6) & 0x3F) as usize] as char);
        } else {
            out.push('=');
        }
        if chunk.len() > 2 {
            out.push(TABLE[(n & 0x3F) as usize] as char);
        } else {
            out.push('=');
        }
    }
    out
}
