//! `quoted!` (C677; the user's: "putting quoted lists into the binary's
//! static memory", "express it as a procedural macro so that the code
//! generation for KFX is more like a transpiler"): a quoted datum, given as
//! its written text, laid out as rustc builds: a `static` of Fixpt's
//! two-word cell for each pair (`kayak_rt::PairLit`), each symbol's and
//! string's object a static as `sym_lit!` and `str_lit!` make them, each
//! fixnum, character and boolean an immediate word. Its value a
//! `kayak_rt::value::Value` of the first pair's word: nothing allocated,
//! one object for the quote, as Fixpt makes a quote's constant once.
//!
//! The text, kfx's (`put-quoted`), is a datum as FX-26 writes one, of what
//! a static can be: a list (`(a b)`, `(a . b)`, `()`); an integer of a
//! fixnum's range; a string, `\\` and `\"` its escapes; a character
//! (`#\c`, `#\space`, `#\newline`, `#\tab`, `#\xHEX`); `#t`, `#f`; a symbol, bare or between bars (`|a b|`, `\|` and
//! `\\` its escapes). Anything else is refused as rustc builds: kfx gives
//! such a datum (a bignum, a float, a vector, bytes) as it did before.

use proc_macro::TokenStream;

/// A datum read from the text.
enum Datum {
    Pair(Box<Datum>, Box<Datum>),
    Nil,
    Int(i64),
    Str(String),
    Char(char),
    Bool(bool),
    Sym(String),
}

/// A fixnum's range: 61 bits, as Fixpt's.
const FIXNUM_MIN: i64 = -(1 << 60);
const FIXNUM_MAX: i64 = (1 << 60) - 1;

struct Reader<'a> {
    s: &'a [char],
    i: usize,
}

impl Reader<'_> {
    fn space(&mut self) {
        while self.i < self.s.len() && self.s[self.i].is_whitespace() {
            self.i += 1;
        }
    }

    fn peek(&self) -> Option<char> {
        self.s.get(self.i).copied()
    }

    fn delimiter(c: char) -> bool {
        c.is_whitespace() || c == '(' || c == ')' || c == '"'
    }

    fn datum(&mut self) -> Result<Datum, String> {
        self.space();
        match self.peek() {
            None => Err("quoted!: the text ends where a datum is wanted".into()),
            Some('(') => {
                self.i += 1;
                self.items()
            }
            Some(')') => Err("quoted!: a `)` where a datum is wanted".into()),
            Some('"') => {
                self.i += 1;
                let mut t = String::new();
                loop {
                    match self.peek() {
                        None => return Err("quoted!: a string with no end".into()),
                        Some('"') => {
                            self.i += 1;
                            return Ok(Datum::Str(t));
                        }
                        Some('\\') => {
                            self.i += 1;
                            match self.peek() {
                                Some(c @ ('\\' | '"')) => t.push(c),
                                _ => {
                                    return Err(
                                        "quoted!: a string's escape is `\\\\` or `\\\"`".into()
                                    );
                                }
                            }
                            self.i += 1;
                        }
                        Some(c) => {
                            t.push(c);
                            self.i += 1;
                        }
                    }
                }
            }
            Some('|') => {
                self.i += 1;
                let mut t = String::new();
                loop {
                    match self.peek() {
                        None => return Err("quoted!: a symbol with no closing bar".into()),
                        Some('|') => {
                            self.i += 1;
                            return Ok(Datum::Sym(t));
                        }
                        Some('\\') => {
                            self.i += 1;
                            match self.peek() {
                                Some(c @ ('\\' | '|')) => t.push(c),
                                _ => {
                                    return Err(
                                        "quoted!: a symbol's escape is `\\\\` or `\\|`".into()
                                    );
                                }
                            }
                            self.i += 1;
                        }
                        Some(c) => {
                            t.push(c);
                            self.i += 1;
                        }
                    }
                }
            }
            // A character: `#\` and at least one character, whatever it is
            // (`#\(`), then to a delimiter (`#\space`, `#\x41`).
            Some('#') if self.s.get(self.i + 1) == Some(&'\\') && self.i + 2 < self.s.len() => {
                let start = self.i;
                self.i += 3;
                while self.peek().is_some_and(|c| !Self::delimiter(c)) {
                    self.i += 1;
                }
                let t: String = self.s[start..self.i].iter().collect();
                atom(&t)
            }
            Some(_) => {
                let start = self.i;
                while self.peek().is_some_and(|c| !Self::delimiter(c)) {
                    self.i += 1;
                }
                let t: String = self.s[start..self.i].iter().collect();
                atom(&t)
            }
        }
    }

    /// A list's items, its `(` read, to its `)`.
    fn items(&mut self) -> Result<Datum, String> {
        self.space();
        match self.peek() {
            None => Err("quoted!: a list with no `)`".into()),
            Some(')') => {
                self.i += 1;
                Ok(Datum::Nil)
            }
            _ => {
                let car = self.datum()?;
                self.space();
                // `. rest)`: a dotted tail.
                if self.peek() == Some('.')
                    && self.s.get(self.i + 1).is_none_or(|&c| Self::delimiter(c))
                {
                    self.i += 1;
                    let cdr = self.datum()?;
                    self.space();
                    if self.peek() != Some(')') {
                        return Err("quoted!: a dotted tail's datum not last".into());
                    }
                    self.i += 1;
                    return Ok(Datum::Pair(Box::new(car), Box::new(cdr)));
                }
                let cdr = self.items()?;
                Ok(Datum::Pair(Box::new(car), Box::new(cdr)))
            }
        }
    }
}

/// An atom's text: an integer, a character, a boolean, or a bare symbol.
fn atom(t: &str) -> Result<Datum, String> {
    match t {
        "#t" => return Ok(Datum::Bool(true)),
        "#f" => return Ok(Datum::Bool(false)),
        _ => {}
    }
    if let Some(name) = t.strip_prefix("#\\") {
        let mut cs = name.chars();
        if let (Some(c), None) = (cs.next(), cs.next()) {
            return Ok(Datum::Char(c));
        }
        let named = match name {
            "space" => Some(' '),
            "newline" => Some('\n'),
            "tab" => Some('\t'),
            _ => None,
        };
        if let Some(c) = named {
            return Ok(Datum::Char(c));
        }
        if let Some(hex) = name.strip_prefix('x') {
            let n = u32::from_str_radix(hex, 16)
                .map_err(|_| format!("quoted!: not a character: {t}"))?;
            return char::from_u32(n)
                .map(Datum::Char)
                .ok_or_else(|| format!("quoted!: not a character: {t}"));
        }
        return Err(format!("quoted!: not a character: {t}"));
    }
    let digits = t.strip_prefix('-').unwrap_or(t);
    if !digits.is_empty() && digits.bytes().all(|b| b.is_ascii_digit()) {
        return match t.parse::<i64>() {
            Ok(n) if (FIXNUM_MIN..=FIXNUM_MAX).contains(&n) => Ok(Datum::Int(n)),
            _ => Err(format!("quoted!: an integer past a fixnum: {t}")),
        };
    }
    if t.starts_with('#') || t == "." {
        return Err(format!("quoted!: a datum a static is not: {t}"));
    }
    Ok(Datum::Sym(t.to_string()))
}

/// The literal's text: a string literal's, plain or raw.
fn literal_text(src: &str) -> Result<String, String> {
    if let Some(rest) = src.strip_prefix('r') {
        let hashes = rest.len() - rest.trim_start_matches('#').len();
        let inner = &rest[hashes..];
        let inner = inner
            .strip_prefix('"')
            .and_then(|s| s.strip_suffix(&format!("\"{}", "#".repeat(hashes))))
            .ok_or("quoted!: a raw string literal is wanted")?;
        return Ok(inner.to_string());
    }
    let inner = src
        .strip_prefix('"')
        .and_then(|s| s.strip_suffix('"'))
        .ok_or("quoted!: a string literal is wanted")?;
    let mut out = String::new();
    let mut cs = inner.chars();
    while let Some(c) = cs.next() {
        if c != '\\' {
            out.push(c);
            continue;
        }
        match cs.next() {
            Some('n') => out.push('\n'),
            Some('t') => out.push('\t'),
            Some('r') => out.push('\r'),
            Some('0') => out.push('\0'),
            Some(c @ ('\\' | '"' | '\'')) => out.push(c),
            Some('u') => {
                let hex: String = cs.by_ref().skip(1).take_while(|&c| c != '}').collect();
                let n = u32::from_str_radix(&hex, 16).map_err(|_| "quoted!: a bad `\\u{…}`")?;
                out.push(char::from_u32(n).ok_or("quoted!: a bad `\\u{…}`")?);
            }
            _ => return Err("quoted!: a string escape it does not read".into()),
        }
    }
    Ok(out)
}

/// The statics a datum's pairs are, each `static QN: PairLit = …;`, onto
/// `out`; its word's expression, a constant one.
fn word(d: &Datum, out: &mut Vec<String>) -> String {
    match d {
        Datum::Nil => "::kayak_rt::HeapWord::NULL".into(),
        Datum::Int(n) => format!("::kayak_rt::HeapWord::fixnum({n})"),
        Datum::Bool(b) => format!("::kayak_rt::HeapWord::boolean({b})"),
        Datum::Char(c) => format!("::kayak_rt::HeapWord::of_char_lit({c:?})"),
        Datum::Sym(s) => format!("::kayak_rt::tag_lit!({s:?}).word()"),
        Datum::Str(s) => format!(
            "{{ const S: &str = {s:?}; static O: ::kayak_rt::StrLit<{{ ::kayak_rt::str_lit_words(S) }}> = ::kayak_rt::StrLit::new(S); ::kayak_rt::HeapWord::of_str_lit(&O) }}"
        ),
        Datum::Pair(car, cdr) => {
            let k = out.len();
            out.push(String::new());
            let a = word(car, out);
            let b = word(cdr, out);
            out[k] =
                format!("static Q{k}: ::kayak_rt::PairLit = ::kayak_rt::PairLit::new({a}, {b});");
            format!("Q{k}.word()")
        }
    }
}

/// `quoted!("(a 1 \"s\" (b . c))")`: the datum's value, laid out in the
/// binary's static memory (module docs).
#[proc_macro]
pub fn quoted(input: TokenStream) -> TokenStream {
    let src = input.to_string();
    let made = literal_text(src.trim()).and_then(|text| {
        let cs: Vec<char> = text.chars().collect();
        let mut r = Reader { s: &cs, i: 0 };
        let d = r.datum()?;
        r.space();
        if r.i != cs.len() {
            return Err("quoted!: more than one datum".into());
        }
        Ok(d)
    });
    let code = match made {
        Ok(d) => {
            let mut statics = Vec::new();
            let w = word(&d, &mut statics);
            format!(
                "{{ {} ::kayak_rt::value::Value::of_static({w}) }}",
                statics.join(" ")
            )
        }
        Err(m) => format!("::core::compile_error!({m:?})"),
    };
    code.parse()
        .expect("quoted!: Rust it made that rustc does not read")
}
