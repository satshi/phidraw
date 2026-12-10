pub mod engine;
pub mod geometry;
pub mod json;
pub mod model;
pub mod pdf;
pub mod presets;
pub mod svg;

pub use engine::PhiDrawEngine;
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
        let pdf_bytes = pdf::export_vector_pdf(&engine.doc);
        assert!(pdf_bytes.starts_with(b"%PDF-1.4"));
        assert!(pdf_bytes.ends_with(b"%%EOF\n"));
        assert!(pdf_bytes.len() > 800);

        engine.dispatch_json(r#"{"cmd":"insert_component","preset":"light_cone","cx":400,"cy":260}"#);
        assert!(engine.doc.nodes.len() > 15);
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
            std::fs::read(format!("{fonts_dir}/latinmodern-math.otf")).unwrap()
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
}
