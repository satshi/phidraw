pub mod engine;
#[cfg(not(target_arch = "wasm32"))]
pub mod fonts;
pub mod geometry;
pub mod json;
pub mod model;
pub mod pdf;
pub mod presets;
pub mod svg;

pub use engine::PhiDrawEngine;
pub use model::MathFontPreset;
pub use phidraw_math::FontSet;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::json::JsonVal;

    #[test]
    fn test_svg_roundtrip_preserves_latex_and_physics_primitives() {
        let mut engine = PhiDrawEngine::new();
        engine.load_template("oscillator");

        let original_count = engine.doc.nodes.len();
        let exported = svg::export_svg(&engine.doc, true);
        assert!(exported.contains("xmlns:phi=\"https://phidraw.app/ns/1.0\""));
        assert!(exported.contains("phi:source="));

        let reimported = svg::import_svg(&exported).expect("roundtrip import failed");
        assert_eq!(reimported.nodes.len(), original_count);

        // Verify spring and LaTeX source survived roundtrip
        assert!(reimported
            .nodes
            .iter()
            .any(|n| matches!(n.kind, model::NodeKind::Spring { coils: 8, .. })));
        assert!(reimported.nodes.iter().any(|n| match &n.kind {
            model::NodeKind::RichText { source, .. } => source.contains(r"\omega_0"),
            _ => false,
        }));
    }

    #[test]
    fn test_boolean_union_and_undo_redo() {
        let mut engine = PhiDrawEngine::new();
        engine.dispatch_json(r#"{"cmd":"load_template","name":"blank"}"#);
        engine.dispatch_json(
            r##"{"cmd":"add_node","node":{"kind":"rect","x":100,"y":100,"w":120,"h":100,"style":{"fillKind":"solid","fillColor":"#bfdbfe"}}}"##,
        );
        engine.dispatch_json(
            r##"{"cmd":"add_node","node":{"kind":"rect","x":160,"y":130,"w":120,"h":100,"style":{"fillKind":"solid","fillColor":"#fecaca"}}}"##,
        );
        assert_eq!(engine.doc.nodes.len(), 2);
        let id1 = engine.doc.nodes[0].id;
        let id2 = engine.doc.nodes[1].id;

        engine.dispatch_json(&format!(r#"{{"cmd":"select","ids":[{id1},{id2}]}}"#));
        let out = engine.dispatch_json(r#"{"cmd":"boolean_op","op":"union"}"#);
        let parsed = JsonVal::parse(&out).unwrap();
        assert_eq!(parsed.get_bool("ok"), Some(true));
        assert_eq!(engine.doc.nodes.len(), 1);
        assert!(matches!(engine.doc.nodes[0].kind, model::NodeKind::Path { closed: true, .. }));

        // Undo restores the two original rectangles
        engine.dispatch_json(r#"{"cmd":"undo"}"#);
        assert_eq!(engine.doc.nodes.len(), 2);
        // Redo re-applies boolean union
        engine.dispatch_json(r#"{"cmd":"redo"}"#);
        assert_eq!(engine.doc.nodes.len(), 1);
    }

    #[test]
    fn test_external_svg_path_import_and_direct_vector_pdf_export() {
        let external_svg = r##"<svg width="400" height="300"><path d="M 10 20 C 30 40 50 40 70 20 L 90 60 Z" fill="#e2e8f0" stroke="#0f172a" stroke-width="2"/></svg>"##;
        let doc = svg::import_svg(external_svg).expect("external svg import failed");
        assert_eq!(doc.nodes.len(), 1);
        assert!(matches!(doc.nodes[0].kind, model::NodeKind::Path { closed: true, .. }));

        let mut engine = PhiDrawEngine::new();
        assert!(engine.doc.nodes.is_empty(), "default canvas should start blank");

        engine.dispatch_json(r#"{"cmd":"insert_component","preset":"light_cone","cx":400,"cy":260}"#);
        assert!(engine.doc.nodes.len() >= 7);

        let pdf_bytes = pdf::export_vector_pdf(&engine.doc);
        assert!(pdf_bytes.starts_with(b"%PDF-1.4"));
        assert!(pdf_bytes.ends_with(b"%%EOF\n"));
        assert!(pdf_bytes.len() > 800);
    }

    #[test]
    fn test_grouping_roundtrip_and_preset_autogroup() {
        let mut engine = PhiDrawEngine::new();
        engine.dispatch_json(r#"{"cmd":"load_template","name":"blank"}"#);

        // Preset insertion automatically groups all created nodes
        engine.dispatch_json(r#"{"cmd":"insert_component","preset":"axes_2d","cx":300,"cy":240}"#);
        assert_eq!(engine.doc.nodes.len(), 5);
        let preset_gid = engine.doc.nodes[0].group_path[0];
        assert!(engine.doc.nodes.iter().all(|n| n.group_path == vec![preset_gid]));
        assert_eq!(engine.doc.get_group_name(preset_gid), Some("2D座標軸"));

        // Clicking one member with expandGroups selects the entire group
        let first_id = engine.doc.nodes[0].id;
        engine.dispatch_json(&format!(
            r#"{{"cmd":"select","ids":[{first_id}],"expandGroups":true}}"#
        ));
        assert_eq!(engine.selected_ids.len(), 5);

        // Entering the group lets us select an individual child
        engine.dispatch_json(&format!(r#"{{"cmd":"enter_group","nodeId":{first_id}}}"#));
        assert_eq!(engine.active_group_id, Some(preset_gid));
        assert_eq!(engine.selected_ids, vec![first_id]);

        // Exit group re-selects the whole group
        engine.dispatch_json(r#"{"cmd":"exit_group"}"#);
        assert_eq!(engine.active_group_id, None);
        assert_eq!(engine.selected_ids.len(), 5);

        // Round-trip SVG export & import preserves group_path and group_names
        let exported = svg::export_svg(&engine.doc, true);
        let reimported = svg::import_svg(&exported).expect("group roundtrip import failed");
        assert_eq!(reimported.nodes.len(), 5);
        assert!(reimported
            .nodes
            .iter()
            .all(|n| n.group_path == vec![preset_gid]));
        assert_eq!(reimported.get_group_name(preset_gid), Some("2D座標軸"));

        // Ungroup releases all nodes
        engine.dispatch_json(r#"{"cmd":"ungroup_selected"}"#);
        assert!(engine.doc.nodes.iter().all(|n| n.group_path.is_empty()));
        assert_eq!(engine.selected_ids.len(), 5);
    }

    #[test]
    fn test_object_based_bbox_snapping_and_axis_lock() {
        let mut engine = PhiDrawEngine::new();
        engine.dispatch_json(r#"{"cmd":"load_template","name":"blank"}"#);
        // Reference rect at x=100..200, y=100..200
        engine.dispatch_json(
            r##"{"cmd":"add_node","node":{"kind":"rect","x":100,"y":100,"w":100,"h":100}}"##,
        );
        // Moving rect at x=300..360, y=104..164 (top edge y=104 is within 8px of y=100)
        engine.dispatch_json(
            r##"{"cmd":"add_node","node":{"kind":"rect","x":300,"y":104,"w":60,"h":60}}"##,
        );
        let moving_id = engine.doc.nodes[1].id;
        engine.dispatch_json(&format!(r#"{{"cmd":"select","ids":[{moving_id}]}}"#));
        engine.dispatch_json(r#"{"cmd":"begin_transaction"}"#);

        // Move slightly left by -96 -> left edge goes to 204, within 8px of ref max_x=200!
        let out = engine.dispatch_json(
            r#"{"cmd":"move_selected_from_baseline","rawDx":-96,"rawDy":0,"threshold":8,"lockX":false,"lockY":false}"#,
        );
        let parsed = JsonVal::parse(&out).unwrap();
        assert_eq!(parsed.get_bool("ok"), Some(true));
        if let model::NodeKind::Rect { x, y, .. } = engine.doc.nodes[1].kind {
            assert!((x - 200.0).abs() < 0.01, "expected x snapped to 200, got {x}");
            assert!((y - 100.0).abs() < 0.01, "expected y snapped to 100, got {y}");
        } else {
            panic!("expected rect");
        }

        // With lockY=true, Y must stay locked at original y=104 (must NOT snap to 100!)
        engine.dispatch_json(
            r#"{"cmd":"move_selected_from_baseline","rawDx":-96,"rawDy":50,"threshold":8,"lockX":false,"lockY":true}"#,
        );
        if let model::NodeKind::Rect { x, y, .. } = engine.doc.nodes[1].kind {
            assert!((x - 200.0).abs() < 0.01, "expected x snapped to 200, got {x}");
            assert!((y - 104.0).abs() < 0.01, "expected y locked at 104, got {y}");
        }
    }

    #[test]
    fn test_baseline_group_rotation_and_scaling() {
        let mut engine = PhiDrawEngine::new();
        engine.dispatch_json(r#"{"cmd":"load_template","name":"blank"}"#);
        engine.dispatch_json(
            r##"{"cmd":"add_node","node":{"kind":"rect","x":100,"y":100,"w":40,"h":40}}"##,
        );
        engine.dispatch_json(
            r##"{"cmd":"add_node","node":{"kind":"rect","x":200,"y":100,"w":40,"h":40}}"##,
        );
        let id1 = engine.doc.nodes[0].id;
        let id2 = engine.doc.nodes[1].id;
        engine.dispatch_json(&format!(r#"{{"cmd":"select","ids":[{id1},{id2}]}}"#));
        engine.dispatch_json(r#"{"cmd":"group_selected"}"#);

        // Rotate group by 90 deg around shared center (170, 120)
        engine.dispatch_json(r#"{"cmd":"begin_transaction"}"#);
        engine.dispatch_json(
            r#"{"cmd":"rotate_selected_from_baseline","deltaDeg":90,"cx":170,"cy":120}"#,
        );
        // Rect 1 center was (120, 120) -> rotated +90 deg around (170, 120) => (170, 70)
        if let model::NodeKind::Rect { x, y, w, h, .. } = engine.doc.nodes[0].kind {
            let cx = x + w * 0.5;
            let cy = y + h * 0.5;
            assert!((cx - 170.0).abs() < 0.1 && (cy - 70.0).abs() < 0.1, "got ({cx},{cy})");
            assert!((engine.doc.nodes[0].rotation_deg - 90.0).abs() < 0.1);
        }

        // Undo returns to unrotated state cleanly
        engine.dispatch_json(r#"{"cmd":"undo"}"#);
        assert!((engine.doc.nodes[0].rotation_deg).abs() < 0.01);

        // Multi-scale group 2x in width and height: orig 100..240 (w=140), 100..140 (h=40)
        engine.dispatch_json(r#"{"cmd":"begin_transaction"}"#);
        engine.dispatch_json(
            r#"{"cmd":"scale_selected_from_baseline","origMinX":100,"origMinY":100,"origMaxX":240,"origMaxY":140,"x":100,"y":100,"w":280,"h":80}"#,
        );
        if let model::NodeKind::Rect { x, y, w, h, .. } = engine.doc.nodes[1].kind {
            assert!((x - 300.0).abs() < 0.1 && (y - 100.0).abs() < 0.1);
            assert!((w - 80.0).abs() < 0.1 && (h - 80.0).abs() < 0.1);
        }
    }

    #[test]
    fn test_group_aware_align_reorder_and_duplicate_for_drag() {
        let mut engine = PhiDrawEngine::new();
        engine.dispatch_json(r#"{"cmd":"load_template","name":"blank"}"#);
        // Group A: two rects at x=100..140 and x=150..190 (group min_x = 100)
        engine.dispatch_json(r##"{"cmd":"add_node","node":{"kind":"rect","x":100,"y":100,"w":40,"h":40}}"##);
        engine.dispatch_json(r##"{"cmd":"add_node","node":{"kind":"rect","x":150,"y":100,"w":40,"h":40}}"##);
        let a1 = engine.doc.nodes[0].id;
        let a2 = engine.doc.nodes[1].id;
        engine.dispatch_json(&format!(r#"{{"cmd":"select","ids":[{a1},{a2}]}}"#));
        engine.dispatch_json(r#"{"cmd":"group_selected"}"#);
        let gid_a = engine.doc.nodes[0].group_path[0];

        // Standalone rect B at x=300..340
        engine.dispatch_json(r##"{"cmd":"add_node","node":{"kind":"rect","x":300,"y":200,"w":40,"h":40}}"##);
        let b1 = engine.doc.nodes[2].id;

        // Align Group A + Rect B to left -> Group A stays rigid (offset 0), B moves to x=100
        engine.dispatch_json(&format!(r#"{{"cmd":"select","ids":[{a1},{a2},{b1}]}}"#));
        engine.dispatch_json(r#"{"cmd":"align_selected","mode":"left"}"#);
        if let model::NodeKind::Rect { x, .. } = engine.doc.nodes[1].kind {
            assert!((x - 150.0).abs() < 0.1, "Group A inner spacing must stay intact, got {x}");
        }
        if let model::NodeKind::Rect { x, .. } = engine.doc.nodes[2].kind {
            assert!((x - 100.0).abs() < 0.1, "Rect B should align to Group A left edge, got {x}");
        }

        // Duplicate Group A in place for Option+Drag -> gets fresh independent group ID
        engine.dispatch_json(&format!(r#"{{"cmd":"select","ids":[{a1}],"expandGroups":true}}"#));
        engine.dispatch_json(r#"{"cmd":"duplicate_selected","offsetX":0,"offsetY":0,"beginTransform":true}"#);
        assert_eq!(engine.doc.nodes.len(), 5);
        assert_eq!(engine.selected_ids.len(), 2);
        let dup_gid = engine.doc.nodes[3].group_path[0];
        assert_ne!(dup_gid, gid_a);
        assert_eq!(engine.doc.nodes[4].group_path[0], dup_gid);

        // Single undo removes the Option+Drag duplicate cleanly
        engine.dispatch_json(r#"{"cmd":"undo"}"#);
        assert_eq!(engine.doc.nodes.len(), 3);
    }

    #[test]
    fn test_fit_canvas_to_content_and_publication_pdf_svg_with_fonts() {
        let mut engine = PhiDrawEngine::new();
        let fonts_dir = concat!(env!("CARGO_MANIFEST_DIR"), "/../../apps/web/public/fonts");
        assert!(engine.load_font(
            "math",
            std::fs::read(format!("{fonts_dir}/NewCMMath-Regular.otf")).unwrap()
        ));
        assert!(engine.load_font(
            "roman_regular",
            std::fs::read(format!("{fonts_dir}/lmroman10-regular.otf")).unwrap()
        ));
        assert!(engine.load_font(
            "roman_italic",
            std::fs::read(format!("{fonts_dir}/lmroman10-italic.otf")).unwrap()
        ));
        if let Ok(cjk_bytes) = std::fs::read("/System/Library/Fonts/ヒラギノ明朝 ProN.ttc") {
            assert!(engine.load_font("cjk", cjk_bytes));
        }

        // Load oscillator template (has Japanese text + LaTeX math + hatching + spring)
        engine.load_template("oscillator");
        let orig_w = engine.doc.width;

        // Test auto-crop SVG with outlined paths and mm physical dimensions
        let outlined_svg = svg::export_svg_with_options(
            &engine.doc,
            Some(&engine.fonts),
            &svg::SvgExportOptions {
                include_metadata: false,
                outline_text: true,
                crop_margin_px: Some(8.0),
                physical_mm: true,
            },
        );
        assert!(outlined_svg.contains("mm\""));
        assert!(outlined_svg.contains("<path d=\"M "));
        assert!(outlined_svg.contains("translate("));
        // When CJK font is loaded on macOS, every single character is outlined so ZERO <text> tags remain!
        if engine.fonts.cjk.is_some() {
            assert!(!outlined_svg.contains("<text "));
        }

        // Test publication PDF with real outlines, physical pt scaling (0.75), and crop
        let pdf_bytes = pdf::export_vector_pdf_with_options(
            &engine.doc,
            Some(&engine.fonts),
            &pdf::PdfExportOptions {
                crop_margin_px: Some(8.0),
                pt_per_px: 0.75,
            },
        );
        assert!(pdf_bytes.starts_with(b"%PDF-1.4"));
        assert!(pdf_bytes.ends_with(b"%%EOF\n"));
        // Outlined math + Japanese glyphs produce a rich vector PDF with cubic Beziers
        assert!(pdf_bytes.len() > 20_000, "expected rich outlined PDF, got {} bytes", pdf_bytes.len());
        let pdf_str = String::from_utf8_lossy(&pdf_bytes);
        if engine.fonts.cjk.is_some() {
            // No Type1 BT...Tj text fallback needed when both LM and Hiragino fonts are loaded!
            assert!(!pdf_str.contains(" Tj ET"));
        }

        // Test translucent contour template triggers PDF ExtGState alpha
        engine.load_template("contour");
        let contour_pdf = pdf::export_vector_pdf_with_options(
            &engine.doc,
            Some(&engine.fonts),
            &pdf::PdfExportOptions::default(),
        );
        let contour_str = String::from_utf8_lossy(&contour_pdf);
        assert!(contour_str.contains("/ExtGState"));
        assert!(contour_str.contains("/GS0 gs"));

        // Test fit_canvas_to_content resizes artboard and supports Undo
        engine.dispatch_json(r#"{"cmd":"load_template","name":"blank"}"#);
        engine.dispatch_json(r##"{"cmd":"add_node","node":{"kind":"rect","x":200,"y":150,"w":100,"h":80}}"##);
        engine.dispatch_json(r#"{"cmd":"fit_canvas_to_content","marginPx":10}"#);
        assert!(engine.doc.width < 140.0 && engine.doc.width > 115.0);
        assert!(engine.doc.height < 120.0 && engine.doc.height > 95.0);
        engine.dispatch_json(r#"{"cmd":"undo"}"#);
        assert!((engine.doc.width - orig_w).abs() < 1.0);
    }

    #[test]
    fn test_curved_spring_wave_decorated_curves_and_custom_parts() {
        let mut engine = PhiDrawEngine::new();
        engine.dispatch_json(r#"{"cmd":"load_template","name":"blank"}"#);

        // 1. Curved helical gluon spring & curved photon wave
        engine.dispatch_json(
            r##"{"cmd":"add_node","node":{"kind":"spring","x1":100,"y1":200,"x2":300,"y2":200,"coils":7,"amplitude":12,"lead":6,"helical":true,"curve":0}}"##,
        );
        let sp_id = engine.doc.nodes[0].id;
        let straight_bbox = geometry::render_node_geometry(
            &engine.doc.nodes[0],
            &phidraw_math::MacroTable::with_physics_defaults(),
        )
        .bbox;

        engine.dispatch_json(&format!(
            r#"{{"cmd":"update_node","id":{sp_id},"patch":{{"curve":-65}}}}"#
        ));
        let curved_bbox = geometry::render_node_geometry(
            &engine.doc.nodes[0],
            &phidraw_math::MacroTable::with_physics_defaults(),
        )
        .bbox;
        assert!(
            curved_bbox.min_y < straight_bbox.min_y - 40.0 || curved_bbox.max_y > straight_bbox.max_y + 40.0,
            "curved spring should arch well outside straight bbox: straight={straight_bbox:?} curved={curved_bbox:?}"
        );

        // 2. Curved wave + Arc with gluon decoration + Path with wave decoration
        engine.dispatch_json(
            r##"{"cmd":"add_node","node":{"kind":"wave","x1":100,"y1":320,"x2":300,"y2":320,"wavelengths":5,"amplitude":10,"curve":45}}"##,
        );
        engine.dispatch_json(
            r##"{"cmd":"add_node","node":{"kind":"arc","cx":460,"cy":220,"r":70,"startDeg":-180,"endDeg":0,"arcMode":"open","style":{"decoKind":"gluon","decoCount":8,"decoAmplitude":10}}}"##,
        );
        engine.dispatch_json(
            r##"{"cmd":"add_node","node":{"kind":"path","closed":false,"points":[{"x":400,"y":360,"inX":400,"inY":360,"outX":460,"outY":300,"mode":"smooth"},{"x":560,"y":360,"inX":500,"inY":420,"outX":560,"outY":360,"mode":"smooth"}],"style":{"decoKind":"wave","decoCount":6,"decoAmplitude":8}}}"##,
        );

        // SVG round-trip preserves curve and decoKind/decoCount/decoAmplitude
        let exported = svg::export_svg(&engine.doc, true);
        let reimported = svg::import_svg(&exported).expect("step3 roundtrip failed");
        assert_eq!(reimported.nodes.len(), 4);
        match reimported.nodes[0].kind {
            model::NodeKind::Spring { curve, helical, .. } => {
                assert!(helical);
                assert!((curve - (-65.0)).abs() < 0.01);
            }
            _ => panic!("expected curved spring"),
        }
        match reimported.nodes[1].kind {
            model::NodeKind::Wave { curve, .. } => assert!((curve - 45.0).abs() < 0.01),
            _ => panic!("expected curved wave"),
        }
        assert_eq!(reimported.nodes[2].style.deco_kind, model::StrokeDecoKind::Gluon);
        assert!((reimported.nodes[2].style.deco_count - 8.0).abs() < 0.01);
        assert_eq!(reimported.nodes[3].style.deco_kind, model::StrokeDecoKind::Wave);

        // 3. QCD gluon_loop preset inserts curved gluon arcs + auto-groups them
        let before_preset = engine.doc.nodes.len();
        engine.dispatch_json(r#"{"cmd":"insert_component","preset":"gluon_loop","cx":440,"cy":260}"#);
        assert!(engine.doc.nodes.len() > before_preset + 5);
        assert!(engine
            .doc
            .nodes
            .iter()
            .any(|n| matches!(n.kind, model::NodeKind::Arc { .. }) && n.style.deco_kind == model::StrokeDecoKind::Gluon));
        let pdf_bytes = pdf::export_vector_pdf(&engine.doc);
        assert!(pdf_bytes.starts_with(b"%PDF-1.4") && pdf_bytes.len() > 2000);

        // 4. insert_custom_component (My Parts): centers, remaps IDs/groups, auto-groups, and undoes cleanly
        let custom_part_cmd = r##"{
            "cmd":"insert_custom_component",
            "name":"カスタム頂点",
            "cx":200,
            "cy":180,
            "nodes":[
                {"id":999,"name":"V","kind":"ellipse","cx":500,"cy":400,"rx":5,"ry":5,"groupPath":[],"style":{"fillKind":"solid","fillColor":"#0f172a","strokeEnabled":false}},
                {"id":1000,"name":"G","kind":"spring","x1":500,"y1":400,"x2":600,"y2":400,"coils":5,"amplitude":10,"lead":4,"helical":true,"curve":24,"groupPath":[],"style":{"strokeColor":"#dc2626","strokeWidth":2}}
            ]
        }"##;
        let count_before_part = engine.doc.nodes.len();
        let res = engine.dispatch_json(custom_part_cmd);
        let parsed = JsonVal::parse(&res).unwrap();
        assert_eq!(parsed.get_bool("ok"), Some(true));
        assert_eq!(engine.doc.nodes.len(), count_before_part + 2);
        assert_eq!(engine.selected_ids.len(), 2);

        let inserted = &engine.doc.nodes[count_before_part..];
        assert_ne!(inserted[0].id, 999);
        assert_eq!(inserted[0].group_path.len(), 1);
        assert_eq!(inserted[0].group_path, inserted[1].group_path);
        assert_eq!(
            engine.doc.get_group_name(inserted[0].group_path[0]),
            Some("カスタム頂点")
        );
        // Combined center of inserted part should be near (200, 180)
        let macros = phidraw_math::MacroTable::with_physics_defaults();
        let mut combined = geometry::BBox::default();
        for (i, n) in inserted.iter().enumerate() {
            let wb = geometry::render_node_geometry(n, &macros)
                .bbox
                .rotated_aabb(n.rotation_deg);
            if i == 0 {
                combined = wb;
            } else {
                combined.min_x = combined.min_x.min(wb.min_x);
                combined.min_y = combined.min_y.min(wb.min_y);
                combined.max_x = combined.max_x.max(wb.max_x);
                combined.max_y = combined.max_y.max(wb.max_y);
            }
        }
        let (ccx, ccy) = combined.center();
        assert!((ccx - 200.0).abs() < 1.5 && (ccy - 180.0).abs() < 1.5, "got ({ccx},{ccy})");

        // Single undo removes entire custom part
        engine.dispatch_json(r#"{"cmd":"undo"}"#);
        assert_eq!(engine.doc.nodes.len(), count_before_part);
    }

    #[test]
    fn test_multistop_linear_and_radial_gradients_svg_and_pdf() {
        let mut engine = PhiDrawEngine::new();
        engine.dispatch_json(r#"{"cmd":"load_template","name":"blank"}"#);

        // Linear gradient with custom angle (30 deg), shifted center (0.35, 0.65), and 4 stops
        engine.dispatch_json(
            r##"{
                "cmd":"add_node",
                "node":{
                    "kind":"rect","x":80,"y":80,"w":220,"h":140,"rx":12,
                    "style":{
                        "fillKind":"gradient",
                        "gradAngle":30,
                        "gradCenterX":0.35,
                        "gradCenterY":0.65,
                        "gradRadius":0.6,
                        "gradStops":[
                            {"offset":0.0,"color":"#1d4ed8","opacity":1.0},
                            {"offset":0.35,"color":"#38bdf8","opacity":0.85},
                            {"offset":0.7,"color":"#fde047","opacity":1.0},
                            {"offset":1.0,"color":"#dc2626","opacity":0.9}
                        ]
                    }
                }
            }"##,
        );

        // Radial gradient with custom center, off-center focal highlight, radius, and 3 stops
        engine.dispatch_json(
            r##"{
                "cmd":"add_node",
                "node":{
                    "kind":"ellipse","cx":460,"cy":160,"rx":90,"ry":70,
                    "style":{
                        "fillKind":"radial",
                        "gradCenterX":0.55,
                        "gradCenterY":0.45,
                        "gradFocalX":0.35,
                        "gradFocalY":0.3,
                        "gradRadius":0.65,
                        "gradStops":[
                            {"offset":0.0,"color":"#ffffff","opacity":1.0},
                            {"offset":0.45,"color":"#60a5fa","opacity":1.0},
                            {"offset":1.0,"color":"#1e3a8a","opacity":1.0}
                        ]
                    }
                }
            }"##,
        );

        let exported_svg = svg::export_svg(&engine.doc, true);
        assert!(exported_svg.contains("<linearGradient "));
        assert!(exported_svg.contains("<radialGradient "));
        assert!(exported_svg.contains("stop-opacity=\"0.850\""));
        assert!(exported_svg.contains("fx=\"35.00%\""));
        assert!(exported_svg.contains("offset=\"70.00%\""));

        // Lossless SVG round-trip
        let reimported = svg::import_svg(&exported_svg).expect("gradient roundtrip failed");
        assert_eq!(reimported.nodes.len(), 2);
        let st0 = &reimported.nodes[0].style;
        assert_eq!(st0.fill_kind, model::FillKind::LinearGradient);
        assert!((st0.grad_angle - 30.0).abs() < 0.01);
        assert!((st0.grad_center_x - 0.35).abs() < 0.01);
        assert_eq!(st0.grad_stops.len(), 4);
        assert!((st0.grad_stops[1].opacity - 0.85).abs() < 0.01);

        let st1 = &reimported.nodes[1].style;
        assert_eq!(st1.fill_kind, model::FillKind::RadialGradient);
        assert!((st1.grad_focal_x - 0.35).abs() < 0.01);
        assert!((st1.grad_radius - 0.65).abs() < 0.01);
        assert_eq!(st1.grad_stops.len(), 3);

        // Native PDF shading objects (Axial Type 2 + Radial Type 3 + Stitching Function Type 3)
        let pdf_bytes = pdf::export_vector_pdf(&reimported);
        let pdf_str = String::from_utf8_lossy(&pdf_bytes);
        assert!(pdf_str.contains("/Shading <<"));
        assert!(pdf_str.contains("/ShadingType 2"));
        assert!(pdf_str.contains("/ShadingType 3"));
        assert!(pdf_str.contains("/FunctionType 3"));
        assert!(pdf_str.contains("/SH0 sh"));
        assert!(pdf_str.contains("/SH1 sh"));
    }

    #[test]
    fn test_inkscape_bezier_node_editing_commands() {
        let mut engine = PhiDrawEngine::new();
        engine.dispatch_json(r#"{"cmd":"load_template","name":"blank"}"#);

        // Add a single cubic curve segment from (100,200) to (300,200) with symmetric arch handles
        engine.dispatch_json(
            r##"{
                "cmd":"add_node",
                "node":{
                    "kind":"path","closed":false,
                    "points":[
                        {"x":100,"y":200,"inX":100,"inY":200,"outX":150,"outY":100,"mode":"corner"},
                        {"x":300,"y":200,"inX":250,"inY":100,"outX":300,"outY":200,"mode":"corner"}
                    ]
                }
            }"##,
        );
        let pid = engine.doc.nodes[0].id;

        // Evaluate original curve at t = 0.4
        let eval_orig = |t: f32| -> (f32, f32) {
            let mt = 1.0 - t;
            let x = mt * mt * mt * 100.0 + 3.0 * mt * mt * t * 150.0 + 3.0 * mt * t * t * 250.0 + t * t * t * 300.0;
            let y = mt * mt * mt * 200.0 + 3.0 * mt * mt * t * 100.0 + 3.0 * mt * t * t * 100.0 + t * t * t * 200.0;
            (x, y)
        };
        let (ex, ey) = eval_orig(0.4);

        // 1. Insert vertex at t = 0.4 via exact de Casteljau subdivision
        let res = engine.dispatch_json(&format!(
            r#"{{"cmd":"insert_path_node","id":{pid},"segIndex":0,"t":0.4}}"#
        ));
        let parsed = JsonVal::parse(&res).unwrap();
        assert_eq!(parsed.get_u64("insertedIndex"), Some(1));
        if let model::NodeKind::Path { ref points, .. } = engine.doc.nodes[0].kind {
            assert_eq!(points.len(), 3);
            assert!((points[1].x - ex).abs() < 0.05 && (points[1].y - ey).abs() < 0.05);
            assert_eq!(points[1].mode, model::BezierNodeMode::Smooth);
        } else {
            panic!("expected path");
        }

        // 2. Delete the newly inserted vertex -> recovers exact original handles closely
        engine.dispatch_json(&format!(
            r#"{{"cmd":"delete_path_nodes","id":{pid},"indices":[1]}}"#
        ));
        if let model::NodeKind::Path { ref points, .. } = engine.doc.nodes[0].kind {
            assert_eq!(points.len(), 2);
            assert!((points[0].out_x - 150.0).abs() < 15.0 && (points[0].out_y - 100.0).abs() < 15.0);
        }

        // 3. Insert midpoint, sharpen vertex ("sharp"), then smooth & symmetric
        engine.dispatch_json(&format!(
            r#"{{"cmd":"insert_path_nodes_midpoints","id":{pid},"indices":[0,1]}}"#
        ));
        engine.dispatch_json(&format!(
            r#"{{"cmd":"set_path_node_mode","id":{pid},"indices":[1],"mode":"sharp"}}"#
        ));
        if let model::NodeKind::Path { ref points, .. } = engine.doc.nodes[0].kind {
            assert_eq!(points[1].mode, model::BezierNodeMode::Corner);
            assert!((points[1].in_x - points[1].x).abs() < 0.01);
            assert!((points[1].out_x - points[1].x).abs() < 0.01);
        }

        engine.dispatch_json(&format!(
            r#"{{"cmd":"set_path_node_mode","id":{pid},"indices":[1],"mode":"symmetric"}}"#
        ));
        if let model::NodeKind::Path { ref points, .. } = engine.doc.nodes[0].kind {
            assert_eq!(points[1].mode, model::BezierNodeMode::Symmetric);
            let lin = (points[1].in_x - points[1].x).hypot(points[1].in_y - points[1].y);
            let lout = (points[1].out_x - points[1].x).hypot(points[1].out_y - points[1].y);
            assert!(lin > 10.0 && (lin - lout).abs() < 0.1);
        }

        // 4. Segment to straight line, then back to curve
        engine.dispatch_json(&format!(
            r#"{{"cmd":"convert_path_segments","id":{pid},"indices":[0,1],"toCurve":false}}"#
        ));
        if let model::NodeKind::Path { ref points, .. } = engine.doc.nodes[0].kind {
            assert!((points[0].out_x - points[0].x).abs() < 0.01);
            assert!((points[1].in_x - points[1].x).abs() < 0.01);
        }
        engine.dispatch_json(&format!(
            r#"{{"cmd":"convert_path_segments","id":{pid},"indices":[0,1],"toCurve":true}}"#
        ));
        if let model::NodeKind::Path { ref points, .. } = engine.doc.nodes[0].kind {
            assert!((points[0].out_x - points[0].x).hypot(points[0].out_y - points[0].y) > 5.0);
        }

        // 5. Toggle closed & reverse path
        engine.dispatch_json(&format!(r#"{{"cmd":"toggle_path_closed","id":{pid}}}"#));
        assert!(matches!(engine.doc.nodes[0].kind, model::NodeKind::Path { closed: true, .. }));
        let first_x_before = match &engine.doc.nodes[0].kind {
            model::NodeKind::Path { points, .. } => points[0].x,
            _ => 0.0,
        };
        engine.dispatch_json(&format!(r#"{{"cmd":"reverse_path","id":{pid}}}"#));
        if let model::NodeKind::Path { ref points, .. } = engine.doc.nodes[0].kind {
            assert!((points.last().unwrap().x - first_x_before).abs() < 0.01);
        }
    }

    #[test]
    fn test_document_math_font_times_roundtrip_and_export() {
        let mut engine = PhiDrawEngine::new();
        let fonts_dir = concat!(env!("CARGO_MANIFEST_DIR"), "/../../apps/web/public/fonts");
        assert!(engine.load_font(
            "math",
            std::fs::read(format!("{fonts_dir}/NewCMMath-Regular.otf")).unwrap()
        ));
        assert!(engine.load_font(
            "roman_regular",
            std::fs::read(format!("{fonts_dir}/lmroman10-regular.otf")).unwrap()
        ));
        assert!(engine.load_font(
            "times_math",
            std::fs::read(format!("{fonts_dir}/texgyretermes-math.otf")).unwrap()
        ));
        assert!(engine.load_font(
            "times_regular",
            std::fs::read(format!("{fonts_dir}/texgyretermes-regular.otf")).unwrap()
        ));
        assert!(engine.load_font(
            "times_italic",
            std::fs::read(format!("{fonts_dir}/texgyretermes-italic.otf")).unwrap()
        ));

        engine.load_template("feynman");
        assert_eq!(engine.doc.math_font, MathFontPreset::ComputerModern);
        let cm_pdf = pdf::export_vector_pdf_with_options(
            &engine.doc,
            Some(&engine.fonts),
            &pdf::PdfExportOptions::default(),
        );

        // Switch document-wide math font to Times (TeX Gyre Termes)
        let resp = engine.dispatch_json(r#"{"cmd":"update_doc","mathFont":"times"}"#);
        assert!(resp.contains("\"mathFont\":\"times\""));
        assert_eq!(engine.doc.math_font, MathFontPreset::Times);

        // Round-trip SVG preserves mathFont and uses TeX Gyre Termes font-family in non-outlined SVG
        let rt_svg = svg::export_svg(&engine.doc, true);
        assert!(rt_svg.contains("TeX Gyre Termes"));
        let reimported = svg::import_svg(&rt_svg).expect("reimport times svg");
        assert_eq!(reimported.math_font, MathFontPreset::Times);

        // Outlined Times PDF differs from CM PDF (authentic TeX Gyre Termes outlines!)
        let times_pdf = pdf::export_vector_pdf_with_options(
            &engine.doc,
            Some(&engine.fonts),
            &pdf::PdfExportOptions::default(),
        );
        assert!(times_pdf.starts_with(b"%PDF-1.4"));
        assert_ne!(cm_pdf, times_pdf, "Times PDF outlines should differ from Computer Modern");

        // Undo reverts mathFont cleanly back to ComputerModern
        assert!(engine.undo());
        assert_eq!(engine.doc.math_font, MathFontPreset::ComputerModern);
    }
}
