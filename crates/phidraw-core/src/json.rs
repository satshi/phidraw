use std::collections::BTreeMap;

#[derive(Clone, Debug, PartialEq)]
pub enum JsonVal {
    Null,
    Bool(bool),
    Num(f64),
    Str(String),
    Arr(Vec<JsonVal>),
    Obj(BTreeMap<String, JsonVal>),
}

impl JsonVal {
    pub fn obj() -> Self {
        JsonVal::Obj(BTreeMap::new())
    }

    pub fn insert(&mut self, k: &str, v: JsonVal) {
        if let JsonVal::Obj(ref mut map) = self {
            map.insert(k.to_string(), v);
        }
    }

    pub fn get(&self, k: &str) -> Option<&JsonVal> {
        if let JsonVal::Obj(ref map) = self {
            map.get(k)
        } else {
            None
        }
    }

    pub fn as_str(&self) -> Option<&str> {
        if let JsonVal::Str(ref s) = self {
            Some(s.as_str())
        } else {
            None
        }
    }

    pub fn as_f32(&self) -> Option<f32> {
        if let JsonVal::Num(n) = self {
            Some(*n as f32)
        } else {
            None
        }
    }

    pub fn as_u64(&self) -> Option<u64> {
        if let JsonVal::Num(n) = self {
            Some(*n as u64)
        } else {
            None
        }
    }

    pub fn as_bool(&self) -> Option<bool> {
        if let JsonVal::Bool(b) = self {
            Some(*b)
        } else {
            None
        }
    }

    pub fn as_arr(&self) -> Option<&[JsonVal]> {
        if let JsonVal::Arr(ref a) = self {
            Some(a.as_slice())
        } else {
            None
        }
    }

    pub fn get_str(&self, k: &str) -> Option<&str> {
        self.get(k).and_then(|v| v.as_str())
    }

    pub fn get_f32(&self, k: &str) -> Option<f32> {
        self.get(k).and_then(|v| v.as_f32())
    }

    pub fn get_u64(&self, k: &str) -> Option<u64> {
        self.get(k).and_then(|v| v.as_u64())
    }

    pub fn get_bool(&self, k: &str) -> Option<bool> {
        self.get(k).and_then(|v| v.as_bool())
    }

    pub fn to_json_string(&self) -> String {
        let mut buf = String::with_capacity(256);
        self.write_to(&mut buf);
        buf
    }

    pub fn write_to(&self, out: &mut String) {
        match self {
            JsonVal::Null => out.push_str("null"),
            JsonVal::Bool(true) => out.push_str("true"),
            JsonVal::Bool(false) => out.push_str("false"),
            JsonVal::Num(n) => {
                if n.is_finite() {
                    if (*n - n.round()).abs() < 1e-9 && n.abs() < 1e15 {
                        out.push_str(&format!("{}", *n as i64));
                    } else {
                        let s = format!("{:.4}", n);
                        let trimmed = s.trim_end_matches('0').trim_end_matches('.');
                        out.push_str(if trimmed.is_empty() || trimmed == "-" { "0" } else { trimmed });
                    }
                } else {
                    out.push('0');
                }
            }
            JsonVal::Str(s) => write_escaped_str(s, out),
            JsonVal::Arr(items) => {
                out.push('[');
                for (idx, item) in items.iter().enumerate() {
                    if idx > 0 {
                        out.push(',');
                    }
                    item.write_to(out);
                }
                out.push(']');
            }
            JsonVal::Obj(map) => {
                out.push('{');
                for (idx, (k, v)) in map.iter().enumerate() {
                    if idx > 0 {
                        out.push(',');
                    }
                    write_escaped_str(k, out);
                    out.push(':');
                    v.write_to(out);
                }
                out.push('}');
            }
        }
    }

    pub fn parse(input: &str) -> Result<JsonVal, String> {
        let bytes = input.as_bytes();
        let mut p = JsonParser {
            input,
            bytes,
            pos: 0,
        };
        let val = p.parse_val()?;
        p.skip_ws();
        Ok(val)
    }
}

pub fn write_escaped_str(s: &str, out: &mut String) {
    out.push('"');
    for ch in s.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => {
                out.push_str(&format!("\\u{:04x}", c as u32));
            }
            c => out.push(c),
        }
    }
    out.push('"');
}

struct JsonParser<'a> {
    input: &'a str,
    bytes: &'a [u8],
    pos: usize,
}

impl<'a> JsonParser<'a> {
    fn skip_ws(&mut self) {
        while self.pos < self.bytes.len() && self.bytes[self.pos].is_ascii_whitespace() {
            self.pos += 1;
        }
    }

    fn peek(&self) -> Option<u8> {
        self.bytes.get(self.pos).copied()
    }

    fn parse_val(&mut self) -> Result<JsonVal, String> {
        self.skip_ws();
        let b = self.peek().ok_or_else(|| "Unexpected EOF in JSON".to_string())?;
        match b {
            b'n' => {
                if self.bytes[self.pos..].starts_with(b"null") {
                    self.pos += 4;
                    Ok(JsonVal::Null)
                } else {
                    Err("Invalid null".to_string())
                }
            }
            b't' => {
                if self.bytes[self.pos..].starts_with(b"true") {
                    self.pos += 4;
                    Ok(JsonVal::Bool(true))
                } else {
                    Err("Invalid true".to_string())
                }
            }
            b'f' => {
                if self.bytes[self.pos..].starts_with(b"false") {
                    self.pos += 5;
                    Ok(JsonVal::Bool(false))
                } else {
                    Err("Invalid false".to_string())
                }
            }
            b'"' => Ok(JsonVal::Str(self.parse_str()?)),
            b'[' => self.parse_arr(),
            b'{' => self.parse_obj(),
            b'-' | b'0'..=b'9' => self.parse_num(),
            _ => Err(format!("Unexpected byte '{}' at {}", b as char, self.pos)),
        }
    }

    fn parse_str(&mut self) -> Result<String, String> {
        if self.peek() != Some(b'"') {
            return Err("Expected '\"'".to_string());
        }
        self.pos += 1;
        let mut out = String::new();
        while self.pos < self.bytes.len() {
            let ch = self.input[self.pos..]
                .chars()
                .next()
                .ok_or_else(|| "Invalid UTF-8".to_string())?;
            self.pos += ch.len_utf8();
            if ch == '"' {
                return Ok(out);
            }
            if ch == '\\' {
                if self.pos >= self.bytes.len() {
                    return Err("Unterminated escape".to_string());
                }
                let esc = self.bytes[self.pos] as char;
                self.pos += 1;
                match esc {
                    '"' => out.push('"'),
                    '\\' => out.push('\\'),
                    '/' => out.push('/'),
                    'n' => out.push('\n'),
                    'r' => out.push('\r'),
                    't' => out.push('\t'),
                    'b' => out.push('\u{0008}'),
                    'f' => out.push('\u{000C}'),
                    'u' => {
                        if self.pos + 4 <= self.bytes.len() {
                            let hex = &self.input[self.pos..self.pos + 4];
                            self.pos += 4;
                            if let Ok(code) = u32::from_str_radix(hex, 16) {
                                if let Some(uch) = char::from_u32(code) {
                                    out.push(uch);
                                }
                            }
                        }
                    }
                    other => out.push(other),
                }
            } else {
                out.push(ch);
            }
        }
        Err("Unterminated string".to_string())
    }

    fn parse_num(&mut self) -> Result<JsonVal, String> {
        let start = self.pos;
        if self.peek() == Some(b'-') {
            self.pos += 1;
        }
        while let Some(b) = self.peek() {
            if b.is_ascii_digit() || matches!(b, b'.' | b'e' | b'E' | b'+' | b'-') {
                self.pos += 1;
            } else {
                break;
            }
        }
        let s = &self.input[start..self.pos];
        let val: f64 = s
            .parse()
            .map_err(|_| format!("Invalid number '{s}'"))?;
        Ok(JsonVal::Num(val))
    }

    fn parse_arr(&mut self) -> Result<JsonVal, String> {
        self.pos += 1; // '['
        let mut items = Vec::new();
        loop {
            self.skip_ws();
            if self.peek() == Some(b']') {
                self.pos += 1;
                return Ok(JsonVal::Arr(items));
            }
            items.push(self.parse_val()?);
            self.skip_ws();
            match self.peek() {
                Some(b',') => self.pos += 1,
                Some(b']') => {
                    self.pos += 1;
                    return Ok(JsonVal::Arr(items));
                }
                _ => return Err("Expected ',' or ']' in array".to_string()),
            }
        }
    }

    fn parse_obj(&mut self) -> Result<JsonVal, String> {
        self.pos += 1; // '{'
        let mut map = BTreeMap::new();
        loop {
            self.skip_ws();
            if self.peek() == Some(b'}') {
                self.pos += 1;
                return Ok(JsonVal::Obj(map));
            }
            let key = self.parse_str()?;
            self.skip_ws();
            if self.peek() != Some(b':') {
                return Err("Expected ':' in object".to_string());
            }
            self.pos += 1;
            let val = self.parse_val()?;
            map.insert(key, val);
            self.skip_ws();
            match self.peek() {
                Some(b',') => self.pos += 1,
                Some(b'}') => {
                    self.pos += 1;
                    return Ok(JsonVal::Obj(map));
                }
                _ => return Err("Expected ',' or '}' in object".to_string()),
            }
        }
    }
}
