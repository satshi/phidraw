use std::collections::HashMap;

#[derive(Clone, Debug)]
pub struct MacroDef {
    pub arity: usize,
    pub default_opt: Option<String>,
    pub body: String,
}

#[derive(Clone, Debug, Default)]
pub struct MacroTable {
    defs: HashMap<String, MacroDef>,
}

impl MacroTable {
    pub fn with_physics_defaults() -> Self {
        let mut t = Self {
            defs: HashMap::new(),
        };
        t.insert("dd", 0, None, r"\mathrm{d}");
        t.insert("ket", 1, None, r"\left| #1 \right\rangle");
        t.insert("bra", 1, None, r"\left\langle #1 \right|");
        t.insert("braket", 2, None, r"\left\langle #1 \middle| #2 \right\rangle");
        t.insert("mel", 3, None, r"\left\langle #1 \middle| #2 \middle| #3 \right\rangle");
        t.insert("dyad", 2, None, r"\left| #1 \right\rangle\left\langle #2 \right|");
        t.insert("expval", 1, None, r"\left\langle #1 \right\rangle");
        t.insert("ev", 1, None, r"\left\langle #1 \right\rangle");
        t.insert("comm", 2, None, r"\left[ #1 , #2 \right]");
        t.insert("acomm", 2, None, r"\left\{ #1 , #2 \right\}");
        t.insert("vb", 1, None, r"\mathbf{#1}");
        t.insert("vu", 1, None, r"\hat{\mathbf{#1}}");
        t.insert("abs", 1, None, r"\left| #1 \right|");
        t.insert("norm", 1, None, r"\left\| #1 \right\|");
        t.insert("Set", 1, None, r"\left\{ #1 \right\}");
        t.insert("grad", 0, None, r"\nabla");
        t.insert("Order", 1, None, r"\mathcal{O}\left( #1 \right)");
        t
    }

    pub fn insert(&mut self, name: &str, arity: usize, default_opt: Option<String>, body: &str) {
        self.defs.insert(
            name.trim_start_matches('\\').to_string(),
            MacroDef {
                arity,
                default_opt,
                body: body.to_string(),
            },
        );
    }

    pub fn parse_preamble(&mut self, preamble: &str) {
        let chars: Vec<char> = preamble.chars().collect();
        let mut i = 0;
        while i < chars.len() {
            if chars[i] == '%' {
                while i < chars.len() && chars[i] != '\n' {
                    i += 1;
                }
                continue;
            }
            if chars[i] == '\\' {
                let cmd = read_ident(&chars, &mut i);
                if cmd == "newcommand" || cmd == "renewcommand" {
                    skip_ws(&chars, &mut i);
                    if i < chars.len() && chars[i] == '*' {
                        i += 1;
                        skip_ws(&chars, &mut i);
                    }
                    let name = if i < chars.len() && chars[i] == '{' {
                        let raw = read_braced(&chars, &mut i);
                        raw.trim().trim_start_matches('\\').to_string()
                    } else if i < chars.len() && chars[i] == '\\' {
                        read_ident(&chars, &mut i)
                    } else {
                        continue;
                    };
                    skip_ws(&chars, &mut i);
                    let mut arity = 0usize;
                    if i < chars.len() && chars[i] == '[' {
                        let num_s = read_bracketed(&chars, &mut i);
                        arity = num_s.trim().parse::<usize>().unwrap_or(0).min(9);
                    }
                    skip_ws(&chars, &mut i);
                    let mut default_opt = None;
                    if i < chars.len() && chars[i] == '[' {
                        default_opt = Some(read_bracketed(&chars, &mut i));
                    }
                    skip_ws(&chars, &mut i);
                    if i < chars.len() && chars[i] == '{' {
                        let body = read_braced(&chars, &mut i);
                        if !name.is_empty() {
                            self.insert(&name, arity, default_opt, &body);
                        }
                    }
                    continue;
                }
            }
            i += 1;
        }
    }

    pub fn expand(&self, input: &str) -> String {
        let mut current = input.to_string();
        for _ in 0..8 {
            let (next, changed) = self.expand_once(&current);
            current = next;
            if !changed {
                break;
            }
        }
        current
    }

    fn expand_once(&self, input: &str) -> (String, bool) {
        let chars: Vec<char> = input.chars().collect();
        let mut out = String::with_capacity(input.len());
        let mut i = 0;
        let mut changed = false;

        while i < chars.len() {
            if chars[i] == '\\' {
                let start = i;
                let cmd = read_ident(&chars, &mut i);
                if cmd.is_empty() {
                    out.push('\\');
                    if i < chars.len() {
                        out.push(chars[i]);
                        i += 1;
                    }
                    continue;
                }
                // Built-in derivative macros with optional order [n]: \dv[2]{x}{t}, \pdv{\psi}{x}
                if cmd == "dv" || cmd == "pdv" {
                    let sym = if cmd == "dv" { r"\mathrm{d}" } else { r"\partial" };
                    let mut look = i;
                    skip_ws(&chars, &mut look);
                    let order = if look < chars.len() && chars[look] == '[' {
                        Some(read_bracketed(&chars, &mut look))
                    } else {
                        None
                    };
                    if let Some(arg1) = read_math_arg(&chars, &mut look) {
                        let mut look2 = look;
                        if let Some(arg2) = read_math_arg(&chars, &mut look2) {
                            i = look2;
                            changed = true;
                            if let Some(n) = order.filter(|s| !s.trim().is_empty()) {
                                out.push_str(&format!(
                                    r"\frac{{{sym}^{{{n}}} {arg1}}}{{{sym} {arg2}^{{{n}}}}}"
                                ));
                            } else {
                                out.push_str(&format!(r"\frac{{{sym} {arg1}}}{{{sym} {arg2}}}"));
                            }
                        } else {
                            i = look;
                            changed = true;
                            if let Some(n) = order.filter(|s| !s.trim().is_empty()) {
                                out.push_str(&format!(r"\frac{{{sym}^{{{n}}}}}{{{sym} {arg1}^{{{n}}}}}"));
                            } else {
                                out.push_str(&format!(r"\frac{{{sym}}}{{{sym} {arg1}}}"));
                            }
                        }
                        continue;
                    }
                }

                if let Some(def) = self.defs.get(&cmd) {
                    let mut look = i;
                    let mut args: Vec<String> = Vec::with_capacity(def.arity);
                    let mut ok = true;
                    if let Some(ref def_opt) = def.default_opt {
                        skip_ws(&chars, &mut look);
                        if look < chars.len() && chars[look] == '[' {
                            args.push(read_bracketed(&chars, &mut look));
                        } else {
                            args.push(def_opt.clone());
                        }
                    }
                    while args.len() < def.arity {
                        if let Some(a) = read_math_arg(&chars, &mut look) {
                            args.push(a);
                        } else {
                            ok = false;
                            break;
                        }
                    }
                    if ok {
                        i = look;
                        changed = true;
                        let mut expanded = def.body.clone();
                        for (idx, val) in args.iter().enumerate() {
                            let needle = format!("#{}", idx + 1);
                            expanded = expanded.replace(&needle, val);
                        }
                        out.push('{');
                        out.push_str(&expanded);
                        out.push('}');
                        if i < chars.len() && chars[i].is_ascii_alphabetic() {
                            out.push(' ');
                        }
                        continue;
                    }
                }

                for ch in &chars[start..i] {
                    out.push(*ch);
                }
            } else {
                out.push(chars[i]);
                i += 1;
            }
        }

        (out, changed)
    }
}

fn skip_ws(chars: &[char], i: &mut usize) {
    while *i < chars.len() && chars[*i].is_whitespace() {
        *i += 1;
    }
}

fn read_ident(chars: &[char], i: &mut usize) -> String {
    if *i < chars.len() && chars[*i] == '\\' {
        *i += 1;
    }
    let start = *i;
    while *i < chars.len() && chars[*i].is_ascii_alphabetic() {
        *i += 1;
    }
    chars[start..*i].iter().collect()
}

fn read_braced(chars: &[char], i: &mut usize) -> String {
    if *i >= chars.len() || chars[*i] != '{' {
        return String::new();
    }
    *i += 1;
    let mut depth = 1usize;
    let mut out = String::new();
    while *i < chars.len() && depth > 0 {
        let c = chars[*i];
        *i += 1;
        if c == '\\' && *i < chars.len() {
            out.push(c);
            out.push(chars[*i]);
            *i += 1;
            continue;
        }
        if c == '{' {
            depth += 1;
            out.push(c);
        } else if c == '}' {
            depth -= 1;
            if depth > 0 {
                out.push(c);
            }
        } else {
            out.push(c);
        }
    }
    out
}

fn read_bracketed(chars: &[char], i: &mut usize) -> String {
    if *i >= chars.len() || chars[*i] != '[' {
        return String::new();
    }
    *i += 1;
    let mut depth = 1usize;
    let mut out = String::new();
    while *i < chars.len() && depth > 0 {
        let c = chars[*i];
        *i += 1;
        if c == '[' {
            depth += 1;
            out.push(c);
        } else if c == ']' {
            depth -= 1;
            if depth > 0 {
                out.push(c);
            }
        } else {
            out.push(c);
        }
    }
    out
}

fn read_math_arg(chars: &[char], i: &mut usize) -> Option<String> {
    skip_ws(chars, i);
    if *i >= chars.len() {
        return None;
    }
    if chars[*i] == '{' {
        Some(read_braced(chars, i))
    } else if chars[*i] == '\\' {
        let start = *i;
        let id = read_ident(chars, i);
        if id.is_empty() && *i < chars.len() {
            *i += 1;
        }
        Some(chars[start..*i].iter().collect())
    } else {
        let c = chars[*i];
        *i += 1;
        Some(c.to_string())
    }
}
