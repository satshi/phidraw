pub mod engine;
pub mod geometry;
pub mod json;
pub mod model;
pub mod pdf;
pub mod presets;
pub mod svg;

pub use engine::PhiDrawEngine;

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
}
