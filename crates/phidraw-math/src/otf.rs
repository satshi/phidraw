use crate::layout::{FontRole, PositionedGlyph};

/// Parsed OpenType CFF 1.0 font (supports single `.otf` files and `.ttc` collections).
/// Extracts exact glyph advance widths (`hmtx`) and cubic Bézier vector outlines (`CFF ` Type 2 CharStrings)
/// with zero external dependencies.
#[derive(Clone)]
pub struct OtfFont {
    data: Vec<u8>,
    units_per_em: f32,
    num_h_metrics: usize,
    hmtx_offset: usize,
    cmap_f12_offset: Option<usize>,
    cmap_f4_offset: Option<usize>,
    cff_offset: usize,
    charstrings: CffIndex,
    global_subrs: CffIndex,
    default_local_subrs: Option<CffIndex>,
    fd_local_subrs: Vec<Option<CffIndex>>,
    fd_select_offset: Option<usize>,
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
        Self::from_bytes_with_face(data, 0)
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
                _ => {}
            }
        }

        let head_off = head_off?;
        let hhea_off = hhea_off?;
        let hmtx_offset = hmtx_off?;
        let cmap_off = cmap_off?;
        let cff_offset = cff_off?;

        let units_per_em = (read_u16(&data, head_off + 18)? as f32).max(1.0);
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

        // Parse CFF 1.0 header & top-level INDEXes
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
                    let subrs = fda_idx
                        .get(&data, i)
                        .and_then(|bytes| {
                            let d = parse_cff_dict(bytes);
                            let (ps, po) = d.private?;
                            parse_private_subrs(&data, cff_offset + po, ps)
                        });
                    fd_local_subrs.push(subrs);
                }
            }
        }
        let fd_select_offset = top_dict.fd_select_offset.map(|rel| cff_offset + rel);

        Some(Self {
            data,
            units_per_em,
            num_h_metrics,
            hmtx_offset,
            cmap_f12_offset,
            cmap_f4_offset,
            cff_offset,
            charstrings,
            global_subrs,
            default_local_subrs,
            fd_local_subrs,
            fd_select_offset,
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
        if let Some(fds_off) = self.fd_select_offset {
            if let Some(fd_idx) = lookup_fd_select(&self.data, fds_off, gid) {
                return self.fd_local_subrs.get(fd_idx).copied().flatten();
            }
        }
        self.default_local_subrs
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
        let _ = self.cff_offset;
        let cs = self.charstrings.get(&self.data, gid as usize)?;
        let local_subrs = self.local_subrs_for_glyph(gid);
        let scale = font_size / self.units_per_em;
        let mut interp = CharStringInterpreter {
            buf: &self.data,
            global_subrs: self.global_subrs,
            local_subrs,
            origin_x,
            baseline_y,
            scale,
            stack: Vec::with_capacity(48),
            cx: 0.0,
            cy: 0.0,
            in_subpath: false,
            has_checked_width: false,
            num_stems: 0,
            finished: false,
            path: String::with_capacity(128),
        };
        interp.exec(cs, 0);
        if interp.in_subpath {
            interp.path.push_str(" Z");
        }
        Some(interp.path)
    }
}

/// Collection of OpenType fonts used for authentic LaTeX math metrics and vector outline export.
#[derive(Clone, Default)]
pub struct FontSet {
    pub math: Option<OtfFont>,
    pub roman_regular: Option<OtfFont>,
    pub roman_italic: Option<OtfFont>,
    pub roman_bold: Option<OtfFont>,
    pub roman_bold_italic: Option<OtfFont>,
    pub cjk: Option<OtfFont>,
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
            || self.cjk.is_some()
    }

    pub fn load_font(&mut self, slot: &str, bytes: Vec<u8>) -> bool {
        let Some(font) = OtfFont::from_bytes(bytes) else {
            return false;
        };
        match slot {
            "math" => self.math = Some(font),
            "roman_regular" | "regular" => self.roman_regular = Some(font),
            "roman_italic" | "italic" => self.roman_italic = Some(font),
            "roman_bold" | "bold" => self.roman_bold = Some(font),
            "roman_bold_italic" | "bold_italic" => self.roman_bold_italic = Some(font),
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
            // 1. In Latin Modern Math, use true Unicode Mathematical Alphanumeric / Math Italic codepoints
            if let Some(ref mf) = self.math {
                if let Some(styled_ch) = map_math_styled_char(ch, italic, bold) {
                    if let Some(gid) = mf.glyph_id(styled_ch) {
                        return Some((mf, gid));
                    }
                }
            }
            // 2. For styled Latin letters/digits, check matching Latin Modern Roman face
            if ch.is_ascii() {
                let roman_choice = match (bold, italic) {
                    (false, false) => self.roman_regular.as_ref(),
                    (false, true) => self.roman_italic.as_ref(),
                    (true, false) => self.roman_bold.as_ref(),
                    (true, true) => self.roman_bold_italic.as_ref(),
                };
                if let Some(rf) = roman_choice {
                    if let Some(gid) = rf.glyph_id(ch) {
                        return Some((rf, gid));
                    }
                }
            }
            // 3. Direct lookup in Latin Modern Math
            if let Some(ref mf) = self.math {
                if let Some(gid) = mf.glyph_id(ch) {
                    return Some((mf, gid));
                }
            }
            // 4. Fallback to CJK if non-ASCII text appeared inside math (\text{...})
            if !ch.is_ascii() {
                if let Some(ref cf) = self.cjk {
                    if let Some(gid) = cf.glyph_id(ch) {
                        return Some((cf, gid));
                    }
                }
            }
            return None;
        }

        // FontRole::Body
        if ch.is_ascii() {
            let roman_choice = match (bold, italic) {
                (false, false) => self.roman_regular.as_ref(),
                (false, true) => self.roman_italic.as_ref(),
                (true, false) => self.roman_bold.as_ref(),
                (true, true) => self.roman_bold_italic.as_ref(),
            };
            if let Some(rf) = roman_choice {
                if let Some(gid) = rf.glyph_id(ch) {
                    return Some((rf, gid));
                }
            }
            if let Some(ref rf) = self.roman_regular {
                if let Some(gid) = rf.glyph_id(ch) {
                    return Some((rf, gid));
                }
            }
            if let Some(ref mf) = self.math {
                if let Some(gid) = mf.glyph_id(ch) {
                    return Some((mf, gid));
                }
            }
        } else {
            if let Some(ref cf) = self.cjk {
                if let Some(gid) = cf.glyph_id(ch) {
                    return Some((cf, gid));
                }
            }
            if let Some(ref mf) = self.math {
                if let Some(gid) = mf.glyph_id(ch) {
                    return Some((mf, gid));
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

// ---------- Type 2 CharString Interpreter ----------

struct CharStringInterpreter<'a> {
    buf: &'a [u8],
    global_subrs: CffIndex,
    local_subrs: Option<CffIndex>,
    origin_x: f32,
    baseline_y: f32,
    scale: f32,
    stack: Vec<f32>,
    cx: f32,
    cy: f32,
    in_subpath: bool,
    has_checked_width: bool,
    num_stems: usize,
    finished: bool,
    path: String,
}

impl<'a> CharStringInterpreter<'a> {
    #[inline]
    fn tx(&self, x: f32) -> f32 {
        self.origin_x + x * self.scale
    }

    #[inline]
    fn ty(&self, y: f32) -> f32 {
        self.baseline_y - y * self.scale
    }

    fn move_to_rel(&mut self, dx: f32, dy: f32) {
        if self.in_subpath {
            self.path.push_str(" Z");
        }
        self.cx += dx;
        self.cy += dy;
        self.in_subpath = true;
        if !self.path.is_empty() {
            self.path.push(' ');
        }
        self.path
            .push_str(&format!("M {:.2} {:.2}", self.tx(self.cx), self.ty(self.cy)));
    }

    fn line_to_rel(&mut self, dx: f32, dy: f32) {
        self.cx += dx;
        self.cy += dy;
        self.path
            .push_str(&format!(" L {:.2} {:.2}", self.tx(self.cx), self.ty(self.cy)));
    }

    fn curve_to_rel(&mut self, dx1: f32, dy1: f32, dx2: f32, dy2: f32, dx3: f32, dy3: f32) {
        let x1 = self.cx + dx1;
        let y1 = self.cy + dy1;
        let x2 = x1 + dx2;
        let y2 = y1 + dy2;
        let x3 = x2 + dx3;
        let y3 = y2 + dy3;
        self.cx = x3;
        self.cy = y3;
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
