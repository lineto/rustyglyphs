//! Property lists that remember where in the text each value stands, so an
//! edit can replace one value and leave the rest of the text alone.

use std::ops::Range;

use crate::Error;

/// Deeper than any font, and shallow enough for the stack.
const MAX_DEPTH: usize = 200;

#[derive(Clone, Debug)]
pub(crate) struct Node {
    pub span: Range<usize>,
    pub value: Value,
}

#[derive(Clone, Debug)]
pub(crate) enum Value {
    Dict(Vec<Entry>),
    Array(Vec<Node>),
    /// A string or a number, which a file does not tell apart.
    Text(String),
}

#[derive(Clone, Debug)]
pub(crate) struct Entry {
    pub key: String,
    pub value: Node,
    /// All of `key = value;`.
    pub span: Range<usize>,
}

impl Node {
    pub fn get(&self, key: &str) -> Option<&Node> {
        self.entries().iter().find(|entry| entry.key == key).map(|entry| &entry.value)
    }

    /// The entries of a dictionary, none for any other value.
    pub fn entries(&self) -> &[Entry] {
        match &self.value {
            Value::Dict(entries) => entries,
            _ => &[],
        }
    }

    /// The items of an array, none for any other value.
    pub fn items(&self) -> &[Node] {
        match &self.value {
            Value::Array(items) => items,
            _ => &[],
        }
    }

    /// The items of the array under `key`, none where it is absent.
    pub fn list(&self, key: &str) -> &[Node] {
        self.get(key).map_or(&[], Node::items)
    }

    pub fn as_str(&self) -> Option<&str> {
        match &self.value {
            Value::Text(text) => Some(text),
            _ => None,
        }
    }

    pub fn text(&self, key: &str) -> Option<&str> {
        self.get(key).and_then(Node::as_str)
    }

    pub fn as_number(&self) -> Result<f64, Error> {
        let number = self.as_str().and_then(|text| text.trim().parse().ok()).filter(|number: &f64| number.is_finite());
        number.ok_or_else(|| Error::Malformed(format!("a number is missing at byte {}", self.span.start)))
    }

    /// The number under `key`, or `default` where it is absent.
    pub fn number(&self, key: &str, default: f64) -> Result<f64, Error> {
        self.get(key).map_or(Ok(default), Node::as_number)
    }

    pub fn is_true(&self, key: &str) -> bool {
        self.text(key) == Some("1")
    }
}

/// A name as a file writes it. More is quoted than would have to be, which
/// Glyphs does as well.
pub(crate) fn quoted(text: &str) -> String {
    let is_plain = |byte: u8| byte.is_ascii_alphanumeric() || matches!(byte, b'_' | b'.');
    if !text.is_empty() && !text.starts_with(|first: char| first.is_ascii_digit()) && text.bytes().all(is_plain) {
        return text.to_owned();
    }
    format!("\"{}\"", text.replace('\\', "\\\\").replace('"', "\\\""))
}

/// A number as Glyphs writes it, with three decimals at most.
pub(crate) fn number(value: f64) -> String {
    let rounded = (value * 1000.0).round() / 1000.0;
    // Not -0:
    format!("{}", rounded + 0.0)
}

pub(crate) fn parse(text: &str) -> Result<Node, Error> {
    let mut parser = Parser { text, at: 0 };
    let node = parser.value(0)?;
    parser.skip_space()?;
    match parser.peek() {
        None => Ok(node),
        Some(_) => Err(parser.fail("more text after the end")),
    }
}

struct Parser<'a> {
    text: &'a str,
    at: usize,
}

impl Parser<'_> {
    fn fail(&self, reason: &str) -> Error {
        Error::Malformed(format!("{reason} at byte {}", self.at))
    }

    fn peek(&self) -> Option<u8> {
        self.text.as_bytes().get(self.at).copied()
    }

    /// Glyphs writes no comments, but a file can hold some.
    fn skip_space(&mut self) -> Result<(), Error> {
        loop {
            let rest = &self.text[self.at..];
            self.at += if rest.starts_with("//") {
                rest.find('\n').unwrap_or(rest.len())
            } else if rest.starts_with("/*") {
                rest.find("*/").ok_or_else(|| self.fail("a comment has no end"))? + 2
            } else {
                match rest.len() - rest.trim_start().len() {
                    0 => return Ok(()),
                    space => space,
                }
            };
        }
    }

    fn take(&mut self, byte: u8) -> Result<bool, Error> {
        self.skip_space()?;
        let is_next = self.peek() == Some(byte);
        self.at += usize::from(is_next);
        Ok(is_next)
    }

    fn value(&mut self, depth: usize) -> Result<Node, Error> {
        if depth > MAX_DEPTH {
            return Err(self.fail("nested too deeply"));
        }
        self.skip_space()?;
        let start = self.at;
        let value = match self.peek() {
            Some(b'{') => self.dict(depth)?,
            Some(b'(') => self.array(depth)?,
            _ => Value::Text(self.string()?),
        };
        Ok(Node { span: start..self.at, value })
    }

    fn dict(&mut self, depth: usize) -> Result<Value, Error> {
        self.at += 1;
        let mut entries = Vec::new();
        while !self.take(b'}')? {
            let start = self.at;
            let key = self.string()?;
            if !self.take(b'=')? {
                return Err(self.fail("an equals sign is missing"));
            }
            let value = self.value(depth + 1)?;
            if !self.take(b';')? {
                return Err(self.fail("a semicolon is missing"));
            }
            entries.push(Entry { key, value, span: start..self.at });
        }
        Ok(Value::Dict(entries))
    }

    fn array(&mut self, depth: usize) -> Result<Value, Error> {
        self.at += 1;
        let mut items = Vec::new();
        while !self.take(b')')? {
            items.push(self.value(depth + 1)?);
            // Version 4 also writes a comma after the last item.
            if !self.take(b',')? {
                match self.take(b')')? {
                    true => break,
                    false => return Err(self.fail("a comma is missing")),
                }
            }
        }
        Ok(Value::Array(items))
    }

    fn string(&mut self) -> Result<String, Error> {
        let rest = &self.text[self.at..];
        let length = match rest.as_bytes().first() {
            Some(b'"') => return self.quoted_string(),
            // Data, kept as it is written:
            Some(b'<') => rest.find('>').map_or(0, |end| end + 1),
            _ => rest.find(|c: char| c.is_whitespace() || "{}()<>,;=\"".contains(c)).unwrap_or(rest.len()),
        };
        if length == 0 {
            return Err(self.fail("a value is missing"));
        }
        self.at += length;
        Ok(rest[..length].to_owned())
    }

    fn quoted_string(&mut self) -> Result<String, Error> {
        let mut out = String::new();
        self.at += 1;
        loop {
            let rest = &self.text[self.at..];
            let plain = rest.find(['"', '\\']).ok_or_else(|| self.fail("a string has no end"))?;
            out.push_str(&rest[..plain]);
            self.at += plain + 1;
            if rest.as_bytes()[plain] == b'"' {
                return Ok(out);
            }
            out.push(self.escaped()?);
        }
    }

    /// The character after a backslash.
    fn escaped(&mut self) -> Result<char, Error> {
        let next = self.text[self.at..].chars().next().ok_or_else(|| self.fail("a string has no end"))?;
        let code = match next {
            '0'..='7' => self.digits(3, 8),
            'U' => {
                self.at += 1;
                match self.digits(4, 16) {
                    // A character above U+FFFF is written as two halves.
                    high @ 0xD800..=0xDBFF if self.text[self.at..].starts_with("\\U") => {
                        self.at += 2;
                        let low = self.digits(4, 16);
                        0x10000 + ((high - 0xD800) << 10) + (low.wrapping_sub(0xDC00) & 0x3FF)
                    }
                    code => code,
                }
            }
            _ => {
                self.at += next.len_utf8();
                return Ok(match next {
                    'a' => '\x07',
                    'b' => '\x08',
                    'e' => '\x1B',
                    'f' => '\x0C',
                    'n' => '\n',
                    'r' => '\r',
                    't' => '\t',
                    'v' => '\x0B',
                    other => other,
                });
            }
        };
        char::from_u32(code).ok_or_else(|| self.fail("a character is not valid"))
    }

    /// The number of up to `most` digits from here on.
    fn digits(&mut self, most: usize, radix: u32) -> u32 {
        let digits = self.text[self.at..].chars().take(most).map_while(|digit| digit.to_digit(radix));
        let digits: Vec<u32> = digits.collect();
        self.at += digits.len();
        digits.iter().fold(0, |code, digit| code * radix + digit)
    }
}
