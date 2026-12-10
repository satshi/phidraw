use crate::model::{
    ArcMode, ArrowKind, BezierNodeMode, BezierPoint, DashKind, Document, FillKind, Node, NodeKind,
    ShapeStyle, StrokeDecoKind,
};

fn add(doc: &mut Document, name: &str, style: ShapeStyle, kind: NodeKind) -> u64 {
    let id = doc.alloc_id();
    doc.nodes.push(Node {
        id,
        name: name.to_string(),
        layer: "Layer 1".to_string(),
        group_path: Vec::new(),
        visible: true,
        locked: false,
        rotation_deg: 0.0,
        style,
        kind,
    });
    id
}

fn add_label(doc: &mut Document, x: f32, y: f32, size: f32, color: &str, src: &str) -> u64 {
    add(
        doc,
        "Label",
        ShapeStyle::default(),
        NodeKind::RichText {
            x,
            y,
            source: src.to_string(),
            font_size: size,
            color: color.to_string(),
        },
    )
}

/// Inserts a ready-to-edit theoretical physics or mathematics diagram component centered around `(cx, cy)`.
pub fn insert_component(doc: &mut Document, preset: &str, cx: f32, cy: f32) -> Vec<u64> {
    let mut ids = Vec::new();
    match preset {
        "axes_2d" => {
            let axis = ShapeStyle {
                stroke_color: "#0f172a".to_string(),
                stroke_width: 1.8,
                arrow_end: ArrowKind::Stealth,
                ..ShapeStyle::default()
            };
            ids.push(add(doc, "x-axis", axis.clone(), NodeKind::Line {
                x1: cx - 120.0, y1: cy + 60.0, x2: cx + 130.0, y2: cy + 60.0,
            }));
            ids.push(add(doc, "y-axis", axis, NodeKind::Line {
                x1: cx - 80.0, y1: cy + 100.0, x2: cx - 80.0, y2: cy - 110.0,
            }));
            ids.push(add_label(doc, cx + 136.0, cy + 48.0, 17.0, "#0f172a", "$x$"));
            ids.push(add_label(doc, cx - 72.0, cy - 122.0, 17.0, "#0f172a", "$y$"));
            ids.push(add_label(doc, cx - 102.0, cy + 66.0, 15.0, "#475569", "$O$"));
        }

        "axes_3d" => {
            let axis = ShapeStyle {
                stroke_color: "#0f172a".to_string(),
                stroke_width: 1.8,
                arrow_end: ArrowKind::Stealth,
                ..ShapeStyle::default()
            };
            ids.push(add(doc, "z-axis", axis.clone(), NodeKind::Line {
                x1: cx, y1: cy + 30.0, x2: cx, y2: cy - 120.0,
            }));
            ids.push(add(doc, "y-axis", axis.clone(), NodeKind::Line {
                x1: cx, y1: cy + 30.0, x2: cx + 135.0, y2: cy + 30.0,
            }));
            ids.push(add(doc, "x-axis", axis, NodeKind::Line {
                x1: cx, y1: cy + 30.0, x2: cx - 85.0, y2: cy + 105.0,
            }));
            ids.push(add_label(doc, cx + 8.0, cy - 128.0, 17.0, "#0f172a", "$z$"));
            ids.push(add_label(doc, cx + 142.0, cy + 18.0, 17.0, "#0f172a", "$y$"));
            ids.push(add_label(doc, cx - 105.0, cy + 102.0, 17.0, "#0f172a", "$x$"));
        }

        "light_cone" => {
            let cone_fill = ShapeStyle {
                fill_kind: FillKind::Solid,
                fill_color: "#dbeafe".to_string(),
                opacity: 0.45,
                stroke_color: "#2563eb".to_string(),
                stroke_width: 1.5,
                ..ShapeStyle::default()
            };
            // Upper & lower light cone rims
            ids.push(add(doc, "Future Light Cone Rim", cone_fill.clone(), NodeKind::Ellipse {
                cx, cy: cy - 95.0, rx: 85.0, ry: 22.0,
            }));
            ids.push(add(doc, "Past Light Cone Rim", cone_fill, NodeKind::Ellipse {
                cx, cy: cy + 95.0, rx: 85.0, ry: 22.0,
            }));
            let ray = ShapeStyle {
                stroke_color: "#2563eb".to_string(),
                stroke_width: 1.7,
                ..ShapeStyle::default()
            };
            ids.push(add(doc, "Null Ray 1", ray.clone(), NodeKind::Line {
                x1: cx - 85.0, y1: cy + 95.0, x2: cx + 85.0, y2: cy - 95.0,
            }));
            ids.push(add(doc, "Null Ray 2", ray, NodeKind::Line {
                x1: cx + 85.0, y1: cy + 95.0, x2: cx - 85.0, y2: cy - 95.0,
            }));
            let axis = ShapeStyle {
                stroke_color: "#0f172a".to_string(),
                stroke_width: 1.6,
                arrow_end: ArrowKind::Stealth,
                ..ShapeStyle::default()
            };
            ids.push(add(doc, "ct-axis", axis.clone(), NodeKind::Line {
                x1: cx, y1: cy + 130.0, x2: cx, y2: cy - 135.0,
            }));
            ids.push(add(doc, "x-axis", axis, NodeKind::Line {
                x1: cx - 125.0, y1: cy, x2: cx + 125.0, y2: cy,
            }));
            ids.push(add_label(doc, cx + 8.0, cy - 142.0, 16.0, "#0f172a", "$ct$"));
            ids.push(add_label(doc, cx + 130.0, cy - 12.0, 16.0, "#0f172a", "$x$"));
            ids.push(add_label(doc, cx + 70.0, cy - 75.0, 15.0, "#1d4ed8", "$\\dd s^2 = 0$"));
        }

        "feynman_loop" => {
            let photon = ShapeStyle {
                stroke_color: "#2563eb".to_string(),
                stroke_width: 2.1,
                ..ShapeStyle::default()
            };
            ids.push(add(doc, "Incoming Photon", photon.clone(), NodeKind::Wave {
                x1: cx - 150.0, y1: cy, x2: cx - 55.0, y2: cy, wavelengths: 3.0, amplitude: 9.0, curve: 0.0,
            }));
            ids.push(add(doc, "Outgoing Photon", photon, NodeKind::Wave {
                x1: cx + 55.0, y1: cy, x2: cx + 150.0, y2: cy, wavelengths: 3.0, amplitude: 9.0, curve: 0.0,
            }));
            let loop_arc = ShapeStyle {
                stroke_color: "#0f172a".to_string(),
                stroke_width: 2.0,
                arrow_mid: ArrowKind::Stealth,
                ..ShapeStyle::default()
            };
            ids.push(add(doc, "Fermion Upper Arc", loop_arc.clone(), NodeKind::Arc {
                cx, cy, r: 55.0, start_deg: -180.0, end_deg: 0.0, mode: ArcMode::Open,
            }));
            ids.push(add(doc, "Fermion Lower Arc", loop_arc, NodeKind::Arc {
                cx, cy, r: 55.0, start_deg: 0.0, end_deg: 180.0, mode: ArcMode::Open,
            }));
            ids.push(add_label(doc, cx - 16.0, cy - 84.0, 16.0, "#0f172a", "$k + q$"));
            ids.push(add_label(doc, cx - 8.0, cy + 64.0, 16.0, "#0f172a", "$k$"));
            ids.push(add_label(doc, cx - 125.0, cy - 30.0, 16.0, "#1d4ed8", "$\\gamma(q)$"));
        }

        "potential_well" => {
            let well_style = ShapeStyle {
                stroke_color: "#0f172a".to_string(),
                stroke_width: 2.4,
                ..ShapeStyle::default()
            };
            let pts = vec![
                BezierPoint::corner(cx - 140.0, cy - 55.0),
                BezierPoint::corner(cx - 70.0, cy - 55.0),
                BezierPoint::corner(cx - 70.0, cy + 55.0),
                BezierPoint::corner(cx + 70.0, cy + 55.0),
                BezierPoint::corner(cx + 70.0, cy - 55.0),
                BezierPoint::corner(cx + 140.0, cy - 55.0),
            ];
            ids.push(add(doc, "Potential V(x)", well_style, NodeKind::Path { points: pts, closed: false }));

            let energy_line = ShapeStyle {
                stroke_color: "#64748b".to_string(),
                stroke_width: 1.4,
                dash: DashKind::Dashed,
                ..ShapeStyle::default()
            };
            ids.push(add(doc, "Energy Level E_1", energy_line, NodeKind::Line {
                x1: cx - 115.0, y1: cy + 10.0, x2: cx + 115.0, y2: cy + 10.0,
            }));

            let psi_style = ShapeStyle {
                stroke_color: "#dc2626".to_string(),
                stroke_width: 2.2,
                ..ShapeStyle::default()
            };
            let wf = vec![
                BezierPoint {
                    x: cx - 120.0, y: cy + 9.0,
                    in_x: cx - 130.0, in_y: cy + 10.0,
                    out_x: cx - 85.0, out_y: cy + 8.0,
                    mode: BezierNodeMode::Smooth,
                },
                BezierPoint {
                    x: cx, y: cy - 36.0,
                    in_x: cx - 45.0, in_y: cy - 36.0,
                    out_x: cx + 45.0, out_y: cy - 36.0,
                    mode: BezierNodeMode::Symmetric,
                },
                BezierPoint {
                    x: cx + 120.0, y: cy + 9.0,
                    in_x: cx + 85.0, in_y: cy + 8.0,
                    out_x: cx + 130.0, out_y: cy + 10.0,
                    mode: BezierNodeMode::Smooth,
                },
            ];
            ids.push(add(doc, "Ground State psi_1(x)", psi_style, NodeKind::Path { points: wf, closed: false }));
            ids.push(add_label(doc, cx - 22.0, cy - 64.0, 16.0, "#b91c1c", "$\\psi_1(x)$"));
            ids.push(add_label(doc, cx + 82.0, cy - 82.0, 16.0, "#0f172a", "$V(x) = V_0$"));
        }

        "convex_lens" => {
            let lens_style = ShapeStyle {
                fill_kind: FillKind::LinearGradient,
                fill_color: "#e0f2fe".to_string(),
                fill_color2: "#bae6fd".to_string(),
                stroke_color: "#0284c7".to_string(),
                stroke_width: 2.0,
                opacity: 0.82,
                ..ShapeStyle::default()
            };
            let h = 95.0;
            let bulge = 28.0;
            let pts = vec![
                BezierPoint {
                    x: cx, y: cy - h,
                    in_x: cx - bulge, in_y: cy - h * 0.45,
                    out_x: cx + bulge, out_y: cy - h * 0.45,
                    mode: BezierNodeMode::Corner,
                },
                BezierPoint {
                    x: cx, y: cy + h,
                    in_x: cx + bulge, in_y: cy + h * 0.45,
                    out_x: cx - bulge, out_y: cy + h * 0.45,
                    mode: BezierNodeMode::Corner,
                },
            ];
            ids.push(add(doc, "Convex Lens", lens_style, NodeKind::Path { points: pts, closed: true }));
            let axis = ShapeStyle {
                stroke_color: "#64748b".to_string(),
                stroke_width: 1.3,
                dash: DashKind::DashDot,
                ..ShapeStyle::default()
            };
            ids.push(add(doc, "Optical Axis", axis, NodeKind::Line {
                x1: cx - 140.0, y1: cy, x2: cx + 140.0, y2: cy,
            }));
        }

        "torus" => {
            let outer = ShapeStyle {
                fill_kind: FillKind::LinearGradient,
                fill_color: "#f1f5f9".to_string(),
                fill_color2: "#cbd5e1".to_string(),
                stroke_color: "#0f172a".to_string(),
                stroke_width: 2.0,
                ..ShapeStyle::default()
            };
            ids.push(add(doc, "Torus Outer", outer, NodeKind::Ellipse {
                cx, cy, rx: 115.0, ry: 62.0,
            }));
            let hole_lower = ShapeStyle {
                stroke_color: "#0f172a".to_string(),
                stroke_width: 2.0,
                ..ShapeStyle::default()
            };
            ids.push(add(doc, "Torus Hole Lower", hole_lower, NodeKind::Arc {
                cx, cy: cy - 10.0, r: 46.0, start_deg: 22.0, end_deg: 158.0, mode: ArcMode::Open,
            }));
            let hole_upper = ShapeStyle {
                fill_kind: FillKind::Solid,
                fill_color: "#ffffff".to_string(),
                stroke_color: "#0f172a".to_string(),
                stroke_width: 2.0,
                ..ShapeStyle::default()
            };
            ids.push(add(doc, "Torus Hole Upper", hole_upper, NodeKind::Arc {
                cx, cy: cy + 20.0, r: 38.0, start_deg: -152.0, end_deg: -28.0, mode: ArcMode::Open,
            }));
            ids.push(add_label(doc, cx - 35.0, cy + 72.0, 17.0, "#0f172a", "$T^2 \\simeq S^1 \\times S^1$"));
        }

        "gluon_loop" => {
            let gluon = ShapeStyle {
                stroke_color: "#dc2626".to_string(),
                stroke_width: 1.9,
                ..ShapeStyle::default()
            };
            ids.push(add(doc, "Incoming Gluon", gluon.clone(), NodeKind::Spring {
                x1: cx - 155.0, y1: cy, x2: cx - 58.0, y2: cy,
                coils: 4, amplitude: 11.0, lead: 4.0, helical: true, curve: 0.0,
            }));
            ids.push(add(doc, "Outgoing Gluon", gluon, NodeKind::Spring {
                x1: cx + 58.0, y1: cy, x2: cx + 155.0, y2: cy,
                coils: 4, amplitude: 11.0, lead: 4.0, helical: true, curve: 0.0,
            }));
            let gluon_arc = ShapeStyle {
                stroke_color: "#dc2626".to_string(),
                stroke_width: 1.9,
                deco_kind: StrokeDecoKind::Gluon,
                deco_count: 7.0,
                deco_amplitude: 10.0,
                ..ShapeStyle::default()
            };
            ids.push(add(doc, "Gluon Loop Upper", gluon_arc.clone(), NodeKind::Arc {
                cx, cy, r: 58.0, start_deg: -180.0, end_deg: 0.0, mode: ArcMode::Open,
            }));
            ids.push(add(doc, "Gluon Loop Lower", gluon_arc, NodeKind::Arc {
                cx, cy, r: 58.0, start_deg: 0.0, end_deg: 180.0, mode: ArcMode::Open,
            }));
            let v_style = ShapeStyle {
                fill_kind: FillKind::Solid,
                fill_color: "#0f172a".to_string(),
                stroke_enabled: false,
                ..ShapeStyle::default()
            };
            ids.push(add(doc, "Vertex L", v_style.clone(), NodeKind::Ellipse { cx: cx - 58.0, cy, rx: 4.0, ry: 4.0 }));
            ids.push(add(doc, "Vertex R", v_style, NodeKind::Ellipse { cx: cx + 58.0, cy, rx: 4.0, ry: 4.0 }));
            ids.push(add_label(doc, cx - 18.0, cy - 92.0, 15.0, "#b91c1c", "$k + q$"));
            ids.push(add_label(doc, cx - 8.0, cy + 72.0, 15.0, "#b91c1c", "$k$"));
        }

        _ => {}
    }

    if ids.len() >= 2 {
        let gid = doc.alloc_id();
        let group_label = match preset {
            "axes_2d" => "2D座標軸",
            "axes_3d" => "3D座標軸",
            "light_cone" => "ミンコフスキー光円錐",
            "feynman_loop" => "1ループ自己エネルギー",
            "gluon_loop" => "QCD グルーオンループ",
            "potential_well" => "井戸型ポテンシャル",
            "convex_lens" => "凸レンズと光軸",
            "torus" => "トーラス T²",
            _ => "パーツグループ",
        };
        doc.set_group_name(gid, group_label.to_string());
        for node in &mut doc.nodes {
            if ids.contains(&node.id) {
                node.group_path.push(gid);
            }
        }
    }

    ids
}
