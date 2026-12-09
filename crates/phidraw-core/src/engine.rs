use phidraw_math::{layout_rich_text, FontRole, MacroTable};

use crate::geometry::{
    boolean_combine, compute_snap, convert_node_to_path, hit_test_node, render_node_geometry, BBox,
    BoolOp, SnapGuide,
};
use crate::json::JsonVal;
use crate::model::{
    ArcMode, ArrowKind, BezierNodeMode, BezierPoint, DashKind, Document, FillKind, Node, NodeKind,
    ShapeStyle,
};
use crate::svg::{
    deserialize_node_from_roundtrip, export_svg, import_svg, serialize_node_for_roundtrip,
};

const MAX_UNDO_STEPS: usize = 100;

pub struct PhiDrawEngine {
    pub doc: Document,
    pub selected_ids: Vec<u64>,
    pub undo_stack: Vec<Document>,
    pub redo_stack: Vec<Document>,
    pub active_guides: Vec<SnapGuide>,
}

impl Default for PhiDrawEngine {
    fn default() -> Self {
        let mut eng = Self {
            doc: Document::default(),
            selected_ids: Vec::new(),
            undo_stack: Vec::new(),
            redo_stack: Vec::new(),
            active_guides: Vec::new(),
        };
        eng.load_template("feynman");
        eng.undo_stack.clear();
        eng.redo_stack.clear();
        eng
    }
}

impl PhiDrawEngine {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn macros(&self) -> MacroTable {
        let mut m = MacroTable::with_physics_defaults();
        m.parse_preamble(&self.doc.latex_preamble);
        m
    }

    pub fn push_undo(&mut self) {
        if self.undo_stack.last() == Some(&self.doc) {
            return;
        }
        if self.undo_stack.len() >= MAX_UNDO_STEPS {
            self.undo_stack.remove(0);
        }
        self.undo_stack.push(self.doc.clone());
        self.redo_stack.clear();
    }

    pub fn undo(&mut self) -> bool {
        if let Some(prev) = self.undo_stack.pop() {
            self.redo_stack.push(self.doc.clone());
            self.doc = prev;
            self.retain_valid_selection();
            true
        } else {
            false
        }
    }

    pub fn redo(&mut self) -> bool {
        if let Some(next) = self.redo_stack.pop() {
            self.undo_stack.push(self.doc.clone());
            self.doc = next;
            self.retain_valid_selection();
            true
        } else {
            false
        }
    }

    fn retain_valid_selection(&mut self) {
        self.selected_ids
            .retain(|id| self.doc.nodes.iter().any(|n| n.id == *id));
    }

    pub fn dispatch_json(&mut self, request_str: &str) -> String {
        let req = match JsonVal::parse(request_str) {
            Ok(v) => v,
            Err(e) => {
                let mut err = JsonVal::obj();
                err.insert("ok", JsonVal::Bool(false));
                err.insert("error", JsonVal::Str(e));
                return err.to_json_string();
            }
        };

        let cmd = req.get_str("cmd").unwrap_or("get_scene");
        match cmd {
            "get_scene" => self.scene_to_json().to_json_string(),

            "begin_transaction" => {
                self.push_undo();
                let mut r = JsonVal::obj();
                r.insert("ok", JsonVal::Bool(true));
                r.to_json_string()
            }

            "clear_guides" => {
                self.active_guides.clear();
                self.scene_to_json().to_json_string()
            }

            "undo" => {
                self.undo();
                self.active_guides.clear();
                self.scene_to_json().to_json_string()
            }

            "redo" => {
                self.redo();
                self.active_guides.clear();
                self.scene_to_json().to_json_string()
            }

            "load_template" => {
                self.push_undo();
                let name = req.get_str("name").unwrap_or("blank");
                self.load_template(name);
                self.selected_ids.clear();
                self.active_guides.clear();
                self.scene_to_json().to_json_string()
            }

            "update_doc" => {
                if req.get_bool("recordUndo").unwrap_or(true) {
                    self.push_undo();
                }
                if let Some(w) = req.get_f32("width") {
                    self.doc.width = w.clamp(120.0, 8000.0);
                }
                if let Some(h) = req.get_f32("height") {
                    self.doc.height = h.clamp(120.0, 8000.0);
                }
                if let Some(bg) = req.get_str("background") {
                    self.doc.background = bg.to_string();
                }
                if let Some(gs) = req.get_f32("gridSize") {
                    self.doc.grid_size = gs.clamp(4.0, 200.0);
                }
                if let Some(sg) = req.get_bool("showGrid") {
                    self.doc.show_grid = sg;
                }
                if let Some(se) = req.get_bool("snapEnabled") {
                    self.doc.snap_enabled = se;
                }
                if let Some(pre) = req.get_str("latexPreamble") {
                    self.doc.latex_preamble = pre.to_string();
                }
                self.scene_to_json().to_json_string()
            }

            "select" => {
                if let Some(arr) = req.get("ids").and_then(|v| v.as_arr()) {
                    self.selected_ids = arr.iter().filter_map(|x| x.as_u64()).collect();
                    self.retain_valid_selection();
                }
                self.scene_to_json().to_json_string()
            }

            "hit_test" => {
                let x = req.get_f32("x").unwrap_or(0.0);
                let y = req.get_f32("y").unwrap_or(0.0);
                let tol = req.get_f32("tolerance").unwrap_or(6.0);
                let macros = self.macros();
                let hit_id = self
                    .doc
                    .nodes
                    .iter()
                    .rev()
                    .find(|n| !n.locked && hit_test_node(n, x, y, tol, &macros))
                    .map(|n| n.id);
                let mut res = JsonVal::obj();
                res.insert("ok", JsonVal::Bool(true));
                res.insert(
                    "hitId",
                    match hit_id {
                        Some(id) => JsonVal::Num(id as f64),
                        None => JsonVal::Null,
                    },
                );
                res.to_json_string()
            }

            "marquee_select" => {
                let x1 = req.get_f32("x1").unwrap_or(0.0);
                let y1 = req.get_f32("y1").unwrap_or(0.0);
                let x2 = req.get_f32("x2").unwrap_or(0.0);
                let y2 = req.get_f32("y2").unwrap_or(0.0);
                let box_sel = BBox {
                    min_x: x1.min(x2),
                    min_y: y1.min(y2),
                    max_x: x1.max(x2),
                    max_y: y1.max(y2),
                };
                let macros = self.macros();
                let mut ids = Vec::new();
                for n in &self.doc.nodes {
                    if !n.visible || n.locked {
                        continue;
                    }
                    let g = render_node_geometry(n, &macros);
                    if box_sel.intersects(g.bbox) {
                        ids.push(n.id);
                    }
                }
                self.selected_ids = ids;
                self.scene_to_json().to_json_string()
            }

            "snap_point" => {
                let x = req.get_f32("x").unwrap_or(0.0);
                let y = req.get_f32("y").unwrap_or(0.0);
                let thresh = req.get_f32("threshold").unwrap_or(9.0);
                let exclude: Vec<u64> = req
                    .get("excludeIds")
                    .and_then(|v| v.as_arr())
                    .map(|a| a.iter().filter_map(|i| i.as_u64()).collect())
                    .unwrap_or_default();
                let macros = self.macros();
                let (sx, sy, guides) = compute_snap(&self.doc, x, y, &exclude, thresh, &macros);
                self.active_guides = guides;
                let mut res = JsonVal::obj();
                res.insert("ok", JsonVal::Bool(true));
                res.insert("x", JsonVal::Num(sx as f64));
                res.insert("y", JsonVal::Num(sy as f64));
                res.insert("guides", self.guides_to_json());
                res.to_json_string()
            }

            "add_node" => {
                if req.get_bool("recordUndo").unwrap_or(true) {
                    self.push_undo();
                }
                if let Some(node_obj) = req.get("node") {
                    if let Some(mut node) = deserialize_node_from_roundtrip(node_obj) {
                        let id = self.doc.alloc_id();
                        node.id = id;
                        if node.name.is_empty() || node.name == "Object" {
                            node.name = format!("{} {}", capitalize(node.kind.type_name()), id);
                        }
                        self.doc.nodes.push(node);
                        if req.get_bool("select").unwrap_or(true) {
                            self.selected_ids = vec![id];
                        }
                    }
                }
                self.scene_to_json().to_json_string()
            }

            "update_node" => {
                if req.get_bool("recordUndo").unwrap_or(false) {
                    self.push_undo();
                }
                let id = req.get_u64("id").unwrap_or(0);
                if let Some(patch) = req.get("patch") {
                    if let Some(node) = self.doc.nodes.iter_mut().find(|n| n.id == id) {
                        apply_node_patch(node, patch);
                    }
                }
                self.scene_to_json().to_json_string()
            }

            "update_selected_style" => {
                if req.get_bool("recordUndo").unwrap_or(true) {
                    self.push_undo();
                }
                if let Some(style_patch) = req.get("style") {
                    let sel = self.selected_ids.clone();
                    for node in &mut self.doc.nodes {
                        if sel.contains(&node.id) && !node.locked {
                            node.style.apply_patch(style_patch);
                            if let (Some(col), NodeKind::RichText { ref mut color, .. }) =
                                (style_patch.get_str("strokeColor"), &mut node.kind)
                            {
                                *color = col.to_string();
                            }
                        }
                    }
                }
                self.scene_to_json().to_json_string()
            }

            "translate_selected" => {
                if req.get_bool("recordUndo").unwrap_or(false) {
                    self.push_undo();
                }
                let dx = req.get_f32("dx").unwrap_or(0.0);
                let dy = req.get_f32("dy").unwrap_or(0.0);
                let sel = self.selected_ids.clone();
                for node in &mut self.doc.nodes {
                    if sel.contains(&node.id) && !node.locked {
                        node.kind.translate(dx, dy);
                    }
                }
                self.scene_to_json().to_json_string()
            }

            "scale_node_bbox" => {
                if req.get_bool("recordUndo").unwrap_or(false) {
                    self.push_undo();
                }
                let id = req.get_u64("id").unwrap_or(0);
                let nx = req.get_f32("x").unwrap_or(0.0);
                let ny = req.get_f32("y").unwrap_or(0.0);
                let nw = req.get_f32("w").unwrap_or(10.0).max(2.0);
                let nh = req.get_f32("h").unwrap_or(10.0).max(2.0);
                let macros = self.macros();
                if let Some(node) = self.doc.nodes.iter_mut().find(|n| n.id == id && !n.locked) {
                    resize_node_to_bbox(node, nx, ny, nw, nh, &macros);
                }
                self.scene_to_json().to_json_string()
            }

            "delete_selected" => {
                if !self.selected_ids.is_empty() {
                    self.push_undo();
                    let sel = self.selected_ids.clone();
                    self.doc.nodes.retain(|n| !sel.contains(&n.id) || n.locked);
                    self.selected_ids.clear();
                }
                self.scene_to_json().to_json_string()
            }

            "duplicate_selected" => {
                if !self.selected_ids.is_empty() {
                    self.push_undo();
                    let sel = self.selected_ids.clone();
                    let mut new_ids = Vec::new();
                    let clones: Vec<Node> = self
                        .doc
                        .nodes
                        .iter()
                        .filter(|n| sel.contains(&n.id))
                        .cloned()
                        .collect();
                    for mut c in clones {
                        let nid = self.doc.alloc_id();
                        c.id = nid;
                        c.name = format!("{} copy", c.name);
                        c.locked = false;
                        c.kind.translate(18.0, 18.0);
                        self.doc.nodes.push(c);
                        new_ids.push(nid);
                    }
                    self.selected_ids = new_ids;
                }
                self.scene_to_json().to_json_string()
            }

            "reorder_selected" => {
                let dir = req.get_str("dir").unwrap_or("front");
                if let Some(&id) = self.selected_ids.first() {
                    if let Some(pos) = self.doc.nodes.iter().position(|n| n.id == id) {
                        self.push_undo();
                        match dir {
                            "front" => {
                                let n = self.doc.nodes.remove(pos);
                                self.doc.nodes.push(n);
                            }
                            "back" => {
                                let n = self.doc.nodes.remove(pos);
                                self.doc.nodes.insert(0, n);
                            }
                            "forward" if pos + 1 < self.doc.nodes.len() => {
                                self.doc.nodes.swap(pos, pos + 1);
                            }
                            "backward" if pos > 0 => {
                                self.doc.nodes.swap(pos, pos - 1);
                            }
                            _ => {}
                        }
                    }
                }
                self.scene_to_json().to_json_string()
            }

            "align_selected" => {
                let mode = req.get_str("mode").unwrap_or("left");
                if self.selected_ids.len() >= 2 {
                    self.push_undo();
                    let macros = self.macros();
                    let mut boxes: Vec<(u64, BBox)> = Vec::new();
                    let mut total: Option<BBox> = None;
                    for n in &self.doc.nodes {
                        if self.selected_ids.contains(&n.id) && !n.locked {
                            let b = render_node_geometry(n, &macros).bbox;
                            total = Some(match total {
                                Some(t) => t.union(b),
                                None => b,
                            });
                            boxes.push((n.id, b));
                        }
                    }
                    if let Some(tb) = total {
                        for (id, b) in boxes {
                            let (dx, dy) = match mode {
                                "left" => (tb.min_x - b.min_x, 0.0),
                                "center_x" => (tb.center().0 - b.center().0, 0.0),
                                "right" => (tb.max_x - b.max_x, 0.0),
                                "top" => (0.0, tb.min_y - b.min_y),
                                "center_y" => (0.0, tb.center().1 - b.center().1),
                                "bottom" => (0.0, tb.max_y - b.max_y),
                                _ => (0.0, 0.0),
                            };
                            if let Some(node) = self.doc.nodes.iter_mut().find(|n| n.id == id) {
                                node.kind.translate(dx, dy);
                            }
                        }
                    }
                }
                self.scene_to_json().to_json_string()
            }

            "convert_to_path" => {
                if !self.selected_ids.is_empty() {
                    self.push_undo();
                    let macros = self.macros();
                    let sel = self.selected_ids.clone();
                    for node in &mut self.doc.nodes {
                        if sel.contains(&node.id) && !node.locked {
                            if let Some(pk) = convert_node_to_path(node, &macros) {
                                node.kind = pk;
                            }
                        }
                    }
                }
                self.scene_to_json().to_json_string()
            }

            "boolean_op" => {
                let op_s = req.get_str("op").unwrap_or("union");
                let op = match op_s {
                    "difference" => BoolOp::Difference,
                    "intersection" => BoolOp::Intersection,
                    _ => BoolOp::Union,
                };
                if self.selected_ids.len() == 2 {
                    let id_a = self.selected_ids[0];
                    let id_b = self.selected_ids[1];
                    let node_a = self.doc.nodes.iter().find(|n| n.id == id_a).cloned();
                    let node_b = self.doc.nodes.iter().find(|n| n.id == id_b).cloned();
                    if let (Some(a), Some(b)) = (node_a, node_b) {
                        let macros = self.macros();
                        if let Some(combined_kind) = boolean_combine(&a, &b, op, &macros) {
                            self.push_undo();
                            self.doc.nodes.retain(|n| n.id != id_a && n.id != id_b);
                            let nid = self.doc.alloc_id();
                            self.doc.nodes.push(Node {
                                id: nid,
                                name: format!("Boolean {nid}"),
                                layer: a.layer.clone(),
                                visible: true,
                                locked: false,
                                rotation_deg: 0.0,
                                style: a.style.clone(),
                                kind: combined_kind,
                            });
                            self.selected_ids = vec![nid];
                        }
                    }
                }
                self.scene_to_json().to_json_string()
            }

            "export_svg" => {
                let include_meta = req.get_bool("includeMetadata").unwrap_or(true);
                let svg = export_svg(&self.doc, include_meta);
                let mut res = JsonVal::obj();
                res.insert("ok", JsonVal::Bool(true));
                res.insert("svg", JsonVal::Str(svg));
                res.to_json_string()
            }

            "export_pdf" => {
                let pdf_bytes = crate::pdf::export_vector_pdf(&self.doc);
                let b64 = crate::pdf::encode_base64(&pdf_bytes);
                let mut res = JsonVal::obj();
                res.insert("ok", JsonVal::Bool(true));
                res.insert("base64Pdf", JsonVal::Str(b64));
                res.to_json_string()
            }

            "insert_component" => {
                let preset = req.get_str("preset").unwrap_or("axes_2d");
                let cx = req.get_f32("cx").unwrap_or(self.doc.width * 0.5);
                let cy = req.get_f32("cy").unwrap_or(self.doc.height * 0.5);
                self.push_undo();
                let new_ids = crate::presets::insert_component(&mut self.doc, preset, cx, cy);
                if !new_ids.is_empty() {
                    self.selected_ids = new_ids;
                }
                self.scene_to_json().to_json_string()
            }

            "import_svg" => {
                let svg_str = req.get_str("svg").unwrap_or("");
                match import_svg(svg_str) {
                    Ok(new_doc) => {
                        self.push_undo();
                        self.doc = new_doc;
                        self.selected_ids.clear();
                        self.active_guides.clear();
                        self.scene_to_json().to_json_string()
                    }
                    Err(e) => {
                        let mut err = JsonVal::obj();
                        err.insert("ok", JsonVal::Bool(false));
                        err.insert("error", JsonVal::Str(e));
                        err.to_json_string()
                    }
                }
            }

            "preview_math" => {
                let src = req.get_str("source").unwrap_or("");
                let fs = req.get_f32("fontSize").unwrap_or(18.0);
                let macros = self.macros();
                let tl = layout_rich_text(src, fs, &macros);
                let mut res = JsonVal::obj();
                res.insert("ok", JsonVal::Bool(true));
                res.insert("layout", rich_text_layout_to_json(&tl));
                res.to_json_string()
            }

            _ => {
                let mut err = JsonVal::obj();
                err.insert("ok", JsonVal::Bool(false));
                err.insert("error", JsonVal::Str(format!("Unknown cmd '{cmd}'")));
                err.to_json_string()
            }
        }
    }

    fn guides_to_json(&self) -> JsonVal {
        JsonVal::Arr(
            self.active_guides
                .iter()
                .map(|g| {
                    let mut o = JsonVal::obj();
                    o.insert("kind", JsonVal::Str(g.kind.to_string()));
                    o.insert("x1", JsonVal::Num(g.x1 as f64));
                    o.insert("y1", JsonVal::Num(g.y1 as f64));
                    o.insert("x2", JsonVal::Num(g.x2 as f64));
                    o.insert("y2", JsonVal::Num(g.y2 as f64));
                    o.insert("label", JsonVal::Str(g.label.to_string()));
                    o
                })
                .collect(),
        )
    }

    pub fn scene_to_json(&self) -> JsonVal {
        let macros = self.macros();
        let mut root = JsonVal::obj();
        root.insert("ok", JsonVal::Bool(true));
        root.insert("canUndo", JsonVal::Bool(!self.undo_stack.is_empty()));
        root.insert("canRedo", JsonVal::Bool(!self.redo_stack.is_empty()));
        root.insert(
            "selectedIds",
            JsonVal::Arr(
                self.selected_ids
                    .iter()
                    .map(|&id| JsonVal::Num(id as f64))
                    .collect(),
            ),
        );
        root.insert("guides", self.guides_to_json());

        let mut doc_o = JsonVal::obj();
        doc_o.insert("width", JsonVal::Num(self.doc.width as f64));
        doc_o.insert("height", JsonVal::Num(self.doc.height as f64));
        doc_o.insert("background", JsonVal::Str(self.doc.background.clone()));
        doc_o.insert("gridSize", JsonVal::Num(self.doc.grid_size as f64));
        doc_o.insert("showGrid", JsonVal::Bool(self.doc.show_grid));
        doc_o.insert("snapEnabled", JsonVal::Bool(self.doc.snap_enabled));
        doc_o.insert("latexPreamble", JsonVal::Str(self.doc.latex_preamble.clone()));
        root.insert("doc", doc_o);

        let mut nodes_arr = Vec::with_capacity(self.doc.nodes.len());
        for node in &self.doc.nodes {
            let mut no = serialize_node_for_roundtrip(node);
            let geom = render_node_geometry(node, &macros);

            let mut ro = JsonVal::obj();
            ro.insert("closed", JsonVal::Bool(geom.closed));
            ro.insert(
                "mainPath",
                match geom.main_path {
                    Some(s) => JsonVal::Str(s),
                    None => JsonVal::Null,
                },
            );
            ro.insert(
                "arrows",
                JsonVal::Arr(
                    geom.arrows
                        .into_iter()
                        .map(|a| {
                            let mut ao = JsonVal::obj();
                            ao.insert("d", JsonVal::Str(a.d));
                            ao.insert("filled", JsonVal::Bool(a.filled));
                            ao.insert("strokeWidth", JsonVal::Num(a.stroke_width as f64));
                            ao
                        })
                        .collect(),
                ),
            );
            let mut bbo = JsonVal::obj();
            bbo.insert("minX", JsonVal::Num(geom.bbox.min_x as f64));
            bbo.insert("minY", JsonVal::Num(geom.bbox.min_y as f64));
            bbo.insert("maxX", JsonVal::Num(geom.bbox.max_x as f64));
            bbo.insert("maxY", JsonVal::Num(geom.bbox.max_y as f64));
            ro.insert("bbox", bbo);

            if let Some(tl) = geom.text_layout {
                ro.insert("textLayout", rich_text_layout_to_json(&tl));
            } else {
                ro.insert("textLayout", JsonVal::Null);
            }

            no.insert("render", ro);
            nodes_arr.push(no);
        }
        root.insert("nodes", JsonVal::Arr(nodes_arr));
        root
    }

    pub fn load_template(&mut self, template_name: &str) {
        let mut doc = Document::default();
        match template_name {
            "feynman" => {
                doc.width = 880.0;
                doc.height = 520.0;
                doc.latex_preamble =
                    "\\newcommand{\\Mamp}{\\mathcal{M}}\n\\newcommand{\\Slash}[1]{#1}".to_string();

                let fermion_style = ShapeStyle {
                    stroke_color: "#0f172a".to_string(),
                    stroke_width: 2.0,
                    arrow_mid: ArrowKind::Stealth,
                    ..ShapeStyle::default()
                };

                // Incoming fermions e- and e+
                push_node(
                    &mut doc,
                    "e- incoming",
                    fermion_style.clone(),
                    NodeKind::Line {
                        x1: 140.0,
                        y1: 110.0,
                        x2: 300.0,
                        y2: 230.0,
                    },
                );
                push_node(
                    &mut doc,
                    "e+ incoming",
                    fermion_style.clone(),
                    NodeKind::Line {
                        x1: 300.0,
                        y1: 230.0,
                        x2: 140.0,
                        y2: 350.0,
                    },
                );

                // Virtual photon propagator \gamma
                let photon_style = ShapeStyle {
                    stroke_color: "#2563eb".to_string(),
                    stroke_width: 2.2,
                    ..ShapeStyle::default()
                };
                push_node(
                    &mut doc,
                    "Virtual Photon",
                    photon_style,
                    NodeKind::Wave {
                        x1: 300.0,
                        y1: 230.0,
                        x2: 540.0,
                        y2: 230.0,
                        wavelengths: 5.5,
                        amplitude: 11.0,
                    },
                );

                // Outgoing quark & antiquark + gluon radiation
                push_node(
                    &mut doc,
                    "q outgoing",
                    fermion_style.clone(),
                    NodeKind::Line {
                        x1: 540.0,
                        y1: 230.0,
                        x2: 720.0,
                        y2: 110.0,
                    },
                );
                push_node(
                    &mut doc,
                    "q-bar outgoing",
                    fermion_style,
                    NodeKind::Line {
                        x1: 720.0,
                        y1: 350.0,
                        x2: 540.0,
                        y2: 230.0,
                    },
                );

                let gluon_style = ShapeStyle {
                    stroke_color: "#dc2626".to_string(),
                    stroke_width: 1.9,
                    ..ShapeStyle::default()
                };
                push_node(
                    &mut doc,
                    "Gluon radiation",
                    gluon_style,
                    NodeKind::Spring {
                        x1: 620.0,
                        y1: 176.0,
                        x2: 750.0,
                        y2: 235.0,
                        coils: 6,
                        amplitude: 13.0,
                        lead: 6.0,
                        helical: true,
                    },
                );

                // Vertex dots
                let v_style = ShapeStyle {
                    fill_kind: FillKind::Solid,
                    fill_color: "#0f172a".to_string(),
                    stroke_enabled: false,
                    ..ShapeStyle::default()
                };
                for &(vx, vy) in &[(300.0, 230.0), (540.0, 230.0), (620.0, 176.0)] {
                    push_node(
                        &mut doc,
                        "Vertex",
                        v_style.clone(),
                        NodeKind::Ellipse {
                            cx: vx,
                            cy: vy,
                            rx: 4.5,
                            ry: 4.5,
                        },
                    );
                }

                // Labels & QED/QCD Amplitude Equation
                push_text(&mut doc, "Title", 140.0, 34.0, 18.0, "#0f172a",
                    r"電子・陽電子対消滅とグルーオン放出 $e^- e^+ \to \gamma^* \to q\bar{q}g$");
                push_text(&mut doc, "e- label", 110.0, 80.0, 17.0, "#0f172a", r"$e^-(p_1)$");
                push_text(&mut doc, "e+ label", 110.0, 360.0, 17.0, "#0f172a", r"$e^+(p_2)$");
                push_text(&mut doc, "photon label", 375.0, 180.0, 17.0, "#1d4ed8", r"$\gamma^*,\; q = p_1 + p_2$");
                push_text(&mut doc, "quark label", 730.0, 92.0, 17.0, "#0f172a", r"$q(k_1)$");
                push_text(&mut doc, "gluon label", 760.0, 226.0, 17.0, "#b91c1c", r"$g^a_\mu(k_3)$");
                push_text(&mut doc, "antiquark label", 730.0, 346.0, 17.0, "#0f172a", r"$\bar{q}(k_2)$");
                push_text(&mut doc, "Amplitude", 170.0, 420.0, 17.0, "#0f172a",
                    r"$$i\Mamp = (-ie)^2 \bar{v}(p_2)\gamma^\mu u(p_1) \frac{-ig_{\mu\nu}}{q^2 + i\varepsilon} \bar{u}(k_1)(-ig_s T^a \gamma^\alpha)\frac{i(\slashed{k}_1 + \slashed{k}_3 + m)}{(k_1+k_3)^2 - m^2}\gamma^\nu v(k_2)\epsilon^*_\alpha(k_3)$$");
            }

            "contour" => {
                doc.width = 880.0;
                doc.height = 520.0;

                let axis_style = ShapeStyle {
                    stroke_color: "#334155".to_string(),
                    stroke_width: 1.6,
                    arrow_end: ArrowKind::Stealth,
                    ..ShapeStyle::default()
                };
                // Real & Imaginary axes
                push_node(&mut doc, "Re Axis", axis_style.clone(), NodeKind::Line {
                    x1: 120.0, y1: 340.0, x2: 720.0, y2: 340.0,
                });
                push_node(&mut doc, "Im Axis", axis_style, NodeKind::Line {
                    x1: 420.0, y1: 440.0, x2: 420.0, y2: 60.0,
                });

                // Upper half-plane contour C_R
                let contour_style = ShapeStyle {
                    fill_kind: FillKind::Solid,
                    fill_color: "#eff6ff".to_string(),
                    opacity: 0.45,
                    stroke_enabled: false,
                    ..ShapeStyle::default()
                };
                push_node(&mut doc, "Interior Region", contour_style, NodeKind::Arc {
                    cx: 420.0, cy: 340.0, r: 210.0, start_deg: -180.0, end_deg: 0.0, mode: ArcMode::Chord,
                });

                let arc_stroke = ShapeStyle {
                    stroke_color: "#2563eb".to_string(),
                    stroke_width: 2.4,
                    arrow_mid: ArrowKind::Stealth,
                    ..ShapeStyle::default()
                };
                push_node(&mut doc, "Semicircle C_R", arc_stroke.clone(), NodeKind::Arc {
                    cx: 420.0, cy: 340.0, r: 210.0, start_deg: 0.0, end_deg: -180.0, mode: ArcMode::Open,
                });
                push_node(&mut doc, "Real Segment [-R, R]", arc_stroke, NodeKind::Line {
                    x1: 210.0, y1: 340.0, x2: 630.0, y2: 340.0,
                });

                // Poles z = +ia and z = -ia
                let pole_style = ShapeStyle {
                    fill_kind: FillKind::Solid,
                    fill_color: "#dc2626".to_string(),
                    stroke_enabled: false,
                    ..ShapeStyle::default()
                };
                push_node(&mut doc, "Pole +ia", pole_style, NodeKind::Ellipse {
                    cx: 420.0, cy: 220.0, rx: 5.0, ry: 5.0,
                });

                let pole_out_style = ShapeStyle {
                    fill_kind: FillKind::Solid,
                    fill_color: "#94a3b8".to_string(),
                    stroke_enabled: false,
                    ..ShapeStyle::default()
                };
                push_node(&mut doc, "Pole -ia", pole_out_style, NodeKind::Ellipse {
                    cx: 420.0, cy: 410.0, rx: 4.5, ry: 4.5,
                });

                push_text(&mut doc, "Re label", 728.0, 328.0, 17.0, "#0f172a", r"$\mathrm{Re}\,z$");
                push_text(&mut doc, "Im label", 434.0, 52.0, 17.0, "#0f172a", r"$\mathrm{Im}\,z$");
                push_text(&mut doc, "-R label", 192.0, 352.0, 16.0, "#0f172a", r"$-R$");
                push_text(&mut doc, "+R label", 622.0, 352.0, 16.0, "#0f172a", r"$+R$");
                push_text(&mut doc, "C_R label", 575.0, 150.0, 18.0, "#1d4ed8", r"$\Gamma_R$");
                push_text(&mut doc, "Pole +ia label", 434.0, 206.0, 17.0, "#b91c1c", r"$z_0 = ia\quad (\mathrm{Res} = \frac{e^{-ka}}{2ia})$");
                push_text(&mut doc, "Pole -ia label", 434.0, 400.0, 16.0, "#64748b", r"$z_1 = -ia$");
                push_text(&mut doc, "Residue Formula", 80.0, 80.0, 16.0, "#0f172a",
                    r"ジョルダンの補題 ($k > 0$):$$\oint_{\Gamma} \frac{e^{ikz}}{z^2 + a^2}\,\dd z = 2\pi i\,\mathrm{Res}_{z=ia} f(z) = \frac{\pi}{a}e^{-ka}$$");
            }

            "oscillator" => {
                doc.width = 880.0;
                doc.height = 500.0;

                // Diagonally hatched wall & floor
                let wall_style = ShapeStyle {
                    fill_kind: FillKind::Hatch,
                    fill_color: "#64748b".to_string(),
                    fill_color2: "#f8fafc".to_string(),
                    hatch_angle: 45.0,
                    hatch_spacing: 8.0,
                    stroke_enabled: true,
                    stroke_color: "#334155".to_string(),
                    stroke_width: 1.8,
                    ..ShapeStyle::default()
                };
                push_node(&mut doc, "Fixed Wall", wall_style.clone(), NodeKind::Rect {
                    x: 120.0, y: 150.0, w: 36.0, h: 170.0, rx: 0.0,
                });
                push_node(&mut doc, "Floor", wall_style, NodeKind::Rect {
                    x: 120.0, y: 320.0, w: 580.0, h: 28.0, rx: 0.0,
                });

                // Spring k
                let spring_style = ShapeStyle {
                    stroke_color: "#0f172a".to_string(),
                    stroke_width: 2.2,
                    ..ShapeStyle::default()
                };
                push_node(&mut doc, "Spring k", spring_style, NodeKind::Spring {
                    x1: 156.0, y1: 250.0, x2: 400.0, y2: 250.0,
                    coils: 8, amplitude: 18.0, lead: 20.0, helical: false,
                });

                // Mass block m
                let mass_style = ShapeStyle {
                    fill_kind: FillKind::LinearGradient,
                    fill_color: "#dbeafe".to_string(),
                    fill_color2: "#93c5fd".to_string(),
                    stroke_color: "#1e3a8a".to_string(),
                    stroke_width: 2.2,
                    ..ShapeStyle::default()
                };
                push_node(&mut doc, "Mass Block m", mass_style, NodeKind::Rect {
                    x: 400.0, y: 180.0, w: 130.0, h: 140.0, rx: 8.0,
                });

                // Force arrow & Coordinate axis
                let force_style = ShapeStyle {
                    stroke_color: "#dc2626".to_string(),
                    stroke_width: 2.6,
                    arrow_end: ArrowKind::Stealth,
                    ..ShapeStyle::default()
                };
                push_node(&mut doc, "Restoring Force", force_style, NodeKind::Line {
                    x1: 400.0, y1: 215.0, x2: 295.0, y2: 215.0,
                });

                let eq_line = ShapeStyle {
                    stroke_color: "#64748b".to_string(),
                    stroke_width: 1.4,
                    dash: DashKind::Dashed,
                    ..ShapeStyle::default()
                };
                push_node(&mut doc, "Equilibrium x=0", eq_line, NodeKind::Line {
                    x1: 350.0, y1: 130.0, x2: 350.0, y2: 390.0,
                });

                let disp_arrow = ShapeStyle {
                    stroke_color: "#2563eb".to_string(),
                    stroke_width: 2.0,
                    arrow_start: ArrowKind::Bar,
                    arrow_end: ArrowKind::Stealth,
                    ..ShapeStyle::default()
                };
                push_node(&mut doc, "Displacement x(t)", disp_arrow, NodeKind::Line {
                    x1: 350.0, y1: 376.0, x2: 465.0, y2: 376.0,
                });

                push_text(&mut doc, "Spring label", 220.0, 274.0, 17.0, "#0f172a", r"ばね定数 $k$");
                push_text(&mut doc, "Mass label", 448.0, 236.0, 22.0, "#1e3a8a", r"$m$");
                push_text(&mut doc, "Force label", 282.0, 174.0, 17.0, "#b91c1c", r"$\vec{F} = -k\vec{x}$");
                push_text(&mut doc, "Disp label", 392.0, 386.0, 17.0, "#1d4ed8", r"$x(t)$");
                push_text(&mut doc, "Origin label", 332.0, 104.0, 15.0, "#475569", r"$x = 0$");
                push_text(&mut doc, "Lagrangian", 140.0, 44.0, 18.0, "#0f172a",
                    r"ラグランジアン $\Lag = \frac{1}{2}m\dot{x}^2 - \frac{1}{2}kx^2 \implies \ddot{x} + \omega_0^2 x = 0 \quad (\omega_0 = \sqrt{\frac{k}{m}})$");
            }

            "commutative" => {
                doc.width = 880.0;
                doc.height = 480.0;

                push_text(&mut doc, "Heading", 180.0, 44.0, 19.0, "#0f172a",
                    r"普遍性と商空間への分解定理 $f = \tilde{f} \circ \pi$");
                push_text(&mut doc, "Node X", 240.0, 140.0, 24.0, "#0f172a", r"$X$");
                push_text(&mut doc, "Node Y", 560.0, 140.0, 24.0, "#0f172a", r"$Y$");
                push_text(&mut doc, "Node X/R", 225.0, 330.0, 24.0, "#0f172a", r"$X / {\sim}$");

                let arr_solid = ShapeStyle {
                    stroke_color: "#0f172a".to_string(),
                    stroke_width: 2.0,
                    arrow_end: ArrowKind::Stealth,
                    ..ShapeStyle::default()
                };
                let arr_dashed = ShapeStyle {
                    stroke_color: "#2563eb".to_string(),
                    stroke_width: 2.0,
                    dash: DashKind::Dashed,
                    arrow_end: ArrowKind::Stealth,
                    ..ShapeStyle::default()
                };

                push_node(&mut doc, "Morphism f", arr_solid.clone(), NodeKind::Line {
                    x1: 280.0, y1: 152.0, x2: 540.0, y2: 152.0,
                });
                push_node(&mut doc, "Projection pi", arr_solid, NodeKind::Line {
                    x1: 252.0, y1: 178.0, x2: 252.0, y2: 315.0,
                });
                push_node(&mut doc, "Induced f-tilde", arr_dashed, NodeKind::Line {
                    x1: 305.0, y1: 332.0, x2: 548.0, y2: 176.0,
                });

                push_text(&mut doc, "f label", 402.0, 118.0, 19.0, "#0f172a", r"$f$");
                push_text(&mut doc, "pi label", 216.0, 236.0, 19.0, "#0f172a", r"$\pi$");
                push_text(&mut doc, "unique f-tilde", 435.0, 266.0, 19.0, "#1d4ed8", r"$\exists!\,\tilde{f}$");
                push_text(&mut doc, "Exact seq", 170.0, 412.0, 18.0, "#334155",
                    r"$$0 \longrightarrow \Ker f \xrightarrow{\;\iota\;} A \xrightarrow{\;f\;} B \xrightarrow{\;\pi\;} \mathrm{Coker}\,f \longrightarrow 0$$");
            }

            _ => {
                // Blank canvas
                doc.width = 880.0;
                doc.height = 540.0;
            }
        }
        self.doc = doc;
    }
}

fn push_node(doc: &mut Document, name: &str, style: ShapeStyle, kind: NodeKind) -> u64 {
    let id = doc.alloc_id();
    doc.nodes.push(Node {
        id,
        name: name.to_string(),
        layer: "Layer 1".to_string(),
        visible: true,
        locked: false,
        rotation_deg: 0.0,
        style,
        kind,
    });
    id
}

fn push_text(
    doc: &mut Document,
    name: &str,
    x: f32,
    y: f32,
    font_size: f32,
    color: &str,
    source: &str,
) -> u64 {
    push_node(
        doc,
        name,
        ShapeStyle::default(),
        NodeKind::RichText {
            x,
            y,
            source: source.to_string(),
            font_size,
            color: color.to_string(),
        },
    )
}

fn capitalize(s: &str) -> String {
    let mut c = s.chars();
    match c.next() {
        None => String::new(),
        Some(f) => f.to_uppercase().collect::<String>() + c.as_str(),
    }
}

fn rich_text_layout_to_json(tl: &phidraw_math::RichTextLayout) -> JsonVal {
    let mut o = JsonVal::obj();
    o.insert("width", JsonVal::Num(tl.width as f64));
    o.insert("height", JsonVal::Num(tl.height as f64));
    o.insert("firstBaselineY", JsonVal::Num(tl.first_baseline_y as f64));
    o.insert(
        "glyphs",
        JsonVal::Arr(
            tl.glyphs
                .iter()
                .map(|g| {
                    let mut go = JsonVal::obj();
                    go.insert("x", JsonVal::Num(g.x as f64));
                    go.insert("y", JsonVal::Num(g.y as f64));
                    go.insert("text", JsonVal::Str(g.text.clone()));
                    go.insert("fontSize", JsonVal::Num(g.font_size as f64));
                    go.insert(
                        "role",
                        JsonVal::Str(
                            match g.role {
                                FontRole::Body => "body",
                                FontRole::MathSerif => "math",
                            }
                            .to_string(),
                        ),
                    );
                    go.insert("italic", JsonVal::Bool(g.italic));
                    go.insert("bold", JsonVal::Bool(g.bold));
                    go.insert(
                        "color",
                        match g.color {
                            Some(ref c) => JsonVal::Str(c.clone()),
                            None => JsonVal::Null,
                        },
                    );
                    go
                })
                .collect(),
        ),
    );
    o.insert(
        "paths",
        JsonVal::Arr(
            tl.paths
                .iter()
                .map(|p| {
                    let mut po = JsonVal::obj();
                    po.insert("d", JsonVal::Str(p.d.clone()));
                    po.insert("strokeWidth", JsonVal::Num(p.stroke_width as f64));
                    po.insert("fill", JsonVal::Bool(p.fill));
                    po.insert(
                        "color",
                        match p.color {
                            Some(ref c) => JsonVal::Str(c.clone()),
                            None => JsonVal::Null,
                        },
                    );
                    po
                })
                .collect(),
        ),
    );
    o
}

fn apply_node_patch(node: &mut Node, patch: &JsonVal) {
    if let Some(name) = patch.get_str("name") {
        node.name = name.to_string();
    }
    if let Some(vis) = patch.get_bool("visible") {
        node.visible = vis;
    }
    if let Some(lck) = patch.get_bool("locked") {
        node.locked = lck;
    }
    if let Some(rot) = patch.get_f32("rotationDeg") {
        node.rotation_deg = rot;
    }
    if let Some(st) = patch.get("style") {
        node.style.apply_patch(st);
    }

    match &mut node.kind {
        NodeKind::Rect { x, y, w, h, rx } => {
            if let Some(v) = patch.get_f32("x") { *x = v; }
            if let Some(v) = patch.get_f32("y") { *y = v; }
            if let Some(v) = patch.get_f32("w") { *w = v; }
            if let Some(v) = patch.get_f32("h") { *h = v; }
            if let Some(v) = patch.get_f32("rx") { *rx = v.max(0.0); }
        }
        NodeKind::Ellipse { cx, cy, rx, ry } => {
            if let Some(v) = patch.get_f32("cx") { *cx = v; }
            if let Some(v) = patch.get_f32("cy") { *cy = v; }
            if let Some(v) = patch.get_f32("rx") { *rx = v.abs().max(1.0); }
            if let Some(v) = patch.get_f32("ry") { *ry = v.abs().max(1.0); }
        }
        NodeKind::Arc {
            cx,
            cy,
            r,
            start_deg,
            end_deg,
            mode,
        } => {
            if let Some(v) = patch.get_f32("cx") { *cx = v; }
            if let Some(v) = patch.get_f32("cy") { *cy = v; }
            if let Some(v) = patch.get_f32("r") { *r = v.abs().max(1.0); }
            if let Some(v) = patch.get_f32("startDeg") { *start_deg = v; }
            if let Some(v) = patch.get_f32("endDeg") { *end_deg = v; }
            if let Some(s) = patch.get_str("arcMode") { *mode = ArcMode::from_str(s); }
        }
        NodeKind::Line { x1, y1, x2, y2 } => {
            if let Some(v) = patch.get_f32("x1") { *x1 = v; }
            if let Some(v) = patch.get_f32("y1") { *y1 = v; }
            if let Some(v) = patch.get_f32("x2") { *x2 = v; }
            if let Some(v) = patch.get_f32("y2") { *y2 = v; }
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
        } => {
            if let Some(v) = patch.get_f32("x1") { *x1 = v; }
            if let Some(v) = patch.get_f32("y1") { *y1 = v; }
            if let Some(v) = patch.get_f32("x2") { *x2 = v; }
            if let Some(v) = patch.get_f32("y2") { *y2 = v; }
            if let Some(v) = patch.get_u64("coils") { *coils = (v as u32).clamp(1, 64); }
            if let Some(v) = patch.get_f32("amplitude") { *amplitude = v.clamp(2.0, 120.0); }
            if let Some(v) = patch.get_f32("lead") { *lead = v.clamp(0.0, 120.0); }
            if let Some(b) = patch.get_bool("helical") { *helical = b; }
        }
        NodeKind::Wave {
            x1,
            y1,
            x2,
            y2,
            wavelengths,
            amplitude,
        } => {
            if let Some(v) = patch.get_f32("x1") { *x1 = v; }
            if let Some(v) = patch.get_f32("y1") { *y1 = v; }
            if let Some(v) = patch.get_f32("x2") { *x2 = v; }
            if let Some(v) = patch.get_f32("y2") { *y2 = v; }
            if let Some(v) = patch.get_f32("wavelengths") { *wavelengths = v.clamp(0.5, 64.0); }
            if let Some(v) = patch.get_f32("amplitude") { *amplitude = v.clamp(1.0, 120.0); }
        }
        NodeKind::Path { points, closed } => {
            if let Some(arr) = patch.get("points").and_then(|a| a.as_arr()) {
                *points = arr.iter().filter_map(BezierPoint::from_json).collect();
            }
            if let Some(b) = patch.get_bool("closed") {
                *closed = b;
            }
            let _ = BezierNodeMode::Corner;
        }
        NodeKind::RichText {
            x,
            y,
            source,
            font_size,
            color,
        } => {
            if let Some(v) = patch.get_f32("x") { *x = v; }
            if let Some(v) = patch.get_f32("y") { *y = v; }
            if let Some(s) = patch.get_str("source") { *source = s.to_string(); }
            if let Some(v) = patch.get_f32("fontSize") { *font_size = v.clamp(6.0, 180.0); }
            if let Some(s) = patch.get_str("color") { *color = s.to_string(); }
        }
    }
}

fn resize_node_to_bbox(
    node: &mut Node,
    nx: f32,
    ny: f32,
    nw: f32,
    nh: f32,
    macros: &MacroTable,
) {
    let old_b = render_node_geometry(node, macros).bbox;
    match &mut node.kind {
        NodeKind::Rect { x, y, w, h, .. } => {
            *x = nx;
            *y = ny;
            *w = nw;
            *h = nh;
        }
        NodeKind::Ellipse { cx, cy, rx, ry } => {
            *cx = nx + nw * 0.5;
            *cy = ny + nh * 0.5;
            *rx = nw * 0.5;
            *ry = nh * 0.5;
        }
        NodeKind::Arc { cx, cy, r, .. } => {
            *cx = nx + nw * 0.5;
            *cy = ny + nh * 0.5;
            *r = nw.min(nh) * 0.5;
        }
        NodeKind::RichText {
            x, y, font_size, ..
        } => {
            let ratio = if old_b.height() > 2.0 {
                (nh / old_b.height()).clamp(0.4, 4.0)
            } else {
                1.0
            };
            *x = nx;
            *y = ny;
            *font_size = (*font_size * ratio).clamp(8.0, 160.0);
        }
        _ => {
            let ow = old_b.width().max(1.0);
            let oh = old_b.height().max(1.0);
            let map_pt = |px: f32, py: f32| -> (f32, f32) {
                (
                    nx + ((px - old_b.min_x) / ow) * nw,
                    ny + ((py - old_b.min_y) / oh) * nh,
                )
            };
            match &mut node.kind {
                NodeKind::Line { x1, y1, x2, y2 }
                | NodeKind::Spring { x1, y1, x2, y2, .. }
                | NodeKind::Wave { x1, y1, x2, y2, .. } => {
                    let (nx1, ny1) = map_pt(*x1, *y1);
                    let (nx2, ny2) = map_pt(*x2, *y2);
                    *x1 = nx1;
                    *y1 = ny1;
                    *x2 = nx2;
                    *y2 = ny2;
                }
                NodeKind::Path { points, .. } => {
                    for p in points {
                        let (ax, ay) = map_pt(p.x, p.y);
                        let (ix, iy) = map_pt(p.in_x, p.in_y);
                        let (ox, oy) = map_pt(p.out_x, p.out_y);
                        p.x = ax;
                        p.y = ay;
                        p.in_x = ix;
                        p.in_y = iy;
                        p.out_x = ox;
                        p.out_y = oy;
                    }
                }
                _ => {}
            }
        }
    }
}
