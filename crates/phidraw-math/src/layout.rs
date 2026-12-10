use crate::macros::MacroTable;
use crate::otf::FontSet;
use crate::parser::{
    parse_latex_math, segment_mixed_text, AccentKind, DelimKind, ExtArrowKind, FracStyleOverride,
    MathFontStyle, MathNode, MatrixKind, Segment,
};
use crate::symbols::{
    char_metrics, to_blackboard_bold, to_calligraphic, to_fraktur, AtomClass, LargeOpKind,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FontRole {
    Body,
    MathSerif,
}

#[derive(Clone, Debug)]
pub struct PositionedGlyph {
    pub x: f32,
    pub y: f32,
    pub text: String,
    pub font_size: f32,
    pub role: FontRole,
    pub italic: bool,
    pub bold: bool,
    pub color: Option<String>,
}

#[derive(Clone, Debug)]
pub struct VectorPath {
    pub d: String,
    pub stroke_width: f32,
    pub fill: bool,
    pub color: Option<String>,
}

#[derive(Clone, Debug, Default)]
pub struct RichTextLayout {
    pub width: f32,
    pub height: f32,
    pub first_baseline_y: f32,
    pub glyphs: Vec<PositionedGlyph>,
    pub paths: Vec<VectorPath>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum MathStyle {
    Display,
    Text,
    Script,
    ScriptScript,
}

impl MathStyle {
    fn scale(self) -> f32 {
        match self {
            MathStyle::Display | MathStyle::Text => 1.0,
            MathStyle::Script => 0.70,
            MathStyle::ScriptScript => 0.56,
        }
    }

    fn script(self) -> MathStyle {
        match self {
            MathStyle::Display | MathStyle::Text => MathStyle::Script,
            MathStyle::Script | MathStyle::ScriptScript => MathStyle::ScriptScript,
        }
    }

    fn frac_child(self) -> MathStyle {
        match self {
            MathStyle::Display => MathStyle::Text,
            MathStyle::Text => MathStyle::Script,
            MathStyle::Script | MathStyle::ScriptScript => MathStyle::ScriptScript,
        }
    }
}

#[derive(Clone, Copy)]
struct LayoutCtx<'a> {
    base_size: f32,
    style: MathStyle,
    font_override: MathFontStyle,
    fonts: Option<&'a FontSet>,
}

impl<'a> LayoutCtx<'a> {
    fn fs(self) -> f32 {
        self.base_size * self.style.scale()
    }

    fn axis(self) -> f32 {
        let axis_em = self
            .fonts
            .and_then(|f| f.math.as_ref())
            .map(|mf| mf.math_axis_em())
            .unwrap_or(0.26);
        axis_em * self.fs()
    }
}

#[derive(Clone, Debug, Default)]
struct MathBox {
    width: f32,
    ascent: f32,
    descent: f32,
    /// Actual ink top above baseline (e.g. `~0.44em` for `x`, `~0.70em` for `H`), used for exact accent placement.
    tight_ascent: f32,
    /// Actual ink bottom below baseline (e.g. `~0.01em` for `x`, `~0.19em` for `p`), used for underbars/underbraces.
    tight_descent: f32,
    /// OpenType `MATH` horizontal top-accent anchor X coordinate (when base is a single glyph or accented glyph).
    top_accent_x: Option<f32>,
    italic_corr: f32,
    class: Option<AtomClass>,
    glyphs: Vec<PositionedGlyph>,
    paths: Vec<VectorPath>,
}

impl MathBox {
    fn effective_tight_ascent(&self) -> f32 {
        if self.tight_ascent > 1e-3 {
            self.tight_ascent
        } else {
            self.ascent
        }
    }

    fn effective_tight_descent(&self) -> f32 {
        if self.tight_descent > 1e-3 {
            self.tight_descent
        } else {
            self.descent
        }
    }

    fn translate(&mut self, dx: f32, dy: f32) {
        for g in &mut self.glyphs {
            g.x += dx;
            g.y += dy;
        }
        if dx.abs() > 1e-4 || dy.abs() > 1e-4 {
            for p in &mut self.paths {
                p.d = translate_svg_path(&p.d, dx, dy);
            }
        }
        if let Some(ref mut ax) = self.top_accent_x {
            *ax += dx;
        }
    }

    fn merge(&mut self, mut other: MathBox, dx: f32, dy: f32) {
        other.translate(dx, dy);
        self.glyphs.extend(other.glyphs);
        self.paths.extend(other.paths);
    }

    fn apply_color(&mut self, color: &str) {
        for g in &mut self.glyphs {
            if g.color.is_none() {
                g.color = Some(color.to_string());
            }
        }
        for p in &mut self.paths {
            if p.color.is_none() {
                p.color = Some(color.to_string());
            }
        }
    }
}

pub fn layout_rich_text(source: &str, base_font_size: f32, macros: &MacroTable) -> RichTextLayout {
    layout_rich_text_with_fonts(source, base_font_size, macros, None)
}

pub fn layout_rich_text_with_fonts(
    source: &str,
    base_font_size: f32,
    macros: &MacroTable,
    fonts: Option<&FontSet>,
) -> RichTextLayout {
    let fs = base_font_size.max(4.0);
    let lines = segment_mixed_text(source);

    struct LineBox {
        width: f32,
        ascent: f32,
        descent: f32,
        is_display_only: bool,
        content: MathBox,
    }

    let mut laid_lines: Vec<LineBox> = Vec::with_capacity(lines.len());

    for segs in lines {
        if segs.is_empty() {
            laid_lines.push(LineBox {
                width: 0.0,
                ascent: fs * 0.80,
                descent: fs * 0.24,
                is_display_only: false,
                content: MathBox::default(),
            });
            continue;
        }

        let is_display_only = segs.len() == 1 && matches!(segs[0], Segment::DisplayMath(_));
        let mut line_box = MathBox::default();
        let mut cursor_x = 0.0f32;
        let mut max_ascent = fs * 0.80;
        let mut max_descent = fs * 0.24;

        for seg in segs {
            match seg {
                Segment::Text(txt) => {
                    let tb = layout_plain_text_run(&txt, fs, FontRole::Body, fonts);
                    max_ascent = max_ascent.max(tb.ascent);
                    max_descent = max_descent.max(tb.descent);
                    let adv = tb.width;
                    line_box.merge(tb, cursor_x, 0.0);
                    cursor_x += adv;
                }
                Segment::InlineMath(latex) => {
                    let ast = parse_latex_math(&latex, macros);
                    let mb = layout_node(
                        &ast,
                        LayoutCtx {
                            base_size: fs,
                            style: MathStyle::Text,
                            font_override: MathFontStyle::Default,
                            fonts,
                        },
                    );
                    let pad = if cursor_x > 0.0 { fs * 0.06 } else { 0.0 };
                    cursor_x += pad;
                    max_ascent = max_ascent.max(mb.ascent);
                    max_descent = max_descent.max(mb.descent);
                    let adv = mb.width + mb.italic_corr + fs * 0.06;
                    line_box.merge(mb, cursor_x, 0.0);
                    cursor_x += adv;
                }
                Segment::DisplayMath(latex) => {
                    let ast = parse_latex_math(&latex, macros);
                    let mb = layout_node(
                        &ast,
                        LayoutCtx {
                            base_size: fs * 1.06,
                            style: MathStyle::Display,
                            font_override: MathFontStyle::Default,
                            fonts,
                        },
                    );
                    max_ascent = max_ascent.max(mb.ascent + fs * 0.15);
                    max_descent = max_descent.max(mb.descent + fs * 0.15);
                    let adv = mb.width + mb.italic_corr;
                    line_box.merge(mb, cursor_x, 0.0);
                    cursor_x += adv;
                }
            }
        }

        laid_lines.push(LineBox {
            width: cursor_x,
            ascent: max_ascent,
            descent: max_descent,
            is_display_only,
            content: line_box,
        });
    }

    let total_width = laid_lines
        .iter()
        .map(|l| l.width)
        .fold(0.0f32, f32::max);

    let mut out = RichTextLayout {
        width: total_width,
        height: 0.0,
        first_baseline_y: 0.0,
        glyphs: Vec::new(),
        paths: Vec::new(),
    };

    let mut cur_y = 0.0f32;
    let line_gap = fs * 0.26;
    for (idx, mut lb) in laid_lines.into_iter().enumerate() {
        let baseline_y = cur_y + lb.ascent;
        if idx == 0 {
            out.first_baseline_y = baseline_y;
        }
        let x_offset = if lb.is_display_only && total_width > lb.width {
            (total_width - lb.width) * 0.5
        } else {
            0.0
        };
        lb.content.translate(x_offset, baseline_y);
        out.glyphs.extend(lb.content.glyphs);
        out.paths.extend(lb.content.paths);
        cur_y = baseline_y + lb.descent;
        if idx + 1 < out_line_marker() {}
        out.height = cur_y;
        cur_y += line_gap;
    }

    out
}

#[inline]
fn out_line_marker() -> usize {
    0
}

fn layout_plain_text_run(
    txt: &str,
    fs: f32,
    role: FontRole,
    fonts: Option<&FontSet>,
) -> MathBox {
    let mut w = 0.0f32;
    for ch in txt.chars() {
        let adj = if let Some(real_em) = fonts.and_then(|f| f.measure_char_em(ch, role, false, false)) {
            real_em
        } else {
            let (cw, _) = char_metrics(ch, false);
            if ch.is_ascii_alphabetic() { cw * 0.96 } else { cw }
        };
        w += adj * fs;
    }
    MathBox {
        width: w,
        ascent: fs * 0.78,
        descent: fs * 0.22,
        italic_corr: 0.0,
        class: Some(AtomClass::Ord),
        glyphs: if txt.is_empty() {
            Vec::new()
        } else {
            vec![PositionedGlyph {
                x: 0.0,
                y: 0.0,
                text: txt.to_string(),
                font_size: fs,
                role,
                italic: false,
                bold: false,
                color: None,
            }]
        },
        paths: Vec::new(),
        ..MathBox::default()
    }
}

fn inter_atom_space_em(prev: Option<AtomClass>, curr: AtomClass, style: MathStyle) -> f32 {
    let is_script = matches!(style, MathStyle::Script | MathStyle::ScriptScript);
    let thin = 0.167;
    let med = if is_script { 0.0 } else { 0.222 };
    let thick = if is_script { 0.0 } else { 0.278 };

    match (prev, curr) {
        (None, _) => 0.0,
        (Some(AtomClass::Open), _) => 0.0,
        (_, AtomClass::Close) | (_, AtomClass::Punct) => 0.0,
        (Some(AtomClass::Punct), _) => thin,
        (Some(AtomClass::Rel), AtomClass::Rel) => 0.0,
        (Some(AtomClass::Rel), _) | (_, AtomClass::Rel) => thick,
        // Unary Bin was already converted to Ord by effective_class()
        (Some(AtomClass::Bin | AtomClass::Op), AtomClass::Bin) => 0.0,
        (Some(AtomClass::Bin), _) | (_, AtomClass::Bin) => med,
        (Some(AtomClass::Op), AtomClass::Ord | AtomClass::Op) => thin,
        (Some(AtomClass::Ord | AtomClass::Close), AtomClass::Op) => thin,
        _ => 0.0,
    }
}

fn effective_class(
    raw: AtomClass,
    prev: Option<AtomClass>,
) -> AtomClass {
    if raw == AtomClass::Bin
        && matches!(
            prev,
            None | Some(
                AtomClass::Bin
                    | AtomClass::Op
                    | AtomClass::Rel
                    | AtomClass::Open
                    | AtomClass::Punct
            )
        )
    {
        AtomClass::Ord
    } else {
        raw
    }
}

fn layout_node(node: &MathNode, ctx: LayoutCtx) -> MathBox {
    let fs = ctx.fs();
    match node {
        MathNode::Placeholder => {
            let w = fs * 0.48;
            let a = fs * 0.62;
            let d = fs * 0.12;
            let path = format!("M 0 {:.2} L {:.2} {:.2} L {:.2} {:.2} L 0 {:.2} Z", -a, w, -a, w, d, d);
            MathBox {
                width: w,
                ascent: a,
                descent: d,
                italic_corr: 0.0,
                class: Some(AtomClass::Ord),
                glyphs: Vec::new(),
                paths: vec![VectorPath {
                    d: path,
                    stroke_width: (fs * 0.05).max(0.75),
                    fill: false,
                    color: Some("#ef4444".to_string()),
                }],
                ..MathBox::default()
            }
        }
        MathNode::Space(em) => MathBox {
            width: (em * fs).max(-fs * 0.5),
            ..MathBox::default()
        },
        MathNode::Row(items) => {
            if items.len() == 1 {
                return layout_node(&items[0], ctx);
            }
            let mut out = MathBox::default();
            let mut x = 0.0f32;
            let mut prev_cls: Option<AtomClass> = None;
            let mut first_cls: Option<AtomClass> = None;

            for item in items {
                let b = layout_node(item, ctx);
                if let Some(raw_c) = b.class {
                    let eff_c = effective_class(raw_c, prev_cls);
                    let gap = inter_atom_space_em(prev_cls, eff_c, ctx.style) * fs;
                    x += gap;
                    if first_cls.is_none() {
                        first_cls = Some(eff_c);
                    }
                    prev_cls = Some(eff_c);
                }
                out.ascent = out.ascent.max(b.ascent);
                out.descent = out.descent.max(b.descent);
                out.tight_ascent = out.tight_ascent.max(b.effective_tight_ascent());
                out.tight_descent = out.tight_descent.max(b.effective_tight_descent());
                out.italic_corr = b.italic_corr;
                let w = b.width;
                out.merge(b, x, 0.0);
                x += w;
            }
            out.width = x.max(0.0);
            out.class = first_cls.or(Some(AtomClass::Ord));
            out
        }
        MathNode::Symbol {
            text,
            class,
            italic,
        } => {
            let (mapped_text, use_italic, use_bold, role) = match ctx.font_override {
                MathFontStyle::Default => (text.clone(), *italic, false, FontRole::MathSerif),
                MathFontStyle::Roman => (text.clone(), false, false, FontRole::MathSerif),
                MathFontStyle::Bold => (text.clone(), false, true, FontRole::MathSerif),
                MathFontStyle::Italic => (text.clone(), true, false, FontRole::MathSerif),
                MathFontStyle::BoldItalic => (text.clone(), true, true, FontRole::MathSerif),
                MathFontStyle::Text => (text.clone(), false, false, FontRole::Body),
                MathFontStyle::Blackboard => {
                    let s: String = text.chars().map(to_blackboard_bold).collect();
                    (s, false, false, FontRole::MathSerif)
                }
                MathFontStyle::Calligraphic => {
                    let s: String = text.chars().map(to_calligraphic).collect();
                    (s, false, false, FontRole::MathSerif)
                }
                MathFontStyle::Fraktur => {
                    let s: String = text.chars().map(to_fraktur).collect();
                    (s, false, false, FontRole::MathSerif)
                }
            };

            let mut width = 0.0f32;
            let mut last_ic = 0.0f32;
            let mut tight_ascent = 0.0f32;
            let mut tight_descent = 0.0f32;
            let mut single_accent_x = None;
            let char_count = mapped_text.chars().count();

            for ch in mapped_text.chars() {
                let (fallback_w, fallback_ic) = char_metrics(ch, use_italic);
                let cw = ctx
                    .fonts
                    .and_then(|f| f.measure_char_em(ch, role, use_italic, use_bold))
                    .unwrap_or(fallback_w);

                if let Some((ta_em, td_em, accent_x_em, font_ic_em)) = ctx
                    .fonts
                    .and_then(|f| f.symbol_accent_metrics_em(ch, role, use_italic, use_bold))
                {
                    tight_ascent = tight_ascent.max(ta_em * fs);
                    tight_descent = tight_descent.max(td_em * fs);
                    if char_count == 1 {
                        single_accent_x = accent_x_em.map(|ax| ax * fs);
                    }
                    last_ic = if font_ic_em > 0.0 {
                        font_ic_em * fs
                    } else {
                        fallback_ic * fs
                    };
                } else {
                    let (est_a, est_d) = estimate_char_tight_height_em(ch);
                    tight_ascent = tight_ascent.max(est_a * fs);
                    tight_descent = tight_descent.max(est_d * fs);
                    last_ic = fallback_ic * fs;
                }
                width += cw * fs;
            }

            MathBox {
                width,
                ascent: tight_ascent.max(fs * 0.74),
                descent: tight_descent.max(fs * 0.20),
                tight_ascent,
                tight_descent,
                top_accent_x: single_accent_x,
                italic_corr: last_ic,
                class: Some(*class),
                glyphs: vec![PositionedGlyph {
                    x: 0.0,
                    y: 0.0,
                    text: mapped_text,
                    font_size: fs,
                    role,
                    italic: use_italic,
                    bold: use_bold,
                    color: None,
                }],
                paths: Vec::new(),
            }
        }
        MathNode::FunctionOp { name, .. } => {
            let mut width = 0.0f32;
            for ch in name.chars() {
                let cw = ctx
                    .fonts
                    .and_then(|f| f.measure_char_em(ch, FontRole::MathSerif, false, false))
                    .unwrap_or_else(|| char_metrics(ch, false).0 * 0.94);
                width += cw * fs;
            }
            MathBox {
                width,
                ascent: fs * 0.74,
                descent: fs * 0.18,
                tight_ascent: fs * 0.68,
                tight_descent: fs * 0.05,
                top_accent_x: None,
                italic_corr: 0.0,
                class: Some(AtomClass::Op),
                glyphs: vec![PositionedGlyph {
                    x: 0.0,
                    y: 0.0,
                    text: name.clone(),
                    font_size: fs,
                    role: FontRole::MathSerif,
                    italic: false,
                    bold: false,
                    color: None,
                }],
                paths: Vec::new(),
            }
        }
        MathNode::LargeOp { kind, .. } => layout_large_op(*kind, ctx),
        MathNode::Styled { font, inner } => {
            let mut sub_ctx = ctx;
            sub_ctx.font_override = *font;
            layout_node(inner, sub_ctx)
        }
        MathNode::Colored { color, inner } => {
            let mut b = layout_node(inner, ctx);
            b.apply_color(color);
            b
        }
        MathNode::Scripts { base, sup, sub } => layout_scripts(base, sup.as_deref(), sub.as_deref(), ctx),
        MathNode::Frac {
            num,
            den,
            has_bar,
            style_override,
        } => layout_frac(num, den, *has_bar, *style_override, ctx),
        MathNode::Sqrt { index, radicand } => layout_sqrt(index.as_deref(), radicand, ctx),
        MathNode::Accent { kind, base } => layout_accent(*kind, base, ctx),
        MathNode::Delimited {
            left,
            segments,
            right,
        } => layout_delimited(*left, segments, *right, ctx),
        MathNode::Matrix { kind, rows } => layout_matrix(*kind, rows, ctx),
        MathNode::ExtArrow { kind, above, below } => {
            layout_ext_arrow(*kind, above, below.as_deref(), ctx)
        }
        MathNode::Stack {
            base,
            over,
            under,
            is_rel,
        } => layout_stack(base, over.as_deref(), under.as_deref(), *is_rel, ctx),
    }
}

fn layout_large_op(kind: LargeOpKind, ctx: LayoutCtx) -> MathBox {
    let fs = ctx.fs();
    let is_disp = ctx.style == MathStyle::Display;
    let axis = ctx.axis();

    // Prefer authentic OpenType MATH glyphs (Text & Display variants) from bundled Latin Modern Math
    if let Some(mf) = ctx.fonts.and_then(|f| f.math.as_ref()) {
        let ch = match kind {
            LargeOpKind::Sum => '∑',
            LargeOpKind::Prod => '∏',
            LargeOpKind::Coprod => '∐',
            LargeOpKind::Int => '∫',
            LargeOpKind::Iint => '∬',
            LargeOpKind::Iiint => '∭',
            LargeOpKind::Oint => '∮',
            LargeOpKind::BigCup => '⋃',
            LargeOpKind::BigCap => '⋂',
            LargeOpKind::BigOplus => '⨁',
            LargeOpKind::BigOtimes => '⨂',
        };
        if let Some(r) = mf.render_large_op(ch, is_disp, fs, axis) {
            let paths = r
                .paths
                .into_iter()
                .map(|d| VectorPath {
                    d,
                    stroke_width: 0.0,
                    fill: true,
                    color: None,
                })
                .collect();
            return MathBox {
                width: r.width,
                ascent: r.ascent.max(fs * 0.72),
                descent: r.descent.max(fs * 0.20),
                italic_corr: r.italic_corr,
                class: Some(AtomClass::Op),
                glyphs: Vec::new(),
                paths,
                ..MathBox::default()
            };
        }
    }

    let half_h = if is_disp { fs * 0.82 } else { fs * 0.56 };
    let top = -axis - half_h;
    let bot = -axis + half_h;
    let sw = (fs * 0.062).max(0.9);

    let mut paths = Vec::new();
    let mut glyphs = Vec::new();
    let width;
    let mut italic_corr = 0.0;

    match kind {
        LargeOpKind::Int | LargeOpKind::Iint | LargeOpKind::Iiint | LargeOpKind::Oint => {
            let count = match kind {
                LargeOpKind::Iint => 2,
                LargeOpKind::Iiint => 3,
                _ => 1,
            };
            let single_w = if is_disp { fs * 0.52 } else { fs * 0.42 };
            let step = fs * 0.28;
            width = single_w + (count - 1) as f32 * step;
            italic_corr = fs * 0.16;

            for k in 0..count {
                let ox = k as f32 * step;
                let d = build_integral_path(ox, top, bot, single_w);
                paths.push(VectorPath {
                    d,
                    stroke_width: sw * 1.08,
                    fill: false,
                    color: None,
                });
            }
            if kind == LargeOpKind::Oint {
                let cx = single_w * 0.50;
                let cy = -axis;
                let r = fs * 0.17;
                let k = r * 0.5523;
                let circle_d = format!(
                    "M {:.2} {:.2} C {:.2} {:.2} {:.2} {:.2} {:.2} {:.2} C {:.2} {:.2} {:.2} {:.2} {:.2} {:.2} C {:.2} {:.2} {:.2} {:.2} {:.2} {:.2} C {:.2} {:.2} {:.2} {:.2} {:.2} {:.2} Z",
                    cx, cy - r,
                    cx + k, cy - r, cx + r, cy - k, cx + r, cy,
                    cx + r, cy + k, cx + k, cy + r, cx, cy + r,
                    cx - k, cy + r, cx - r, cy + k, cx - r, cy,
                    cx - r, cy - k, cx - k, cy - r, cx, cy - r
                );
                paths.push(VectorPath {
                    d: circle_d,
                    stroke_width: sw * 0.9,
                    fill: false,
                    color: None,
                });
            }
        }
        LargeOpKind::Sum => {
            width = if is_disp { fs * 0.96 } else { fs * 0.76 };
            let w = width * 0.92;
            let x0 = width * 0.04;
            let x1 = x0 + w;
            let mid_x = x0 + w * 0.46;
            let mid_y = -axis;
            let serif = fs * 0.13;
            let d = format!(
                "M {:.2} {:.2} L {:.2} {:.2} L {:.2} {:.2} L {:.2} {:.2} L {:.2} {:.2} L {:.2} {:.2}",
                x1, top + serif,
                x1, top,
                x0, top,
                mid_x, mid_y,
                x0, bot,
                x1, bot
            ) + &format!(" L {:.2} {:.2}", x1, bot - serif);
            paths.push(VectorPath {
                d,
                stroke_width: sw * 1.05,
                fill: false,
                color: None,
            });
        }
        LargeOpKind::Prod | LargeOpKind::Coprod => {
            width = if is_disp { fs * 0.96 } else { fs * 0.76 };
            let x0 = width * 0.08;
            let x1 = width * 0.92;
            let leg_l = width * 0.24;
            let leg_r = width * 0.76;
            let bar_y = if kind == LargeOpKind::Prod { top } else { bot };
            let d = format!(
                "M {:.2} {:.2} L {:.2} {:.2} M {:.2} {:.2} L {:.2} {:.2} M {:.2} {:.2} L {:.2} {:.2}",
                x0, bar_y, x1, bar_y,
                leg_l, top, leg_l, bot,
                leg_r, top, leg_r, bot
            );
            paths.push(VectorPath {
                d,
                stroke_width: sw * 1.05,
                fill: false,
                color: None,
            });
        }
        _ => {
            let sym = match kind {
                LargeOpKind::BigCup => "⋃",
                LargeOpKind::BigCap => "⋂",
                LargeOpKind::BigOplus => "⨁",
                LargeOpKind::BigOtimes => "⨂",
                _ => "∑",
            };
            let op_fs = if is_disp { fs * 1.38 } else { fs * 1.08 };
            width = op_fs * 0.85;
            glyphs.push(PositionedGlyph {
                x: 0.0,
                y: fs * 0.10,
                text: sym.to_string(),
                font_size: op_fs,
                role: FontRole::MathSerif,
                italic: false,
                bold: false,
                color: None,
            });
        }
    }

    MathBox {
        width,
        ascent: (-top).max(fs * 0.75),
        descent: bot.max(fs * 0.25),
        italic_corr,
        class: Some(AtomClass::Op),
        glyphs,
        paths,
        ..MathBox::default()
    }
}

fn build_integral_path(ox: f32, top: f32, bot: f32, w: f32) -> String {
    let h = bot - top;
    let x_bot = ox + w * 0.14;
    let x_mid = ox + w * 0.50;
    let x_top = ox + w * 0.86;
    let hook_r = (w * 0.16).min(h * 0.10);
    format!(
        "M {:.2} {:.2} C {:.2} {:.2} {:.2} {:.2} {:.2} {:.2} C {:.2} {:.2} {:.2} {:.2} {:.2} {:.2} C {:.2} {:.2} {:.2} {:.2} {:.2} {:.2}",
        x_bot - hook_r * 0.5, bot - hook_r * 0.9,
        x_bot - hook_r * 0.3, bot + hook_r * 0.4, x_bot + hook_r * 0.9, bot + hook_r * 0.1, x_mid - w * 0.06, top + h * 0.60,
        x_mid, top + h * 0.50, x_mid + w * 0.06, top + h * 0.40, x_top - hook_r * 0.9, top - hook_r * 0.1,
        x_top - hook_r * 0.2, top - hook_r * 0.3, x_top + hook_r * 0.5, top + hook_r * 0.2, x_top + hook_r * 0.3, top + hook_r * 0.9
    )
}

fn layout_scripts(
    base_node: &MathNode,
    sup_node: Option<&MathNode>,
    sub_node: Option<&MathNode>,
    ctx: LayoutCtx,
) -> MathBox {
    let fs = ctx.fs();
    let base = layout_node(base_node, ctx);
    let mut sub_ctx = ctx;
    sub_ctx.style = ctx.style.script();

    let sup_box = sup_node.map(|n| layout_node(n, sub_ctx));
    let sub_box = sub_node.map(|n| layout_node(n, sub_ctx));

    // Determine whether limits go directly above/below (e.g., \sum, \lim in DisplayStyle, or \overbrace/\underbrace)
    let over_under = match base_node {
        MathNode::LargeOp {
            limits_override,
            default_limits,
            ..
        } => limits_override.unwrap_or(*default_limits && ctx.style == MathStyle::Display),
        MathNode::FunctionOp { limits, .. } => *limits && ctx.style == MathStyle::Display,
        MathNode::Accent {
            kind: AccentKind::Overbrace | AccentKind::Underbrace,
            ..
        } => true,
        _ => false,
    };

    if over_under {
        let mut max_w = base.width;
        if let Some(ref sp) = sup_box {
            max_w = max_w.max(sp.width);
        }
        if let Some(ref sb) = sub_box {
            max_w = max_w.max(sb.width);
        }
        let mut out = MathBox {
            width: max_w,
            ascent: base.ascent,
            descent: base.descent,
            italic_corr: 0.0,
            class: base.class,
            glyphs: Vec::new(),
            paths: Vec::new(),
            ..MathBox::default()
        };
        let base_x = (max_w - base.width) * 0.5;
        let base_a = base.ascent;
        let base_d = base.descent;
        let base_ic = base.italic_corr;
        out.merge(base, base_x, 0.0);

        let gap = fs * 0.12;
        if let Some(sp) = sup_box {
            let sx = (max_w - sp.width) * 0.5 + base_ic * 0.35;
            let sy = -base_a - gap - sp.descent;
            out.ascent = out.ascent.max(-sy + sp.ascent);
            out.merge(sp, sx, sy);
        }
        if let Some(sb) = sub_box {
            let sx = (max_w - sb.width) * 0.5 - base_ic * 0.35;
            let sy = base_d + gap + sb.ascent;
            out.descent = out.descent.max(sy + sb.descent);
            out.merge(sb, sx, sy);
        }
        return out;
    }

    // Standard right-side superscript / subscript
    let is_integral = matches!(
        base_node,
        MathNode::LargeOp {
            kind: LargeOpKind::Int | LargeOpKind::Iint | LargeOpKind::Iiint | LargeOpKind::Oint,
            ..
        }
    );

    let has_otf_math = ctx.fonts.and_then(|f| f.math.as_ref()).is_some();
    let sup_x = if is_integral && has_otf_math {
        // In OpenType MATH, integral advance width already reaches the top-right curl
        base.width + fs * 0.02
    } else {
        base.width + base.italic_corr + fs * 0.03
    };
    let sub_x = if is_integral {
        if has_otf_math && base.italic_corr > 0.0 {
            (base.width - base.italic_corr * 0.78).max(base.width * 0.36)
        } else {
            (base.width - fs * 0.10).max(0.0)
        }
    } else {
        base.width + fs * 0.02
    };

    let sup_fs = sub_ctx.fs();
    let mut y_sup = if let Some(ref sp) = sup_box {
        let shift = (base.ascent - sup_fs * 0.36).max(fs * 0.42);
        -shift.max(ctx.axis() + sp.descent + fs * 0.06)
    } else {
        0.0
    };

    let mut y_sub = if let Some(ref sb) = sub_box {
        let shift = if is_integral && has_otf_math {
            (base.descent - sup_fs * 0.04).max(fs * 0.22)
        } else {
            (base.descent + sup_fs * 0.16).max(fs * 0.22)
        };
        shift.max(sb.ascent - ctx.axis() * 0.8)
    } else {
        0.0
    };

    // Prevent superscript & subscript vertical collision
    if let (Some(ref sp), Some(ref sb)) = (&sup_box, &sub_box) {
        let sup_bottom = y_sup + sp.descent;
        let sub_top = y_sub - sb.ascent;
        let min_clear = fs * 0.16;
        if sub_top - sup_bottom < min_clear {
            let push = (min_clear - (sub_top - sup_bottom)) * 0.5;
            y_sup -= push;
            y_sub += push;
        }
    }

    let mut right_edge = base.width;
    let mut ascent = base.ascent;
    let mut descent = base.descent;
    let cls = base.class;

    let mut out = MathBox {
        width: 0.0,
        ascent: 0.0,
        descent: 0.0,
        italic_corr: 0.0,
        class: cls,
        glyphs: Vec::new(),
        paths: Vec::new(),
        ..MathBox::default()
    };
    out.merge(base, 0.0, 0.0);

    if let Some(sp) = sup_box {
        right_edge = right_edge.max(sup_x + sp.width + sp.italic_corr);
        ascent = ascent.max(-y_sup + sp.ascent);
        descent = descent.max(y_sup + sp.descent);
        out.merge(sp, sup_x, y_sup);
    }
    if let Some(sb) = sub_box {
        right_edge = right_edge.max(sub_x + sb.width + sb.italic_corr);
        ascent = ascent.max(-y_sub + sb.ascent);
        descent = descent.max(y_sub + sb.descent);
        out.merge(sb, sub_x, y_sub);
    }

    out.width = right_edge + fs * 0.03;
    out.ascent = ascent;
    out.descent = descent;
    out
}

fn layout_frac(
    num_node: &MathNode,
    den_node: &MathNode,
    has_bar: bool,
    style_override: FracStyleOverride,
    ctx: LayoutCtx,
) -> MathBox {
    let eff_parent_style = match style_override {
        FracStyleOverride::Auto => ctx.style,
        FracStyleOverride::Display => MathStyle::Display,
        FracStyleOverride::Text => MathStyle::Text,
    };
    let mut child_ctx = ctx;
    child_ctx.style = eff_parent_style.frac_child();

    let num = layout_node(num_node, child_ctx);
    let den = layout_node(den_node, child_ctx);

    let fs = ctx.fs();
    let axis = ctx.axis();
    let rule_t = if has_bar { (fs * 0.052).max(0.8) } else { 0.0 };
    let pad_x = fs * 0.12;
    let inner_w = num.width.max(den.width);
    let total_w = inner_w + pad_x * 2.0;

    let gap = if eff_parent_style == MathStyle::Display {
        fs * 0.15
    } else {
        fs * 0.10
    };

    let y_num = -axis - rule_t * 0.5 - gap - num.descent;
    let y_den = -axis + rule_t * 0.5 + gap + den.ascent;

    let mut out = MathBox {
        width: total_w,
        ascent: (-y_num + num.ascent).max(axis + rule_t),
        descent: (y_den + den.descent).max(0.0),
        italic_corr: 0.0,
        class: Some(AtomClass::Ord),
        glyphs: Vec::new(),
        paths: Vec::new(),
        ..MathBox::default()
    };

    let num_x = (total_w - num.width) * 0.5;
    let den_x = (total_w - den.width) * 0.5;
    out.merge(num, num_x, y_num);
    out.merge(den, den_x, y_den);

    if has_bar {
        let bar_d = format!(
            "M {:.2} {:.2} L {:.2} {:.2}",
            fs * 0.04,
            -axis,
            total_w - fs * 0.04,
            -axis
        );
        out.paths.push(VectorPath {
            d: bar_d,
            stroke_width: rule_t,
            fill: false,
            color: None,
        });
    }

    out
}

fn layout_sqrt(index_node: Option<&MathNode>, radicand_node: &MathNode, ctx: LayoutCtx) -> MathBox {
    let fs = ctx.fs();
    let rad = layout_node(radicand_node, ctx);

    // Prefer authentic OpenType MATH radical glyph + flush vinculum bar from Latin Modern Math
    if let Some(mf) = ctx.fonts.and_then(|f| f.math.as_ref()) {
        let rule_t = (mf.math_radical_rule_em() * fs).max(0.75);
        let gap = if ctx.style == MathStyle::Display {
            fs * 0.13
        } else {
            fs * 0.09
        };
        let want_top = -rad.ascent - gap - rule_t;
        let want_bot = rad.descent + fs * 0.05;
        if let Some(surd) = mf.render_vert_stretch('√', want_top, want_bot, fs) {
            let mut out = MathBox::default();
            let surd_w = surd.width.max(surd.right_x);
            let total_h = (surd.bottom_y - surd.top_y).max(fs * 0.7);
            let mut left_offset = 0.0f32;

            if let Some(idx_n) = index_node {
                let mut idx_ctx = ctx;
                idx_ctx.style = MathStyle::ScriptScript;
                let idx_box = layout_node(idx_n, idx_ctx);
                let idx_x = fs * 0.04;
                let overlap = surd_w * 0.52;
                left_offset = (idx_x + idx_box.width - overlap).max(0.0);
                let idx_y = surd.top_y + total_h * 0.44;
                out.ascent = out.ascent.max(-idx_y + idx_box.ascent);
                out.merge(idx_box, idx_x, idx_y);
            }

            let sx = left_offset;
            let bar_x0 = sx + (surd.right_x - rule_t * 0.55).max(surd_w * 0.7);
            let rad_x = sx + surd_w + fs * 0.03;
            let rad_end_x = rad_x + rad.width + fs * 0.08;

            for d in surd.paths {
                let shifted = if sx.abs() > 1e-4 {
                    translate_svg_path(&d, sx, 0.0)
                } else {
                    d
                };
                out.paths.push(VectorPath {
                    d: shifted,
                    stroke_width: 0.0,
                    fill: true,
                    color: None,
                });
            }

            // Flush filled horizontal vinculum bar joining the top-right corner of the surd seamlessly
            let bar_top = surd.top_y;
            let bar_bot = surd.top_y + rule_t;
            let bar_d = format!(
                "M {:.2} {:.2} L {:.2} {:.2} L {:.2} {:.2} L {:.2} {:.2} Z",
                bar_x0, bar_top, rad_end_x, bar_top, rad_end_x, bar_bot, bar_x0, bar_bot
            );
            out.paths.push(VectorPath {
                d: bar_d,
                stroke_width: 0.0,
                fill: true,
                color: None,
            });

            out.width = rad_end_x + fs * 0.04;
            out.ascent = out.ascent.max((-surd.top_y + fs * 0.04).max(rad.ascent + gap + rule_t));
            out.descent = surd.bottom_y.max(rad.descent);
            out.class = Some(AtomClass::Ord);
            out.merge(rad, rad_x, 0.0);
            return out;
        }
    }

    let rule_t = (fs * 0.052).max(0.8);
    let gap = fs * 0.11;
    let bar_y = -rad.ascent - gap - rule_t * 0.5;
    let bot_y = rad.descent + fs * 0.05;
    let total_h = bot_y - bar_y;

    let surd_w = (fs * 0.52).max(total_h * 0.28).min(fs * 0.85);
    let mut left_offset = 0.0f32;
    let mut out = MathBox::default();

    if let Some(idx_n) = index_node {
        let mut idx_ctx = ctx;
        idx_ctx.style = MathStyle::ScriptScript;
        let idx_box = layout_node(idx_n, idx_ctx);
        let idx_x = fs * 0.04;
        let overlap = surd_w * 0.45;
        left_offset = (idx_x + idx_box.width - overlap).max(0.0);
        let idx_y = bar_y + total_h * 0.46;
        out.ascent = out.ascent.max(-idx_y + idx_box.ascent);
        out.merge(idx_box, idx_x, idx_y);
    }

    let sx = left_offset;
    let rad_x = sx + surd_w + fs * 0.05;
    let rad_end_x = rad_x + rad.width + fs * 0.08;

    let hook_y = bar_y + total_h * 0.58;
    let d = format!(
        "M {:.2} {:.2} L {:.2} {:.2} L {:.2} {:.2} L {:.2} {:.2} L {:.2} {:.2}",
        sx + surd_w * 0.06,
        hook_y + fs * 0.06,
        sx + surd_w * 0.22,
        hook_y,
        sx + surd_w * 0.48,
        bot_y,
        sx + surd_w,
        bar_y,
        rad_end_x,
        bar_y
    );
    out.paths.push(VectorPath {
        d,
        stroke_width: rule_t,
        fill: false,
        color: None,
    });

    out.ascent = out.ascent.max(-bar_y + rule_t);
    out.descent = bot_y.max(rad.descent);
    out.width = rad_end_x;
    out.class = Some(AtomClass::Ord);
    out.merge(rad, rad_x, 0.0);
    out
}

fn layout_accent(kind: AccentKind, base_node: &MathNode, ctx: LayoutCtx) -> MathBox {
    let fs = ctx.fs();
    let mut base = layout_node(base_node, ctx);
    let sw = (fs * 0.052).max(0.8);
    let w = base.width.max(fs * 0.35);
    let tight_a = base.effective_tight_ascent();
    let tight_d = base.effective_tight_descent();
    let skew = base.italic_corr * 0.55;
    let attach_x = base.top_accent_x.unwrap_or(w * 0.5 + skew);
    let cx = w * 0.5 + skew;

    // 1. Authentic OpenType MATH accents & horizontal stretch glyphs from bundled Latin Modern Math
    if let Some(mf) = ctx.fonts.and_then(|f| f.math.as_ref()) {
        // Standard & wide top accents rendered via real Latin Modern Math combining/wide glyphs
        let math_accent_spec: Option<(char, bool)> = match kind {
            AccentKind::Hat => Some(('\u{0302}', false)),
            AccentKind::WideHat => Some(('\u{0302}', true)),
            AccentKind::Tilde => Some(('\u{0303}', false)),
            AccentKind::WideTilde => Some(('\u{0303}', true)),
            AccentKind::Bar => Some(('\u{0304}', false)),
            AccentKind::Vec => Some(('\u{20D7}', false)),
            AccentKind::Dot => Some(('\u{0307}', false)),
            AccentKind::Ddot => Some(('\u{0308}', false)),
            AccentKind::Dddot => Some(('\u{20DB}', false)),
            AccentKind::Check => Some(('\u{030C}', false)),
            AccentKind::Breve => Some(('\u{0306}', false)),
            AccentKind::Acute => Some(('\u{0301}', false)),
            AccentKind::Grave => Some(('\u{0300}', false)),
            AccentKind::MathRing => Some(('\u{030A}', false)),
            _ => None,
        };

        if let Some((acc_ch, wide)) = math_accent_spec {
            let target_attach = if wide { w * 0.5 + skew * 0.4 } else { attach_x };
            if let Some(r) = mf.render_top_accent(acc_ch, wide, w, tight_a, target_attach, fs) {
                let acc_left = r.right_x - r.width;
                let shift_x = if acc_left < 0.0 { -acc_left } else { 0.0 };
                if shift_x > 1e-3 {
                    base.translate(shift_x, 0.0);
                    base.width += shift_x;
                }
                for d in r.paths {
                    let shifted = if shift_x > 1e-3 {
                        translate_svg_path(&d, shift_x, 0.0)
                    } else {
                        d
                    };
                    base.paths.push(VectorPath {
                        d: shifted,
                        stroke_width: 0.0,
                        fill: true,
                        color: None,
                    });
                }
                base.width = base.width.max(r.right_x + shift_x);
                base.tight_ascent = base.tight_ascent.max(-r.top_y);
                base.ascent = base.ascent.max(-r.top_y + fs * 0.03);
                return base;
            }
        }

        // Horizontally stretchable MATH accents: \overrightarrow, \overbrace, \underbrace
        match kind {
            AccentKind::OverRightArrow => {
                let anchor_y = -tight_a - fs * 0.09;
                if let Some(r) =
                    mf.render_horiz_stretch('\u{20D7}', w.max(fs * 0.55), w * 0.5, true, anchor_y, fs)
                {
                    let acc_left = r.right_x - r.width;
                    let shift_x = if acc_left < 0.0 { -acc_left } else { 0.0 };
                    if shift_x > 1e-3 {
                        base.translate(shift_x, 0.0);
                        base.width += shift_x;
                    }
                    for d in r.paths {
                        let shifted = if shift_x > 1e-3 {
                            translate_svg_path(&d, shift_x, 0.0)
                        } else {
                            d
                        };
                        base.paths.push(VectorPath {
                            d: shifted,
                            stroke_width: 0.0,
                            fill: true,
                            color: None,
                        });
                    }
                    base.width = base.width.max(r.right_x + shift_x);
                    base.tight_ascent = base.tight_ascent.max(-r.top_y);
                    base.ascent = base.ascent.max(-r.top_y + fs * 0.03);
                    return base;
                }
            }
            AccentKind::Overbrace => {
                let anchor_y = -tight_a - fs * 0.10;
                if let Some(r) =
                    mf.render_horiz_stretch('\u{23DE}', w.max(fs * 0.55), w * 0.5, true, anchor_y, fs)
                {
                    for d in r.paths {
                        base.paths.push(VectorPath {
                            d,
                            stroke_width: 0.0,
                            fill: true,
                            color: None,
                        });
                    }
                    base.tight_ascent = base.tight_ascent.max(-r.top_y);
                    base.ascent = base.ascent.max(-r.top_y + fs * 0.04);
                    return base;
                }
            }
            AccentKind::Underbrace => {
                let anchor_y = tight_d + fs * 0.10;
                if let Some(r) = mf.render_horiz_stretch(
                    '\u{23DF}',
                    w.max(fs * 0.55),
                    w * 0.5,
                    false,
                    anchor_y,
                    fs,
                ) {
                    for d in r.paths {
                        base.paths.push(VectorPath {
                            d,
                            stroke_width: 0.0,
                            fill: true,
                            color: None,
                        });
                    }
                    base.tight_descent = base.tight_descent.max(r.bottom_y);
                    base.descent = base.descent.max(r.bottom_y + fs * 0.04);
                    return base;
                }
            }
            AccentKind::Overline => {
                let gap = mf.math_overbar_gap_em() * fs;
                let rule_t = (mf.math_overbar_rule_em() * fs).max(0.75);
                let bot = -tight_a - gap;
                let top = bot - rule_t;
                let x0 = 0.0f32;
                let x1 = w;
                let d = format!(
                    "M {:.2} {:.2} L {:.2} {:.2} L {:.2} {:.2} L {:.2} {:.2} Z",
                    x0, top, x1, top, x1, bot, x0, bot
                );
                base.paths.push(VectorPath {
                    d,
                    stroke_width: 0.0,
                    fill: true,
                    color: None,
                });
                base.tight_ascent = base.tight_ascent.max(-top);
                base.ascent = base.ascent.max(-top + rule_t);
                return base;
            }
            AccentKind::Underline => {
                let gap = mf.math_underbar_gap_em() * fs;
                let rule_t = (mf.math_underbar_rule_em() * fs).max(0.75);
                let top = tight_d + gap;
                let bot = top + rule_t;
                let d = format!(
                    "M 0 {:.2} L {:.2} {:.2} L {:.2} {:.2} L 0 {:.2} Z",
                    top, w, top, w, bot, bot
                );
                base.paths.push(VectorPath {
                    d,
                    stroke_width: 0.0,
                    fill: true,
                    color: None,
                });
                base.tight_descent = base.tight_descent.max(bot);
                base.descent = base.descent.max(bot + rule_t);
                return base;
            }
            _ => {}
        }
    }

    // 2. Fallback vector strokes when fonts are not loaded (still using exact tight_a / tight_d!)
    match kind {
        AccentKind::Vec | AccentKind::OverRightArrow => {
            let span = if kind == AccentKind::OverRightArrow {
                (w * 0.92).max(fs * 0.46)
            } else {
                (w * 0.72).clamp(fs * 0.36, fs * 0.62)
            };
            let x0 = cx - span * 0.5;
            let x1 = cx + span * 0.5;
            let y = -tight_a - fs * 0.13;
            let ah = fs * 0.11;
            let d = format!(
                "M {:.2} {:.2} L {:.2} {:.2} M {:.2} {:.2} L {:.2} {:.2} L {:.2} {:.2}",
                x0, y, x1, y,
                x1 - ah * 1.1, y - ah * 0.72, x1, y, x1 - ah * 1.1, y + ah * 0.72
            );
            base.paths.push(VectorPath {
                d,
                stroke_width: sw,
                fill: false,
                color: None,
            });
            base.tight_ascent = tight_a + fs * 0.24;
            base.ascent = base.ascent.max(base.tight_ascent);
        }
        AccentKind::Hat | AccentKind::WideHat => {
            let span = if kind == AccentKind::WideHat {
                (w * 0.88).max(fs * 0.42)
            } else {
                (w * 0.62).clamp(fs * 0.30, fs * 0.52)
            };
            let y_base = -tight_a - fs * 0.07;
            let y_peak = y_base - fs * 0.13;
            let d = format!(
                "M {:.2} {:.2} L {:.2} {:.2} L {:.2} {:.2}",
                cx - span * 0.5, y_base, cx, y_peak, cx + span * 0.5, y_base
            );
            base.paths.push(VectorPath {
                d,
                stroke_width: sw,
                fill: false,
                color: None,
            });
            base.tight_ascent = -y_peak + sw;
            base.ascent = base.ascent.max(base.tight_ascent);
        }
        AccentKind::Bar | AccentKind::Overline => {
            let span = if kind == AccentKind::Overline {
                w * 0.96
            } else {
                (w * 0.70).clamp(fs * 0.30, fs * 0.60)
            };
            let y = -tight_a - fs * 0.11;
            let d = format!("M {:.2} {:.2} L {:.2} {:.2}", cx - span * 0.5, y, cx + span * 0.5, y);
            base.paths.push(VectorPath {
                d,
                stroke_width: sw,
                fill: false,
                color: None,
            });
            base.tight_ascent = -y + sw;
            base.ascent = base.ascent.max(base.tight_ascent);
        }
        AccentKind::Underline => {
            let y = tight_d + fs * 0.10;
            let d = format!("M 0 {:.2} L {:.2} {:.2}", y, w, y);
            base.paths.push(VectorPath {
                d,
                stroke_width: sw,
                fill: false,
                color: None,
            });
            base.tight_descent = y + sw;
            base.descent = base.descent.max(base.tight_descent);
        }
        AccentKind::Dot | AccentKind::Ddot | AccentKind::Dddot => {
            let y = -tight_a - fs * 0.12;
            let r = (fs * 0.048).max(0.8);
            let offsets: &[f32] = match kind {
                AccentKind::Ddot => &[-fs * 0.11, fs * 0.11],
                AccentKind::Dddot => &[-fs * 0.18, 0.0, fs * 0.18],
                _ => &[0.0],
            };
            for dx in offsets {
                let px = cx + *dx;
                let d = format!(
                    "M {:.2} {:.2} A {:.2} {:.2} 0 1 0 {:.2} {:.2} A {:.2} {:.2} 0 1 0 {:.2} {:.2} Z",
                    px - r, y, r, r, px + r, y, r, r, px - r, y
                );
                base.paths.push(VectorPath {
                    d,
                    stroke_width: 0.0,
                    fill: true,
                    color: None,
                });
            }
            base.tight_ascent = -y + r * 2.0;
            base.ascent = base.ascent.max(base.tight_ascent);
        }
        AccentKind::Tilde | AccentKind::WideTilde => {
            let span = if kind == AccentKind::WideTilde {
                (w * 0.88).max(fs * 0.44)
            } else {
                (w * 0.66).clamp(fs * 0.34, fs * 0.56)
            };
            let x0 = cx - span * 0.5;
            let x1 = cx + span * 0.5;
            let y = -tight_a - fs * 0.13;
            let amp = fs * 0.085;
            let d = format!(
                "M {:.2} {:.2} C {:.2} {:.2} {:.2} {:.2} {:.2} {:.2}",
                x0, y + amp * 0.4,
                x0 + span * 0.33, y - amp * 1.2,
                x0 + span * 0.67, y + amp * 1.2,
                x1, y - amp * 0.4
            );
            base.paths.push(VectorPath {
                d,
                stroke_width: sw,
                fill: false,
                color: None,
            });
            base.tight_ascent = -y + amp + sw;
            base.ascent = base.ascent.max(base.tight_ascent);
        }
        AccentKind::Overbrace => {
            let y = -tight_a - fs * 0.12;
            let h = fs * 0.13;
            let mx = w * 0.5;
            let d = format!(
                "M 0 {:.2} Q 0 {:.2} {:.2} {:.2} L {:.2} {:.2} Q {:.2} {:.2} {:.2} {:.2} Q {:.2} {:.2} {:.2} {:.2} L {:.2} {:.2} Q {:.2} {:.2} {:.2} {:.2}",
                y + h, y, (w * 0.12).min(h), y,
                (mx - h).max(0.0), y, mx, y, mx, y - h,
                mx, y, (mx + h).min(w), y,
                (w - (w * 0.12).min(h)).max(mx), y, w, y, w, y + h
            );
            base.paths.push(VectorPath {
                d,
                stroke_width: sw,
                fill: false,
                color: None,
            });
            base.tight_ascent = -(y - h) + sw;
            base.ascent = base.ascent.max(base.tight_ascent);
        }
        AccentKind::Underbrace => {
            let y = tight_d + fs * 0.12;
            let h = fs * 0.13;
            let mx = w * 0.5;
            let d = format!(
                "M 0 {:.2} Q 0 {:.2} {:.2} {:.2} L {:.2} {:.2} Q {:.2} {:.2} {:.2} {:.2} Q {:.2} {:.2} {:.2} {:.2} L {:.2} {:.2} Q {:.2} {:.2} {:.2} {:.2}",
                y - h, y, (w * 0.12).min(h), y,
                (mx - h).max(0.0), y, mx, y, mx, y + h,
                mx, y, (mx + h).min(w), y,
                (w - (w * 0.12).min(h)).max(mx), y, w, y, w, y - h
            );
            base.paths.push(VectorPath {
                d,
                stroke_width: sw,
                fill: false,
                color: None,
            });
            base.tight_descent = y + h + sw;
            base.descent = base.descent.max(base.tight_descent);
        }
        AccentKind::Check | AccentKind::Breve => {
            let span = (w * 0.62).clamp(fs * 0.30, fs * 0.52);
            let y_top = -tight_a - fs * 0.20;
            let y_bot = y_top + fs * 0.13;
            let d = if kind == AccentKind::Breve {
                format!(
                    "M {:.2} {:.2} Q {:.2} {:.2} {:.2} {:.2}",
                    cx - span * 0.5, y_top, cx, y_bot + fs * 0.06, cx + span * 0.5, y_top
                )
            } else {
                format!(
                    "M {:.2} {:.2} L {:.2} {:.2} L {:.2} {:.2}",
                    cx - span * 0.5, y_top, cx, y_bot, cx + span * 0.5, y_top
                )
            };
            base.paths.push(VectorPath {
                d,
                stroke_width: sw,
                fill: false,
                color: None,
            });
            base.tight_ascent = -y_top + sw;
            base.ascent = base.ascent.max(base.tight_ascent);
        }
        AccentKind::Acute | AccentKind::Grave => {
            let dx = fs * 0.10 * if kind == AccentKind::Acute { 1.0 } else { -1.0 };
            let y_bot = -tight_a - fs * 0.08;
            let y_top = y_bot - fs * 0.13;
            let d = format!("M {:.2} {:.2} L {:.2} {:.2}", cx - dx, y_bot, cx + dx, y_top);
            base.paths.push(VectorPath {
                d,
                stroke_width: sw,
                fill: false,
                color: None,
            });
            base.tight_ascent = -y_top + sw;
            base.ascent = base.ascent.max(base.tight_ascent);
        }
        AccentKind::MathRing => {
            let y = -tight_a - fs * 0.13;
            let r = (fs * 0.075).max(1.2);
            let d = format!(
                "M {:.2} {:.2} A {:.2} {:.2} 0 1 0 {:.2} {:.2} A {:.2} {:.2} 0 1 0 {:.2} {:.2} Z",
                cx - r, y, r, r, cx + r, y, r, r, cx - r, y
            );
            base.paths.push(VectorPath {
                d,
                stroke_width: sw * 0.8,
                fill: false,
                color: None,
            });
            base.tight_ascent = -y + r + sw;
            base.ascent = base.ascent.max(base.tight_ascent);
        }
        AccentKind::Slashed => {
            // Feynman slash notation (\slashed{p}, \slashed{\partial}, \slashed{D})
            let x0 = -w * 0.05;
            let x1 = w * 1.02 + base.italic_corr * 0.5;
            let y0 = tight_d * 0.65 + fs * 0.09;
            let y1 = -tight_a - fs * 0.08;
            let d = format!("M {:.2} {:.2} L {:.2} {:.2}", x0, y0, x1, y1);
            base.paths.push(VectorPath {
                d,
                stroke_width: sw * 1.05,
                fill: false,
                color: None,
            });
            base.tight_ascent = base.tight_ascent.max(-y1);
            base.ascent = base.ascent.max(-y1);
            base.descent = base.descent.max(y0);
        }
        AccentKind::Cancel => {
            let pad = fs * 0.06;
            let d = format!(
                "M {:.2} {:.2} L {:.2} {:.2}",
                -pad,
                base.descent + pad,
                w + pad,
                -base.ascent - pad
            );
            base.paths.push(VectorPath {
                d,
                stroke_width: sw,
                fill: false,
                color: None,
            });
        }
        AccentKind::Boxed => {
            let pad = fs * 0.22;
            let mut boxed = MathBox {
                width: base.width + pad * 2.0,
                ascent: base.ascent + pad,
                descent: base.descent + pad,
                tight_ascent: base.ascent + pad,
                tight_descent: base.descent + pad,
                top_accent_x: None,
                italic_corr: 0.0,
                class: Some(AtomClass::Ord),
                glyphs: Vec::new(),
                paths: Vec::new(),
            };
            let bw = boxed.width;
            let top = -boxed.ascent;
            let bot = boxed.descent;
            boxed.merge(base, pad, 0.0);
            boxed.paths.push(VectorPath {
                d: format!(
                    "M 0 {:.2} L {:.2} {:.2} L {:.2} {:.2} L 0 {:.2} Z",
                    top, bw, top, bw, bot, bot
                ),
                stroke_width: sw,
                fill: false,
                color: None,
            });
            return boxed;
        }
    }

    base
}

fn layout_ext_arrow(
    kind: ExtArrowKind,
    above_node: &MathNode,
    below_node: Option<&MathNode>,
    ctx: LayoutCtx,
) -> MathBox {
    let fs = ctx.fs();
    let axis = ctx.axis();
    let sw = (fs * 0.056).max(0.85);
    let mut sub_ctx = ctx;
    sub_ctx.style = ctx.style.script();

    let above = layout_node(above_node, sub_ctx);
    let below = below_node.map(|n| layout_node(n, sub_ctx));

    let label_w = above
        .width
        .max(below.as_ref().map(|b| b.width).unwrap_or(0.0));
    let total_w = (label_w + fs * 0.72).max(fs * 1.15);
    let ah = fs * 0.18;
    let y = -axis;

    let mut paths = Vec::new();
    match kind {
        ExtArrowKind::Right => {
            paths.push(VectorPath {
                d: format!(
                    "M {:.2} {:.2} L {:.2} {:.2} M {:.2} {:.2} L {:.2} {:.2} L {:.2} {:.2}",
                    fs * 0.04,
                    y,
                    total_w - fs * 0.04,
                    y,
                    total_w - fs * 0.04 - ah * 1.15,
                    y - ah * 0.85,
                    total_w - fs * 0.04,
                    y,
                    total_w - fs * 0.04 - ah * 1.15,
                    y + ah * 0.85
                ),
                stroke_width: sw,
                fill: false,
                color: None,
            });
        }
        ExtArrowKind::Left => {
            paths.push(VectorPath {
                d: format!(
                    "M {:.2} {:.2} L {:.2} {:.2} M {:.2} {:.2} L {:.2} {:.2} L {:.2} {:.2}",
                    fs * 0.04,
                    y,
                    total_w - fs * 0.04,
                    y,
                    fs * 0.04 + ah * 1.15,
                    y - ah * 0.85,
                    fs * 0.04,
                    y,
                    fs * 0.04 + ah * 1.15,
                    y + ah * 0.85
                ),
                stroke_width: sw,
                fill: false,
                color: None,
            });
        }
        ExtArrowKind::LeftRight => {
            paths.push(VectorPath {
                d: format!(
                    "M {:.2} {:.2} L {:.2} {:.2} M {:.2} {:.2} L {:.2} {:.2} L {:.2} {:.2} M {:.2} {:.2} L {:.2} {:.2} L {:.2} {:.2}",
                    fs * 0.05, y, total_w - fs * 0.05, y,
                    fs * 0.05 + ah * 1.1, y - ah * 0.85, fs * 0.05, y, fs * 0.05 + ah * 1.1, y + ah * 0.85,
                    total_w - fs * 0.05 - ah * 1.1, y - ah * 0.85, total_w - fs * 0.05, y, total_w - fs * 0.05 - ah * 1.1, y + ah * 0.85
                ),
                stroke_width: sw,
                fill: false,
                color: None,
            });
        }
        ExtArrowKind::DoubleRight => {
            let sep = fs * 0.08;
            let x1 = total_w - fs * 0.05;
            paths.push(VectorPath {
                d: format!(
                    "M {:.2} {:.2} L {:.2} {:.2} M {:.2} {:.2} L {:.2} {:.2} M {:.2} {:.2} L {:.2} {:.2} L {:.2} {:.2}",
                    fs * 0.05, y - sep, x1 - ah * 0.5, y - sep,
                    fs * 0.05, y + sep, x1 - ah * 0.5, y + sep,
                    x1 - ah * 1.25, y - ah * 1.05, x1, y, x1 - ah * 1.25, y + ah * 1.05
                ),
                stroke_width: sw,
                fill: false,
                color: None,
            });
        }
    }

    let mut out = MathBox {
        width: total_w,
        ascent: axis + ah + fs * 0.1,
        descent: (ah - axis).max(fs * 0.12),
        italic_corr: 0.0,
        class: Some(AtomClass::Rel),
        glyphs: Vec::new(),
        paths,
        ..MathBox::default()
    };

    if above.width > 0.0 {
        let ax = (total_w - above.width) * 0.5;
        let ay = y - fs * 0.16 - above.descent;
        out.ascent = out.ascent.max(-ay + above.ascent);
        out.merge(above, ax, ay);
    }
    if let Some(bel) = below {
        if bel.width > 0.0 {
            let bx = (total_w - bel.width) * 0.5;
            let by = y + fs * 0.18 + bel.ascent;
            out.descent = out.descent.max(by + bel.descent);
            out.merge(bel, bx, by);
        }
    }
    out
}

fn layout_stack(
    base_node: &MathNode,
    over_node: Option<&MathNode>,
    under_node: Option<&MathNode>,
    is_rel: bool,
    ctx: LayoutCtx,
) -> MathBox {
    let fs = ctx.fs();
    let base = layout_node(base_node, ctx);
    let mut sub_ctx = ctx;
    sub_ctx.style = ctx.style.script();
    let over = over_node.map(|n| layout_node(n, sub_ctx));
    let under = under_node.map(|n| layout_node(n, sub_ctx));

    let max_w = base
        .width
        .max(over.as_ref().map(|b| b.width).unwrap_or(0.0))
        .max(under.as_ref().map(|b| b.width).unwrap_or(0.0));
    let base_a = base.ascent;
    let base_d = base.descent;
    let cls = if is_rel {
        Some(AtomClass::Rel)
    } else {
        base.class
    };

    let base_w = base.width;
    let mut out = MathBox {
        width: max_w,
        ascent: base_a,
        descent: base_d,
        italic_corr: 0.0,
        class: cls,
        glyphs: Vec::new(),
        paths: Vec::new(),
        ..MathBox::default()
    };
    out.merge(base, (max_w - base_w) * 0.5, 0.0);

    let gap = fs * 0.12;
    if let Some(ov) = over {
        let ox = (max_w - ov.width) * 0.5;
        let oy = -base_a - gap - ov.descent;
        out.ascent = out.ascent.max(-oy + ov.ascent);
        out.merge(ov, ox, oy);
    }
    if let Some(un) = under {
        let ux = (max_w - un.width) * 0.5;
        let uy = base_d + gap + un.ascent;
        out.descent = out.descent.max(uy + un.descent);
        out.merge(un, ux, uy);
    }
    out
}

fn layout_delimited(
    left: DelimKind,
    segments: &[(MathNode, Option<DelimKind>)],
    right: DelimKind,
    ctx: LayoutCtx,
) -> MathBox {
    let fs = ctx.fs();
    let axis = ctx.axis();

    let mut seg_boxes = Vec::with_capacity(segments.len());
    let mut max_a = fs * 0.68;
    let mut max_d = fs * 0.18;
    for (node, mid) in segments {
        let b = layout_node(node, ctx);
        max_a = max_a.max(b.ascent);
        max_d = max_d.max(b.descent);
        seg_boxes.push((b, *mid));
    }

    // Knuth symmetric span around math axis
    let half_span = (max_a - axis).max(max_d + axis).max(fs * 0.44) + fs * 0.06;
    let top_y = -axis - half_span;
    let bot_y = -axis + half_span;

    let mut out = MathBox {
        width: 0.0,
        ascent: (-top_y).max(max_a),
        descent: bot_y.max(max_d),
        italic_corr: 0.0,
        class: Some(AtomClass::Ord),
        glyphs: Vec::new(),
        paths: Vec::new(),
        ..MathBox::default()
    };

    let mut x = 0.0f32;
    if left != DelimKind::None {
        let db = build_delim_box(left, top_y, bot_y, fs, ctx.fonts);
        let dw = db.width;
        out.ascent = out.ascent.max(db.ascent);
        out.descent = out.descent.max(db.descent);
        out.merge(db, x, 0.0);
        x += dw + fs * 0.04;
    }

    for (b, mid_opt) in seg_boxes {
        let bw = b.width;
        out.merge(b, x, 0.0);
        x += bw;
        if let Some(mid) = mid_opt {
            x += fs * 0.08;
            if mid != DelimKind::None {
                let db = build_delim_box(mid, top_y, bot_y, fs, ctx.fonts);
                let dw = db.width;
                out.ascent = out.ascent.max(db.ascent);
                out.descent = out.descent.max(db.descent);
                out.merge(db, x, 0.0);
                x += dw;
            }
            x += fs * 0.08;
        }
    }

    if right != DelimKind::None {
        x += fs * 0.04;
        let db = build_delim_box(right, top_y, bot_y, fs, ctx.fonts);
        let dw = db.width;
        out.ascent = out.ascent.max(db.ascent);
        out.descent = out.descent.max(db.descent);
        out.merge(db, x, 0.0);
        x += dw;
    }

    out.width = x;
    out
}

fn build_delim_box(
    kind: DelimKind,
    top: f32,
    bot: f32,
    fs: f32,
    fonts: Option<&FontSet>,
) -> MathBox {
    if kind != DelimKind::None {
        if let Some(mf) = fonts.and_then(|f| f.math.as_ref()) {
            let ch = match kind {
                DelimKind::None => ' ',
                DelimKind::LParen => '(',
                DelimKind::RParen => ')',
                DelimKind::LBracket => '[',
                DelimKind::RBracket => ']',
                DelimKind::LBrace => '{',
                DelimKind::RBrace => '}',
                DelimKind::LAngle => '⟨',
                DelimKind::RAngle => '⟩',
                DelimKind::Pipe => '|',
                DelimKind::DoublePipe => '‖',
                DelimKind::LFloor => '⌊',
                DelimKind::RFloor => '⌋',
                DelimKind::LCeil => '⌈',
                DelimKind::RCeil => '⌉',
            };
            if let Some(r) = mf.render_vert_stretch(ch, top, bot, fs) {
                let paths = r
                    .paths
                    .into_iter()
                    .map(|d| VectorPath {
                        d,
                        stroke_width: 0.0,
                        fill: true,
                        color: None,
                    })
                    .collect();
                return MathBox {
                    width: r.width,
                    ascent: r.ascent.max(-top),
                    descent: r.descent.max(bot),
                    italic_corr: r.italic_corr,
                    class: None,
                    glyphs: Vec::new(),
                    paths,
                    ..MathBox::default()
                };
            }
        }
    }

    let h = (bot - top).max(fs * 0.6);
    let sw = (fs * 0.056).max(0.85);
    let w = match kind {
        DelimKind::None => 0.0,
        DelimKind::Pipe => fs * 0.22,
        DelimKind::DoublePipe => fs * 0.36,
        DelimKind::LBrace | DelimKind::RBrace => (fs * 0.38).max(h * 0.14).min(fs * 0.56),
        _ => (fs * 0.32).max(h * 0.12).min(fs * 0.48),
    };

    let pad = fs * 0.05;
    let x_l = pad;
    let x_r = (w - pad).max(x_l + 1.0);
    let mid_y = (top + bot) * 0.5;

    let mut paths = Vec::new();
    match kind {
        DelimKind::None => {}
        DelimKind::LParen => {
            let cx = x_l - w * 0.12;
            let d = format!(
                "M {:.2} {:.2} C {:.2} {:.2} {:.2} {:.2} {:.2} {:.2}",
                x_r, top, cx, top + h * 0.24, cx, bot - h * 0.24, x_r, bot
            );
            paths.push(VectorPath { d, stroke_width: sw, fill: false, color: None });
        }
        DelimKind::RParen => {
            let cx = x_r + w * 0.12;
            let d = format!(
                "M {:.2} {:.2} C {:.2} {:.2} {:.2} {:.2} {:.2} {:.2}",
                x_l, top, cx, top + h * 0.24, cx, bot - h * 0.24, x_l, bot
            );
            paths.push(VectorPath { d, stroke_width: sw, fill: false, color: None });
        }
        DelimKind::LBracket => {
            let d = format!(
                "M {:.2} {:.2} L {:.2} {:.2} L {:.2} {:.2} L {:.2} {:.2}",
                x_r, top, x_l, top, x_l, bot, x_r, bot
            );
            paths.push(VectorPath { d, stroke_width: sw, fill: false, color: None });
        }
        DelimKind::RBracket => {
            let d = format!(
                "M {:.2} {:.2} L {:.2} {:.2} L {:.2} {:.2} L {:.2} {:.2}",
                x_l, top, x_r, top, x_r, bot, x_l, bot
            );
            paths.push(VectorPath { d, stroke_width: sw, fill: false, color: None });
        }
        DelimKind::LCeil => {
            let d = format!("M {:.2} {:.2} L {:.2} {:.2} L {:.2} {:.2}", x_r, top, x_l, top, x_l, bot);
            paths.push(VectorPath { d, stroke_width: sw, fill: false, color: None });
        }
        DelimKind::RCeil => {
            let d = format!("M {:.2} {:.2} L {:.2} {:.2} L {:.2} {:.2}", x_l, top, x_r, top, x_r, bot);
            paths.push(VectorPath { d, stroke_width: sw, fill: false, color: None });
        }
        DelimKind::LFloor => {
            let d = format!("M {:.2} {:.2} L {:.2} {:.2} L {:.2} {:.2}", x_l, top, x_l, bot, x_r, bot);
            paths.push(VectorPath { d, stroke_width: sw, fill: false, color: None });
        }
        DelimKind::RFloor => {
            let d = format!("M {:.2} {:.2} L {:.2} {:.2} L {:.2} {:.2}", x_r, top, x_r, bot, x_l, bot);
            paths.push(VectorPath { d, stroke_width: sw, fill: false, color: None });
        }
        DelimKind::LAngle => {
            let d = format!("M {:.2} {:.2} L {:.2} {:.2} L {:.2} {:.2}", x_r, top, x_l, mid_y, x_r, bot);
            paths.push(VectorPath { d, stroke_width: sw, fill: false, color: None });
        }
        DelimKind::RAngle => {
            let d = format!("M {:.2} {:.2} L {:.2} {:.2} L {:.2} {:.2}", x_l, top, x_r, mid_y, x_l, bot);
            paths.push(VectorPath { d, stroke_width: sw, fill: false, color: None });
        }
        DelimKind::Pipe => {
            let cx = w * 0.5;
            let d = format!("M {:.2} {:.2} L {:.2} {:.2}", cx, top, cx, bot);
            paths.push(VectorPath { d, stroke_width: sw, fill: false, color: None });
        }
        DelimKind::DoublePipe => {
            let c1 = w * 0.34;
            let c2 = w * 0.66;
            let d = format!(
                "M {:.2} {:.2} L {:.2} {:.2} M {:.2} {:.2} L {:.2} {:.2}",
                c1, top, c1, bot, c2, top, c2, bot
            );
            paths.push(VectorPath { d, stroke_width: sw, fill: false, color: None });
        }
        DelimKind::LBrace => {
            let xm = (x_l + x_r) * 0.5;
            let r = (h * 0.10).min((x_r - xm).max(1.5));
            let d = format!(
                "M {:.2} {:.2} Q {:.2} {:.2} {:.2} {:.2} L {:.2} {:.2} Q {:.2} {:.2} {:.2} {:.2} Q {:.2} {:.2} {:.2} {:.2} L {:.2} {:.2} Q {:.2} {:.2} {:.2} {:.2}",
                x_r, top, xm, top, xm, top + r,
                xm, mid_y - r, xm, mid_y, x_l, mid_y,
                xm, mid_y, xm, mid_y + r,
                xm, bot - r, xm, bot, x_r, bot
            );
            paths.push(VectorPath { d, stroke_width: sw, fill: false, color: None });
        }
        DelimKind::RBrace => {
            let xm = (x_l + x_r) * 0.5;
            let r = (h * 0.10).min((xm - x_l).max(1.5));
            let d = format!(
                "M {:.2} {:.2} Q {:.2} {:.2} {:.2} {:.2} L {:.2} {:.2} Q {:.2} {:.2} {:.2} {:.2} Q {:.2} {:.2} {:.2} {:.2} L {:.2} {:.2} Q {:.2} {:.2} {:.2} {:.2}",
                x_l, top, xm, top, xm, top + r,
                xm, mid_y - r, xm, mid_y, x_r, mid_y,
                xm, mid_y, xm, mid_y + r,
                xm, bot - r, xm, bot, x_l, bot
            );
            paths.push(VectorPath { d, stroke_width: sw, fill: false, color: None });
        }
    }

    MathBox {
        width: w,
        ascent: -top,
        descent: bot,
        italic_corr: 0.0,
        class: None,
        glyphs: Vec::new(),
        paths,
        ..MathBox::default()
    }
}

fn layout_matrix(kind: MatrixKind, rows: &[Vec<MathNode>], ctx: LayoutCtx) -> MathBox {
    let fs = ctx.fs();
    let axis = ctx.axis();
    let mut cell_ctx = ctx;
    if kind != MatrixKind::Aligned {
        cell_ctx.style = MathStyle::Text;
    }

    let num_rows = rows.len().max(1);
    let num_cols = rows.iter().map(|r| r.len()).max().unwrap_or(1).max(1);

    let mut grid: Vec<Vec<MathBox>> = Vec::with_capacity(num_rows);
    let mut col_widths = vec![0.0f32; num_cols];
    let mut row_ascents = vec![fs * 0.65; num_rows];
    let mut row_descents = vec![fs * 0.20; num_rows];

    for (r_idx, row) in rows.iter().enumerate() {
        let mut laid_row = Vec::with_capacity(num_cols);
        for c_idx in 0..num_cols {
            let cell = if let Some(node) = row.get(c_idx) {
                layout_node(node, cell_ctx)
            } else {
                MathBox::default()
            };
            col_widths[c_idx] = col_widths[c_idx].max(cell.width);
            row_ascents[r_idx] = row_ascents[r_idx].max(cell.ascent);
            row_descents[r_idx] = row_descents[r_idx].max(cell.descent);
            laid_row.push(cell);
        }
        grid.push(laid_row);
    }

    let col_gap = match kind {
        MatrixKind::Aligned => 0.0,
        MatrixKind::Cases => fs * 0.65,
        _ => fs * 0.55,
    };
    let row_gap = fs * 0.28;

    let mut total_h = 0.0f32;
    for r in 0..num_rows {
        total_h += row_ascents[r] + row_descents[r];
        if r + 1 < num_rows {
            total_h += row_gap;
        }
    }

    let mut inner_w = 0.0f32;
    for c in 0..num_cols {
        inner_w += col_widths[c];
        if c + 1 < num_cols {
            if kind == MatrixKind::Aligned && c % 2 == 0 {
                inner_w += fs * 0.06;
            } else if kind == MatrixKind::Aligned {
                inner_w += fs * 0.65;
            } else {
                inner_w += col_gap;
            }
        }
    }

    let top_y = -axis - total_h * 0.5;
    let bot_y = -axis + total_h * 0.5;

    let mut content = MathBox {
        width: inner_w,
        ascent: -top_y,
        descent: bot_y,
        italic_corr: 0.0,
        class: Some(AtomClass::Ord),
        glyphs: Vec::new(),
        paths: Vec::new(),
        ..MathBox::default()
    };

    let mut cur_y = top_y;
    for (r_idx, laid_row) in grid.into_iter().enumerate() {
        let baseline_y = cur_y + row_ascents[r_idx];
        let mut cur_x = 0.0f32;
        for (c_idx, cell) in laid_row.into_iter().enumerate() {
            let cw = col_widths[c_idx];
            let cell_x = match kind {
                MatrixKind::Cases => cur_x, // left-align in cases
                MatrixKind::Aligned => {
                    if c_idx % 2 == 0 {
                        cur_x + (cw - cell.width) // right-align LHS before &
                    } else {
                        cur_x // left-align RHS after &
                    }
                }
                _ => cur_x + (cw - cell.width) * 0.5, // center in matrices
            };
            content.merge(cell, cell_x, baseline_y);
            cur_x += cw;
            if c_idx + 1 < num_cols {
                if kind == MatrixKind::Aligned && c_idx % 2 == 0 {
                    cur_x += fs * 0.06;
                } else if kind == MatrixKind::Aligned {
                    cur_x += fs * 0.65;
                } else {
                    cur_x += col_gap;
                }
            }
        }
        cur_y = baseline_y + row_descents[r_idx] + row_gap;
    }

    let (left_d, right_d) = match kind {
        MatrixKind::Plain | MatrixKind::Aligned => (DelimKind::None, DelimKind::None),
        MatrixKind::Paren => (DelimKind::LParen, DelimKind::RParen),
        MatrixKind::Bracket => (DelimKind::LBracket, DelimKind::RBracket),
        MatrixKind::Brace => (DelimKind::LBrace, DelimKind::RBrace),
        MatrixKind::VBar => (DelimKind::Pipe, DelimKind::Pipe),
        MatrixKind::DoubleVBar => (DelimKind::DoublePipe, DelimKind::DoublePipe),
        MatrixKind::Cases => (DelimKind::LBrace, DelimKind::None),
    };

    if left_d == DelimKind::None && right_d == DelimKind::None {
        return content;
    }

    let pad_v = fs * 0.06;
    let d_top = top_y - pad_v;
    let d_bot = bot_y + pad_v;
    let mut wrapped = MathBox {
        width: 0.0,
        ascent: -d_top,
        descent: d_bot,
        italic_corr: 0.0,
        class: Some(AtomClass::Ord),
        glyphs: Vec::new(),
        paths: Vec::new(),
        ..MathBox::default()
    };
    let mut x = 0.0f32;
    if left_d != DelimKind::None {
        let lb = build_delim_box(left_d, d_top, d_bot, fs, ctx.fonts);
        let lw = lb.width;
        wrapped.ascent = wrapped.ascent.max(lb.ascent);
        wrapped.descent = wrapped.descent.max(lb.descent);
        wrapped.merge(lb, x, 0.0);
        x += lw + fs * 0.10;
    }
    let cw = content.width;
    wrapped.merge(content, x, 0.0);
    x += cw;
    if right_d != DelimKind::None {
        x += fs * 0.10;
        let rb = build_delim_box(right_d, d_top, d_bot, fs, ctx.fonts);
        let rw = rb.width;
        wrapped.ascent = wrapped.ascent.max(rb.ascent);
        wrapped.descent = wrapped.descent.max(rb.descent);
        wrapped.merge(rb, x, 0.0);
        x += rw;
    }
    wrapped.width = x;
    wrapped
}

/// Translates absolute SVG path commands (`M`, `L`, `C`, `Q`, `A`, `Z`) by `(dx, dy)`.
pub fn translate_svg_path(d: &str, dx: f32, dy: f32) -> String {
    let mut out = String::with_capacity(d.len() + 16);
    let mut tokens = d.split_whitespace().peekable();
    let mut cmd = 'M';

    while let Some(tok) = tokens.next() {
        if tok.len() == 1 && tok.chars().next().unwrap().is_ascii_alphabetic() {
            cmd = tok.chars().next().unwrap();
            if !out.is_empty() {
                out.push(' ');
            }
            out.push(cmd);
            continue;
        }

        // Put token back into local coordinate parser according to current command
        let first_val: f32 = tok.parse().unwrap_or(0.0);
        match cmd {
            'M' | 'L' => {
                let y: f32 = tokens.next().and_then(|s| s.parse().ok()).unwrap_or(0.0);
                out.push_str(&format!(" {:.2} {:.2}", first_val + dx, y + dy));
            }
            'Q' => {
                let y1: f32 = tokens.next().and_then(|s| s.parse().ok()).unwrap_or(0.0);
                let x: f32 = tokens.next().and_then(|s| s.parse().ok()).unwrap_or(0.0);
                let y: f32 = tokens.next().and_then(|s| s.parse().ok()).unwrap_or(0.0);
                out.push_str(&format!(
                    " {:.2} {:.2} {:.2} {:.2}",
                    first_val + dx,
                    y1 + dy,
                    x + dx,
                    y + dy
                ));
            }
            'C' => {
                let y1: f32 = tokens.next().and_then(|s| s.parse().ok()).unwrap_or(0.0);
                let x2: f32 = tokens.next().and_then(|s| s.parse().ok()).unwrap_or(0.0);
                let y2: f32 = tokens.next().and_then(|s| s.parse().ok()).unwrap_or(0.0);
                let x: f32 = tokens.next().and_then(|s| s.parse().ok()).unwrap_or(0.0);
                let y: f32 = tokens.next().and_then(|s| s.parse().ok()).unwrap_or(0.0);
                out.push_str(&format!(
                    " {:.2} {:.2} {:.2} {:.2} {:.2} {:.2}",
                    first_val + dx,
                    y1 + dy,
                    x2 + dx,
                    y2 + dy,
                    x + dx,
                    y + dy
                ));
            }
            'A' => {
                // rx ry x-axis-rotation large-arc-flag sweep-flag x y
                let ry: f32 = tokens.next().and_then(|s| s.parse().ok()).unwrap_or(0.0);
                let rot = tokens.next().unwrap_or("0");
                let laf = tokens.next().unwrap_or("0");
                let sf = tokens.next().unwrap_or("0");
                let x: f32 = tokens.next().and_then(|s| s.parse().ok()).unwrap_or(0.0);
                let y: f32 = tokens.next().and_then(|s| s.parse().ok()).unwrap_or(0.0);
                out.push_str(&format!(
                    " {:.2} {:.2} {} {} {} {:.2} {:.2}",
                    first_val,
                    ry,
                    rot,
                    laf,
                    sf,
                    x + dx,
                    y + dy
                ));
            }
            _ => {
                out.push(' ');
                out.push_str(tok);
            }
        }
    }
    out
}

/// Fallback `(tight_ascent_em, tight_descent_em)` when no font metrics are loaded.
fn estimate_char_tight_height_em(ch: char) -> (f32, f32) {
    match ch {
        'a' | 'c' | 'e' | 'm' | 'n' | 'o' | 'r' | 's' | 'u' | 'v' | 'w' | 'x' | 'z' | 'ı'
        | 'α' | 'ε' | 'ϵ' | 'ι' | 'κ' | 'ν' | 'ο' | 'π' | 'σ' | 'τ' | 'υ' | 'ω' | 'ϖ' => {
            (0.44, 0.01)
        }
        'g' | 'p' | 'q' | 'y' | 'ȷ' | 'γ' | 'η' | 'μ' | 'ρ' | 'χ' | 'ς' | 'ϱ' => (0.44, 0.20),
        'b' | 'd' | 'h' | 'i' | 'k' | 'l' | 't' | 'δ' | 'θ' | 'λ' | 'ϑ' => (0.70, 0.01),
        'f' | 'j' | 'β' | 'ζ' | 'ξ' | 'φ' | 'ϕ' | 'ψ' => (0.70, 0.20),
        _ if ch.is_ascii_uppercase() || ch.is_ascii_digit() => (0.70, 0.01),
        _ => (0.68, 0.14),
    }
}
