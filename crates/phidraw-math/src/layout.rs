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
        0.26 * self.fs()
    }
}

#[derive(Clone, Debug, Default)]
struct MathBox {
    width: f32,
    ascent: f32,
    descent: f32,
    italic_corr: f32,
    class: Option<AtomClass>,
    glyphs: Vec<PositionedGlyph>,
    paths: Vec<VectorPath>,
}

impl MathBox {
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
            }
        }
        MathNode::Space(em) => MathBox {
            width: (em * fs).max(-fs * 0.5),
            ascent: 0.0,
            descent: 0.0,
            italic_corr: 0.0,
            class: None,
            glyphs: Vec::new(),
            paths: Vec::new(),
        },
        MathNode::Row(items) => {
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
            for ch in mapped_text.chars() {
                let (fallback_w, ic) = char_metrics(ch, use_italic);
                let cw = ctx
                    .fonts
                    .and_then(|f| f.measure_char_em(ch, role, use_italic, use_bold))
                    .unwrap_or(fallback_w);
                width += cw * fs;
                last_ic = ic * fs;
            }

            MathBox {
                width,
                ascent: fs * 0.74,
                descent: fs * 0.20,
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

    let sup_x = base.width + base.italic_corr + fs * 0.03;
    let sub_x = if is_integral {
        (base.width - fs * 0.10).max(0.0)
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
        let shift = (base.descent + sup_fs * 0.16).max(fs * 0.22);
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
    let skew = base.italic_corr * 0.55;
    let cx = w * 0.5 + skew;

    match kind {
        AccentKind::Vec | AccentKind::OverRightArrow => {
            let span = if kind == AccentKind::OverRightArrow {
                (w * 0.92).max(fs * 0.46)
            } else {
                (w * 0.72).clamp(fs * 0.36, fs * 0.62)
            };
            let x0 = cx - span * 0.5;
            let x1 = cx + span * 0.5;
            let y = -base.ascent - fs * 0.13;
            let ah = fs * 0.12;
            let d = format!(
                "M {:.2} {:.2} L {:.2} {:.2} M {:.2} {:.2} L {:.2} {:.2} L {:.2} {:.2}",
                x0, y, x1, y,
                x1 - ah * 1.1, y - ah * 0.75, x1, y, x1 - ah * 1.1, y + ah * 0.75
            );
            base.paths.push(VectorPath {
                d,
                stroke_width: sw,
                fill: false,
                color: None,
            });
            base.ascent += fs * 0.25;
        }
        AccentKind::Hat | AccentKind::WideHat => {
            let span = if kind == AccentKind::WideHat {
                (w * 0.88).max(fs * 0.42)
            } else {
                (w * 0.62).clamp(fs * 0.30, fs * 0.52)
            };
            let y_base = -base.ascent - fs * 0.06;
            let y_peak = y_base - fs * 0.14;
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
            base.ascent += fs * 0.24;
        }
        AccentKind::Bar | AccentKind::Overline => {
            let span = if kind == AccentKind::Overline {
                w * 0.96
            } else {
                (w * 0.70).clamp(fs * 0.30, fs * 0.60)
            };
            let y = -base.ascent - fs * 0.11;
            let d = format!("M {:.2} {:.2} L {:.2} {:.2}", cx - span * 0.5, y, cx + span * 0.5, y);
            base.paths.push(VectorPath {
                d,
                stroke_width: sw,
                fill: false,
                color: None,
            });
            base.ascent += fs * 0.20;
        }
        AccentKind::Underline => {
            let y = base.descent + fs * 0.10;
            let d = format!("M 0 {:.2} L {:.2} {:.2}", y, w, y);
            base.paths.push(VectorPath {
                d,
                stroke_width: sw,
                fill: false,
                color: None,
            });
            base.descent += fs * 0.18;
        }
        AccentKind::Dot | AccentKind::Ddot => {
            let y = -base.ascent - fs * 0.12;
            let r = (fs * 0.048).max(0.8);
            let offsets: &[f32] = if kind == AccentKind::Ddot {
                &[-fs * 0.11, fs * 0.11]
            } else {
                &[0.0]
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
            base.ascent += fs * 0.22;
        }
        AccentKind::Tilde | AccentKind::WideTilde => {
            let span = if kind == AccentKind::WideTilde {
                (w * 0.88).max(fs * 0.44)
            } else {
                (w * 0.66).clamp(fs * 0.34, fs * 0.56)
            };
            let x0 = cx - span * 0.5;
            let x1 = cx + span * 0.5;
            let y = -base.ascent - fs * 0.13;
            let amp = fs * 0.09;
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
            base.ascent += fs * 0.24;
        }
        AccentKind::Overbrace => {
            let y = -base.ascent - fs * 0.12;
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
            base.ascent += fs * 0.30;
        }
        AccentKind::Underbrace => {
            let y = base.descent + fs * 0.12;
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
            base.descent += fs * 0.30;
        }
        AccentKind::Check => {
            let span = (w * 0.62).clamp(fs * 0.30, fs * 0.52);
            let y_top = -base.ascent - fs * 0.20;
            let y_bot = y_top + fs * 0.14;
            let d = format!(
                "M {:.2} {:.2} L {:.2} {:.2} L {:.2} {:.2}",
                cx - span * 0.5, y_top, cx, y_bot, cx + span * 0.5, y_top
            );
            base.paths.push(VectorPath {
                d,
                stroke_width: sw,
                fill: false,
                color: None,
            });
            base.ascent += fs * 0.24;
        }
        AccentKind::Slashed => {
            // Feynman slash notation (\slashed{p}, \slashed{\partial}, \slashed{D})
            let x0 = -w * 0.05;
            let x1 = w * 1.02 + base.italic_corr * 0.5;
            let y0 = base.descent * 0.55 + fs * 0.08;
            let y1 = -base.ascent - fs * 0.06;
            let d = format!("M {:.2} {:.2} L {:.2} {:.2}", x0, y0, x1, y1);
            base.paths.push(VectorPath {
                d,
                stroke_width: sw * 1.05,
                fill: false,
                color: None,
            });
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
    };

    let mut x = 0.0f32;
    if left != DelimKind::None {
        let db = build_delim_box(left, top_y, bot_y, fs);
        let dw = db.width;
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
                let db = build_delim_box(mid, top_y, bot_y, fs);
                let dw = db.width;
                out.merge(db, x, 0.0);
                x += dw;
            }
            x += fs * 0.08;
        }
    }

    if right != DelimKind::None {
        x += fs * 0.04;
        let db = build_delim_box(right, top_y, bot_y, fs);
        let dw = db.width;
        out.merge(db, x, 0.0);
        x += dw;
    }

    out.width = x;
    out
}

fn build_delim_box(kind: DelimKind, top: f32, bot: f32, fs: f32) -> MathBox {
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
    };
    let mut x = 0.0f32;
    if left_d != DelimKind::None {
        let lb = build_delim_box(left_d, d_top, d_bot, fs);
        let lw = lb.width;
        wrapped.merge(lb, x, 0.0);
        x += lw + fs * 0.10;
    }
    let cw = content.width;
    wrapped.merge(content, x, 0.0);
    x += cw;
    if right_d != DelimKind::None {
        x += fs * 0.10;
        let rb = build_delim_box(right_d, d_top, d_bot, fs);
        let rw = rb.width;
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
