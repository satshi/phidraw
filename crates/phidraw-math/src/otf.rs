use std::sync::Arc;

use crate::layout::{FontRole, PositionedGlyph};

#[derive(Clone, Debug)]
pub struct VertVariant {
    pub gid: u16,
    pub advance: u16,
}

#[derive(Clone, Debug)]
pub struct GlyphAssemblyPart {
    pub gid: u16,
    pub start_connector: u16,
    pub end_connector: u16,
    pub full_advance: u16,
    pub is_extender: bool,
}

#[derive(Clone, Debug)]
pub struct VertConstruction {
    pub variants: Vec<VertVariant>,
    pub assembly_parts: Vec<GlyphAssemblyPart>,
    pub assembly_italic_corr: i16,
}

#[derive(Clone, Debug)]
pub struct MathGlyphRender {
    pub paths: Vec<String>,
    pub width: f32,
    pub ascent: f32,
    pub descent: f32,
    pub top_y: f32,
    pub bottom_y: f32,
    pub right_x: f32,
    pub italic_corr: f32,
}

#[derive(Clone)]
enum OutlineBackend {
    Cff {
        cff_offset: usize,
        charstrings: CffIndex,
        global_subrs: CffIndex,
        default_local_subrs: Option<CffIndex>,
        fd_local_subrs: Vec<Option<CffIndex>>,
        fd_select_offset: Option<usize>,
    },
    TrueType {
        glyf_offset: usize,
        loca_offset: usize,
        index_to_loc_format: i16,
        num_glyphs: usize,
    },
}

/// Parsed OpenType font (supports both CFF 1.0 `.otf`/`.ttc` and TrueType `glyf`/`loca` `.ttf`/`.ttc`).
/// Extracts exact glyph advance widths (`hmtx`), OpenType `MATH` table variants/assemblies,
/// and cubic Bézier vector outlines with zero external dependencies.
#[derive(Clone)]
pub struct OtfFont {
    data: Vec<u8>,
    units_per_em: f32,
    num_h_metrics: usize,
    hmtx_offset: usize,
    cmap_f12_offset: Option<usize>,
    cmap_f4_offset: Option<usize>,
    outline: OutlineBackend,
    math_axis_em: f32,
    math_accent_base_height_em: f32,
    math_overbar_gap_em: f32,
    math_overbar_rule_em: f32,
    math_underbar_gap_em: f32,
    math_underbar_rule_em: f32,
    math_display_op_min_height: u16,
    math_min_connector_overlap: u16,
    math_radical_rule_em: f32,
    math_italic_corr: Vec<(u16, i16)>,
    math_top_accent: Vec<(u16, i16)>,
    math_vert_variants: Vec<(u16, VertConstruction)>,
    math_horiz_variants: Vec<(u16, VertConstruction)>,
}

#[derive(Clone, Copy, Debug)]
struct CffIndex {
    count: usize,
    off_size: usize,
    offsets_start: usize,
    data_start: usize,
    end: usize,
}

impl CffIndex {
    fn parse(buf: &[u8], start: usize) -> Option<Self> {
        if start + 2 > buf.len() {
            return None;
        }
        let count = read_u16(buf, start)? as usize;
        if count == 0 {
            return Some(Self {
                count: 0,
                off_size: 0,
                offsets_start: start + 2,
                data_start: start + 2,
                end: start + 2,
            });
        }
        if start + 3 > buf.len() {
            return None;
        }
        let off_size = buf[start + 2] as usize;
        if !(1..=4).contains(&off_size) {
            return None;
        }
        let offsets_start = start + 3;
        let data_start = offsets_start + (count + 1) * off_size;
        if data_start > buf.len() {
            return None;
        }
        let last_off = read_offset(buf, offsets_start + count * off_size, off_size)?;
        let end = data_start.checked_add(last_off.saturating_sub(1))?;
        if end > buf.len() {
            return None;
        }
        Some(Self {
            count,
            off_size,
            offsets_start,
            data_start,
            end,
        })
    }

    fn get<'a>(&self, buf: &'a [u8], idx: usize) -> Option<&'a [u8]> {
        if idx >= self.count {
            return None;
        }
        let o0 = read_offset(buf, self.offsets_start + idx * self.off_size, self.off_size)?;
        let o1 = read_offset(
            buf,
            self.offsets_start + (idx + 1) * self.off_size,
            self.off_size,
        )?;
        if o0 == 0 || o1 < o0 {
            return None;
        }
        let s = self.data_start + (o0 - 1);
        let e = self.data_start + (o1 - 1);
        buf.get(s..e)
    }

    fn subr_bias(&self) -> i32 {
        if self.count < 1240 {
            107
        } else if self.count < 33900 {
            1131
        } else {
            32768
        }
    }
}

impl OtfFont {
    pub fn from_bytes(data: Vec<u8>) -> Option<Self> {
        Self::from_bytes_selecting(data, &[])
    }

    /// Parses a single `.otf`/`.ttf` or `.ttc` collection, picking the face that covers the most
    /// characters in `prefer_chars` (short-circuiting on a full match).
    pub fn from_bytes_prefer_chars(data: Vec<u8>, prefer_chars: &[char]) -> Option<Self> {
        Self::from_bytes_selecting(data, prefer_chars)
    }

    fn from_bytes_selecting(data: Vec<u8>, prefer_chars: &[char]) -> Option<Self> {
        if data.len() < 16 {
            return None;
        }
        if &data[0..4] == b"ttcf" {
            let num_fonts = (read_u32(&data, 8)? as usize).min(16);
            let mut best_font: Option<Self> = None;
            let mut best_score = 0usize;
            for face_idx in 0..num_fonts {
                if let Some(font) = Self::parse_face_borrowed(&data, face_idx) {
                    if prefer_chars.is_empty() {
                        return Some(font);
                    }
                    let score = prefer_chars
                        .iter()
                        .filter(|&&ch| font.glyph_id(ch).is_some())
                        .count();
                    if score == prefer_chars.len() {
                        return Some(font);
                    }
                    if best_font.is_none() || score > best_score {
                        best_score = score;
                        best_font = Some(font);
                    }
                }
            }
            return best_font;
        }
        Self::from_bytes_with_face(data, 0)
    }

    fn parse_face_borrowed(data: &[u8], face_index: usize) -> Option<Self> {
        Self::from_bytes_with_face(data.to_vec(), face_index)
    }

    pub fn from_bytes_with_face(data: Vec<u8>, face_index: usize) -> Option<Self> {
        if data.len() < 16 {
            return None;
        }
        let sfnt_offset = if &data[0..4] == b"ttcf" {
            let num_fonts = read_u32(&data, 8)? as usize;
            if face_index >= num_fonts {
                return None;
            }
            read_u32(&data, 12 + face_index * 4)? as usize
        } else {
            0
        };

        let num_tables = read_u16(&data, sfnt_offset + 4)? as usize;
        let mut head_off = None;
        let mut hhea_off = None;
        let mut hmtx_off = None;
        let mut cmap_off = None;
        let mut cff_off = None;
        let mut glyf_off = None;
        let mut loca_off = None;
        let mut maxp_off = None;
        let mut math_off = None;

        for i in 0..num_tables {
            let rec = sfnt_offset + 12 + i * 16;
            if rec + 16 > data.len() {
                break;
            }
            let tag = &data[rec..rec + 4];
            let toff = read_u32(&data, rec + 8)? as usize;
            match tag {
                b"head" => head_off = Some(toff),
                b"hhea" => hhea_off = Some(toff),
                b"hmtx" => hmtx_off = Some(toff),
                b"cmap" => cmap_off = Some(toff),
                b"CFF " => cff_off = Some(toff),
                b"glyf" => glyf_off = Some(toff),
                b"loca" => loca_off = Some(toff),
                b"maxp" => maxp_off = Some(toff),
                b"MATH" => math_off = Some(toff),
                _ => {}
            }
        }

        let head_off = head_off?;
        let hhea_off = hhea_off?;
        let hmtx_offset = hmtx_off?;
        let cmap_off = cmap_off?;

        let units_per_em = (read_u16(&data, head_off + 18)? as f32).max(1.0);
        let index_to_loc_format = read_i16(&data, head_off + 50).unwrap_or(0);
        let num_h_metrics = read_u16(&data, hhea_off + 34)? as usize;

        // Locate Unicode cmap format 12 (preferred, full Unicode) and format 4 (BMP)
        let cmap_count = read_u16(&data, cmap_off + 2)? as usize;
        let mut cmap_f12_offset = None;
        let mut cmap_f4_offset = None;
        for i in 0..cmap_count {
            let rec = cmap_off + 4 + i * 8;
            if rec + 8 > data.len() {
                break;
            }
            let pid = read_u16(&data, rec)?;
            let eid = read_u16(&data, rec + 2)?;
            let sub = cmap_off + read_u32(&data, rec + 4)? as usize;
            let fmt = read_u16(&data, sub)?;
            if fmt == 12 && ((pid == 3 && eid == 10) || (pid == 0 && eid == 4)) {
                cmap_f12_offset = Some(sub);
            } else if fmt == 4 && ((pid == 3 && eid == 1) || (pid == 0 && eid == 3)) {
                if cmap_f4_offset.is_none() || pid == 3 {
                    cmap_f4_offset = Some(sub);
                }
            }
        }

        // Choose CFF 1.0 outline backend when present; otherwise parse TrueType `glyf` + `loca`
        let outline = if let Some(cff_offset) = cff_off {
            if cff_offset + 4 > data.len() || data[cff_offset] != 1 {
                return None;
            }
            let hdr_size = data[cff_offset + 2] as usize;
            let name_idx = CffIndex::parse(&data, cff_offset + hdr_size)?;
            let top_dict_idx = CffIndex::parse(&data, name_idx.end)?;
            let string_idx = CffIndex::parse(&data, top_dict_idx.end)?;
            let global_subrs = CffIndex::parse(&data, string_idx.end)?;

            let top_dict_bytes = top_dict_idx.get(&data, 0)?;
            let top_dict = parse_cff_dict(top_dict_bytes);

            let cs_rel = top_dict.charstrings_offset?;
            let charstrings = CffIndex::parse(&data, cff_offset + cs_rel)?;

            let default_local_subrs = if let Some((priv_size, priv_rel)) = top_dict.private {
                parse_private_subrs(&data, cff_offset + priv_rel, priv_size)
            } else {
                None
            };

            let mut fd_local_subrs = Vec::new();
            if let Some(fda_rel) = top_dict.fd_array_offset {
                if let Some(fda_idx) = CffIndex::parse(&data, cff_offset + fda_rel) {
                    for i in 0..fda_idx.count {
                        let subrs = fda_idx.get(&data, i).and_then(|bytes| {
                            let d = parse_cff_dict(bytes);
                            let (ps, po) = d.private?;
                            parse_private_subrs(&data, cff_offset + po, ps)
                        });
                        fd_local_subrs.push(subrs);
                    }
                }
            }
            let fd_select_offset = top_dict.fd_select_offset.map(|rel| cff_offset + rel);

            OutlineBackend::Cff {
                cff_offset,
                charstrings,
                global_subrs,
                default_local_subrs,
                fd_local_subrs,
                fd_select_offset,
            }
        } else if let (Some(glyf_offset), Some(loca_offset), Some(maxp_off)) =
            (glyf_off, loca_off, maxp_off)
        {
            let num_glyphs = read_u16(&data, maxp_off + 4)? as usize;
            if num_glyphs == 0 || (index_to_loc_format != 0 && index_to_loc_format != 1) {
                return None;
            }
            OutlineBackend::TrueType {
                glyf_offset,
                loca_offset,
                index_to_loc_format,
                num_glyphs,
            }
        } else {
            return None;
        };

        let math_parsed = math_off
            .and_then(|mo| parse_math_table(&data, mo, units_per_em))
            .unwrap_or_default();

        Some(Self {
            data,
            units_per_em,
            num_h_metrics,
            hmtx_offset,
            cmap_f12_offset,
            cmap_f4_offset,
            outline,
            math_axis_em: math_parsed.axis_em,
            math_accent_base_height_em: math_parsed.accent_base_height_em,
            math_overbar_gap_em: math_parsed.overbar_gap_em,
            math_overbar_rule_em: math_parsed.overbar_rule_em,
            math_underbar_gap_em: math_parsed.underbar_gap_em,
            math_underbar_rule_em: math_parsed.underbar_rule_em,
            math_display_op_min_height: math_parsed.display_op_min_height,
            math_min_connector_overlap: math_parsed.min_connector_overlap,
            math_radical_rule_em: math_parsed.radical_rule_em,
            math_italic_corr: math_parsed.italic_corr,
            math_top_accent: math_parsed.top_accent,
            math_vert_variants: math_parsed.vert_variants,
            math_horiz_variants: math_parsed.horiz_variants,
        })
    }

    pub fn glyph_id(&self, ch: char) -> Option<u16> {
        let cp = ch as u32;
        if let Some(sub) = self.cmap_f12_offset {
            if let Some(gid) = lookup_cmap_format12(&self.data, sub, cp) {
                if gid != 0 {
                    return Some(gid);
                }
            }
        }
        if cp <= 0xFFFF {
            if let Some(sub) = self.cmap_f4_offset {
                if let Some(gid) = lookup_cmap_format4(&self.data, sub, cp as u16) {
                    if gid != 0 {
                        return Some(gid);
                    }
                }
            }
        }
        None
    }

    /// Returns advance width normalized to 1.0 em (`advance_units / units_per_em`).
    pub fn advance_em(&self, gid: u16) -> f32 {
        if self.num_h_metrics == 0 {
            return 0.5;
        }
        let idx = (gid as usize).min(self.num_h_metrics - 1);
        let aw = read_u16(&self.data, self.hmtx_offset + idx * 4).unwrap_or(500);
        aw as f32 / self.units_per_em
    }

    fn local_subrs_for_glyph(&self, gid: u16) -> Option<CffIndex> {
        if let OutlineBackend::Cff {
            fd_select_offset,
            ref fd_local_subrs,
            default_local_subrs,
            ..
        } = self.outline
        {
            if let Some(fds_off) = fd_select_offset {
                if let Some(fd_idx) = lookup_fd_select(&self.data, fds_off, gid) {
                    return fd_local_subrs.get(fd_idx).copied().flatten();
                }
            }
            return default_local_subrs;
        }
        None
    }

    pub fn math_axis_em(&self) -> f32 {
        self.math_axis_em
    }

    pub fn math_accent_base_height_em(&self) -> f32 {
        self.math_accent_base_height_em
    }

    pub fn math_overbar_gap_em(&self) -> f32 {
        self.math_overbar_gap_em
    }

    pub fn math_overbar_rule_em(&self) -> f32 {
        self.math_overbar_rule_em
    }

    pub fn math_underbar_gap_em(&self) -> f32 {
        self.math_underbar_gap_em
    }

    pub fn math_underbar_rule_em(&self) -> f32 {
        self.math_underbar_rule_em
    }

    pub fn math_radical_rule_em(&self) -> f32 {
        self.math_radical_rule_em
    }

    pub fn math_italic_corr_em(&self, gid: u16) -> f32 {
        self.math_italic_corr
            .binary_search_by_key(&gid, |&(g, _)| g)
            .ok()
            .map(|idx| self.math_italic_corr[idx].1 as f32 / self.units_per_em)
            .unwrap_or(0.0)
    }

    pub fn math_top_accent_em(&self, gid: u16) -> Option<f32> {
        self.math_top_accent
            .binary_search_by_key(&gid, |&(g, _)| g)
            .ok()
            .map(|idx| self.math_top_accent[idx].1 as f32 / self.units_per_em)
    }

    fn math_top_accent_units(&self, gid: u16) -> Option<f32> {
        self.math_top_accent
            .binary_search_by_key(&gid, |&(g, _)| g)
            .ok()
            .map(|idx| self.math_top_accent[idx].1 as f32)
    }

    fn vert_construction(&self, gid: u16) -> Option<&VertConstruction> {
        self.math_vert_variants
            .binary_search_by_key(&gid, |(g, _)| *g)
            .ok()
            .map(|idx| &self.math_vert_variants[idx].1)
    }

    fn horiz_construction(&self, gid: u16) -> Option<&VertConstruction> {
        self.math_horiz_variants
            .binary_search_by_key(&gid, |(g, _)| *g)
            .ok()
            .map(|idx| &self.math_horiz_variants[idx].1)
    }

    fn ttf_glyph_slice(&self, gid: u16) -> Option<&[u8]> {
        let OutlineBackend::TrueType {
            glyf_offset,
            loca_offset,
            index_to_loc_format,
            num_glyphs,
        } = self.outline
        else {
            return None;
        };
        let gi = gid as usize;
        if gi >= num_glyphs {
            return None;
        }
        let (o0, o1) = if index_to_loc_format == 0 {
            let a = (read_u16(&self.data, loca_offset + gi * 2)? as usize) * 2;
            let b = (read_u16(&self.data, loca_offset + (gi + 1) * 2)? as usize) * 2;
            (a, b)
        } else {
            let a = read_u32(&self.data, loca_offset + gi * 4)? as usize;
            let b = read_u32(&self.data, loca_offset + (gi + 1) * 4)? as usize;
            (a, b)
        };
        if o1 < o0 {
            return None;
        }
        let start = glyf_offset.checked_add(o0)?;
        let end = glyf_offset.checked_add(o1)?;
        self.data.get(start..end)
    }

    /// Computes a glyph's bounding box in font units `[min_x, min_y, max_x, max_y]` (+Y upward).
    pub fn glyph_font_bbox(&self, gid: u16) -> Option<[f32; 4]> {
        match self.outline {
            OutlineBackend::Cff {
                charstrings,
                global_subrs,
                ..
            } => {
                let cs = charstrings.get(&self.data, gid as usize)?;
                let local_subrs = self.local_subrs_for_glyph(gid);
                let mut interp = CharStringInterpreter::new(
                    &self.data,
                    global_subrs,
                    local_subrs,
                    0.0,
                    0.0,
                    1.0,
                    1.0,
                    false,
                );
                interp.exec(cs, 0);
                if interp.has_bounds {
                    Some([interp.min_x, interp.min_y, interp.max_x, interp.max_y])
                } else {
                    None
                }
            }
            OutlineBackend::TrueType { .. } => {
                let glyph = self.ttf_glyph_slice(gid)?;
                if glyph.len() < 10 {
                    return None;
                }
                let x_min = read_i16(glyph, 2)? as f32;
                let y_min = read_i16(glyph, 4)? as f32;
                let x_max = read_i16(glyph, 6)? as f32;
                let y_max = read_i16(glyph, 8)? as f32;
                Some([x_min, y_min, x_max, y_max])
            }
        }
    }

    /// Extracts an SVG/PDF-compatible cubic Bézier path (`M`, `L`, `C`, `Z`) positioned at
    /// `(origin_x, baseline_y)` in screen/SVG coordinates (+Y downward).
    pub fn glyph_outline_svg(
        &self,
        gid: u16,
        origin_x: f32,
        baseline_y: f32,
        font_size: f32,
    ) -> Option<String> {
        let scale = font_size / self.units_per_em;
        self.glyph_outline_svg_scaled(gid, origin_x, baseline_y, scale, scale)
    }

    pub fn glyph_outline_svg_scaled(
        &self,
        gid: u16,
        origin_x: f32,
        baseline_y: f32,
        scale_x: f32,
        scale_y: f32,
    ) -> Option<String> {
        match self.outline {
            OutlineBackend::Cff {
                cff_offset,
                charstrings,
                global_subrs,
                ..
            } => {
                let _ = cff_offset;
                let cs = charstrings.get(&self.data, gid as usize)?;
                let local_subrs = self.local_subrs_for_glyph(gid);
                let mut interp = CharStringInterpreter::new(
                    &self.data,
                    global_subrs,
                    local_subrs,
                    origin_x,
                    baseline_y,
                    scale_x,
                    scale_y,
                    true,
                );
                interp.exec(cs, 0);
                if interp.in_subpath {
                    interp.path.push_str(" Z");
                }
                Some(interp.path)
            }
            OutlineBackend::TrueType { .. } => {
                let mut path = String::new();
                self.append_ttf_glyph_svg(
                    gid,
                    [scale_x / scale_y.max(1e-6), 0.0, 0.0, 1.0, 0.0, 0.0],
                    origin_x,
                    baseline_y,
                    scale_y,
                    0,
                    &mut path,
                );
                Some(path)
            }
        }
    }

    fn append_ttf_glyph_svg(
        &self,
        gid: u16,
        xf: [f32; 6], // [a, b, c, d, tx, ty] where x' = a*x + c*y + tx, y' = b*x + d*y + ty
        origin_x: f32,
        baseline_y: f32,
        scale: f32,
        depth: u8,
        out: &mut String,
    ) {
        if depth > 8 {
            return;
        }
        let Some(glyph) = self.ttf_glyph_slice(gid) else {
            return;
        };
        if glyph.len() < 10 {
            return;
        }
        let Some(num_contours) = read_i16(glyph, 0) else {
            return;
        };

        if num_contours > 0 {
            let nc = num_contours as usize;
            if 10 + nc * 2 + 2 > glyph.len() {
                return;
            }
            let mut end_pts = Vec::with_capacity(nc);
            for i in 0..nc {
                let Some(ep) = read_u16(glyph, 10 + i * 2) else {
                    return;
                };
                end_pts.push(ep as usize);
            }
            let total_pts = end_pts.last().copied().unwrap_or(0) + 1;
            let mut pos = 10 + nc * 2;
            let Some(instr_len) = read_u16(glyph, pos) else {
                return;
            };
            pos += 2 + instr_len as usize;
            if pos > glyph.len() {
                return;
            }

            // Decode point flags
            let mut flags = Vec::with_capacity(total_pts);
            while flags.len() < total_pts {
                let Some(&f) = glyph.get(pos) else {
                    return;
                };
                pos += 1;
                flags.push(f);
                if (f & 0x08) != 0 {
                    let Some(&rep) = glyph.get(pos) else {
                        return;
                    };
                    pos += 1;
                    for _ in 0..rep {
                        if flags.len() >= total_pts {
                            break;
                        }
                        flags.push(f);
                    }
                }
            }

            // Decode delta-encoded X coordinates
            let mut xs = Vec::with_capacity(total_pts);
            let mut cur_x: i32 = 0;
            for &f in &flags {
                let short = (f & 0x02) != 0;
                let same_or_pos = (f & 0x10) != 0;
                if short {
                    let Some(&b) = glyph.get(pos) else {
                        return;
                    };
                    pos += 1;
                    cur_x += if same_or_pos { b as i32 } else { -(b as i32) };
                } else if !same_or_pos {
                    let Some(d) = read_i16(glyph, pos) else {
                        return;
                    };
                    pos += 2;
                    cur_x += d as i32;
                }
                xs.push(cur_x as f32);
            }

            // Decode delta-encoded Y coordinates
            let mut ys = Vec::with_capacity(total_pts);
            let mut cur_y: i32 = 0;
            for &f in &flags {
                let short = (f & 0x04) != 0;
                let same_or_pos = (f & 0x20) != 0;
                if short {
                    let Some(&b) = glyph.get(pos) else {
                        return;
                    };
                    pos += 1;
                    cur_y += if same_or_pos { b as i32 } else { -(b as i32) };
                } else if !same_or_pos {
                    let Some(d) = read_i16(glyph, pos) else {
                        return;
                    };
                    pos += 2;
                    cur_y += d as i32;
                }
                ys.push(cur_y as f32);
            }

            let map_pt = |x: f32, y: f32| -> (f32, f32) {
                let fx = xf[0] * x + xf[2] * y + xf[4];
                let fy = xf[1] * x + xf[3] * y + xf[5];
                (origin_x + fx * scale, baseline_y - fy * scale)
            };

            let emit_quad_as_cubic =
                |out: &mut String, p0: (f32, f32), q: (f32, f32), p2: (f32, f32)| {
                    let c1x = p0.0 + (2.0 / 3.0) * (q.0 - p0.0);
                    let c1y = p0.1 + (2.0 / 3.0) * (q.1 - p0.1);
                    let c2x = p2.0 + (2.0 / 3.0) * (q.0 - p2.0);
                    let c2y = p2.1 + (2.0 / 3.0) * (q.1 - p2.1);
                    out.push_str(&format!(
                        " C {:.2} {:.2} {:.2} {:.2} {:.2} {:.2}",
                        c1x, c1y, c2x, c2y, p2.0, p2.1
                    ));
                };

            let mut c_start = 0usize;
            for &c_end in &end_pts {
                if c_end >= total_pts || c_end < c_start {
                    break;
                }
                let count = c_end - c_start + 1;
                if count < 2 {
                    c_start = c_end + 1;
                    continue;
                }
                let mut c_pts: Vec<(f32, f32, bool)> = Vec::with_capacity(count);
                for k in c_start..=c_end {
                    let (sx, sy) = map_pt(xs[k], ys[k]);
                    c_pts.push((sx, sy, (flags[k] & 0x01) != 0));
                }
                c_start = c_end + 1;

                // Find an on-curve start point (or implied midpoint if all/boundary off-curve)
                let (start_pt, iter_start, iter_end) = if c_pts[0].2 {
                    ((c_pts[0].0, c_pts[0].1), 1usize, count)
                } else if c_pts[count - 1].2 {
                    ((c_pts[count - 1].0, c_pts[count - 1].1), 0usize, count - 1)
                } else {
                    let mx = (c_pts[count - 1].0 + c_pts[0].0) * 0.5;
                    let my = (c_pts[count - 1].1 + c_pts[0].1) * 0.5;
                    ((mx, my), 0usize, count)
                };

                if !out.is_empty() {
                    out.push(' ');
                }
                out.push_str(&format!("M {:.2} {:.2}", start_pt.0, start_pt.1));
                let mut cur = start_pt;
                let mut pending_off: Option<(f32, f32)> = None;

                for &(px, py, on_curve) in &c_pts[iter_start..iter_end] {
                    if on_curve {
                        if let Some(q) = pending_off.take() {
                            emit_quad_as_cubic(out, cur, q, (px, py));
                        } else {
                            out.push_str(&format!(" L {:.2} {:.2}", px, py));
                        }
                        cur = (px, py);
                    } else if let Some(q) = pending_off {
                        let mid = ((q.0 + px) * 0.5, (q.1 + py) * 0.5);
                        emit_quad_as_cubic(out, cur, q, mid);
                        cur = mid;
                        pending_off = Some((px, py));
                    } else {
                        pending_off = Some((px, py));
                    }
                }
                if let Some(q) = pending_off.take() {
                    emit_quad_as_cubic(out, cur, q, start_pt);
                }
                out.push_str(" Z");
            }
        } else if num_contours < 0 {
            // Composite glyph: decode component transforms and recurse
            let mut pos = 10usize;
            loop {
                let Some(flags) = read_u16(glyph, pos) else {
                    break;
                };
                let Some(comp_gid) = read_u16(glyph, pos + 2) else {
                    break;
                };
                pos += 4;

                let arg_words = (flags & 0x0001) != 0;
                let args_xy = (flags & 0x0002) != 0;
                let have_scale = (flags & 0x0008) != 0;
                let more = (flags & 0x0020) != 0;
                let have_xy_scale = (flags & 0x0040) != 0;
                let have_2x2 = (flags & 0x0080) != 0;

                let (arg1, arg2) = if arg_words {
                    let (Some(a), Some(b)) = (read_i16(glyph, pos), read_i16(glyph, pos + 2)) else {
                        break;
                    };
                    pos += 4;
                    (a as f32, b as f32)
                } else {
                    let (Some(&a), Some(&b)) = (glyph.get(pos), glyph.get(pos + 1)) else {
                        break;
                    };
                    pos += 2;
                    (a as i8 as f32, b as i8 as f32)
                };
                let (dx, dy) = if args_xy { (arg1, arg2) } else { (0.0, 0.0) };

                let (mut a, mut b, mut c, mut d) = (1.0f32, 0.0f32, 0.0f32, 1.0f32);
                if have_scale {
                    let Some(s) = read_i16(glyph, pos) else {
                        break;
                    };
                    pos += 2;
                    let sf = s as f32 / 16384.0;
                    a = sf;
                    d = sf;
                } else if have_xy_scale {
                    let (Some(sx), Some(sy)) = (read_i16(glyph, pos), read_i16(glyph, pos + 2))
                    else {
                        break;
                    };
                    pos += 4;
                    a = sx as f32 / 16384.0;
                    d = sy as f32 / 16384.0;
                } else if have_2x2 {
                    let (Some(m00), Some(m01), Some(m10), Some(m11)) = (
                        read_i16(glyph, pos),
                        read_i16(glyph, pos + 2),
                        read_i16(glyph, pos + 4),
                        read_i16(glyph, pos + 6),
                    ) else {
                        break;
                    };
                    pos += 8;
                    a = m00 as f32 / 16384.0;
                    b = m01 as f32 / 16384.0;
                    c = m10 as f32 / 16384.0;
                    d = m11 as f32 / 16384.0;
                }

                // Compose parent xf with child transform
                let child_xf = [
                    xf[0] * a + xf[2] * b,
                    xf[1] * a + xf[3] * b,
                    xf[0] * c + xf[2] * d,
                    xf[1] * c + xf[3] * d,
                    xf[0] * dx + xf[2] * dy + xf[4],
                    xf[1] * dx + xf[3] * dy + xf[5],
                ];
                self.append_ttf_glyph_svg(
                    comp_gid,
                    child_xf,
                    origin_x,
                    baseline_y,
                    scale,
                    depth + 1,
                    out,
                );
                if !more {
                    break;
                }
            }
        }
    }

    /// Renders an authentic OpenType `MATH` large operator (`∑`, `∏`, `∐`, `∫`, `∬`, `∭`, `∮`, `⋃`, `⋂`, `⨁`, `⨂`)
    /// vertically centered on the math axis (`y = -axis`), using the Display or Text size variant from `MATH`.
    pub fn render_large_op(
        &self,
        ch: char,
        display: bool,
        fs: f32,
        axis: f32,
    ) -> Option<MathGlyphRender> {
        let base_gid = self.glyph_id(ch)?;
        let gid = if let Some(constr) = self.vert_construction(base_gid) {
            if display {
                constr
                    .variants
                    .iter()
                    .find(|v| v.advance >= self.math_display_op_min_height)
                    .or_else(|| constr.variants.last())
                    .map(|v| v.gid)
                    .unwrap_or(base_gid)
            } else {
                constr.variants.first().map(|v| v.gid).unwrap_or(base_gid)
            }
        } else {
            base_gid
        };

        let [_, ymin_u, xmax_u, ymax_u] = self.glyph_font_bbox(gid)?;
        let scale = fs / self.units_per_em;
        let mid_u = (ymin_u + ymax_u) * 0.5;
        let baseline_y = -axis + mid_u * scale;
        let d = self.glyph_outline_svg(gid, 0.0, baseline_y, fs)?;
        let top_y = baseline_y - ymax_u * scale;
        let bottom_y = baseline_y - ymin_u * scale;
        let width = self.advance_em(gid) * fs;
        let italic_corr = self.math_italic_corr_em(gid) * fs;

        Some(MathGlyphRender {
            paths: vec![d],
            width,
            ascent: (-top_y).max(0.0),
            descent: bottom_y.max(0.0),
            top_y,
            bottom_y,
            right_x: xmax_u * scale,
            italic_corr,
        })
    }

    /// Renders an authentic OpenType `MATH` vertically stretchable glyph (delimiters `( ) [ ] { } | ‖ ⟨ ⟩ ⌊ ⌋ ⌈ ⌉`
    /// or radical `√`) covering `[target_top_y, target_bot_y]`, selecting discrete `MathGlyphVariantRecord` sizes
    /// or seamlessly assembling multi-part `GlyphAssembly` pieces when taller than the largest discrete variant.
    pub fn render_vert_stretch(
        &self,
        ch: char,
        target_top_y: f32,
        target_bot_y: f32,
        fs: f32,
    ) -> Option<MathGlyphRender> {
        let base_gid = self.glyph_id(ch)?;
        let target_h_px = (target_bot_y - target_top_y).max(fs * 0.72);
        let target_h_units = (target_h_px / fs) * self.units_per_em;
        let target_mid_y = (target_top_y + target_bot_y) * 0.5;
        let scale = fs / self.units_per_em;

        if let Some(constr) = self.vert_construction(base_gid) {
            // 1. Try discrete size variants (allow ~6% TeX delimiter shortfall before jumping up)
            let chosen_discrete = constr
                .variants
                .iter()
                .find(|v| (v.advance as f32) >= target_h_units * 0.94)
                .map(|v| v.gid);

            if let Some(gid) = chosen_discrete.or_else(|| {
                if constr.assembly_parts.is_empty() {
                    constr.variants.last().map(|v| v.gid)
                } else {
                    None
                }
            }) {
                let [_, ymin_u, xmax_u, ymax_u] = self.glyph_font_bbox(gid)?;
                let mid_u = (ymin_u + ymax_u) * 0.5;
                let baseline_y = target_mid_y + mid_u * scale;
                let d = self.glyph_outline_svg(gid, 0.0, baseline_y, fs)?;
                let top_y = baseline_y - ymax_u * scale;
                let bottom_y = baseline_y - ymin_u * scale;
                return Some(MathGlyphRender {
                    paths: vec![d],
                    width: self.advance_em(gid) * fs,
                    ascent: (-top_y).max(0.0),
                    descent: bottom_y.max(0.0),
                    top_y,
                    bottom_y,
                    right_x: xmax_u * scale,
                    italic_corr: self.math_italic_corr_em(gid) * fs,
                });
            }

            // 2. Multi-part GlyphAssembly (bottom-to-top pieces with repeatable extenders)
            if !constr.assembly_parts.is_empty() {
                let min_ov = self.math_min_connector_overlap as f32;
                let mut seq: Vec<GlyphAssemblyPart> = Vec::new();
                for repeats in 0..=24usize {
                    seq.clear();
                    for part in &constr.assembly_parts {
                        if part.is_extender {
                            for _ in 0..repeats {
                                seq.push(part.clone());
                            }
                        } else {
                            seq.push(part.clone());
                        }
                    }
                    if seq.is_empty() {
                        continue;
                    }
                    let sum_adv: f32 = seq.iter().map(|p| p.full_advance as f32).sum();
                    let max_h = sum_adv - (seq.len().saturating_sub(1) as f32) * min_ov;
                    if max_h >= target_h_units {
                        break;
                    }
                }
                if !seq.is_empty() {
                    let sum_adv: f32 = seq.iter().map(|p| p.full_advance as f32).sum();
                    let mut max_ovs = Vec::with_capacity(seq.len().saturating_sub(1));
                    for w in seq.windows(2) {
                        let mov = (w[0].end_connector.min(w[1].start_connector) as f32).max(min_ov);
                        max_ovs.push(mov);
                    }
                    let max_h = sum_adv - (max_ovs.len() as f32) * min_ov;
                    let sum_max_ov: f32 = max_ovs.iter().sum();
                    let min_h = sum_adv - sum_max_ov;
                    let t = if (max_h - min_h).abs() > 1e-3 {
                        ((max_h - target_h_units) / (max_h - min_h)).clamp(0.0, 1.0)
                    } else {
                        0.0
                    };

                    let mut y_offsets_u = Vec::with_capacity(seq.len());
                    let mut cur_y_u = 0.0f32;
                    for (idx, part) in seq.iter().enumerate() {
                        y_offsets_u.push(cur_y_u);
                        if idx < max_ovs.len() {
                            let ov = min_ov + t * (max_ovs[idx] - min_ov);
                            cur_y_u += (part.full_advance as f32) - ov;
                        }
                    }

                    // Measure assembled font-space bounds
                    let mut total_ymin_u = f32::INFINITY;
                    let mut total_ymax_u = f32::NEG_INFINITY;
                    let mut total_xmax_u = f32::NEG_INFINITY;
                    let mut max_adv_em = 0.0f32;
                    for (part, &y_off_u) in seq.iter().zip(y_offsets_u.iter()) {
                        max_adv_em = max_adv_em.max(self.advance_em(part.gid));
                        if let Some([_, p_ymin, p_xmax, p_ymax]) = self.glyph_font_bbox(part.gid) {
                            total_ymin_u = total_ymin_u.min(y_off_u + p_ymin);
                            total_ymax_u = total_ymax_u.max(y_off_u + p_ymax);
                            total_xmax_u = total_xmax_u.max(p_xmax);
                        }
                    }

                    if total_ymin_u.is_finite() && total_ymax_u.is_finite() {
                        let mid_u = (total_ymin_u + total_ymax_u) * 0.5;
                        let base_y_screen = target_mid_y + mid_u * scale;
                        let mut paths = Vec::with_capacity(seq.len());
                        for (part, &y_off_u) in seq.iter().zip(y_offsets_u.iter()) {
                            let part_baseline = base_y_screen - y_off_u * scale;
                            if let Some(d) = self.glyph_outline_svg(part.gid, 0.0, part_baseline, fs) {
                                if !d.is_empty() {
                                    paths.push(d);
                                }
                            }
                        }
                        let top_y = base_y_screen - total_ymax_u * scale;
                        let bottom_y = base_y_screen - total_ymin_u * scale;
                        return Some(MathGlyphRender {
                            paths,
                            width: max_adv_em * fs,
                            ascent: (-top_y).max(0.0),
                            descent: bottom_y.max(0.0),
                            top_y,
                            bottom_y,
                            right_x: total_xmax_u * scale,
                            italic_corr: constr.assembly_italic_corr as f32 * scale,
                        });
                    }
                }
            }
        }

        // Fallback: single base glyph scaled vertically centered
        let [_, ymin_u, xmax_u, ymax_u] = self.glyph_font_bbox(base_gid)?;
        let mid_u = (ymin_u + ymax_u) * 0.5;
        let baseline_y = target_mid_y + mid_u * scale;
        let d = self.glyph_outline_svg(base_gid, 0.0, baseline_y, fs)?;
        let top_y = baseline_y - ymax_u * scale;
        let bottom_y = baseline_y - ymin_u * scale;
        Some(MathGlyphRender {
            paths: vec![d],
            width: self.advance_em(base_gid) * fs,
            ascent: (-top_y).max(0.0),
            descent: bottom_y.max(0.0),
            top_y,
            bottom_y,
            right_x: xmax_u * scale,
            italic_corr: self.math_italic_corr_em(base_gid) * fs,
        })
    }

    /// Renders an authentic OpenType `MATH` top accent (`\hat`, `\tilde`, `\bar`, `\vec`, `\dot`,
    /// `\ddot`, `\check`, `\breve`, `\acute`, `\grave`, `\mathring`, `\widehat`, `\widetilde`)
    /// using real `NewCMMath-Regular.otf` OpenType MATH glyphs, `accentBaseHeight`, `MathTopAccentAttachment`,
    /// and horizontal discrete `MathVariants` for wide accents.
    pub fn render_top_accent(
        &self,
        ch: char,
        wide: bool,
        target_width_px: f32,
        base_tight_ascent_px: f32,
        base_attach_x_px: f32,
        fs: f32,
    ) -> Option<MathGlyphRender> {
        let base_gid = self.glyph_id(ch)?;
        let scale_y = fs / self.units_per_em;
        let target_w_units = (target_width_px / fs) * self.units_per_em;

        let mut chosen_gid = base_gid;
        let mut stretch_x = 1.0f32;

        if wide {
            if let Some(constr) = self.horiz_construction(base_gid) {
                if !constr.variants.is_empty() {
                    // For wide accents (\widehat, \widetilde), prefer a discrete variant covering ~86%+ of base width
                    let picked = constr
                        .variants
                        .iter()
                        .find(|v| (v.advance as f32) >= target_w_units * 0.86)
                        .or_else(|| constr.variants.last())?;
                    chosen_gid = picked.gid;
                    if (picked.advance as f32) > 1.0 && target_w_units > (picked.advance as f32) * 1.12 {
                        stretch_x = ((target_w_units * 0.94) / (picked.advance as f32)).clamp(1.0, 2.5);
                    }
                }
            }
        }

        let [xmin_u, ymin_u, xmax_u, ymax_u] = self.glyph_font_bbox(chosen_gid)?;
        let scale_x = scale_y * stretch_x;

        // Horizontal alignment: use MATH TopAccentAttachment for combining accents, exact ink center for wide variants
        let acc_anchor_u = if !wide {
            self.math_top_accent_units(chosen_gid)
                .unwrap_or((xmin_u + xmax_u) * 0.5)
        } else {
            (xmin_u + xmax_u) * 0.5
        };
        let origin_x = base_attach_x_px - acc_anchor_u * scale_x;

        // Vertical alignment: OpenType MATH spec `shift_up = max(0, base_ascent - accentBaseHeight)`
        let accent_base_h_px = self.math_accent_base_height_em * fs;
        let mut baseline_y = if ymin_u > 250.0 {
            -(base_tight_ascent_px - accent_base_h_px).max(0.0)
        } else {
            -base_tight_ascent_px - fs * 0.075 + ymin_u * scale_y
        };
        // Guarantee a crisp minimum clearance above the base glyph's ink top
        let min_clearance = fs * 0.055;
        let acc_bot_y = baseline_y - ymin_u * scale_y;
        if acc_bot_y > -base_tight_ascent_px - min_clearance {
            baseline_y -= acc_bot_y - (-base_tight_ascent_px - min_clearance);
        }

        let d = self.glyph_outline_svg_scaled(chosen_gid, origin_x, baseline_y, scale_x, scale_y)?;
        if d.is_empty() {
            return None;
        }
        let top_y = baseline_y - ymax_u * scale_y;
        let bottom_y = baseline_y - ymin_u * scale_y;
        let right_x = origin_x + xmax_u * scale_x;
        let width = (xmax_u - xmin_u) * scale_x;

        Some(MathGlyphRender {
            paths: vec![d],
            width,
            ascent: (-top_y).max(0.0),
            descent: bottom_y.max(0.0),
            top_y,
            bottom_y,
            right_x,
            italic_corr: 0.0,
        })
    }

    /// Renders an authentic OpenType `MATH` horizontally stretchable glyph (`\overbrace`, `\underbrace`,
    /// `\overrightarrow`) centered at `center_x_px` with its ink anchored to `anchor_y_px`.
    pub fn render_horiz_stretch(
        &self,
        ch: char,
        target_width_px: f32,
        center_x_px: f32,
        is_above: bool,
        anchor_y_px: f32,
        fs: f32,
    ) -> Option<MathGlyphRender> {
        let base_gid = self.glyph_id(ch)?;
        let scale = fs / self.units_per_em;
        let target_w_units = (target_width_px.max(fs * 0.45) / fs) * self.units_per_em;

        if let Some(constr) = self.horiz_construction(base_gid) {
            // 1. Try discrete horizontal variants
            let chosen_discrete = constr
                .variants
                .iter()
                .find(|v| (v.advance as f32) >= target_w_units * 0.94)
                .map(|v| v.gid)
                .or_else(|| {
                    if constr.assembly_parts.is_empty() {
                        constr.variants.last().map(|v| v.gid)
                    } else {
                        None
                    }
                });

            if let Some(gid) = chosen_discrete {
                let [xmin_u, ymin_u, xmax_u, ymax_u] = self.glyph_font_bbox(gid)?;
                let origin_x = center_x_px - (xmin_u + xmax_u) * 0.5 * scale;
                let baseline_y = if is_above {
                    anchor_y_px + ymin_u * scale
                } else {
                    anchor_y_px + ymax_u * scale
                };
                let d = self.glyph_outline_svg(gid, origin_x, baseline_y, fs)?;
                let top_y = baseline_y - ymax_u * scale;
                let bottom_y = baseline_y - ymin_u * scale;
                return Some(MathGlyphRender {
                    paths: vec![d],
                    width: (xmax_u - xmin_u) * scale,
                    ascent: (-top_y).max(0.0),
                    descent: bottom_y.max(0.0),
                    top_y,
                    bottom_y,
                    right_x: origin_x + xmax_u * scale,
                    italic_corr: 0.0,
                });
            }

            // 2. Multi-part horizontal GlyphAssembly (left-to-right with repeatable extenders)
            if !constr.assembly_parts.is_empty() {
                let min_ov = self.math_min_connector_overlap as f32;
                let mut seq: Vec<GlyphAssemblyPart> = Vec::new();
                for repeats in 0..=40usize {
                    seq.clear();
                    for part in &constr.assembly_parts {
                        if part.is_extender {
                            for _ in 0..repeats {
                                seq.push(part.clone());
                            }
                        } else {
                            seq.push(part.clone());
                        }
                    }
                    if seq.is_empty() {
                        continue;
                    }
                    let sum_adv: f32 = seq.iter().map(|p| p.full_advance as f32).sum();
                    let max_w = sum_adv - (seq.len().saturating_sub(1) as f32) * min_ov;
                    if max_w >= target_w_units {
                        break;
                    }
                }
                if !seq.is_empty() {
                    let sum_adv: f32 = seq.iter().map(|p| p.full_advance as f32).sum();
                    let mut max_ovs = Vec::with_capacity(seq.len().saturating_sub(1));
                    for w in seq.windows(2) {
                        let mov = (w[0].end_connector.min(w[1].start_connector) as f32).max(min_ov);
                        max_ovs.push(mov);
                    }
                    let max_w = sum_adv - (max_ovs.len() as f32) * min_ov;
                    let sum_max_ov: f32 = max_ovs.iter().sum();
                    let min_w = sum_adv - sum_max_ov;
                    let t = if (max_w - min_w).abs() > 1e-3 {
                        ((max_w - target_w_units) / (max_w - min_w)).clamp(0.0, 1.0)
                    } else {
                        0.0
                    };

                    let mut x_offsets_u = Vec::with_capacity(seq.len());
                    let mut cur_x_u = 0.0f32;
                    for (idx, part) in seq.iter().enumerate() {
                        x_offsets_u.push(cur_x_u);
                        if idx < max_ovs.len() {
                            let ov = min_ov + t * (max_ovs[idx] - min_ov);
                            cur_x_u += (part.full_advance as f32) - ov;
                        }
                    }

                    let mut total_xmin_u = f32::INFINITY;
                    let mut total_xmax_u = f32::NEG_INFINITY;
                    let mut total_ymin_u = f32::INFINITY;
                    let mut total_ymax_u = f32::NEG_INFINITY;
                    for (part, &x_off_u) in seq.iter().zip(x_offsets_u.iter()) {
                        if let Some([px0, py0, px1, py1]) = self.glyph_font_bbox(part.gid) {
                            total_xmin_u = total_xmin_u.min(x_off_u + px0);
                            total_xmax_u = total_xmax_u.max(x_off_u + px1);
                            total_ymin_u = total_ymin_u.min(py0);
                            total_ymax_u = total_ymax_u.max(py1);
                        }
                    }
                    if total_xmin_u.is_finite() && total_ymin_u.is_finite() {
                        let base_x = center_x_px - (total_xmin_u + total_xmax_u) * 0.5 * scale;
                        let baseline_y = if is_above {
                            anchor_y_px + total_ymin_u * scale
                        } else {
                            anchor_y_px + total_ymax_u * scale
                        };
                        let mut paths = Vec::with_capacity(seq.len());
                        for (part, &x_off_u) in seq.iter().zip(x_offsets_u.iter()) {
                            let px = base_x + x_off_u * scale;
                            if let Some(d) = self.glyph_outline_svg(part.gid, px, baseline_y, fs) {
                                if !d.is_empty() {
                                    paths.push(d);
                                }
                            }
                        }
                        let top_y = baseline_y - total_ymax_u * scale;
                        let bottom_y = baseline_y - total_ymin_u * scale;
                        return Some(MathGlyphRender {
                            paths,
                            width: (total_xmax_u - total_xmin_u) * scale,
                            ascent: (-top_y).max(0.0),
                            descent: bottom_y.max(0.0),
                            top_y,
                            bottom_y,
                            right_x: base_x + total_xmax_u * scale,
                            italic_corr: 0.0,
                        });
                    }
                }
            }
        }
        None
    }
}

/// Collection of OpenType fonts used for authentic LaTeX math metrics and vector outline export.
/// Supports both Computer Modern (`math` / `roman_*`) and Times (`times_math` / `times_*`) families,
/// wrapped in `Arc` so switching active views (`for_times`) is a zero-copy pointer clone.
#[derive(Clone, Default)]
pub struct FontSet {
    pub math: Option<Arc<OtfFont>>,
    pub roman_regular: Option<Arc<OtfFont>>,
    pub roman_italic: Option<Arc<OtfFont>>,
    pub roman_bold: Option<Arc<OtfFont>>,
    pub roman_bold_italic: Option<Arc<OtfFont>>,
    pub times_math: Option<Arc<OtfFont>>,
    pub times_regular: Option<Arc<OtfFont>>,
    pub times_italic: Option<Arc<OtfFont>>,
    pub times_bold: Option<Arc<OtfFont>>,
    pub times_bold_italic: Option<Arc<OtfFont>>,
    pub fallback_math: Option<Arc<OtfFont>>,
    pub cjk: Option<Arc<OtfFont>>,
}

impl FontSet {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn has_any(&self) -> bool {
        self.math.is_some()
            || self.roman_regular.is_some()
            || self.roman_italic.is_some()
            || self.roman_bold.is_some()
            || self.roman_bold_italic.is_some()
            || self.times_math.is_some()
            || self.times_regular.is_some()
            || self.times_italic.is_some()
            || self.times_bold.is_some()
            || self.times_bold_italic.is_some()
            || self.cjk.is_some()
    }

    pub fn has_times(&self) -> bool {
        self.times_math.is_some()
    }

    /// Returns a lightweight (`Arc`-cloned) view configured for the Times (`TeX Gyre Termes`) family,
    /// gracefully falling back to Computer Modern for any slot or rare glyph not present in Termes.
    pub fn for_times(&self) -> Self {
        Self {
            math: self.times_math.clone().or_else(|| self.math.clone()),
            roman_regular: self
                .times_regular
                .clone()
                .or_else(|| self.roman_regular.clone()),
            roman_italic: self
                .times_italic
                .clone()
                .or_else(|| self.roman_italic.clone()),
            roman_bold: self.times_bold.clone().or_else(|| self.roman_bold.clone()),
            roman_bold_italic: self
                .times_bold_italic
                .clone()
                .or_else(|| self.roman_bold_italic.clone()),
            times_math: self.times_math.clone(),
            times_regular: self.times_regular.clone(),
            times_italic: self.times_italic.clone(),
            times_bold: self.times_bold.clone(),
            times_bold_italic: self.times_bold_italic.clone(),
            fallback_math: self.math.clone(),
            cjk: self.cjk.clone(),
        }
    }

    pub fn load_font(&mut self, slot: &str, bytes: Vec<u8>) -> bool {
        if slot == "cjk" && bytes.is_empty() {
            self.cjk = None;
            return true;
        }
        let font = if slot == "cjk" {
            OtfFont::from_bytes_prefer_chars(bytes, &['あ', 'の', '波', '動', '関', '数', '電'])
        } else {
            OtfFont::from_bytes(bytes)
        };
        let Some(font) = font else {
            return false;
        };
        let font = Arc::new(font);
        match slot {
            "math" => self.math = Some(font),
            "roman_regular" | "regular" => self.roman_regular = Some(font),
            "roman_italic" | "italic" => self.roman_italic = Some(font),
            "roman_bold" | "bold" => self.roman_bold = Some(font),
            "roman_bold_italic" | "bold_italic" => self.roman_bold_italic = Some(font),
            "times_math" => self.times_math = Some(font),
            "times_regular" => self.times_regular = Some(font),
            "times_italic" => self.times_italic = Some(font),
            "times_bold" => self.times_bold = Some(font),
            "times_bold_italic" => self.times_bold_italic = Some(font),
            "cjk" => self.cjk = Some(font),
            _ => return false,
        }
        true
    }

    /// Resolves `(font, glyph_id)` matching the exact style and font role.
    pub fn resolve_glyph(
        &self,
        ch: char,
        role: FontRole,
        italic: bool,
        bold: bool,
    ) -> Option<(&OtfFont, u16)> {
        if role == FontRole::MathSerif {
            // 1. In active Math OTF, use true Unicode Mathematical Alphanumeric / Math Italic codepoints
            if let Some(ref mf) = self.math {
                if let Some(styled_ch) = map_math_styled_char(ch, italic, bold) {
                    if let Some(gid) = mf.glyph_id(styled_ch) {
                        return Some((mf.as_ref(), gid));
                    }
                }
            }
            // 2. For styled Latin letters/digits, check matching active Roman/Text face
            if ch.is_ascii() {
                let roman_choice = match (bold, italic) {
                    (false, false) => self.roman_regular.as_deref(),
                    (false, true) => self.roman_italic.as_deref(),
                    (true, false) => self.roman_bold.as_deref(),
                    (true, true) => self.roman_bold_italic.as_deref(),
                };
                if let Some(rf) = roman_choice {
                    if let Some(gid) = rf.glyph_id(ch) {
                        return Some((rf, gid));
                    }
                }
            }
            // 3. Direct lookup in active Math OTF
            if let Some(ref mf) = self.math {
                if let Some(gid) = mf.glyph_id(ch) {
                    return Some((mf.as_ref(), gid));
                }
            }
            // 4. Fallback to secondary math font (e.g., CM) for rare Unicode symbols missing from Times
            if let Some(ref fb) = self.fallback_math {
                if let Some(styled_ch) = map_math_styled_char(ch, italic, bold) {
                    if let Some(gid) = fb.glyph_id(styled_ch) {
                        return Some((fb.as_ref(), gid));
                    }
                }
                if let Some(gid) = fb.glyph_id(ch) {
                    return Some((fb.as_ref(), gid));
                }
            }
            // 5. Fallback to CJK if non-ASCII text appeared inside math (\text{...})
            if !ch.is_ascii() {
                if let Some(ref cf) = self.cjk {
                    if let Some(gid) = cf.glyph_id(ch) {
                        return Some((cf.as_ref(), gid));
                    }
                }
            }
            return None;
        }

        // FontRole::Body
        if ch.is_ascii() {
            let roman_choice = match (bold, italic) {
                (false, false) => self.roman_regular.as_deref(),
                (false, true) => self.roman_italic.as_deref(),
                (true, false) => self.roman_bold.as_deref(),
                (true, true) => self.roman_bold_italic.as_deref(),
            };
            if let Some(rf) = roman_choice {
                if let Some(gid) = rf.glyph_id(ch) {
                    return Some((rf, gid));
                }
            }
            if let Some(ref rf) = self.roman_regular {
                if let Some(gid) = rf.glyph_id(ch) {
                    return Some((rf.as_ref(), gid));
                }
            }
            if let Some(ref mf) = self.math {
                if let Some(gid) = mf.glyph_id(ch) {
                    return Some((mf.as_ref(), gid));
                }
            }
        } else {
            if let Some(ref cf) = self.cjk {
                if let Some(gid) = cf.glyph_id(ch) {
                    return Some((cf.as_ref(), gid));
                }
            }
            if let Some(ref mf) = self.math {
                if let Some(gid) = mf.glyph_id(ch) {
                    return Some((mf.as_ref(), gid));
                }
            }
            if let Some(ref fb) = self.fallback_math {
                if let Some(gid) = fb.glyph_id(ch) {
                    return Some((fb.as_ref(), gid));
                }
            }
        }
        None
    }

    pub fn measure_char_em(
        &self,
        ch: char,
        role: FontRole,
        italic: bool,
        bold: bool,
    ) -> Option<f32> {
        let (font, gid) = self.resolve_glyph(ch, role, italic, bold)?;
        Some(font.advance_em(gid))
    }

    /// Returns `(tight_ascent_em, tight_descent_em, top_accent_x_em, math_italic_corr_em)`
    /// computed directly from the resolved glyph's font outline bbox and OpenType `MATH` table.
    pub fn symbol_accent_metrics_em(
        &self,
        ch: char,
        role: FontRole,
        italic: bool,
        bold: bool,
    ) -> Option<(f32, f32, Option<f32>, f32)> {
        let (font, gid) = self.resolve_glyph(ch, role, italic, bold)?;
        let [xmin_u, ymin_u, xmax_u, ymax_u] = font.glyph_font_bbox(gid)?;
        let tight_ascent = (ymax_u / font.units_per_em).max(0.0);
        let tight_descent = (-ymin_u / font.units_per_em).max(0.0);
        let top_accent = font
            .math_top_accent_em(gid)
            .or_else(|| Some(((xmin_u + xmax_u) * 0.5) / font.units_per_em));
        let ic = font.math_italic_corr_em(gid);
        Some((tight_ascent, tight_descent, top_accent, ic))
    }

    /// Outlines all resolvable characters in a `PositionedGlyph` into filled SVG/PDF paths.
    /// Returns `(paths, all_chars_resolved)`.
    pub fn outline_glyph_run(
        &self,
        g: &PositionedGlyph,
        offset_x: f32,
        offset_y: f32,
    ) -> (Vec<String>, bool) {
        let mut paths = Vec::new();
        let mut cur_x = offset_x + g.x;
        let baseline_y = offset_y + g.y;
        let mut all_ok = true;

        for ch in g.text.chars() {
            if ch == ' ' || ch == '\u{00A0}' {
                let sp = self
                    .measure_char_em(' ', g.role, g.italic, g.bold)
                    .unwrap_or(0.28);
                cur_x += sp * g.font_size;
                continue;
            }
            if let Some((font, gid)) = self.resolve_glyph(ch, g.role, g.italic, g.bold) {
                let adv = font.advance_em(gid) * g.font_size;
                if let Some(d) = font.glyph_outline_svg(gid, cur_x, baseline_y, g.font_size) {
                    if !d.is_empty() {
                        paths.push(d);
                    }
                }
                cur_x += adv;
            } else {
                all_ok = false;
                let (w, _) = crate::symbols::char_metrics(ch, g.italic);
                cur_x += w * g.font_size;
            }
        }
        (paths, all_ok)
    }
}

fn map_math_styled_char(ch: char, italic: bool, bold: bool) -> Option<char> {
    match (bold, italic) {
        (false, true) => {
            if ch.is_ascii_uppercase() {
                return char::from_u32(0x1D434 + (ch as u32 - 'A' as u32));
            }
            if ch == 'h' {
                return Some('\u{210E}'); // Planck constant (math italic h)
            }
            if ch == 'ı' {
                return Some('\u{1D6A4}'); // Mathematical Italic Small Dotless I (\imath)
            }
            if ch == 'ȷ' {
                return Some('\u{1D6A5}'); // Mathematical Italic Small Dotless J (\jmath)
            }
            if ch.is_ascii_lowercase() {
                return char::from_u32(0x1D44E + (ch as u32 - 'a' as u32));
            }
            // Lowercase Greek -> Mathematical Italic Small Greek
            match ch {
                'α'..='ω' => {
                    // α (U+03B1) .. ω (U+03C9), skipping ς (U+03C2) carefully
                    let idx = match ch {
                        'α' => 0,
                        'β' => 1,
                        'γ' => 2,
                        'δ' => 3,
                        'ε' => 4,
                        'ζ' => 5,
                        'η' => 6,
                        'θ' => 7,
                        'ι' => 8,
                        'κ' => 9,
                        'λ' => 10,
                        'μ' => 11,
                        'ν' => 12,
                        'ξ' => 13,
                        'ο' => 14,
                        'π' => 15,
                        'ρ' => 16,
                        'ς' => 17,
                        'σ' => 18,
                        'τ' => 19,
                        'υ' => 20,
                        'φ' => 21,
                        'χ' => 22,
                        'ψ' => 23,
                        'ω' => 24,
                        _ => return None,
                    };
                    char::from_u32(0x1D6FC + idx)
                }
                '∂' => Some('\u{1D715}'),
                'ϵ' => Some('\u{1D716}'),
                'ϑ' => Some('\u{1D717}'),
                'ϰ' => Some('\u{1D718}'),
                'ϕ' => Some('\u{1D719}'),
                'ϱ' => Some('\u{1D71A}'),
                'ϖ' => Some('\u{1D71B}'),
                _ => None,
            }
        }
        (true, false) => {
            if ch.is_ascii_uppercase() {
                return char::from_u32(0x1D400 + (ch as u32 - 'A' as u32));
            }
            if ch.is_ascii_lowercase() {
                return char::from_u32(0x1D41A + (ch as u32 - 'a' as u32));
            }
            if ch.is_ascii_digit() {
                return char::from_u32(0x1D7CE + (ch as u32 - '0' as u32));
            }
            None
        }
        (true, true) => {
            if ch.is_ascii_uppercase() {
                return char::from_u32(0x1D468 + (ch as u32 - 'A' as u32));
            }
            if ch.is_ascii_lowercase() {
                return char::from_u32(0x1D482 + (ch as u32 - 'a' as u32));
            }
            match ch {
                'α'..='ω' => {
                    let idx = match ch {
                        'α' => 0,
                        'β' => 1,
                        'γ' => 2,
                        'δ' => 3,
                        'ε' => 4,
                        'ζ' => 5,
                        'η' => 6,
                        'θ' => 7,
                        'ι' => 8,
                        'κ' => 9,
                        'λ' => 10,
                        'μ' => 11,
                        'ν' => 12,
                        'ξ' => 13,
                        'ο' => 14,
                        'π' => 15,
                        'ρ' => 16,
                        'ς' => 17,
                        'σ' => 18,
                        'τ' => 19,
                        'υ' => 20,
                        'φ' => 21,
                        'χ' => 22,
                        'ψ' => 23,
                        'ω' => 24,
                        _ => return None,
                    };
                    char::from_u32(0x1D770 + idx)
                }
                'ϕ' => Some('\u{1D78D}'),
                'ϵ' => Some('\u{1D78A}'),
                'ϑ' => Some('\u{1D78B}'),
                _ => None,
            }
        }
        (false, false) => None,
    }
}

// ---------- Low-level OpenType / CFF binary readers ----------

#[inline]
fn read_u16(b: &[u8], off: usize) -> Option<u16> {
    let s = b.get(off..off + 2)?;
    Some(u16::from_be_bytes([s[0], s[1]]))
}

#[inline]
fn read_i16(b: &[u8], off: usize) -> Option<i16> {
    let s = b.get(off..off + 2)?;
    Some(i16::from_be_bytes([s[0], s[1]]))
}

#[inline]
fn read_u32(b: &[u8], off: usize) -> Option<u32> {
    let s = b.get(off..off + 4)?;
    Some(u32::from_be_bytes([s[0], s[1], s[2], s[3]]))
}

#[inline]
fn read_i32(b: &[u8], off: usize) -> Option<i32> {
    let s = b.get(off..off + 4)?;
    Some(i32::from_be_bytes([s[0], s[1], s[2], s[3]]))
}

fn read_offset(b: &[u8], off: usize, size: usize) -> Option<usize> {
    let s = b.get(off..off + size)?;
    let mut v = 0usize;
    for &byte in s {
        v = (v << 8) | (byte as usize);
    }
    Some(v)
}

fn lookup_cmap_format12(b: &[u8], sub: usize, cp: u32) -> Option<u16> {
    let num_groups = read_u32(b, sub + 12)? as usize;
    let base = sub + 16;
    let mut lo = 0usize;
    let mut hi = num_groups;
    while lo < hi {
        let mid = lo + (hi - lo) / 2;
        let rec = base + mid * 12;
        let start = read_u32(b, rec)?;
        let end = read_u32(b, rec + 4)?;
        if cp < start {
            hi = mid;
        } else if cp > end {
            lo = mid + 1;
        } else {
            let start_gid = read_u32(b, rec + 8)?;
            return Some((start_gid + (cp - start)) as u16);
        }
    }
    None
}

fn lookup_cmap_format4(b: &[u8], sub: usize, cp: u16) -> Option<u16> {
    let seg_count = (read_u16(b, sub + 6)? / 2) as usize;
    let end_base = sub + 14;
    let start_base = end_base + seg_count * 2 + 2;
    let delta_base = start_base + seg_count * 2;
    let range_base = delta_base + seg_count * 2;

    let mut lo = 0usize;
    let mut hi = seg_count;
    while lo < hi {
        let mid = lo + (hi - lo) / 2;
        let end_code = read_u16(b, end_base + mid * 2)?;
        if cp > end_code {
            lo = mid + 1;
        } else {
            hi = mid;
        }
    }
    if lo >= seg_count {
        return None;
    }
    let start_code = read_u16(b, start_base + lo * 2)?;
    if cp < start_code {
        return None;
    }
    let id_delta = read_i16(b, delta_base + lo * 2)?;
    let range_off_pos = range_base + lo * 2;
    let id_range_off = read_u16(b, range_off_pos)?;
    if id_range_off == 0 {
        return Some((cp as i32 + id_delta as i32) as u16);
    }
    let glyph_off = range_off_pos + id_range_off as usize + (cp - start_code) as usize * 2;
    let gid = read_u16(b, glyph_off)?;
    if gid == 0 {
        None
    } else {
        Some((gid as i32 + id_delta as i32) as u16)
    }
}

fn lookup_fd_select(b: &[u8], off: usize, gid: u16) -> Option<usize> {
    let fmt = *b.get(off)?;
    match fmt {
        0 => Some(*b.get(off + 1 + gid as usize)? as usize),
        3 => {
            let n_ranges = read_u16(b, off + 1)? as usize;
            let base = off + 3;
            let mut lo = 0usize;
            let mut hi = n_ranges;
            while lo < hi {
                let mid = lo + (hi - lo) / 2;
                let first = read_u16(b, base + mid * 3)?;
                let next_first = read_u16(b, base + (mid + 1) * 3)?;
                if gid < first {
                    hi = mid;
                } else if gid >= next_first {
                    lo = mid + 1;
                } else {
                    return Some(*b.get(base + mid * 3 + 2)? as usize);
                }
            }
            None
        }
        _ => None,
    }
}

#[derive(Default)]
struct CffDict {
    charstrings_offset: Option<usize>,
    private: Option<(usize, usize)>,
    subrs_offset: Option<usize>,
    fd_array_offset: Option<usize>,
    fd_select_offset: Option<usize>,
}

fn parse_cff_dict(bytes: &[u8]) -> CffDict {
    let mut dict = CffDict::default();
    let mut nums: Vec<f64> = Vec::new();
    let mut i = 0usize;
    while i < bytes.len() {
        let b0 = bytes[i];
        if b0 <= 21 {
            let op = if b0 == 12 {
                i += 1;
                if i >= bytes.len() {
                    break;
                }
                1200 + bytes[i] as u32
            } else {
                b0 as u32
            };
            match op {
                17 => {
                    if let Some(&v) = nums.first() {
                        dict.charstrings_offset = Some(v as usize);
                    }
                }
                18 => {
                    if nums.len() >= 2 {
                        dict.private = Some((nums[0] as usize, nums[1] as usize));
                    }
                }
                19 => {
                    if let Some(&v) = nums.first() {
                        dict.subrs_offset = Some(v as usize);
                    }
                }
                1236 => {
                    if let Some(&v) = nums.first() {
                        dict.fd_array_offset = Some(v as usize);
                    }
                }
                1237 => {
                    if let Some(&v) = nums.first() {
                        dict.fd_select_offset = Some(v as usize);
                    }
                }
                _ => {}
            }
            nums.clear();
            i += 1;
        } else if b0 == 28 {
            if let Some(v) = read_i16(bytes, i + 1) {
                nums.push(v as f64);
            }
            i += 3;
        } else if b0 == 29 {
            if let Some(v) = read_i32(bytes, i + 1) {
                nums.push(v as f64);
            }
            i += 5;
        } else if b0 == 30 {
            // BCD real number: skip nibbles until 0xF
            i += 1;
            let mut s = String::new();
            'bcd: while i < bytes.len() {
                let byte = bytes[i];
                i += 1;
                for nib in [byte >> 4, byte & 0x0F] {
                    match nib {
                        0..=9 => s.push((b'0' + nib) as char),
                        0xA => s.push('.'),
                        0xB => s.push('E'),
                        0xC => s.push_str("E-"),
                        0xE => s.push('-'),
                        0xF => break 'bcd,
                        _ => {}
                    }
                }
            }
            nums.push(s.parse::<f64>().unwrap_or(0.0));
        } else if (32..=246).contains(&b0) {
            nums.push((b0 as i32 - 139) as f64);
            i += 1;
        } else if (247..=250).contains(&b0) {
            if i + 1 < bytes.len() {
                let b1 = bytes[i + 1] as i32;
                nums.push(((b0 as i32 - 247) * 256 + b1 + 108) as f64);
            }
            i += 2;
        } else if (251..=254).contains(&b0) {
            if i + 1 < bytes.len() {
                let b1 = bytes[i + 1] as i32;
                nums.push((-(b0 as i32 - 251) * 256 - b1 - 108) as f64);
            }
            i += 2;
        } else {
            i += 1;
        }
    }
    dict
}

fn parse_private_subrs(data: &[u8], priv_off: usize, priv_size: usize) -> Option<CffIndex> {
    let priv_bytes = data.get(priv_off..priv_off + priv_size)?;
    let d = parse_cff_dict(priv_bytes);
    let subrs_rel = d.subrs_offset?;
    CffIndex::parse(data, priv_off + subrs_rel)
}

// ---------- OpenType MATH Table Parser ----------

struct ParsedMathTable {
    axis_em: f32,
    accent_base_height_em: f32,
    overbar_gap_em: f32,
    overbar_rule_em: f32,
    underbar_gap_em: f32,
    underbar_rule_em: f32,
    display_op_min_height: u16,
    min_connector_overlap: u16,
    radical_rule_em: f32,
    italic_corr: Vec<(u16, i16)>,
    top_accent: Vec<(u16, i16)>,
    vert_variants: Vec<(u16, VertConstruction)>,
    horiz_variants: Vec<(u16, VertConstruction)>,
}

impl Default for ParsedMathTable {
    fn default() -> Self {
        Self {
            axis_em: 0.25,
            accent_base_height_em: 0.45,
            overbar_gap_em: 0.12,
            overbar_rule_em: 0.04,
            underbar_gap_em: 0.12,
            underbar_rule_em: 0.04,
            display_op_min_height: 1300,
            min_connector_overlap: 20,
            radical_rule_em: 0.04,
            italic_corr: Vec::new(),
            top_accent: Vec::new(),
            vert_variants: Vec::new(),
            horiz_variants: Vec::new(),
        }
    }
}

fn read_coverage_gids(b: &[u8], off: usize) -> Vec<u16> {
    let Some(fmt) = read_u16(b, off) else {
        return Vec::new();
    };
    let mut gids = Vec::new();
    match fmt {
        1 => {
            let cnt = read_u16(b, off + 2).unwrap_or(0) as usize;
            for i in 0..cnt {
                if let Some(g) = read_u16(b, off + 4 + i * 2) {
                    gids.push(g);
                }
            }
        }
        2 => {
            let cnt = read_u16(b, off + 2).unwrap_or(0) as usize;
            for i in 0..cnt {
                let rec = off + 4 + i * 6;
                if let (Some(s), Some(e)) = (read_u16(b, rec), read_u16(b, rec + 2)) {
                    for g in s..=e {
                        gids.push(g);
                    }
                }
            }
        }
        _ => {}
    }
    gids
}

fn parse_math_table(b: &[u8], math_off: usize, units_per_em: f32) -> Option<ParsedMathTable> {
    if read_u16(b, math_off)? != 1 {
        return None;
    }
    let const_rel = read_u16(b, math_off + 4)? as usize;
    let glyph_info_rel = read_u16(b, math_off + 6)? as usize;
    let variants_rel = read_u16(b, math_off + 8)? as usize;

    let mut out = ParsedMathTable::default();

    // 1. MathConstants
    if const_rel > 0 {
        let c = math_off + const_rel;
        if let Some(domh) = read_u16(b, c + 6) {
            if domh > 0 {
                out.display_op_min_height = domh;
            }
        }
        if let Some(axis) = read_i16(b, c + 12) {
            out.axis_em = (axis as f32 / units_per_em).clamp(0.10, 0.45);
        }
        if let Some(abh) = read_i16(b, c + 16) {
            if abh > 0 {
                out.accent_base_height_em = (abh as f32 / units_per_em).clamp(0.30, 0.70);
            }
        }
        if let Some(ovg) = read_i16(b, c + 164) {
            if ovg > 0 {
                out.overbar_gap_em = (ovg as f32 / units_per_em).clamp(0.05, 0.30);
            }
        }
        if let Some(ort) = read_i16(b, c + 168) {
            if ort > 0 {
                out.overbar_rule_em = (ort as f32 / units_per_em).clamp(0.02, 0.10);
            }
        }
        if let Some(uvg) = read_i16(b, c + 176) {
            if uvg > 0 {
                out.underbar_gap_em = (uvg as f32 / units_per_em).clamp(0.05, 0.30);
            }
        }
        if let Some(urt) = read_i16(b, c + 180) {
            if urt > 0 {
                out.underbar_rule_em = (urt as f32 / units_per_em).clamp(0.02, 0.10);
            }
        }
        if let Some(rrt) = read_i16(b, c + 196) {
            if rrt > 0 {
                out.radical_rule_em = (rrt as f32 / units_per_em).clamp(0.02, 0.10);
            }
        }
    }

    // 2. MathGlyphInfo -> MathItalicsCorrectionInfo & MathTopAccentAttachment
    if glyph_info_rel > 0 {
        let gi = math_off + glyph_info_rel;
        if let Some(ic_rel) = read_u16(b, gi) {
            if ic_rel > 0 {
                let ic_off = gi + ic_rel as usize;
                if let (Some(cov_rel), Some(cnt)) =
                    (read_u16(b, ic_off), read_u16(b, ic_off + 2))
                {
                    let cov = read_coverage_gids(b, ic_off + cov_rel as usize);
                    let n = (cnt as usize).min(cov.len());
                    for i in 0..n {
                        if let Some(val) = read_i16(b, ic_off + 4 + i * 4) {
                            out.italic_corr.push((cov[i], val));
                        }
                    }
                    out.italic_corr.sort_by_key(|&(g, _)| g);
                }
            }
        }
        if let Some(taa_rel) = read_u16(b, gi + 2) {
            if taa_rel > 0 {
                let taa_off = gi + taa_rel as usize;
                if let (Some(cov_rel), Some(cnt)) =
                    (read_u16(b, taa_off), read_u16(b, taa_off + 2))
                {
                    let cov = read_coverage_gids(b, taa_off + cov_rel as usize);
                    let n = (cnt as usize).min(cov.len());
                    for i in 0..n {
                        if let Some(val) = read_i16(b, taa_off + 4 + i * 4) {
                            out.top_accent.push((cov[i], val));
                        }
                    }
                    out.top_accent.sort_by_key(|&(g, _)| g);
                }
            }
        }
    }

    // 3. MathVariants -> vertical & horizontal variants and assemblies
    if variants_rel > 0 {
        let voff = math_off + variants_rel;
        if let Some(mco) = read_u16(b, voff) {
            out.min_connector_overlap = mco;
        }
        let vert_cov_rel = read_u16(b, voff + 2).unwrap_or(0) as usize;
        let horiz_cov_rel = read_u16(b, voff + 4).unwrap_or(0) as usize;
        let vert_cnt = read_u16(b, voff + 6).unwrap_or(0) as usize;
        let horiz_cnt = read_u16(b, voff + 8).unwrap_or(0) as usize;

        if vert_cov_rel > 0 && vert_cnt > 0 {
            parse_math_constructions(
                b,
                voff,
                vert_cov_rel,
                vert_cnt,
                voff + 10,
                &mut out.vert_variants,
            );
        }
        if horiz_cov_rel > 0 && horiz_cnt > 0 {
            parse_math_constructions(
                b,
                voff,
                horiz_cov_rel,
                horiz_cnt,
                voff + 10 + vert_cnt * 2,
                &mut out.horiz_variants,
            );
        }
    }

    Some(out)
}

fn parse_math_constructions(
    b: &[u8],
    voff: usize,
    cov_rel: usize,
    cnt: usize,
    offsets_base: usize,
    out: &mut Vec<(u16, VertConstruction)>,
) {
    let cov = read_coverage_gids(b, voff + cov_rel);
    let n = cnt.min(cov.len());
    for i in 0..n {
        let Some(constr_rel) = read_u16(b, offsets_base + i * 2) else {
            continue;
        };
        if constr_rel == 0 {
            continue;
        }
        let coff = voff + constr_rel as usize;
        let asm_rel = read_u16(b, coff).unwrap_or(0) as usize;
        let v_count = read_u16(b, coff + 2).unwrap_or(0) as usize;

        let mut variants = Vec::with_capacity(v_count);
        for k in 0..v_count {
            let rec = coff + 4 + k * 4;
            if let (Some(vgid), Some(adv)) = (read_u16(b, rec), read_u16(b, rec + 2)) {
                variants.push(VertVariant {
                    gid: vgid,
                    advance: adv,
                });
            }
        }

        let mut assembly_parts = Vec::new();
        let mut assembly_italic_corr = 0i16;
        if asm_rel > 0 {
            let aoff = coff + asm_rel;
            assembly_italic_corr = read_i16(b, aoff).unwrap_or(0);
            let p_count = read_u16(b, aoff + 4).unwrap_or(0) as usize;
            for p in 0..p_count {
                let po = aoff + 6 + p * 10;
                if let (Some(pgid), Some(sc), Some(ec), Some(fa), Some(fl)) = (
                    read_u16(b, po),
                    read_u16(b, po + 2),
                    read_u16(b, po + 4),
                    read_u16(b, po + 6),
                    read_u16(b, po + 8),
                ) {
                    assembly_parts.push(GlyphAssemblyPart {
                        gid: pgid,
                        start_connector: sc,
                        end_connector: ec,
                        full_advance: fa,
                        is_extender: (fl & 0x0001) != 0,
                    });
                }
            }
        }

        out.push((
            cov[i],
            VertConstruction {
                variants,
                assembly_parts,
                assembly_italic_corr,
            },
        ));
    }
    out.sort_by_key(|(g, _)| *g);
}

// ---------- Type 2 CharString Interpreter ----------

struct CharStringInterpreter<'a> {
    buf: &'a [u8],
    global_subrs: CffIndex,
    local_subrs: Option<CffIndex>,
    origin_x: f32,
    baseline_y: f32,
    scale_x: f32,
    scale_y: f32,
    emit_path: bool,
    stack: Vec<f32>,
    cx: f32,
    cy: f32,
    min_x: f32,
    min_y: f32,
    max_x: f32,
    max_y: f32,
    has_bounds: bool,
    in_subpath: bool,
    has_checked_width: bool,
    num_stems: usize,
    finished: bool,
    path: String,
}

impl<'a> CharStringInterpreter<'a> {
    fn new(
        buf: &'a [u8],
        global_subrs: CffIndex,
        local_subrs: Option<CffIndex>,
        origin_x: f32,
        baseline_y: f32,
        scale_x: f32,
        scale_y: f32,
        emit_path: bool,
    ) -> Self {
        Self {
            buf,
            global_subrs,
            local_subrs,
            origin_x,
            baseline_y,
            scale_x,
            scale_y,
            emit_path,
            stack: Vec::with_capacity(48),
            cx: 0.0,
            cy: 0.0,
            min_x: f32::INFINITY,
            min_y: f32::INFINITY,
            max_x: f32::NEG_INFINITY,
            max_y: f32::NEG_INFINITY,
            has_bounds: false,
            in_subpath: false,
            has_checked_width: false,
            num_stems: 0,
            finished: false,
            path: if emit_path {
                String::with_capacity(128)
            } else {
                String::new()
            },
        }
    }

    #[inline]
    fn include_pt(&mut self, x: f32, y: f32) {
        self.min_x = self.min_x.min(x);
        self.min_y = self.min_y.min(y);
        self.max_x = self.max_x.max(x);
        self.max_y = self.max_y.max(y);
        self.has_bounds = true;
    }

    #[inline]
    fn tx(&self, x: f32) -> f32 {
        self.origin_x + x * self.scale_x
    }

    #[inline]
    fn ty(&self, y: f32) -> f32 {
        self.baseline_y - y * self.scale_y
    }

    fn move_to_rel(&mut self, dx: f32, dy: f32) {
        if self.in_subpath && self.emit_path {
            self.path.push_str(" Z");
        }
        self.cx += dx;
        self.cy += dy;
        self.include_pt(self.cx, self.cy);
        self.in_subpath = true;
        if self.emit_path {
            if !self.path.is_empty() {
                self.path.push(' ');
            }
            self.path
                .push_str(&format!("M {:.2} {:.2}", self.tx(self.cx), self.ty(self.cy)));
        }
    }

    fn line_to_rel(&mut self, dx: f32, dy: f32) {
        self.cx += dx;
        self.cy += dy;
        self.include_pt(self.cx, self.cy);
        if self.emit_path {
            self.path
                .push_str(&format!(" L {:.2} {:.2}", self.tx(self.cx), self.ty(self.cy)));
        }
    }

    fn curve_to_rel(&mut self, dx1: f32, dy1: f32, dx2: f32, dy2: f32, dx3: f32, dy3: f32) {
        let x1 = self.cx + dx1;
        let y1 = self.cy + dy1;
        let x2 = x1 + dx2;
        let y2 = y1 + dy2;
        let x3 = x2 + dx3;
        let y3 = y2 + dy3;
        self.include_pt(x1, y1);
        self.include_pt(x2, y2);
        self.include_pt(x3, y3);
        self.cx = x3;
        self.cy = y3;
        if self.emit_path {
            self.path.push_str(&format!(
                " C {:.2} {:.2} {:.2} {:.2} {:.2} {:.2}",
                self.tx(x1),
                self.ty(y1),
                self.tx(x2),
                self.ty(y2),
                self.tx(x3),
                self.ty(y3)
            ));
        }
    }

    fn consume_optional_width(&mut self, expected_even: bool) {
        if !self.has_checked_width {
            self.has_checked_width = true;
            if expected_even {
                if self.stack.len() % 2 == 1 {
                    self.stack.remove(0);
                }
            } else if self.stack.len() % 2 == 0 && !self.stack.is_empty() {
                self.stack.remove(0);
            }
        }
    }

    fn exec(&mut self, cs: &[u8], depth: usize) {
        if depth > 16 || self.finished {
            return;
        }
        let mut i = 0usize;
        while i < cs.len() && !self.finished {
            let b0 = cs[i];
            match b0 {
                // Stem hints
                1 | 3 | 18 | 23 => {
                    self.consume_optional_width(true);
                    self.num_stems += self.stack.len() / 2;
                    self.stack.clear();
                    i += 1;
                }
                // Hintmask / cntrmask
                19 | 20 => {
                    self.consume_optional_width(true);
                    self.num_stems += self.stack.len() / 2;
                    self.stack.clear();
                    let mask_bytes = (self.num_stems + 7) / 8;
                    i += 1 + mask_bytes;
                }
                // vmoveto
                4 => {
                    self.consume_optional_width(false);
                    if let Some(&dy) = self.stack.first() {
                        self.move_to_rel(0.0, dy);
                    }
                    self.stack.clear();
                    i += 1;
                }
                // rmoveto
                21 => {
                    self.consume_optional_width(true);
                    if self.stack.len() >= 2 {
                        let dx = self.stack[0];
                        let dy = self.stack[1];
                        self.move_to_rel(dx, dy);
                    }
                    self.stack.clear();
                    i += 1;
                }
                // hmoveto
                22 => {
                    self.consume_optional_width(false);
                    if let Some(&dx) = self.stack.first() {
                        self.move_to_rel(dx, 0.0);
                    }
                    self.stack.clear();
                    i += 1;
                }
                // rlineto
                5 => {
                    let args = std::mem::take(&mut self.stack);
                    for chunk in args.chunks_exact(2) {
                        self.line_to_rel(chunk[0], chunk[1]);
                    }
                    i += 1;
                }
                // hlineto
                6 => {
                    let args = std::mem::take(&mut self.stack);
                    let mut horiz = true;
                    for &v in &args {
                        if horiz {
                            self.line_to_rel(v, 0.0);
                        } else {
                            self.line_to_rel(0.0, v);
                        }
                        horiz = !horiz;
                    }
                    i += 1;
                }
                // vlineto
                7 => {
                    let args = std::mem::take(&mut self.stack);
                    let mut horiz = false;
                    for &v in &args {
                        if horiz {
                            self.line_to_rel(v, 0.0);
                        } else {
                            self.line_to_rel(0.0, v);
                        }
                        horiz = !horiz;
                    }
                    i += 1;
                }
                // rrcurveto
                8 => {
                    let args = std::mem::take(&mut self.stack);
                    for c in args.chunks_exact(6) {
                        self.curve_to_rel(c[0], c[1], c[2], c[3], c[4], c[5]);
                    }
                    i += 1;
                }
                // rcurveline
                24 => {
                    let args = std::mem::take(&mut self.stack);
                    if args.len() >= 8 {
                        let line_start = args.len() - 2;
                        for c in args[..line_start].chunks_exact(6) {
                            self.curve_to_rel(c[0], c[1], c[2], c[3], c[4], c[5]);
                        }
                        self.line_to_rel(args[line_start], args[line_start + 1]);
                    }
                    i += 1;
                }
                // rlinecurve
                25 => {
                    let args = std::mem::take(&mut self.stack);
                    if args.len() >= 8 {
                        let curve_start = args.len() - 6;
                        for c in args[..curve_start].chunks_exact(2) {
                            self.line_to_rel(c[0], c[1]);
                        }
                        let c = &args[curve_start..];
                        self.curve_to_rel(c[0], c[1], c[2], c[3], c[4], c[5]);
                    }
                    i += 1;
                }
                // vvcurveto
                26 => {
                    let args = std::mem::take(&mut self.stack);
                    let mut idx = 0usize;
                    let mut first_dx1 = if args.len() % 4 == 1 {
                        idx = 1;
                        args[0]
                    } else {
                        0.0
                    };
                    while idx + 4 <= args.len() {
                        self.curve_to_rel(
                            first_dx1,
                            args[idx],
                            args[idx + 1],
                            args[idx + 2],
                            0.0,
                            args[idx + 3],
                        );
                        first_dx1 = 0.0;
                        idx += 4;
                    }
                    i += 1;
                }
                // hhcurveto
                27 => {
                    let args = std::mem::take(&mut self.stack);
                    let mut idx = 0usize;
                    let mut first_dy1 = if args.len() % 4 == 1 {
                        idx = 1;
                        args[0]
                    } else {
                        0.0
                    };
                    while idx + 4 <= args.len() {
                        self.curve_to_rel(
                            args[idx],
                            first_dy1,
                            args[idx + 1],
                            args[idx + 2],
                            args[idx + 3],
                            0.0,
                        );
                        first_dy1 = 0.0;
                        idx += 4;
                    }
                    i += 1;
                }
                // vhcurveto (30) & hvcurveto (31)
                30 | 31 => {
                    let args = std::mem::take(&mut self.stack);
                    let mut horiz = b0 == 31;
                    let mut idx = 0usize;
                    while idx + 4 <= args.len() {
                        let has_extra = idx + 5 == args.len();
                        let extra = if has_extra { args[idx + 4] } else { 0.0 };
                        if horiz {
                            self.curve_to_rel(
                                args[idx],
                                0.0,
                                args[idx + 1],
                                args[idx + 2],
                                extra,
                                args[idx + 3],
                            );
                        } else {
                            self.curve_to_rel(
                                0.0,
                                args[idx],
                                args[idx + 1],
                                args[idx + 2],
                                args[idx + 3],
                                extra,
                            );
                        }
                        horiz = !horiz;
                        idx += if has_extra { 5 } else { 4 };
                    }
                    i += 1;
                }
                // callsubr
                10 => {
                    i += 1;
                    if let (Some(subr_num), Some(lsub)) = (self.stack.pop(), self.local_subrs) {
                        let real = subr_num as i32 + lsub.subr_bias();
                        if real >= 0 {
                            if let Some(sub) = lsub.get(self.buf, real as usize) {
                                self.exec(sub, depth + 1);
                            }
                        }
                    }
                }
                // callgsubr
                29 => {
                    i += 1;
                    if let Some(subr_num) = self.stack.pop() {
                        let real = subr_num as i32 + self.global_subrs.subr_bias();
                        if real >= 0 {
                            if let Some(sub) = self.global_subrs.get(self.buf, real as usize) {
                                self.exec(sub, depth + 1);
                            }
                        }
                    }
                }
                // return
                11 => return,
                // endchar
                14 => {
                    self.consume_optional_width(true);
                    self.stack.clear();
                    self.finished = true;
                    return;
                }
                // Two-byte escape operators (12 <op2>)
                12 => {
                    i += 1;
                    if i >= cs.len() {
                        break;
                    }
                    let op2 = cs[i];
                    i += 1;
                    match op2 {
                        // hflex
                        34 => {
                            let a = std::mem::take(&mut self.stack);
                            if a.len() >= 7 {
                                self.curve_to_rel(a[0], 0.0, a[1], a[2], a[3], 0.0);
                                self.curve_to_rel(a[4], 0.0, a[5], -a[2], a[6], 0.0);
                            }
                        }
                        // flex
                        35 => {
                            let a = std::mem::take(&mut self.stack);
                            if a.len() >= 12 {
                                self.curve_to_rel(a[0], a[1], a[2], a[3], a[4], a[5]);
                                self.curve_to_rel(a[6], a[7], a[8], a[9], a[10], a[11]);
                            }
                        }
                        // hflex1
                        36 => {
                            let a = std::mem::take(&mut self.stack);
                            if a.len() >= 9 {
                                self.curve_to_rel(a[0], a[1], a[2], a[3], a[4], 0.0);
                                self.curve_to_rel(a[5], 0.0, a[6], a[7], a[8], -(a[1] + a[3] + a[7]));
                            }
                        }
                        // flex1
                        37 => {
                            let a = std::mem::take(&mut self.stack);
                            if a.len() >= 11 {
                                let sx = a[0] + a[2] + a[4] + a[6] + a[8];
                                let sy = a[1] + a[3] + a[5] + a[7] + a[9];
                                let (dx6, dy6) = if sx.abs() > sy.abs() {
                                    (a[10], -sy)
                                } else {
                                    (-sx, a[10])
                                };
                                self.curve_to_rel(a[0], a[1], a[2], a[3], a[4], a[5]);
                                self.curve_to_rel(a[6], a[7], a[8], a[9], dx6, dy6);
                            }
                        }
                        // Arithmetic / stack ops (rarely used in CFF, handle basic ones gracefully)
                        9 => {
                            if let Some(v) = self.stack.last_mut() {
                                *v = v.abs();
                            }
                        }
                        10 => {
                            if let (Some(b), Some(a)) = (self.stack.pop(), self.stack.pop()) {
                                self.stack.push(a + b);
                            }
                        }
                        11 => {
                            if let (Some(b), Some(a)) = (self.stack.pop(), self.stack.pop()) {
                                self.stack.push(a - b);
                            }
                        }
                        12 => {
                            if let (Some(b), Some(a)) = (self.stack.pop(), self.stack.pop()) {
                                self.stack.push(if b.abs() > 1e-6 { a / b } else { 0.0 });
                            }
                        }
                        14 => {
                            if let Some(v) = self.stack.last_mut() {
                                *v = -*v;
                            }
                        }
                        18 => {
                            self.stack.pop();
                        }
                        24 => {
                            if let (Some(b), Some(a)) = (self.stack.pop(), self.stack.pop()) {
                                self.stack.push(a * b);
                            }
                        }
                        27 => {
                            if let Some(&v) = self.stack.last() {
                                self.stack.push(v);
                            }
                        }
                        28 => {
                            let len = self.stack.len();
                            if len >= 2 {
                                self.stack.swap(len - 1, len - 2);
                            }
                        }
                        _ => {}
                    }
                }
                // Numbers
                28 => {
                    if let Some(v) = read_i16(cs, i + 1) {
                        self.stack.push(v as f32);
                    }
                    i += 3;
                }
                32..=246 => {
                    self.stack.push((b0 as i32 - 139) as f32);
                    i += 1;
                }
                247..=250 => {
                    if i + 1 < cs.len() {
                        let b1 = cs[i + 1] as i32;
                        self.stack
                            .push(((b0 as i32 - 247) * 256 + b1 + 108) as f32);
                    }
                    i += 2;
                }
                251..=254 => {
                    if i + 1 < cs.len() {
                        let b1 = cs[i + 1] as i32;
                        self.stack
                            .push((-(b0 as i32 - 251) * 256 - b1 - 108) as f32);
                    }
                    i += 2;
                }
                255 => {
                    if let Some(v) = read_i32(cs, i + 1) {
                        self.stack.push(v as f32 / 65536.0);
                    }
                    i += 5;
                }
                _ => {
                    i += 1;
                }
            }
        }
    }
}
