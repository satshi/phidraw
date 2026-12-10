use std::collections::BTreeMap;
use std::f32::consts::PI;

use phidraw_math::{layout_rich_text_with_fonts, FontRole, FontSet, MacroTable};

use crate::geometry::{
    boolean_combine, compute_content_bbox, compute_snap, compute_snap_bbox, convert_node_to_path,
    hit_test_node, node_world_bbox, render_node_geometry, render_node_geometry_with_fonts, BBox,
    BoolOp, SnapGuide,
};
use crate::json::JsonVal;
use crate::model::{
    ArcMode, ArrowKind, BezierNodeMode, BezierPoint, DashKind, Document, FillKind, MathFontPreset,
    Node, NodeKind, ShapeStyle,
};
use crate::pdf::{export_vector_pdf_with_options, PdfExportOptions};
use crate::svg::{
    deserialize_node_from_roundtrip, export_svg_with_options, import_svg,
    serialize_node_for_roundtrip, SvgExportOptions,
};

const MAX_UNDO_STEPS: usize = 100;

pub struct PhiDrawEngine {
    pub doc: Document,
    pub selected_ids: Vec<u64>,
    pub active_group_id: Option<u64>,
    pub undo_stack: Vec<Document>,
    pub redo_stack: Vec<Document>,
    pub active_guides: Vec<SnapGuide>,
    pub transform_baseline: Option<Document>,
    pub fonts: FontSet,
}

impl Default for PhiDrawEngine {
    fn default() -> Self {
        let mut eng = Self {
            doc: Document::default(),
            selected_ids: Vec::new(),
            active_group_id: None,
            undo_stack: Vec::new(),
            redo_stack: Vec::new(),
            active_guides: Vec::new(),
            transform_baseline: None,
            fonts: FontSet::new(),
        };
        eng.load_template("blank");
        eng.undo_stack.clear();
        eng.redo_stack.clear();
        eng
    }
}

impl PhiDrawEngine {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn load_font(&mut self, slot: &str, bytes: Vec<u8>) -> bool {
        self.fonts.load_font(slot, bytes)
    }

    fn opt_fonts(&self) -> Option<&FontSet> {
        if self.fonts.has_any() {
            Some(&self.fonts)
        } else {
            None
        }
    }

    fn active_fonts(&self) -> Option<FontSet> {
        self.doc.resolve_fonts(self.opt_fonts())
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
            self.transform_baseline = None;
            self.retain_valid_selection();
            self.validate_active_group();
            true
        } else {
            false
        }
    }

    pub fn redo(&mut self) -> bool {
        if let Some(next) = self.redo_stack.pop() {
            self.undo_stack.push(self.doc.clone());
            self.doc = next;
            self.transform_baseline = None;
            self.retain_valid_selection();
            self.validate_active_group();
            true
        } else {
            false
        }
    }

    fn retain_valid_selection(&mut self) {
        self.selected_ids
            .retain(|id| self.doc.nodes.iter().any(|n| n.id == *id));
    }

    fn validate_active_group(&mut self) {
        if let Some(ag) = self.active_group_id {
            let exists = self.doc.nodes.iter().any(|n| n.group_path.contains(&ag));
            if !exists {
                self.active_group_id = None;
            }
        }
    }

    fn active_group_depth(&self) -> usize {
        let Some(ag) = self.active_group_id else {
            return 0;
        };
        for n in &self.doc.nodes {
            if let Some(pos) = n.group_path.iter().position(|&g| g == ag) {
                return pos + 1;
            }
        }
        0
    }

    fn active_group_prefix(&self) -> Vec<u64> {
        let Some(ag) = self.active_group_id else {
            return Vec::new();
        };
        for n in &self.doc.nodes {
            if let Some(pos) = n.group_path.iter().position(|&g| g == ag) {
                return n.group_path[..=pos].to_vec();
            }
        }
        Vec::new()
    }

    fn node_in_active_scope(&self, node: &Node) -> bool {
        match self.active_group_id {
            None => true,
            Some(ag) => node.group_path.contains(&ag),
        }
    }

    /// Expands a set of node IDs to include all visible, unlocked siblings sharing a group
    /// at the current editing depth (`active_group_depth`).
    fn expand_ids_for_groups(&self, raw_ids: &[u64]) -> Vec<u64> {
        let depth = self.active_group_depth();
        let mut target_groups: Vec<u64> = Vec::new();
        for &id in raw_ids {
            if let Some(node) = self.doc.nodes.iter().find(|n| n.id == id) {
                if let Some(&gid) = node.group_path.get(depth) {
                    if !target_groups.contains(&gid) {
                        target_groups.push(gid);
                    }
                }
            }
        }
        let mut expanded = Vec::new();
        for node in &self.doc.nodes {
            let directly = raw_ids.contains(&node.id);
            let via_group = node.visible
                && !node.locked
                && node
                    .group_path
                    .get(depth)
                    .map(|g| target_groups.contains(g))
                    .unwrap_or(false);
            if directly || via_group {
                expanded.push(node.id);
            }
        }
        expanded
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
                self.transform_baseline = Some(self.doc.clone());
                let mut r = JsonVal::obj();
                r.insert("ok", JsonVal::Bool(true));
                r.to_json_string()
            }

            "end_transaction" => {
                self.transform_baseline = None;
                self.active_guides.clear();
                self.scene_to_json().to_json_string()
            }

            "clear_guides" => {
                self.active_guides.clear();
                self.transform_baseline = None;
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
                self.active_group_id = None;
                self.transform_baseline = None;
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
                if let Some(mf) = req.get_str("mathFont") {
                    self.doc.math_font = MathFontPreset::from_str(mf);
                }
                self.scene_to_json().to_json_string()
            }

            "select" => {
                if let Some(arr) = req.get("ids").and_then(|v| v.as_arr()) {
                    let raw: Vec<u64> = arr.iter().filter_map(|x| x.as_u64()).collect();
                    let expand = req.get_bool("expandGroups").unwrap_or(false);
                    if req.get_bool("exitGroupIfOutside").unwrap_or(false) {
                        if let Some(ag) = self.active_group_id {
                            let all_inside = !raw.is_empty()
                                && raw.iter().all(|id| {
                                    self.doc
                                        .nodes
                                        .iter()
                                        .find(|n| n.id == *id)
                                        .map(|n| n.group_path.contains(&ag))
                                        .unwrap_or(false)
                                });
                            if !all_inside {
                                self.active_group_id = None;
                            }
                        }
                    }
                    self.selected_ids = if expand {
                        self.expand_ids_for_groups(&raw)
                    } else {
                        raw
                    };
                    self.retain_valid_selection();
                }
                self.scene_to_json().to_json_string()
            }

            "select_all" => {
                self.selected_ids = self
                    .doc
                    .nodes
                    .iter()
                    .filter(|n| n.visible && !n.locked && self.node_in_active_scope(n))
                    .map(|n| n.id)
                    .collect();
                self.scene_to_json().to_json_string()
            }

            "group_selected" => {
                let depth = self.active_group_depth();
                let unlocked_sel: Vec<u64> = self
                    .doc
                    .nodes
                    .iter()
                    .filter(|n| {
                        self.selected_ids.contains(&n.id)
                            && !n.locked
                            && self.node_in_active_scope(n)
                    })
                    .map(|n| n.id)
                    .collect();

                // Only group if at least 2 nodes and not already all inside the same single group at `depth`
                let already_single_group = unlocked_sel.len() >= 2 && {
                    let first_g = self
                        .doc
                        .nodes
                        .iter()
                        .find(|n| n.id == unlocked_sel[0])
                        .and_then(|n| n.group_path.get(depth).copied());
                    match first_g {
                        Some(gid) => unlocked_sel.iter().all(|id| {
                            self.doc
                                .nodes
                                .iter()
                                .find(|n| n.id == *id)
                                .and_then(|n| n.group_path.get(depth).copied())
                                == Some(gid)
                        }),
                        None => false,
                    }
                };

                if unlocked_sel.len() >= 2 && !already_single_group {
                    self.push_undo();
                    let gid = self.doc.alloc_id();
                    let gname = req
                        .get_str("name")
                        .map(|s| s.to_string())
                        .unwrap_or_else(|| format!("グループ {gid}"));
                    self.doc.set_group_name(gid, gname);

                    // Move grouped nodes to sit contiguously at the highest z-index among them
                    let mut highest_idx = 0usize;
                    for (idx, n) in self.doc.nodes.iter().enumerate() {
                        if unlocked_sel.contains(&n.id) {
                            highest_idx = idx;
                        }
                    }
                    let mut extracted = Vec::new();
                    let mut remaining = Vec::with_capacity(self.doc.nodes.len());
                    let mut insert_at = 0usize;
                    for (idx, mut n) in self.doc.nodes.drain(..).enumerate() {
                        if unlocked_sel.contains(&n.id) {
                            let pos = depth.min(n.group_path.len());
                            n.group_path.insert(pos, gid);
                            extracted.push(n);
                        } else {
                            remaining.push(n);
                        }
                        if idx == highest_idx {
                            insert_at = remaining.len();
                        }
                    }
                    let tail = remaining.split_off(insert_at);
                    remaining.extend(extracted);
                    remaining.extend(tail);
                    self.doc.nodes = remaining;
                    self.selected_ids = unlocked_sel;
                }
                self.scene_to_json().to_json_string()
            }

            "ungroup_selected" => {
                let depth = self.active_group_depth();
                let mut target_gids: Vec<u64> = Vec::new();
                for n in &self.doc.nodes {
                    if self.selected_ids.contains(&n.id) && !n.locked {
                        if let Some(&gid) = n.group_path.get(depth) {
                            if !target_gids.contains(&gid) {
                                target_gids.push(gid);
                            }
                        }
                    }
                }
                if !target_gids.is_empty() {
                    self.push_undo();
                    let mut ungrouped_ids = Vec::new();
                    for n in &mut self.doc.nodes {
                        if n.group_path
                            .get(depth)
                            .map(|g| target_gids.contains(g))
                            .unwrap_or(false)
                        {
                            n.group_path.remove(depth);
                            ungrouped_ids.push(n.id);
                        }
                    }
                    self.doc.prune_empty_or_singleton_groups();
                    self.validate_active_group();
                    if !ungrouped_ids.is_empty() {
                        self.selected_ids = ungrouped_ids;
                    }
                }
                self.scene_to_json().to_json_string()
            }

            "enter_group" => {
                let depth = self.active_group_depth();
                if let Some(gid) = req.get_u64("groupId") {
                    if self.doc.nodes.iter().any(|n| n.group_path.contains(&gid)) {
                        self.active_group_id = Some(gid);
                        self.selected_ids.retain(|id| {
                            self.doc
                                .nodes
                                .iter()
                                .find(|n| n.id == *id)
                                .map(|n| n.group_path.contains(&gid))
                                .unwrap_or(false)
                        });
                    }
                } else if let Some(node_id) = req.get_u64("nodeId") {
                    let target_gid = self
                        .doc
                        .nodes
                        .iter()
                        .find(|n| n.id == node_id)
                        .and_then(|n| n.group_path.get(depth).copied());
                    if let Some(gid) = target_gid {
                        self.active_group_id = Some(gid);
                        self.selected_ids = self.expand_ids_for_groups(&[node_id]);
                    }
                }
                self.scene_to_json().to_json_string()
            }

            "exit_group" => {
                if req.get_bool("toTop").unwrap_or(false) {
                    self.active_group_id = None;
                } else if let Some(ag) = self.active_group_id {
                    let parent = self.doc.nodes.iter().find_map(|n| {
                        let pos = n.group_path.iter().position(|&g| g == ag)?;
                        if pos > 0 {
                            Some(n.group_path[pos - 1])
                        } else {
                            None
                        }
                    });
                    self.active_group_id = parent;
                    // Select the group we just exited
                    let members: Vec<u64> = self
                        .doc
                        .nodes
                        .iter()
                        .filter(|n| n.visible && !n.locked && n.group_path.contains(&ag))
                        .map(|n| n.id)
                        .collect();
                    if !members.is_empty() {
                        self.selected_ids = members;
                    }
                }
                self.scene_to_json().to_json_string()
            }

            "set_group_props" => {
                if let Some(gid) = req.get_u64("groupId") {
                    self.push_undo();
                    if let Some(name) = req.get_str("name") {
                        self.doc.set_group_name(gid, name.to_string());
                    }
                    if let Some(vis) = req.get_bool("visible") {
                        for n in &mut self.doc.nodes {
                            if n.group_path.contains(&gid) {
                                n.visible = vis;
                            }
                        }
                    }
                    if let Some(lck) = req.get_bool("locked") {
                        for n in &mut self.doc.nodes {
                            if n.group_path.contains(&gid) {
                                n.locked = lck;
                            }
                        }
                    }
                }
                self.scene_to_json().to_json_string()
            }

            "hit_test" => {
                let x = req.get_f32("x").unwrap_or(0.0);
                let y = req.get_f32("y").unwrap_or(0.0);
                let tol = req.get_f32("tolerance").unwrap_or(6.0);
                let macros = self.macros();
                // Prefer nodes in active group scope first, then fall back to outside nodes
                let hit_id = self
                    .doc
                    .nodes
                    .iter()
                    .rev()
                    .find(|n| {
                        !n.locked
                            && self.node_in_active_scope(n)
                            && hit_test_node(n, x, y, tol, &macros)
                    })
                    .or_else(|| {
                        self.doc
                            .nodes
                            .iter()
                            .rev()
                            .find(|n| !n.locked && hit_test_node(n, x, y, tol, &macros))
                    })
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
                    if !n.visible || n.locked || !self.node_in_active_scope(n) {
                        continue;
                    }
                    let g = render_node_geometry(n, &macros);
                    if box_sel.intersects(node_world_bbox(n, &g)) {
                        ids.push(n.id);
                    }
                }
                self.selected_ids = self.expand_ids_for_groups(&ids);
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

            "snap_bbox" => {
                let min_x = req.get_f32("minX").unwrap_or(0.0);
                let min_y = req.get_f32("minY").unwrap_or(0.0);
                let max_x = req.get_f32("maxX").unwrap_or(0.0);
                let max_y = req.get_f32("maxY").unwrap_or(0.0);
                let thresh = req.get_f32("threshold").unwrap_or(8.0);
                let lock_x = req.get_bool("lockX").unwrap_or(false);
                let lock_y = req.get_bool("lockY").unwrap_or(false);
                let exclude: Vec<u64> = req
                    .get("excludeIds")
                    .and_then(|v| v.as_arr())
                    .map(|a| a.iter().filter_map(|i| i.as_u64()).collect())
                    .unwrap_or_else(|| self.selected_ids.clone());
                let macros = self.macros();
                let (dx, dy, guides) = compute_snap_bbox(
                    &self.doc,
                    BBox { min_x, min_y, max_x, max_y },
                    req.get_f32("baselineY"),
                    &[],
                    &exclude,
                    thresh,
                    lock_x,
                    lock_y,
                    &macros,
                );
                self.active_guides = guides;
                let mut res = JsonVal::obj();
                res.insert("ok", JsonVal::Bool(true));
                res.insert("dx", JsonVal::Num(dx as f64));
                res.insert("dy", JsonVal::Num(dy as f64));
                res.insert("guides", self.guides_to_json());
                res.to_json_string()
            }

            "move_selected_from_baseline" => {
                let raw_dx = req.get_f32("rawDx").unwrap_or(0.0);
                let raw_dy = req.get_f32("rawDy").unwrap_or(0.0);
                let thresh = req.get_f32("threshold").unwrap_or(8.0);
                let lock_x = req.get_bool("lockX").unwrap_or(false);
                let lock_y = req.get_bool("lockY").unwrap_or(false);
                let disable_snap = req.get_bool("disableSnap").unwrap_or(false);

                if self.transform_baseline.is_none() {
                    self.transform_baseline = Some(self.doc.clone());
                }
                let baseline = self.transform_baseline.clone().unwrap();
                let macros = self.macros();
                let sel = self.selected_ids.clone();

                let unlocked_sel: Vec<&Node> = baseline
                    .nodes
                    .iter()
                    .filter(|n| sel.contains(&n.id) && !n.locked)
                    .collect();

                if !unlocked_sel.is_empty() {
                    let cand_dx = if lock_x { 0.0 } else { raw_dx };
                    let cand_dy = if lock_y { 0.0 } else { raw_dy };

                    let mut combined: Option<BBox> = None;
                    for n in &unlocked_sel {
                        let g = render_node_geometry(n, &macros);
                        let wb = node_world_bbox(n, &g);
                        combined = Some(match combined {
                            Some(t) => t.union(wb),
                            None => wb,
                        });
                    }

                    let mut moving_baseline_y = None;
                    let mut moving_endpoints: Vec<(f32, f32)> = Vec::new();
                    if unlocked_sel.len() == 1 {
                        let n = unlocked_sel[0];
                        if n.rotation_deg.abs() < 1e-3 {
                            match &n.kind {
                                NodeKind::RichText { y, .. } => {
                                    let g = render_node_geometry(n, &macros);
                                    if let Some(ref tl) = g.text_layout {
                                        moving_baseline_y =
                                            Some(*y + tl.first_baseline_y + cand_dy);
                                    }
                                }
                                NodeKind::Line { x1, y1, x2, y2 }
                                | NodeKind::Spring { x1, y1, x2, y2, .. }
                                | NodeKind::Wave { x1, y1, x2, y2, .. } => {
                                    moving_endpoints.push((*x1 + cand_dx, *y1 + cand_dy));
                                    moving_endpoints.push((*x2 + cand_dx, *y2 + cand_dy));
                                }
                                _ => {}
                            }
                        }
                    }

                    let (snap_dx, snap_dy, guides) = if disable_snap {
                        (0.0, 0.0, Vec::new())
                    } else if let Some(base_bb) = combined {
                        let cand_bb = base_bb.translated(cand_dx, cand_dy);
                        compute_snap_bbox(
                            &baseline,
                            cand_bb,
                            moving_baseline_y,
                            &moving_endpoints,
                            &sel,
                            thresh,
                            lock_x,
                            lock_y,
                            &macros,
                        )
                    } else {
                        (0.0, 0.0, Vec::new())
                    };

                    let final_dx = cand_dx + snap_dx;
                    let final_dy = cand_dy + snap_dy;
                    self.active_guides = guides;

                    self.doc = baseline;
                    for node in &mut self.doc.nodes {
                        if sel.contains(&node.id) && !node.locked {
                            node.kind.translate(final_dx, final_dy);
                        }
                    }
                }
                self.scene_to_json().to_json_string()
            }

            "scale_selected_from_baseline" => {
                let orig_min_x = req.get_f32("origMinX").unwrap_or(0.0);
                let orig_min_y = req.get_f32("origMinY").unwrap_or(0.0);
                let orig_max_x = req.get_f32("origMaxX").unwrap_or(10.0);
                let orig_max_y = req.get_f32("origMaxY").unwrap_or(10.0);
                let nx = req.get_f32("x").unwrap_or(0.0);
                let ny = req.get_f32("y").unwrap_or(0.0);
                let nw = req.get_f32("w").unwrap_or(10.0).max(2.0);
                let nh = req.get_f32("h").unwrap_or(10.0).max(2.0);

                if self.transform_baseline.is_none() {
                    self.transform_baseline = Some(self.doc.clone());
                }
                let baseline = self.transform_baseline.clone().unwrap();
                let macros = self.macros();
                let sel = self.selected_ids.clone();
                let unlocked_ids: Vec<u64> = baseline
                    .nodes
                    .iter()
                    .filter(|n| sel.contains(&n.id) && !n.locked)
                    .map(|n| n.id)
                    .collect();

                if !unlocked_ids.is_empty() {
                    self.doc = baseline;
                    if unlocked_ids.len() == 1 {
                        let target_id = unlocked_ids[0];
                        if let Some(node) = self.doc.nodes.iter_mut().find(|n| n.id == target_id) {
                            let old_b = render_node_geometry(node, &macros).bbox;
                            if node.rotation_deg.abs() > 1e-3 {
                                // Keep opposite corner pinned in world space when resizing in local space
                                let (ocx, ocy) = old_b.center();
                                let ncx_local = nx + nw * 0.5;
                                let ncy_local = ny + nh * 0.5;
                                let ldx = ncx_local - ocx;
                                let ldy = ncy_local - ocy;
                                let rad = node.rotation_deg * PI / 180.0;
                                let wdx = ldx * rad.cos() - ldy * rad.sin();
                                let wdy = ldx * rad.sin() + ldy * rad.cos();
                                resize_node_to_bbox(
                                    node,
                                    nx + (wdx - ldx),
                                    ny + (wdy - ldy),
                                    nw,
                                    nh,
                                    &macros,
                                );
                            } else {
                                resize_node_to_bbox(node, nx, ny, nw, nh, &macros);
                            }
                        }
                    } else {
                        let orig_bb = BBox {
                            min_x: orig_min_x,
                            min_y: orig_min_y,
                            max_x: orig_max_x,
                            max_y: orig_max_y,
                        };
                        let new_bb = BBox {
                            min_x: nx,
                            min_y: ny,
                            max_x: nx + nw,
                            max_y: ny + nh,
                        };
                        for node in &mut self.doc.nodes {
                            if unlocked_ids.contains(&node.id) {
                                scale_node_in_group_bbox(node, orig_bb, new_bb, &macros);
                            }
                        }
                    }
                }
                self.scene_to_json().to_json_string()
            }

            "rotate_selected_from_baseline" => {
                let delta_deg = req.get_f32("deltaDeg").unwrap_or(0.0);
                let cx = req.get_f32("cx").unwrap_or(0.0);
                let cy = req.get_f32("cy").unwrap_or(0.0);

                if self.transform_baseline.is_none() {
                    self.transform_baseline = Some(self.doc.clone());
                }
                let baseline = self.transform_baseline.clone().unwrap();
                let macros = self.macros();
                let sel = self.selected_ids.clone();
                let unlocked_ids: Vec<u64> = baseline
                    .nodes
                    .iter()
                    .filter(|n| sel.contains(&n.id) && !n.locked)
                    .map(|n| n.id)
                    .collect();

                if !unlocked_ids.is_empty() {
                    self.doc = baseline;
                    if unlocked_ids.len() == 1 {
                        let target_id = unlocked_ids[0];
                        if let Some(node) = self.doc.nodes.iter_mut().find(|n| n.id == target_id) {
                            let is_two_point = matches!(
                                node.kind,
                                NodeKind::Line { .. }
                                    | NodeKind::Spring { .. }
                                    | NodeKind::Wave { .. }
                            );
                            if is_two_point && node.rotation_deg.abs() < 1e-3 {
                                rotate_node_around(node, cx, cy, delta_deg, &macros);
                            } else {
                                node.rotation_deg =
                                    normalize_angle_deg(node.rotation_deg + delta_deg);
                            }
                        }
                    } else {
                        for node in &mut self.doc.nodes {
                            if unlocked_ids.contains(&node.id) {
                                rotate_node_around(node, cx, cy, delta_deg, &macros);
                            }
                        }
                    }
                }
                self.scene_to_json().to_json_string()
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
                        if node.group_path.is_empty() && self.active_group_id.is_some() {
                            node.group_path = self.active_group_prefix();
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
                    self.doc.prune_empty_or_singleton_groups();
                    self.validate_active_group();
                    self.selected_ids.clear();
                }
                self.scene_to_json().to_json_string()
            }

            "duplicate_selected" => {
                if !self.selected_ids.is_empty() {
                    let offset_x = req.get_f32("offsetX").unwrap_or(18.0);
                    let offset_y = req.get_f32("offsetY").unwrap_or(18.0);
                    let begin_transform = req.get_bool("beginTransform").unwrap_or(false);
                    let depth = self.active_group_depth();

                    self.push_undo();
                    let sel = self.selected_ids.clone();
                    let clones: Vec<Node> = self
                        .doc
                        .nodes
                        .iter()
                        .filter(|n| sel.contains(&n.id))
                        .cloned()
                        .collect();

                    let mut gid_remap: BTreeMap<u64, u64> = BTreeMap::new();
                    let mut new_ids = Vec::new();
                    for mut c in clones {
                        let nid = self.doc.alloc_id();
                        c.id = nid;
                        c.name = format!("{} copy", c.name);
                        c.locked = false;
                        // Remap group IDs at or below active editing depth so duplicates form independent groups
                        for idx in depth..c.group_path.len() {
                            let old_g = c.group_path[idx];
                            let new_g = if let Some(&mapped) = gid_remap.get(&old_g) {
                                mapped
                            } else {
                                let fresh = self.doc.alloc_id();
                                if let Some(orig_name) =
                                    self.doc.get_group_name(old_g).map(|s| s.to_string())
                                {
                                    self.doc.set_group_name(fresh, format!("{orig_name} copy"));
                                }
                                gid_remap.insert(old_g, fresh);
                                fresh
                            };
                            c.group_path[idx] = new_g;
                        }
                        if offset_x.abs() > 1e-4 || offset_y.abs() > 1e-4 {
                            c.kind.translate(offset_x, offset_y);
                        }
                        self.doc.nodes.push(c);
                        new_ids.push(nid);
                    }
                    self.selected_ids = new_ids;
                    if begin_transform {
                        self.transform_baseline = Some(self.doc.clone());
                    }
                }
                self.scene_to_json().to_json_string()
            }

            "paste_nodes" => {
                let offset_x = req.get_f32("offsetX").unwrap_or(20.0);
                let offset_y = req.get_f32("offsetY").unwrap_or(20.0);
                if let Some(arr) = req.get("nodes").and_then(|v| v.as_arr()) {
                    let parsed: Vec<Node> = arr
                        .iter()
                        .filter_map(deserialize_node_from_roundtrip)
                        .collect();
                    if !parsed.is_empty() {
                        self.push_undo();
                        let prefix = self.active_group_prefix();
                        let mut gid_remap: BTreeMap<u64, u64> = BTreeMap::new();
                        let mut pasted_ids = Vec::new();
                        for mut n in parsed {
                            let nid = self.doc.alloc_id();
                            n.id = nid;
                            n.locked = false;
                            let mut remapped_path = prefix.clone();
                            for old_g in n.group_path {
                                let new_g = if let Some(&mapped) = gid_remap.get(&old_g) {
                                    mapped
                                } else {
                                    let fresh = self.doc.alloc_id();
                                    let orig_name = self
                                        .doc
                                        .get_group_name(old_g)
                                        .map(|s| format!("{s} copy"))
                                        .unwrap_or_else(|| format!("グループ {fresh}"));
                                    self.doc.set_group_name(fresh, orig_name);
                                    gid_remap.insert(old_g, fresh);
                                    fresh
                                };
                                remapped_path.push(new_g);
                            }
                            n.group_path = remapped_path;
                            n.kind.translate(offset_x, offset_y);
                            self.doc.nodes.push(n);
                            pasted_ids.push(nid);
                        }
                        self.doc.prune_empty_or_singleton_groups();
                        self.selected_ids = pasted_ids;
                    }
                }
                self.scene_to_json().to_json_string()
            }

            "reorder_selected" => {
                let dir = req.get_str("dir").unwrap_or("front");
                let sel: Vec<u64> = self
                    .doc
                    .nodes
                    .iter()
                    .filter(|n| self.selected_ids.contains(&n.id))
                    .map(|n| n.id)
                    .collect();
                if !sel.is_empty() {
                    self.push_undo();
                    match dir {
                        "front" => {
                            let mut moved = Vec::new();
                            let mut rest = Vec::new();
                            for n in self.doc.nodes.drain(..) {
                                if sel.contains(&n.id) {
                                    moved.push(n);
                                } else {
                                    rest.push(n);
                                }
                            }
                            rest.extend(moved);
                            self.doc.nodes = rest;
                        }
                        "back" => {
                            let mut moved = Vec::new();
                            let mut rest = Vec::new();
                            for n in self.doc.nodes.drain(..) {
                                if sel.contains(&n.id) {
                                    moved.push(n);
                                } else {
                                    rest.push(n);
                                }
                            }
                            moved.extend(rest);
                            self.doc.nodes = moved;
                        }
                        "forward" => {
                            for i in (0..self.doc.nodes.len().saturating_sub(1)).rev() {
                                if sel.contains(&self.doc.nodes[i].id)
                                    && !sel.contains(&self.doc.nodes[i + 1].id)
                                {
                                    self.doc.nodes.swap(i, i + 1);
                                }
                            }
                        }
                        "backward" => {
                            for i in 1..self.doc.nodes.len() {
                                if sel.contains(&self.doc.nodes[i].id)
                                    && !sel.contains(&self.doc.nodes[i - 1].id)
                                {
                                    self.doc.nodes.swap(i, i - 1);
                                }
                            }
                        }
                        _ => {}
                    }
                }
                self.scene_to_json().to_json_string()
            }

            "align_selected" => {
                let mode = req.get_str("mode").unwrap_or("left");
                if self.selected_ids.len() >= 2 {
                    let depth = self.active_group_depth();
                    let macros = self.macros();

                    // Group selected unlocked nodes by their top-level selection unit
                    // (a shared group at `depth`, or an individual node) so groups move rigidly!
                    let mut unit_order: Vec<u64> = Vec::new();
                    let mut unit_members: BTreeMap<u64, Vec<u64>> = BTreeMap::new();
                    let mut unit_bboxes: BTreeMap<u64, BBox> = BTreeMap::new();

                    for n in &self.doc.nodes {
                        if !self.selected_ids.contains(&n.id) || n.locked {
                            continue;
                        }
                        let g = render_node_geometry(n, &macros);
                        let wb = node_world_bbox(n, &g);
                        // Encode unit key: group IDs and node IDs share the same unique alloc_id() space!
                        let unit_key = n.group_path.get(depth).copied().unwrap_or(n.id);
                        if !unit_members.contains_key(&unit_key) {
                            unit_order.push(unit_key);
                        }
                        unit_members.entry(unit_key).or_default().push(n.id);
                        unit_bboxes
                            .entry(unit_key)
                            .and_modify(|b| *b = b.union(wb))
                            .or_insert(wb);
                    }

                    // If all selected nodes belong to a single group unit, align individual nodes inside it
                    // only if user is inside that group; otherwise if >= 2 units, align the units rigidly.
                    if unit_order.len() >= 2 {
                        self.push_undo();
                        let mut total: Option<BBox> = None;
                        for &key in &unit_order {
                            if let Some(&b) = unit_bboxes.get(&key) {
                                total = Some(match total {
                                    Some(t) => t.union(b),
                                    None => b,
                                });
                            }
                        }
                        if let Some(tb) = total {
                            for key in unit_order {
                                let b = unit_bboxes[&key];
                                let (dx, dy) = match mode {
                                    "left" => (tb.min_x - b.min_x, 0.0),
                                    "center_x" => (tb.center().0 - b.center().0, 0.0),
                                    "right" => (tb.max_x - b.max_x, 0.0),
                                    "top" => (0.0, tb.min_y - b.min_y),
                                    "center_y" => (0.0, tb.center().1 - b.center().1),
                                    "bottom" => (0.0, tb.max_y - b.max_y),
                                    _ => (0.0, 0.0),
                                };
                                if let Some(ids) = unit_members.get(&key) {
                                    for node in &mut self.doc.nodes {
                                        if ids.contains(&node.id) {
                                            node.kind.translate(dx, dy);
                                        }
                                    }
                                }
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

            "insert_path_node" => {
                let target_id = req.get_u64("id").unwrap_or(0);
                let seg_index = req.get_u64("segIndex").unwrap_or(0) as usize;
                let t = req.get_f32("t").unwrap_or(0.5).clamp(0.01, 0.99);
                let mut inserted_idx: Option<usize> = None;
                let can_insert = self.doc.nodes.iter().any(|n| {
                    n.id == target_id
                        && !n.locked
                        && matches!(&n.kind, NodeKind::Path { points, closed } if {
                            let segs = if *closed { points.len() } else { points.len().saturating_sub(1) };
                            points.len() >= 2 && seg_index < segs
                        })
                });
                if can_insert {
                    self.push_undo();
                    if let Some(node) = self.doc.nodes.iter_mut().find(|n| n.id == target_id) {
                        if let NodeKind::Path { points, closed } = &mut node.kind {
                            inserted_idx = Some(subdivide_bezier_segment(points, *closed, seg_index, t));
                        }
                    }
                }
                let mut out = self.scene_to_json();
                if let Some(idx) = inserted_idx {
                    out.insert("insertedIndex", JsonVal::Num(idx as f64));
                }
                out.to_json_string()
            }

            "insert_path_nodes_midpoints" => {
                let target_id = req.get_u64("id").unwrap_or(0);
                let indices = parse_usize_array(req.get("indices"));
                let mut inserted_indices: Vec<usize> = Vec::new();
                let segs_to_split = self.doc.nodes.iter().find(|n| n.id == target_id && !n.locked).and_then(|n| {
                    if let NodeKind::Path { points, closed } = &n.kind {
                        let segs = resolve_target_segments(points.len(), *closed, &indices);
                        if segs.is_empty() { None } else { Some(segs) }
                    } else {
                        None
                    }
                });
                if let Some(mut segs) = segs_to_split {
                    self.push_undo();
                    segs.sort_unstable();
                    segs.dedup();
                    if let Some(node) = self.doc.nodes.iter_mut().find(|n| n.id == target_id) {
                        if let NodeKind::Path { points, closed } = &mut node.kind {
                            // Split from highest segment index down so earlier indices stay valid
                            for &seg in segs.iter().rev() {
                                let ins = subdivide_bezier_segment(points, *closed, seg, 0.5);
                                inserted_indices.push(ins);
                            }
                            // Recompute final positions of inserted indices after lower splits
                            inserted_indices.reverse();
                            for (offset, idx) in inserted_indices.iter_mut().enumerate() {
                                *idx += offset;
                            }
                        }
                    }
                }
                let mut out = self.scene_to_json();
                out.insert(
                    "insertedIndices",
                    JsonVal::Arr(inserted_indices.into_iter().map(|i| JsonVal::Num(i as f64)).collect()),
                );
                out.to_json_string()
            }

            "delete_path_nodes" => {
                let target_id = req.get_u64("id").unwrap_or(0);
                let mut indices = parse_usize_array(req.get("indices"));
                indices.sort_unstable();
                indices.dedup();
                if !indices.is_empty() {
                    let can_delete = self.doc.nodes.iter().any(|n| {
                        n.id == target_id
                            && !n.locked
                            && matches!(&n.kind, NodeKind::Path { points, .. } if points.len() > 2)
                    });
                    if can_delete {
                        self.push_undo();
                        if let Some(node) = self.doc.nodes.iter_mut().find(|n| n.id == target_id) {
                            if let NodeKind::Path { points, closed } = &mut node.kind {
                                delete_bezier_nodes_preserving_curve(points, closed, &indices);
                            }
                        }
                    }
                }
                self.scene_to_json().to_json_string()
            }

            "set_path_node_mode" => {
                let target_id = req.get_u64("id").unwrap_or(0);
                let indices = parse_usize_array(req.get("indices"));
                let mode_str = req.get_str("mode").unwrap_or("smooth");
                let has_target = self.doc.nodes.iter().any(|n| {
                    n.id == target_id
                        && !n.locked
                        && matches!(&n.kind, NodeKind::Path { points, .. } if !points.is_empty())
                });
                if has_target {
                    self.push_undo();
                    if let Some(node) = self.doc.nodes.iter_mut().find(|n| n.id == target_id) {
                        if let NodeKind::Path { points, closed } = &mut node.kind {
                            let targets: Vec<usize> = if indices.is_empty() {
                                (0..points.len()).collect()
                            } else {
                                indices.into_iter().filter(|&i| i < points.len()).collect()
                            };
                            apply_bezier_node_mode(points, *closed, &targets, mode_str);
                        }
                    }
                }
                self.scene_to_json().to_json_string()
            }

            "convert_path_segments" => {
                let target_id = req.get_u64("id").unwrap_or(0);
                let indices = parse_usize_array(req.get("indices"));
                let to_curve = req.get_bool("toCurve").unwrap_or(false);
                let segs_opt = self.doc.nodes.iter().find(|n| n.id == target_id && !n.locked).and_then(|n| {
                    if let NodeKind::Path { points, closed } = &n.kind {
                        let segs = resolve_target_segments(points.len(), *closed, &indices);
                        if segs.is_empty() { None } else { Some(segs) }
                    } else {
                        None
                    }
                });
                if let Some(segs) = segs_opt {
                    self.push_undo();
                    if let Some(node) = self.doc.nodes.iter_mut().find(|n| n.id == target_id) {
                        if let NodeKind::Path { points, closed } = &mut node.kind {
                            let n = points.len();
                            for seg in segs {
                                let i0 = seg;
                                let i1 = if *closed { (seg + 1) % n } else { seg + 1 };
                                if i1 >= n {
                                    continue;
                                }
                                let (p0x, p0y) = (points[i0].x, points[i0].y);
                                let (p1x, p1y) = (points[i1].x, points[i1].y);
                                if to_curve {
                                    let out_len = (points[i0].out_x - p0x).hypot(points[i0].out_y - p0y);
                                    let in_len = (points[i1].in_x - p1x).hypot(points[i1].in_y - p1y);
                                    if out_len < 1.0 {
                                        points[i0].out_x = p0x + (p1x - p0x) / 3.0;
                                        points[i0].out_y = p0y + (p1y - p0y) / 3.0;
                                    }
                                    if in_len < 1.0 {
                                        points[i1].in_x = p0x + (p1x - p0x) * (2.0 / 3.0);
                                        points[i1].in_y = p0y + (p1y - p0y) * (2.0 / 3.0);
                                    }
                                } else {
                                    points[i0].out_x = p0x;
                                    points[i0].out_y = p0y;
                                    points[i0].mode = BezierNodeMode::Corner;
                                    points[i1].in_x = p1x;
                                    points[i1].in_y = p1y;
                                    points[i1].mode = BezierNodeMode::Corner;
                                }
                            }
                        }
                    }
                }
                self.scene_to_json().to_json_string()
            }

            "toggle_path_closed" => {
                let target_id = req.get_u64("id").unwrap_or(0);
                let ok = self.doc.nodes.iter().any(|n| {
                    n.id == target_id
                        && !n.locked
                        && matches!(&n.kind, NodeKind::Path { points, .. } if points.len() >= 2)
                });
                if ok {
                    self.push_undo();
                    if let Some(node) = self.doc.nodes.iter_mut().find(|n| n.id == target_id) {
                        if let NodeKind::Path { closed, .. } = &mut node.kind {
                            *closed = !*closed;
                        }
                    }
                }
                self.scene_to_json().to_json_string()
            }

            "reverse_path" => {
                let target_id = req.get_u64("id").unwrap_or(0);
                let ok = self.doc.nodes.iter().any(|n| {
                    n.id == target_id
                        && !n.locked
                        && matches!(&n.kind, NodeKind::Path { points, .. } if points.len() >= 2)
                });
                if ok {
                    self.push_undo();
                    if let Some(node) = self.doc.nodes.iter_mut().find(|n| n.id == target_id) {
                        if let NodeKind::Path { points, .. } = &mut node.kind {
                            points.reverse();
                            for p in points.iter_mut() {
                                std::mem::swap(&mut p.in_x, &mut p.out_x);
                                std::mem::swap(&mut p.in_y, &mut p.out_y);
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
                                group_path: self.active_group_prefix(),
                                visible: true,
                                locked: false,
                                rotation_deg: 0.0,
                                style: a.style.clone(),
                                kind: combined_kind,
                            });
                            self.doc.prune_empty_or_singleton_groups();
                            self.validate_active_group();
                            self.selected_ids = vec![nid];
                        }
                    }
                }
                self.scene_to_json().to_json_string()
            }

            "fit_canvas_to_content" => {
                let margin = req.get_f32("marginPx").unwrap_or(12.0).clamp(0.0, 200.0);
                let selected_only = req.get_bool("selectedOnly").unwrap_or(false);
                let macros = self.macros();
                let sel_slice = if selected_only && !self.selected_ids.is_empty() {
                    Some(self.selected_ids.as_slice())
                } else {
                    None
                };
                let active_f = self.active_fonts();
                if let Some(cb) =
                    compute_content_bbox(&self.doc, sel_slice, &macros, active_f.as_ref())
                {
                    self.push_undo();
                    let dx = -cb.min_x + margin;
                    let dy = -cb.min_y + margin;
                    for node in &mut self.doc.nodes {
                        node.kind.translate(dx, dy);
                    }
                    self.doc.width = (cb.width() + margin * 2.0).clamp(40.0, 8000.0);
                    self.doc.height = (cb.height() + margin * 2.0).clamp(40.0, 8000.0);
                }
                self.scene_to_json().to_json_string()
            }

            "export_svg" => {
                let opts = SvgExportOptions {
                    include_metadata: req.get_bool("includeMetadata").unwrap_or(true),
                    outline_text: req.get_bool("outlineText").unwrap_or(false),
                    crop_margin_px: req.get_f32("cropMarginPx"),
                    physical_mm: req.get_bool("physicalMm").unwrap_or(false),
                };
                let svg = export_svg_with_options(&self.doc, self.opt_fonts(), &opts);
                let mut res = JsonVal::obj();
                res.insert("ok", JsonVal::Bool(true));
                res.insert("svg", JsonVal::Str(svg));
                res.to_json_string()
            }

            "export_pdf" => {
                let opts = PdfExportOptions {
                    crop_margin_px: req.get_f32("cropMarginPx"),
                    pt_per_px: req.get_f32("ptPerPx").unwrap_or(0.75),
                };
                let pdf_bytes = export_vector_pdf_with_options(&self.doc, self.opt_fonts(), &opts);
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
                self.active_group_id = None;
                let new_ids = crate::presets::insert_component(&mut self.doc, preset, cx, cy);
                if !new_ids.is_empty() {
                    self.selected_ids = new_ids;
                }
                self.scene_to_json().to_json_string()
            }

            "insert_custom_component" => {
                let cx = req.get_f32("cx").unwrap_or(self.doc.width * 0.5);
                let cy = req.get_f32("cy").unwrap_or(self.doc.height * 0.5);
                let part_name = req.get_str("name").unwrap_or("マイパーツ").to_string();
                if let Some(arr) = req.get("nodes").and_then(|v| v.as_arr()) {
                    let mut parsed: Vec<Node> = arr
                        .iter()
                        .filter_map(deserialize_node_from_roundtrip)
                        .collect();
                    if !parsed.is_empty() {
                        let macros = self.macros();
                        let active_f = self.active_fonts();
                        let fonts_opt = active_f.as_ref();
                        // Compute combined bbox of saved nodes to center cleanly at (cx, cy)
                        let mut total: Option<BBox> = None;
                        for n in &parsed {
                            let g = render_node_geometry_with_fonts(n, &macros, fonts_opt);
                            let wb = node_world_bbox(n, &g);
                            total = Some(match total {
                                Some(t) => t.union(wb),
                                None => wb,
                            });
                        }
                        let (dx, dy) = if let Some(tb) = total {
                            let (ocx, ocy) = tb.center();
                            (cx - ocx, cy - ocy)
                        } else {
                            (0.0, 0.0)
                        };

                        self.push_undo();
                        self.active_group_id = None;

                        // Check if already wrapped in a single common outermost group
                        let already_single_group = parsed.len() >= 2
                            && parsed[0].group_path.first().is_some()
                            && parsed
                                .iter()
                                .all(|n| n.group_path.first() == parsed[0].group_path.first());
                        let wrapper_gid = if parsed.len() >= 2 && !already_single_group {
                            let g = self.doc.alloc_id();
                            self.doc.set_group_name(g, part_name.clone());
                            Some(g)
                        } else {
                            None
                        };

                        let mut gid_remap: BTreeMap<u64, u64> = BTreeMap::new();
                        let mut new_ids = Vec::with_capacity(parsed.len());
                        for n in &mut parsed {
                            let nid = self.doc.alloc_id();
                            n.id = nid;
                            n.locked = false;
                            n.visible = true;
                            let mut remapped = Vec::new();
                            if let Some(wg) = wrapper_gid {
                                remapped.push(wg);
                            }
                            for (gi, &old_g) in n.group_path.iter().enumerate() {
                                let new_g = if let Some(&mapped) = gid_remap.get(&old_g) {
                                    mapped
                                } else {
                                    let fresh = self.doc.alloc_id();
                                    let label = if gi == 0 && already_single_group {
                                        part_name.clone()
                                    } else {
                                        format!("グループ {fresh}")
                                    };
                                    self.doc.set_group_name(fresh, label);
                                    gid_remap.insert(old_g, fresh);
                                    fresh
                                };
                                remapped.push(new_g);
                            }
                            n.group_path = remapped;
                            n.kind.translate(dx, dy);
                            new_ids.push(nid);
                        }
                        self.doc.nodes.extend(parsed);
                        self.selected_ids = new_ids;
                    }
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
                        self.active_group_id = None;
                        self.transform_baseline = None;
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
                let active_f = self.active_fonts();
                let tl = layout_rich_text_with_fonts(src, fs, &macros, active_f.as_ref());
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
        root.insert(
            "activeGroupId",
            match self.active_group_id {
                Some(gid) => JsonVal::Num(gid as f64),
                None => JsonVal::Null,
            },
        );
        let mut gn_obj = JsonVal::obj();
        for (gid, name) in &self.doc.group_names {
            gn_obj.insert(&gid.to_string(), JsonVal::Str(name.clone()));
        }
        root.insert("groupNames", gn_obj);
        root.insert("guides", self.guides_to_json());

        let mut doc_o = JsonVal::obj();
        doc_o.insert("width", JsonVal::Num(self.doc.width as f64));
        doc_o.insert("height", JsonVal::Num(self.doc.height as f64));
        doc_o.insert("background", JsonVal::Str(self.doc.background.clone()));
        doc_o.insert("gridSize", JsonVal::Num(self.doc.grid_size as f64));
        doc_o.insert("showGrid", JsonVal::Bool(self.doc.show_grid));
        doc_o.insert("snapEnabled", JsonVal::Bool(self.doc.snap_enabled));
        doc_o.insert("latexPreamble", JsonVal::Str(self.doc.latex_preamble.clone()));
        doc_o.insert("mathFont", JsonVal::Str(self.doc.math_font.as_str().to_string()));
        root.insert("doc", doc_o);

        let mut nodes_arr = Vec::with_capacity(self.doc.nodes.len());
        let active_f = self.active_fonts();
        let fonts_opt = active_f.as_ref();
        for node in &self.doc.nodes {
            let mut no = serialize_node_for_roundtrip(node);
            let geom = render_node_geometry_with_fonts(node, &macros, fonts_opt);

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

            let wb = geom.bbox.rotated_aabb(node.rotation_deg);
            let mut wbbo = JsonVal::obj();
            wbbo.insert("minX", JsonVal::Num(wb.min_x as f64));
            wbbo.insert("minY", JsonVal::Num(wb.min_y as f64));
            wbbo.insert("maxX", JsonVal::Num(wb.max_x as f64));
            wbbo.insert("maxY", JsonVal::Num(wb.max_y as f64));
            ro.insert("worldBbox", wbbo);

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
        doc.math_font = self.doc.math_font;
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
                        curve: 0.0,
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
                        curve: 0.0,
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
                    coils: 8, amplitude: 18.0, lead: 20.0, helical: false, curve: 0.0,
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
        group_path: Vec::new(),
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
            curve,
        } => {
            if let Some(v) = patch.get_f32("x1") { *x1 = v; }
            if let Some(v) = patch.get_f32("y1") { *y1 = v; }
            if let Some(v) = patch.get_f32("x2") { *x2 = v; }
            if let Some(v) = patch.get_f32("y2") { *y2 = v; }
            if let Some(v) = patch.get_u64("coils") { *coils = (v as u32).clamp(1, 64); }
            if let Some(v) = patch.get_f32("amplitude") { *amplitude = v.clamp(2.0, 120.0); }
            if let Some(v) = patch.get_f32("lead") { *lead = v.clamp(0.0, 120.0); }
            if let Some(b) = patch.get_bool("helical") { *helical = b; }
            if let Some(v) = patch.get_f32("curve") { *curve = v.clamp(-400.0, 400.0); }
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
            if let Some(v) = patch.get_f32("x1") { *x1 = v; }
            if let Some(v) = patch.get_f32("y1") { *y1 = v; }
            if let Some(v) = patch.get_f32("x2") { *x2 = v; }
            if let Some(v) = patch.get_f32("y2") { *y2 = v; }
            if let Some(v) = patch.get_f32("wavelengths") { *wavelengths = v.clamp(0.5, 64.0); }
            if let Some(v) = patch.get_f32("amplitude") { *amplitude = v.clamp(1.0, 120.0); }
            if let Some(v) = patch.get_f32("curve") { *curve = v.clamp(-400.0, 400.0); }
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

fn normalize_angle_deg(deg: f32) -> f32 {
    let mut a = deg % 360.0;
    if a > 180.0 {
        a -= 360.0;
    } else if a <= -180.0 {
        a += 360.0;
    }
    if a.abs() < 1e-3 {
        0.0
    } else {
        a
    }
}

fn rotate_pt(px: f32, py: f32, cx: f32, cy: f32, rad: f32) -> (f32, f32) {
    let c = rad.cos();
    let s = rad.sin();
    let dx = px - cx;
    let dy = py - cy;
    (cx + dx * c - dy * s, cy + dx * s + dy * c)
}

fn rotate_node_around(node: &mut Node, cx: f32, cy: f32, delta_deg: f32, macros: &MacroTable) {
    let rad = delta_deg * PI / 180.0;
    if node.rotation_deg.abs() < 1e-3 {
        match &mut node.kind {
            NodeKind::Line { x1, y1, x2, y2 }
            | NodeKind::Spring { x1, y1, x2, y2, .. }
            | NodeKind::Wave { x1, y1, x2, y2, .. } => {
                let (nx1, ny1) = rotate_pt(*x1, *y1, cx, cy, rad);
                let (nx2, ny2) = rotate_pt(*x2, *y2, cx, cy, rad);
                *x1 = nx1;
                *y1 = ny1;
                *x2 = nx2;
                *y2 = ny2;
                return;
            }
            NodeKind::Path { points, .. } => {
                for p in points {
                    let (ax, ay) = rotate_pt(p.x, p.y, cx, cy, rad);
                    let (ix, iy) = rotate_pt(p.in_x, p.in_y, cx, cy, rad);
                    let (ox, oy) = rotate_pt(p.out_x, p.out_y, cx, cy, rad);
                    p.x = ax;
                    p.y = ay;
                    p.in_x = ix;
                    p.in_y = iy;
                    p.out_x = ox;
                    p.out_y = oy;
                }
                return;
            }
            _ => {}
        }
    }

    let geom = render_node_geometry(node, macros);
    let (ncx, ncy) = geom.bbox.center();
    let (rcx, rcy) = rotate_pt(ncx, ncy, cx, cy, rad);
    node.kind.translate(rcx - ncx, rcy - ncy);
    node.rotation_deg = normalize_angle_deg(node.rotation_deg + delta_deg);
}

fn scale_node_in_group_bbox(node: &mut Node, orig_bb: BBox, new_bb: BBox, macros: &MacroTable) {
    let ow = orig_bb.width().max(1.0);
    let oh = orig_bb.height().max(1.0);
    let nw = new_bb.width().max(2.0);
    let nh = new_bb.height().max(2.0);
    let sx = nw / ow;
    let sy = nh / oh;
    let s_avg = (sx + sy) * 0.5;
    let map_pt = |px: f32, py: f32| -> (f32, f32) {
        (
            new_bb.min_x + ((px - orig_bb.min_x) / ow) * nw,
            new_bb.min_y + ((py - orig_bb.min_y) / oh) * nh,
        )
    };

    let old_b = render_node_geometry(node, macros).bbox;
    match &mut node.kind {
        NodeKind::Rect { x, y, w, h, rx } => {
            if node.rotation_deg.abs() > 1e-3 {
                let ocx = *x + *w * 0.5;
                let ocy = *y + *h * 0.5;
                let (ncx, ncy) = map_pt(ocx, ocy);
                *w = (*w * s_avg).max(2.0);
                *h = (*h * s_avg).max(2.0);
                *rx = (*rx * s_avg).max(0.0);
                *x = ncx - *w * 0.5;
                *y = ncy - *h * 0.5;
            } else {
                let (nx, ny) = map_pt(*x, *y);
                *x = nx;
                *y = ny;
                *w = (*w * sx).max(2.0);
                *h = (*h * sy).max(2.0);
                *rx = (*rx * sx.min(sy)).max(0.0);
            }
        }
        NodeKind::Ellipse { cx, cy, rx, ry } => {
            let (ncx, ncy) = map_pt(*cx, *cy);
            *cx = ncx;
            *cy = ncy;
            if node.rotation_deg.abs() > 1e-3 {
                *rx = (*rx * s_avg).max(1.0);
                *ry = (*ry * s_avg).max(1.0);
            } else {
                *rx = (*rx * sx).max(1.0);
                *ry = (*ry * sy).max(1.0);
            }
        }
        NodeKind::Arc { cx, cy, r, .. } => {
            let (ncx, ncy) = map_pt(*cx, *cy);
            *cx = ncx;
            *cy = ncy;
            *r = (*r * s_avg).max(1.0);
        }
        NodeKind::Line { x1, y1, x2, y2 } => {
            let (nx1, ny1) = map_pt(*x1, *y1);
            let (nx2, ny2) = map_pt(*x2, *y2);
            *x1 = nx1;
            *y1 = ny1;
            *x2 = nx2;
            *y2 = ny2;
        }
        NodeKind::Spring { x1, y1, x2, y2, curve, .. }
        | NodeKind::Wave { x1, y1, x2, y2, curve, .. } => {
            let (nx1, ny1) = map_pt(*x1, *y1);
            let (nx2, ny2) = map_pt(*x2, *y2);
            *x1 = nx1;
            *y1 = ny1;
            *x2 = nx2;
            *y2 = ny2;
            *curve *= s_avg;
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
        NodeKind::RichText {
            x, y, font_size, ..
        } => {
            let (ocx, ocy) = old_b.center();
            let (ncx, ncy) = map_pt(ocx, ocy);
            let new_fs = (*font_size * s_avg).clamp(8.0, 160.0);
            let scale_actual = new_fs / (*font_size).max(1.0);
            let new_w = old_b.width() * scale_actual;
            let new_h = old_b.height() * scale_actual;
            *x = ncx - new_w * 0.5;
            *y = ncy - new_h * 0.5;
            *font_size = new_fs;
        }
    }
}

fn parse_usize_array(val: Option<&JsonVal>) -> Vec<usize> {
    val.and_then(|v| v.as_arr())
        .map(|arr| {
            arr.iter()
                .filter_map(|x| x.as_u64().map(|u| u as usize))
                .collect()
        })
        .unwrap_or_default()
}

/// Resolves which Bezier segments to operate on given selected vertex indices.
/// - If 2+ consecutive vertices are selected, operates on every segment connecting two selected vertices.
/// - If 1 vertex is selected (or no consecutive pair), operates on the segment starting at the first selected vertex (or ending at it if it's the last vertex of an open path).
/// - If no vertices are selected, operates on all segments.
fn resolve_target_segments(len: usize, closed: bool, indices: &[usize]) -> Vec<usize> {
    if len < 2 {
        return Vec::new();
    }
    let seg_count = if closed { len } else { len - 1 };
    if indices.is_empty() {
        return (0..seg_count).collect();
    }
    let mut selected = vec![false; len];
    for &i in indices {
        if i < len {
            selected[i] = true;
        }
    }
    let mut pairs = Vec::new();
    for seg in 0..seg_count {
        let next = (seg + 1) % len;
        if selected[seg] && selected[next] {
            pairs.push(seg);
        }
    }
    if !pairs.is_empty() {
        return pairs;
    }
    // Single selected vertex (or non-adjacent selection): pick outgoing segment of first selected vertex
    if let Some(&first) = indices.iter().find(|&&i| i < len) {
        if first < seg_count {
            return vec![first];
        } else if seg_count > 0 {
            return vec![seg_count - 1];
        }
    }
    Vec::new()
}

/// Exact de Casteljau cubic Bezier subdivision at parameter `t`, preserving curve geometry identically.
fn subdivide_bezier_segment(
    points: &mut Vec<BezierPoint>,
    closed: bool,
    seg_index: usize,
    t: f32,
) -> usize {
    let n = points.len();
    let i0 = seg_index;
    let i1 = if closed { (seg_index + 1) % n } else { seg_index + 1 };
    let p0 = points[i0].clone();
    let p1 = points[i1].clone();

    let lerp = |a: (f32, f32), b: (f32, f32), u: f32| -> (f32, f32) {
        (a.0 + (b.0 - a.0) * u, a.1 + (b.1 - a.1) * u)
    };

    let a0 = (p0.x, p0.y);
    let a1 = (p0.out_x, p0.out_y);
    let a2 = (p1.in_x, p1.in_y);
    let a3 = (p1.x, p1.y);

    let is_straight = (a1.0 - a0.0).hypot(a1.1 - a0.1) < 0.5
        && (a2.0 - a3.0).hypot(a2.1 - a3.1) < 0.5;

    let q0 = lerp(a0, a1, t);
    let q1 = lerp(a1, a2, t);
    let q2 = lerp(a2, a3, t);
    let r0 = lerp(q0, q1, t);
    let r1 = lerp(q1, q2, t);
    let s = lerp(r0, r1, t);

    let new_pt = if is_straight {
        BezierPoint::corner(s.0, s.1)
    } else {
        points[i0].out_x = q0.0;
        points[i0].out_y = q0.1;
        points[i1].in_x = q2.0;
        points[i1].in_y = q2.1;
        BezierPoint {
            x: s.0,
            y: s.1,
            in_x: r0.0,
            in_y: r0.1,
            out_x: r1.0,
            out_y: r1.1,
            mode: BezierNodeMode::Smooth,
        }
    };

    let insert_at = i0 + 1;
    points.insert(insert_at, new_pt);
    insert_at
}

/// Deletes selected Bezier vertices while preserving surrounding curve shape via inverse de Casteljau scaling.
fn delete_bezier_nodes_preserving_curve(
    points: &mut Vec<BezierPoint>,
    closed: &mut bool,
    sorted_indices: &[usize],
) {
    // Delete from back to front so indices remain valid; always keep at least 2 points
    for &idx in sorted_indices.iter().rev() {
        if points.len() <= 2 || idx >= points.len() {
            continue;
        }
        let n = points.len();
        let has_prev = *closed || idx > 0;
        let has_next = *closed || idx + 1 < n;
        if has_prev && has_next {
            let prev_i = if idx == 0 { n - 1 } else { idx - 1 };
            let next_i = (idx + 1) % n;
            if prev_i != next_i {
                let p_prev = points[prev_i].clone();
                let p_mid = points[idx].clone();
                let p_next = points[next_i].clone();
                let d1 = (p_mid.x - p_prev.x).hypot(p_mid.y - p_prev.y);
                let d2 = (p_next.x - p_mid.x).hypot(p_next.y - p_mid.y);
                let d_span = (p_next.x - p_prev.x).hypot(p_next.y - p_prev.y);
                let mid_has_handles = (p_mid.in_x - p_mid.x).hypot(p_mid.in_y - p_mid.y) > 0.5
                    || (p_mid.out_x - p_mid.x).hypot(p_mid.out_y - p_mid.y) > 0.5;
                if mid_has_handles && d1 + d2 > 1.0 && d_span > 1.0 {
                    let t = (d1 / (d1 + d2)).clamp(0.12, 0.88);
                    let max_h = d_span * 0.85;
                    let ox = (p_prev.out_x - p_prev.x) / t;
                    let oy = (p_prev.out_y - p_prev.y) / t;
                    let olen = ox.hypot(oy);
                    if olen > 0.5 {
                        let k = (olen.min(max_h)) / olen;
                        points[prev_i].out_x = p_prev.x + ox * k;
                        points[prev_i].out_y = p_prev.y + oy * k;
                    }
                    let ix = (p_next.in_x - p_next.x) / (1.0 - t);
                    let iy = (p_next.in_y - p_next.y) / (1.0 - t);
                    let ilen = ix.hypot(iy);
                    if ilen > 0.5 {
                        let k = (ilen.min(max_h)) / ilen;
                        points[next_i].in_x = p_next.x + ix * k;
                        points[next_i].in_y = p_next.y + iy * k;
                    }
                }
            }
        }
        points.remove(idx);
    }
    if *closed && points.len() < 3 {
        *closed = false;
    }
}

/// Applies Inkscape-style vertex modes (`sharp`, `corner`, `smooth`, `symmetric`, `auto`) to target vertices.
fn apply_bezier_node_mode(
    points: &mut [BezierPoint],
    closed: bool,
    targets: &[usize],
    mode_str: &str,
) {
    let n = points.len();
    if n == 0 {
        return;
    }
    let snapshot = points.to_vec();

    for &idx in targets {
        if idx >= n {
            continue;
        }
        let p = &mut points[idx];
        match mode_str {
            "sharp" => {
                p.mode = BezierNodeMode::Corner;
                p.in_x = p.x;
                p.in_y = p.y;
                p.out_x = p.x;
                p.out_y = p.y;
            }
            "corner" => {
                p.mode = BezierNodeMode::Corner;
            }
            "smooth" | "symmetric" | "auto" => {
                let prev_pt = if idx > 0 {
                    Some(&snapshot[idx - 1])
                } else if closed && n > 1 {
                    Some(&snapshot[n - 1])
                } else {
                    None
                };
                let next_pt = if idx + 1 < n {
                    Some(&snapshot[idx + 1])
                } else if closed && n > 1 {
                    Some(&snapshot[0])
                } else {
                    None
                };

                let d_prev = prev_pt
                    .map(|q| (p.x - q.x).hypot(p.y - q.y))
                    .unwrap_or(0.0);
                let d_next = next_pt
                    .map(|q| (q.x - p.x).hypot(q.y - p.y))
                    .unwrap_or(0.0);

                // Compute Catmull-Rom chord tangent direction from neighbors
                let auto_dir = match (prev_pt, next_pt) {
                    (Some(a), Some(b)) => {
                        let dx = b.x - a.x;
                        let dy = b.y - a.y;
                        let l = dx.hypot(dy);
                        if l > 1e-3 {
                            (dx / l, dy / l)
                        } else {
                            (1.0, 0.0)
                        }
                    }
                    (None, Some(b)) => {
                        let dx = b.x - p.x;
                        let dy = b.y - p.y;
                        let l = dx.hypot(dy);
                        if l > 1e-3 { (dx / l, dy / l) } else { (1.0, 0.0) }
                    }
                    (Some(a), None) => {
                        let dx = p.x - a.x;
                        let dy = p.y - a.y;
                        let l = dx.hypot(dy);
                        if l > 1e-3 { (dx / l, dy / l) } else { (1.0, 0.0) }
                    }
                    (None, None) => (1.0, 0.0),
                };

                let in_dx = p.in_x - p.x;
                let in_dy = p.in_y - p.y;
                let out_dx = p.out_x - p.x;
                let out_dy = p.out_y - p.y;
                let in_len = in_dx.hypot(in_dy);
                let out_len = out_dx.hypot(out_dy);

                if mode_str == "auto" {
                    p.mode = BezierNodeMode::Smooth;
                    let len_in = if prev_pt.is_some() { (d_prev * 0.30).max(6.0) } else { 0.0 };
                    let len_out = if next_pt.is_some() { (d_next * 0.30).max(6.0) } else { 0.0 };
                    p.in_x = p.x - auto_dir.0 * len_in;
                    p.in_y = p.y - auto_dir.1 * len_in;
                    p.out_x = p.x + auto_dir.0 * len_out;
                    p.out_y = p.y + auto_dir.1 * len_out;
                    continue;
                }

                // Determine smooth tangent direction: preserve existing handle direction if available
                let dir = if in_len > 1.0 && out_len > 1.0 {
                    let tx = (out_dx / out_len) - (in_dx / in_len);
                    let ty = (out_dy / out_len) - (in_dy / in_len);
                    let tl = tx.hypot(ty);
                    if tl > 1e-3 {
                        (tx / tl, ty / tl)
                    } else {
                        auto_dir
                    }
                } else if out_len > 1.0 {
                    (out_dx / out_len, out_dy / out_len)
                } else if in_len > 1.0 {
                    (-in_dx / in_len, -in_dy / in_len)
                } else {
                    auto_dir
                };

                if mode_str == "symmetric" {
                    p.mode = BezierNodeMode::Symmetric;
                    let sym_len = if in_len > 1.0 && out_len > 1.0 {
                        (in_len + out_len) * 0.5
                    } else if in_len > 1.0 {
                        in_len
                    } else if out_len > 1.0 {
                        out_len
                    } else {
                        let base = match (prev_pt.is_some(), next_pt.is_some()) {
                            (true, true) => d_prev.min(d_next) * 0.30,
                            (true, false) => d_prev * 0.30,
                            (false, true) => d_next * 0.30,
                            (false, false) => 28.0,
                        };
                        base.clamp(10.0, 90.0)
                    };
                    p.in_x = p.x - dir.0 * sym_len;
                    p.in_y = p.y - dir.1 * sym_len;
                    p.out_x = p.x + dir.0 * sym_len;
                    p.out_y = p.y + dir.1 * sym_len;
                } else {
                    // "smooth"
                    p.mode = BezierNodeMode::Smooth;
                    let new_in = if in_len > 1.0 {
                        in_len
                    } else if prev_pt.is_some() {
                        (d_prev * 0.30).clamp(8.0, 90.0)
                    } else {
                        0.0
                    };
                    let new_out = if out_len > 1.0 {
                        out_len
                    } else if next_pt.is_some() {
                        (d_next * 0.30).clamp(8.0, 90.0)
                    } else {
                        0.0
                    };
                    p.in_x = p.x - dir.0 * new_in;
                    p.in_y = p.y - dir.1 * new_in;
                    p.out_x = p.x + dir.0 * new_out;
                    p.out_y = p.y + dir.1 * new_out;
                }
            }
            _ => {}
        }
    }
}
