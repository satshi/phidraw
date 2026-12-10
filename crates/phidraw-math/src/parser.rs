use crate::macros::MacroTable;
use crate::symbols::{
    lookup_function_op, lookup_large_op, lookup_symbol, AtomClass, LargeOpKind,
};

#[derive(Clone, Debug, PartialEq)]
pub enum Segment {
    Text(String),
    InlineMath(String),
    DisplayMath(String),
}

/// Splits a single line or block of mixed Japanese/Latin text and `$...$` / `$$...$$` math.
/// Handles `\$` escapes and gracefully renders unclosed trailing `$` live during typing.
pub fn segment_mixed_text(source: &str) -> Vec<Vec<Segment>> {
    // First split top-level display math `$$ ... $$` or `\[ ... \]` across lines, while keeping `\n` line breaks in text.
    let chars: Vec<char> = source.chars().collect();
    let mut lines: Vec<Vec<Segment>> = vec![Vec::new()];
    let mut text_buf = String::new();
    let mut i = 0;

    let flush_text = |buf: &mut String, lines: &mut Vec<Vec<Segment>>| {
        if !buf.is_empty() {
            if let Some(last) = lines.last_mut() {
                last.push(Segment::Text(std::mem::take(buf)));
            }
        }
    };

    while i < chars.len() {
        let c = chars[i];
        if c == '\\' && i + 1 < chars.len() {
            let next = chars[i + 1];
            if next == '$' {
                text_buf.push('$');
                i += 2;
                continue;
            } else if next == '(' || next == '[' {
                let is_display = next == '[';
                let close_ch = if is_display { ']' } else { ')' };
                flush_text(&mut text_buf, &mut lines);
                i += 2;
                let mut math_buf = String::new();
                while i < chars.len() {
                    if chars[i] == '\\' && i + 1 < chars.len() && chars[i + 1] == close_ch {
                        i += 2;
                        break;
                    }
                    math_buf.push(chars[i]);
                    i += 1;
                }
                if is_display {
                    if !lines.last().map(|l| l.is_empty()).unwrap_or(true) {
                        lines.push(Vec::new());
                    }
                    lines.last_mut().unwrap().push(Segment::DisplayMath(math_buf));
                    lines.push(Vec::new());
                } else {
                    lines.last_mut().unwrap().push(Segment::InlineMath(math_buf));
                }
                continue;
            }
        }

        if c == '\n' {
            flush_text(&mut text_buf, &mut lines);
            lines.push(Vec::new());
            i += 1;
            continue;
        }

        if c == '$' {
            let is_display = i + 1 < chars.len() && chars[i + 1] == '$';
            flush_text(&mut text_buf, &mut lines);
            i += if is_display { 2 } else { 1 };
            let mut math_buf = String::new();
            while i < chars.len() {
                if chars[i] == '\\' && i + 1 < chars.len() && chars[i + 1] == '$' {
                    math_buf.push('\\');
                    math_buf.push('$');
                    i += 2;
                    continue;
                }
                if is_display {
                    if chars[i] == '$' && i + 1 < chars.len() && chars[i + 1] == '$' {
                        i += 2;
                        break;
                    }
                } else if chars[i] == '$' {
                    i += 1;
                    break;
                } else if chars[i] == '\n' {
                    // Inline math stops at newline if unclosed during live typing
                    break;
                }
                math_buf.push(chars[i]);
                i += 1;
            }
            if is_display {
                if !lines.last().map(|l| l.is_empty()).unwrap_or(true) {
                    lines.push(Vec::new());
                }
                lines.last_mut().unwrap().push(Segment::DisplayMath(math_buf));
                if i < chars.len() {
                    lines.push(Vec::new());
                }
            } else {
                lines.last_mut().unwrap().push(Segment::InlineMath(math_buf));
            }
            continue;
        }

        text_buf.push(c);
        i += 1;
    }

    flush_text(&mut text_buf, &mut lines);
    if lines.len() > 1 && lines.last().map(|l| l.is_empty()).unwrap_or(false) && !source.ends_with('\n') {
        lines.pop();
    }
    lines
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MathFontStyle {
    Default,
    Roman,
    Bold,
    Italic,
    BoldItalic,
    Blackboard,
    Calligraphic,
    Fraktur,
    Text,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AccentKind {
    Vec,
    OverRightArrow,
    Hat,
    WideHat,
    Check,
    Breve,
    Acute,
    Grave,
    MathRing,
    Bar,
    Overline,
    Underline,
    Dot,
    Ddot,
    Dddot,
    Tilde,
    WideTilde,
    Overbrace,
    Underbrace,
    Slashed,
    Cancel,
    Boxed,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ExtArrowKind {
    Right,
    Left,
    DoubleRight,
    LeftRight,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DelimKind {
    None,
    LParen,
    RParen,
    LBracket,
    RBracket,
    LBrace,
    RBrace,
    LAngle,
    RAngle,
    Pipe,
    DoublePipe,
    LCeil,
    RCeil,
    LFloor,
    RFloor,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MatrixKind {
    Plain,
    Paren,
    Bracket,
    Brace,
    VBar,
    DoubleVBar,
    Cases,
    Aligned,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FracStyleOverride {
    Auto,
    Display,
    Text,
}

#[derive(Clone, Debug)]
pub enum MathNode {
    Row(Vec<MathNode>),
    Symbol {
        text: String,
        class: AtomClass,
        italic: bool,
    },
    FunctionOp {
        name: String,
        limits: bool,
    },
    LargeOp {
        kind: LargeOpKind,
        limits_override: Option<bool>,
        default_limits: bool,
    },
    Scripts {
        base: Box<MathNode>,
        sup: Option<Box<MathNode>>,
        sub: Option<Box<MathNode>>,
    },
    Frac {
        num: Box<MathNode>,
        den: Box<MathNode>,
        has_bar: bool,
        style_override: FracStyleOverride,
    },
    Sqrt {
        index: Option<Box<MathNode>>,
        radicand: Box<MathNode>,
    },
    Accent {
        kind: AccentKind,
        base: Box<MathNode>,
    },
    Delimited {
        left: DelimKind,
        segments: Vec<(MathNode, Option<DelimKind>)>,
        right: DelimKind,
    },
    Matrix {
        kind: MatrixKind,
        rows: Vec<Vec<MathNode>>,
    },
    Styled {
        font: MathFontStyle,
        inner: Box<MathNode>,
    },
    Colored {
        color: String,
        inner: Box<MathNode>,
    },
    ExtArrow {
        kind: ExtArrowKind,
        above: Box<MathNode>,
        below: Option<Box<MathNode>>,
    },
    Stack {
        base: Box<MathNode>,
        over: Option<Box<MathNode>>,
        under: Option<Box<MathNode>>,
        is_rel: bool,
    },
    Space(f32), // in em
    Placeholder,
}

pub fn parse_latex_math(input: &str, macros: &MacroTable) -> MathNode {
    let expanded = macros.expand(input);
    let chars: Vec<char> = expanded.chars().collect();
    let mut parser = Parser { chars, pos: 0 };
    parser.parse_row(StopCond::Eof)
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum StopCond {
    Eof,
    RBrace,
    RightOrMiddle,
    EnvEnd,
}

struct Parser {
    chars: Vec<char>,
    pos: usize,
}

impl Parser {
    fn peek(&self) -> Option<char> {
        self.chars.get(self.pos).copied()
    }

    fn skip_ws(&mut self) {
        while let Some(c) = self.peek() {
            if c.is_whitespace() {
                self.pos += 1;
            } else if c == '%' {
                while let Some(nc) = self.peek() {
                    self.pos += 1;
                    if nc == '\n' {
                        break;
                    }
                }
            } else {
                break;
            }
        }
    }

    fn starts_with_cmd(&self, target: &str) -> bool {
        if self.peek() != Some('\\') {
            return false;
        }
        let mut p = self.pos + 1;
        let mut s = String::new();
        while p < self.chars.len() && self.chars[p].is_ascii_alphabetic() {
            s.push(self.chars[p]);
            p += 1;
        }
        s == target
    }

    fn parse_row(&mut self, stop: StopCond) -> MathNode {
        let mut items = Vec::new();
        loop {
            self.skip_ws();
            let Some(c) = self.peek() else {
                break;
            };
            if c == '}' && stop == StopCond::RBrace {
                break;
            }
            if stop == StopCond::RightOrMiddle
                && (self.starts_with_cmd("right") || self.starts_with_cmd("middle"))
            {
                break;
            }
            if stop == StopCond::EnvEnd
                && (c == '&'
                    || (c == '\\' && self.chars.get(self.pos + 1) == Some(&'\\'))
                    || self.starts_with_cmd("end"))
            {
                break;
            }
            if c == '}' {
                // Unmatched closing brace: consume to avoid infinite loop
                self.pos += 1;
                continue;
            }
            if let Some(node) = self.parse_scripted_atom() {
                items.push(node);
            } else {
                break;
            }
        }
        if items.len() == 1 {
            items.pop().unwrap()
        } else {
            MathNode::Row(items)
        }
    }

    fn parse_group_or_atom(&mut self) -> MathNode {
        self.skip_ws();
        match self.peek() {
            None => MathNode::Placeholder,
            Some('{') => {
                self.pos += 1;
                let inner = self.parse_row(StopCond::RBrace);
                if self.peek() == Some('}') {
                    self.pos += 1;
                }
                inner
            }
            _ => self.parse_atom().unwrap_or(MathNode::Placeholder),
        }
    }

    fn parse_optional_bracket(&mut self) -> Option<MathNode> {
        self.skip_ws();
        if self.peek() != Some('[') {
            return None;
        }
        self.pos += 1;
        let mut buf = String::new();
        let mut depth = 1usize;
        while let Some(c) = self.peek() {
            self.pos += 1;
            if c == '[' {
                depth += 1;
                buf.push(c);
            } else if c == ']' {
                depth -= 1;
                if depth == 0 {
                    break;
                }
                buf.push(c);
            } else {
                buf.push(c);
            }
        }
        let mut sub_p = Parser {
            chars: buf.chars().collect(),
            pos: 0,
        };
        Some(sub_p.parse_row(StopCond::Eof))
    }

    fn parse_braced_raw(&mut self) -> String {
        self.skip_ws();
        if self.peek() != Some('{') {
            return String::new();
        }
        self.pos += 1;
        let mut out = String::new();
        let mut depth = 1usize;
        while let Some(c) = self.peek() {
            self.pos += 1;
            if c == '{' {
                depth += 1;
                out.push(c);
            } else if c == '}' {
                depth -= 1;
                if depth == 0 {
                    break;
                }
                out.push(c);
            } else {
                out.push(c);
            }
        }
        out
    }

    fn parse_scripted_atom(&mut self) -> Option<MathNode> {
        self.skip_ws();
        let mut base = if self.peek() == Some('{') {
            self.parse_group_or_atom()
        } else {
            self.parse_atom()?
        };

        // Check for \limits or \nolimits modifier after LargeOp / FunctionOp
        loop {
            self.skip_ws();
            if self.starts_with_cmd("limits") {
                self.read_command();
                match &mut base {
                    MathNode::LargeOp { limits_override, .. } => *limits_override = Some(true),
                    MathNode::FunctionOp { limits, .. } => *limits = true,
                    _ => {}
                }
            } else if self.starts_with_cmd("nolimits") {
                self.read_command();
                match &mut base {
                    MathNode::LargeOp { limits_override, .. } => *limits_override = Some(false),
                    MathNode::FunctionOp { limits, .. } => *limits = false,
                    _ => {}
                }
            } else {
                break;
            }
        }

        let mut sup: Option<Box<MathNode>> = None;
        let mut sub: Option<Box<MathNode>> = None;
        let mut primes = String::new();

        loop {
            self.skip_ws();
            match self.peek() {
                Some('\'') => {
                    self.pos += 1;
                    primes.push('′');
                }
                Some('^') => {
                    self.pos += 1;
                    let arg = self.parse_group_or_atom();
                    sup = Some(Box::new(arg));
                }
                Some('_') => {
                    self.pos += 1;
                    let arg = self.parse_group_or_atom();
                    sub = Some(Box::new(arg));
                }
                _ => break,
            }
        }

        if !primes.is_empty() {
            let prime_node = MathNode::Symbol {
                text: primes,
                class: AtomClass::Ord,
                italic: false,
            };
            sup = Some(Box::new(match sup {
                Some(existing) => MathNode::Row(vec![prime_node, *existing]),
                None => prime_node,
            }));
        }

        if sup.is_some() || sub.is_some() {
            Some(MathNode::Scripts {
                base: Box::new(base),
                sup,
                sub,
            })
        } else {
            Some(base)
        }
    }

    fn read_command(&mut self) -> String {
        if self.peek() == Some('\\') {
            self.pos += 1;
        }
        let Some(first) = self.peek() else {
            return String::new();
        };
        if !first.is_ascii_alphabetic() {
            self.pos += 1;
            return first.to_string();
        }
        let start = self.pos;
        while let Some(c) = self.peek() {
            if c.is_ascii_alphabetic() {
                self.pos += 1;
            } else {
                break;
            }
        }
        self.chars[start..self.pos].iter().collect()
    }

    fn parse_delim_token(&mut self) -> DelimKind {
        self.skip_ws();
        let Some(c) = self.peek() else {
            return DelimKind::None;
        };
        if c == '\\' {
            let cmd = self.read_command();
            match cmd.as_str() {
                "(" => DelimKind::LParen,
                ")" => DelimKind::RParen,
                "[" => DelimKind::LBracket,
                "]" => DelimKind::RBracket,
                "{" | "lbrace" => DelimKind::LBrace,
                "}" | "rbrace" => DelimKind::RBrace,
                "langle" => DelimKind::LAngle,
                "rangle" => DelimKind::RAngle,
                "|" | "Vert" => DelimKind::DoublePipe,
                "vert" => DelimKind::Pipe,
                "lceil" => DelimKind::LCeil,
                "rceil" => DelimKind::RCeil,
                "lfloor" => DelimKind::LFloor,
                "rfloor" => DelimKind::RFloor,
                "." => DelimKind::None,
                _ => DelimKind::None,
            }
        } else {
            self.pos += 1;
            match c {
                '.' => DelimKind::None,
                '(' => DelimKind::LParen,
                ')' => DelimKind::RParen,
                '[' => DelimKind::LBracket,
                ']' => DelimKind::RBracket,
                '{' => DelimKind::LBrace,
                '}' => DelimKind::RBrace,
                '|' => DelimKind::Pipe,
                '<' | '⟨' => DelimKind::LAngle,
                '>' | '⟩' => DelimKind::RAngle,
                _ => DelimKind::None,
            }
        }
    }

    fn parse_atom(&mut self) -> Option<MathNode> {
        self.skip_ws();
        let c = self.peek()?;

        if c == '\\' {
            let cmd = self.read_command();
            match cmd.as_str() {
                "" => return Some(MathNode::Placeholder),
                "," => return Some(MathNode::Space(0.167)),
                ":" | ">" => return Some(MathNode::Space(0.222)),
                ";" => return Some(MathNode::Space(0.278)),
                "!" => return Some(MathNode::Space(-0.167)),
                " " => return Some(MathNode::Space(0.33)),
                "quad" => return Some(MathNode::Space(1.0)),
                "qquad" => return Some(MathNode::Space(2.0)),

                "frac" => {
                    let num = self.parse_group_or_atom();
                    let den = self.parse_group_or_atom();
                    return Some(MathNode::Frac {
                        num: Box::new(num),
                        den: Box::new(den),
                        has_bar: true,
                        style_override: FracStyleOverride::Auto,
                    });
                }
                "dfrac" => {
                    let num = self.parse_group_or_atom();
                    let den = self.parse_group_or_atom();
                    return Some(MathNode::Frac {
                        num: Box::new(num),
                        den: Box::new(den),
                        has_bar: true,
                        style_override: FracStyleOverride::Display,
                    });
                }
                "tfrac" => {
                    let num = self.parse_group_or_atom();
                    let den = self.parse_group_or_atom();
                    return Some(MathNode::Frac {
                        num: Box::new(num),
                        den: Box::new(den),
                        has_bar: true,
                        style_override: FracStyleOverride::Text,
                    });
                }
                "binom" => {
                    let num = self.parse_group_or_atom();
                    let den = self.parse_group_or_atom();
                    let inner = MathNode::Frac {
                        num: Box::new(num),
                        den: Box::new(den),
                        has_bar: false,
                        style_override: FracStyleOverride::Auto,
                    };
                    return Some(MathNode::Delimited {
                        left: DelimKind::LParen,
                        segments: vec![(inner, None)],
                        right: DelimKind::RParen,
                    });
                }
                "sqrt" => {
                    let index = self.parse_optional_bracket().map(Box::new);
                    let radicand = self.parse_group_or_atom();
                    return Some(MathNode::Sqrt {
                        index,
                        radicand: Box::new(radicand),
                    });
                }

                // Accents & over/under decorators
                "vec" => {
                    return Some(MathNode::Accent {
                        kind: AccentKind::Vec,
                        base: Box::new(self.parse_group_or_atom()),
                    })
                }
                "overrightarrow" => {
                    return Some(MathNode::Accent {
                        kind: AccentKind::OverRightArrow,
                        base: Box::new(self.parse_group_or_atom()),
                    })
                }
                "hat" => {
                    return Some(MathNode::Accent {
                        kind: AccentKind::Hat,
                        base: Box::new(self.parse_group_or_atom()),
                    })
                }
                "widehat" => {
                    return Some(MathNode::Accent {
                        kind: AccentKind::WideHat,
                        base: Box::new(self.parse_group_or_atom()),
                    })
                }
                "bar" => {
                    return Some(MathNode::Accent {
                        kind: AccentKind::Bar,
                        base: Box::new(self.parse_group_or_atom()),
                    })
                }
                "overline" => {
                    return Some(MathNode::Accent {
                        kind: AccentKind::Overline,
                        base: Box::new(self.parse_group_or_atom()),
                    })
                }
                "underline" => {
                    return Some(MathNode::Accent {
                        kind: AccentKind::Underline,
                        base: Box::new(self.parse_group_or_atom()),
                    })
                }
                "dot" => {
                    return Some(MathNode::Accent {
                        kind: AccentKind::Dot,
                        base: Box::new(self.parse_group_or_atom()),
                    })
                }
                "ddot" => {
                    return Some(MathNode::Accent {
                        kind: AccentKind::Ddot,
                        base: Box::new(self.parse_group_or_atom()),
                    })
                }
                "dddot" => {
                    return Some(MathNode::Accent {
                        kind: AccentKind::Dddot,
                        base: Box::new(self.parse_group_or_atom()),
                    })
                }
                "breve" => {
                    return Some(MathNode::Accent {
                        kind: AccentKind::Breve,
                        base: Box::new(self.parse_group_or_atom()),
                    })
                }
                "acute" => {
                    return Some(MathNode::Accent {
                        kind: AccentKind::Acute,
                        base: Box::new(self.parse_group_or_atom()),
                    })
                }
                "grave" => {
                    return Some(MathNode::Accent {
                        kind: AccentKind::Grave,
                        base: Box::new(self.parse_group_or_atom()),
                    })
                }
                "mathring" => {
                    return Some(MathNode::Accent {
                        kind: AccentKind::MathRing,
                        base: Box::new(self.parse_group_or_atom()),
                    })
                }
                "tilde" => {
                    return Some(MathNode::Accent {
                        kind: AccentKind::Tilde,
                        base: Box::new(self.parse_group_or_atom()),
                    })
                }
                "widetilde" => {
                    return Some(MathNode::Accent {
                        kind: AccentKind::WideTilde,
                        base: Box::new(self.parse_group_or_atom()),
                    })
                }
                "overbrace" => {
                    return Some(MathNode::Accent {
                        kind: AccentKind::Overbrace,
                        base: Box::new(self.parse_group_or_atom()),
                    })
                }
                "underbrace" => {
                    return Some(MathNode::Accent {
                        kind: AccentKind::Underbrace,
                        base: Box::new(self.parse_group_or_atom()),
                    })
                }
                "check" => {
                    return Some(MathNode::Accent {
                        kind: AccentKind::Check,
                        base: Box::new(self.parse_group_or_atom()),
                    })
                }
                "slashed" => {
                    return Some(MathNode::Accent {
                        kind: AccentKind::Slashed,
                        base: Box::new(self.parse_group_or_atom()),
                    })
                }
                "cancel" => {
                    return Some(MathNode::Accent {
                        kind: AccentKind::Cancel,
                        base: Box::new(self.parse_group_or_atom()),
                    })
                }
                "boxed" => {
                    return Some(MathNode::Accent {
                        kind: AccentKind::Boxed,
                        base: Box::new(self.parse_group_or_atom()),
                    })
                }
                "xrightarrow" => {
                    let below = self.parse_optional_bracket().map(Box::new);
                    let above = Box::new(self.parse_group_or_atom());
                    return Some(MathNode::ExtArrow {
                        kind: ExtArrowKind::Right,
                        above,
                        below,
                    });
                }
                "xleftarrow" => {
                    let below = self.parse_optional_bracket().map(Box::new);
                    let above = Box::new(self.parse_group_or_atom());
                    return Some(MathNode::ExtArrow {
                        kind: ExtArrowKind::Left,
                        above,
                        below,
                    });
                }
                "xRightarrow" => {
                    let below = self.parse_optional_bracket().map(Box::new);
                    let above = Box::new(self.parse_group_or_atom());
                    return Some(MathNode::ExtArrow {
                        kind: ExtArrowKind::DoubleRight,
                        above,
                        below,
                    });
                }
                "xleftrightarrow" => {
                    let below = self.parse_optional_bracket().map(Box::new);
                    let above = Box::new(self.parse_group_or_atom());
                    return Some(MathNode::ExtArrow {
                        kind: ExtArrowKind::LeftRight,
                        above,
                        below,
                    });
                }
                "overset" | "stackrel" => {
                    let over = self.parse_group_or_atom();
                    let base = self.parse_group_or_atom();
                    return Some(MathNode::Stack {
                        base: Box::new(base),
                        over: Some(Box::new(over)),
                        under: None,
                        is_rel: cmd == "stackrel",
                    });
                }
                "underset" => {
                    let under = self.parse_group_or_atom();
                    let base = self.parse_group_or_atom();
                    return Some(MathNode::Stack {
                        base: Box::new(base),
                        over: None,
                        under: Some(Box::new(under)),
                        is_rel: false,
                    });
                }

                // Stretchy delimiters
                "left" => {
                    let left = self.parse_delim_token();
                    let mut segments = Vec::new();
                    loop {
                        let seg = self.parse_row(StopCond::RightOrMiddle);
                        if self.starts_with_cmd("middle") {
                            self.read_command();
                            let mid = self.parse_delim_token();
                            segments.push((seg, Some(mid)));
                        } else {
                            segments.push((seg, None));
                            break;
                        }
                    }
                    let right = if self.starts_with_cmd("right") {
                        self.read_command();
                        self.parse_delim_token()
                    } else {
                        DelimKind::None
                    };
                    return Some(MathNode::Delimited {
                        left,
                        segments,
                        right,
                    });
                }

                // Environments: matrix, pmatrix, bmatrix, vmatrix, cases, aligned
                "begin" => {
                    let env = self.parse_braced_raw();
                    return Some(self.parse_environment(env.trim()));
                }

                // Font styles & text mode
                "text" | "textrm" | "mbox" => {
                    let raw = self.parse_braced_raw();
                    return Some(MathNode::Styled {
                        font: MathFontStyle::Text,
                        inner: Box::new(MathNode::Symbol {
                            text: raw,
                            class: AtomClass::Ord,
                            italic: false,
                        }),
                    });
                }
                "mathrm" | "operatorname" => {
                    return Some(MathNode::Styled {
                        font: MathFontStyle::Roman,
                        inner: Box::new(self.parse_group_or_atom()),
                    });
                }
                "mathbf" => {
                    return Some(MathNode::Styled {
                        font: MathFontStyle::Bold,
                        inner: Box::new(self.parse_group_or_atom()),
                    });
                }
                "boldsymbol" | "bm" => {
                    return Some(MathNode::Styled {
                        font: MathFontStyle::BoldItalic,
                        inner: Box::new(self.parse_group_or_atom()),
                    });
                }
                "mathit" => {
                    return Some(MathNode::Styled {
                        font: MathFontStyle::Italic,
                        inner: Box::new(self.parse_group_or_atom()),
                    });
                }
                "mathbb" | "mathbbm" | "mathds" => {
                    return Some(MathNode::Styled {
                        font: MathFontStyle::Blackboard,
                        inner: Box::new(self.parse_group_or_atom()),
                    });
                }
                "mathcal" | "mathscr" => {
                    return Some(MathNode::Styled {
                        font: MathFontStyle::Calligraphic,
                        inner: Box::new(self.parse_group_or_atom()),
                    });
                }
                "mathfrak" => {
                    return Some(MathNode::Styled {
                        font: MathFontStyle::Fraktur,
                        inner: Box::new(self.parse_group_or_atom()),
                    });
                }
                "color" | "textcolor" => {
                    let col = self.parse_braced_raw();
                    let inner = self.parse_group_or_atom();
                    return Some(MathNode::Colored {
                        color: col.trim().to_string(),
                        inner: Box::new(inner),
                    });
                }
                "displaystyle" | "textstyle" | "scriptstyle" => {
                    return self.parse_atom();
                }
                _ => {
                    if let Some((kind, default_limits)) = lookup_large_op(&cmd) {
                        return Some(MathNode::LargeOp {
                            kind,
                            limits_override: None,
                            default_limits,
                        });
                    }
                    if let Some((label, limits)) = lookup_function_op(&cmd) {
                        return Some(MathNode::FunctionOp {
                            name: label.to_string(),
                            limits,
                        });
                    }
                    if let Some(sym) = lookup_symbol(&cmd) {
                        return Some(MathNode::Symbol {
                            text: sym.text.to_string(),
                            class: sym.class,
                            italic: sym.italic,
                        });
                    }
                    // Unknown command fallback: show command name upright rather than crashing
                    return Some(MathNode::Symbol {
                        text: format!("\\{cmd}"),
                        class: AtomClass::Ord,
                        italic: false,
                    });
                }
            }
        }

        // Single character token
        self.pos += 1;
        if c.is_ascii_digit() {
            let mut num = c.to_string();
            while let Some(nc) = self.peek() {
                if nc.is_ascii_digit() {
                    num.push(nc);
                    self.pos += 1;
                } else {
                    break;
                }
            }
            return Some(MathNode::Symbol {
                text: num,
                class: AtomClass::Ord,
                italic: false,
            });
        }

        if c.is_ascii_alphabetic() {
            return Some(MathNode::Symbol {
                text: c.to_string(),
                class: AtomClass::Ord,
                italic: true,
            });
        }

        let (text, class) = match c {
            '+' => ("+".to_string(), AtomClass::Bin),
            '-' => ("−".to_string(), AtomClass::Bin),
            '*' => ("∗".to_string(), AtomClass::Bin),
            '/' => ("/".to_string(), AtomClass::Ord),
            '=' => ("=".to_string(), AtomClass::Rel),
            '<' => ("<".to_string(), AtomClass::Rel),
            '>' => (">".to_string(), AtomClass::Rel),
            ':' => (":".to_string(), AtomClass::Rel),
            ',' | ';' => (c.to_string(), AtomClass::Punct),
            '(' | '[' => (c.to_string(), AtomClass::Open),
            ')' | ']' | '!' | '?' => (c.to_string(), AtomClass::Close),
            '|' => ("|".to_string(), AtomClass::Ord),
            _ => (c.to_string(), AtomClass::Ord),
        };
        Some(MathNode::Symbol {
            text,
            class,
            italic: false,
        })
    }

    fn parse_environment(&mut self, env_name: &str) -> MathNode {
        let kind = match env_name {
            "pmatrix" => MatrixKind::Paren,
            "bmatrix" => MatrixKind::Bracket,
            "Bmatrix" => MatrixKind::Brace,
            "vmatrix" => MatrixKind::VBar,
            "Vmatrix" => MatrixKind::DoubleVBar,
            "cases" => MatrixKind::Cases,
            "aligned" | "align" | "align*" | "split" => MatrixKind::Aligned,
            _ => MatrixKind::Plain,
        };

        let mut rows: Vec<Vec<MathNode>> = Vec::new();
        let mut current_row: Vec<MathNode> = Vec::new();

        loop {
            let cell = self.parse_row(StopCond::EnvEnd);
            current_row.push(cell);
            self.skip_ws();
            let Some(c) = self.peek() else {
                rows.push(current_row);
                break;
            };
            if c == '&' {
                self.pos += 1;
                continue;
            }
            if c == '\\' && self.chars.get(self.pos + 1) == Some(&'\\') {
                self.pos += 2;
                let _ = self.parse_optional_bracket(); // optional row spacing \\[4pt]
                rows.push(std::mem::take(&mut current_row));
                continue;
            }
            if self.starts_with_cmd("end") {
                self.read_command();
                let _ = self.parse_braced_raw();
                rows.push(current_row);
                break;
            }
            rows.push(current_row);
            break;
        }

        // Remove trailing empty row if user wrote trailing `\\` before `\end{...}`
        if rows.len() > 1 {
            if let Some(last) = rows.last() {
                if last.len() == 1 && matches!(last[0], MathNode::Row(ref v) if v.is_empty()) {
                    rows.pop();
                }
            }
        }

        MathNode::Matrix { kind, rows }
    }
}
