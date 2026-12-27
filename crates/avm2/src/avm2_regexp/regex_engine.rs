use std::collections::HashSet;

// Pattern-control characters as u16 constants. The parser matches on
// UTF-16 code units and Rust byte literals are u8, so they cannot be used
// directly in patterns.
mod pc {
    pub const PIPE: u16 = 124; // vertical bar
    pub const RPAREN: u16 = 41; // close paren
    pub const STAR: u16 = 42; // asterisk
    pub const PLUS: u16 = 43; // plus
    pub const QUEST: u16 = 63; // question mark
    pub const LBRACE: u16 = 123; // open brace
    pub const RBRACE: u16 = 125; // close brace
    pub const COMMA: u16 = 44; // comma
    pub const LBRACK: u16 = 91; // open bracket
    pub const RBRACK: u16 = 93; // close bracket
    pub const CARET: u16 = 94; // caret
    pub const DOLLAR: u16 = 36; // dollar
    pub const BSLASH: u16 = 92; // backslash
    pub const DOT: u16 = 46; // dot
    pub const LPAREN: u16 = 40; // open paren
    pub const COLON: u16 = 58; // colon
    pub const EQ: u16 = 61; // equals
    pub const BANG: u16 = 33; // exclamation
    pub const CD: u16 = 100; // d
    pub const CUP_D: u16 = 68; // D
    pub const CW: u16 = 119; // w
    pub const CUP_W: u16 = 87; // W
    pub const CS: u16 = 115; // s
    pub const CUP_S: u16 = 83; // S
    pub const CB: u16 = 98; // b
    pub const CUP_B: u16 = 66; // B
    pub const CN: u16 = 110; // n
    pub const CR: u16 = 114; // r
    pub const CT: u16 = 116; // t
    pub const CF: u16 = 102; // f
    pub const CV: u16 = 118; // v
    pub const CX: u16 = 120; // x
    pub const CU: u16 = 117; // u
    pub const CP: u16 = 112; // p
    pub const CUP_P: u16 = 80; // P
    pub const ZERO: u16 = 48; // 0
    pub const ONE: u16 = 49; // 1
    pub const NINE: u16 = 57; // 9
    pub const MINUS: u16 = 45; // hyphen
    pub const HASH: u16 = 35; // number sign (comment)
    pub const LT: u16 = 60; // less-than
    pub const GT: u16 = 62; // greater-than
}
use pc::*;

// ---------------------------------------------------------------------------
// Public types
// ---------------------------------------------------------------------------

/// One match result. All indices are UTF-16 code unit offsets into the
/// searched text. `captures[0]` is the whole match; `captures[i]` is group
/// `i` (`None` when the group did not participate).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Match {
    pub start: usize,
    pub end: usize,
    pub captures: Vec<Option<(usize, usize)>>,
}

impl Match {
    /// The matched substring, decoded back to a `String`.
    pub fn matched_str(&self, text: &str) -> String {
        let u16s: Vec<u16> = text.encode_utf16().collect();
        slice_u16(&u16s, self.start, self.end)
    }

    /// The substring of `text` for a capture group span.
    pub fn group_str(&self, text: &str, group: usize) -> Option<String> {
        match self.captures.get(group) {
            Some(Some((s, e))) => {
                let u16s: Vec<u16> = text.encode_utf16().collect();
                Some(slice_u16(&u16s, *s, *e))
            }
            _ => None,
        }
    }
}

/// A compiled regular expression. Immutable after `compile`; all matching
/// methods take `&self` (the type is `Send + Sync`).
#[derive(Debug, Clone)]
pub struct Regex {
    pattern: String,
    flags: String,
    global: bool,
    insensitive: bool,
    #[allow(dead_code)]
    multiline: bool,
    #[allow(dead_code)]
    dot_all: bool,
    extended: bool,
    /// (name, 1-based group index) for named capture groups, in pattern
    /// order.
    names: Vec<(String, usize)>,
    prog: Program,
}

// ---------------------------------------------------------------------------
// AST
// ---------------------------------------------------------------------------

#[derive(Debug, Clone)]
enum Ast {
    Empty,
    Char(u16),
    Class(usize), // index into the class table
    Any,
    AssertStart,
    AssertEnd,
    AssertStartLine,
    AssertEndLine,
    WordB,
    WordNB,
    Alt(Vec<Ast>),
    Seq(Vec<Ast>),
    Group { index: Option<usize>, body: Box<Ast> },
    Look { negative: bool, body: Box<Ast> },
    Repeat { node: Box<Ast>, min: u32, max: Option<u32>, greedy: bool },
    Backref(u32),
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum Shorthand {
    D,
    W,
    S,
}

#[derive(Debug, Clone)]
struct ClassDef {
    negated: bool,
    ranges: Vec<(u16, u16)>,
}

/// True when the node can match without consuming input. Decides whether an
/// unbounded loop needs the empty-iteration check.
fn nullable(ast: &Ast) -> bool {
    match ast {
        Ast::Empty => true,
        Ast::Char(_) | Ast::Class(_) | Ast::Any => false,
        Ast::AssertStart
        | Ast::AssertEnd
        | Ast::AssertStartLine
        | Ast::AssertEndLine
        | Ast::WordB
        | Ast::WordNB => true,
        // A backreference matches empty when its group is unset or empty.
        Ast::Backref(_) => true,
        Ast::Seq(items) => items.iter().all(nullable),
        Ast::Alt(branches) => branches.iter().any(nullable),
        Ast::Group { body, .. } => nullable(body),
        // Lookarounds are zero-width.
        Ast::Look { .. } => true,
        Ast::Repeat { node, min, .. } => *min == 0 || nullable(node),
    }
}

fn is_name_start(c: u16) -> bool {
    (b'A' as u16..=b'Z' as u16).contains(&c)
        || (b'a' as u16..=b'z' as u16).contains(&c)
        || c == 95 // underscore
}

fn is_name_char(c: u16) -> bool {
    is_name_start(c) || (ZERO..=NINE).contains(&c)
}

// ---------------------------------------------------------------------------
// Instruction program
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy)]
enum Inst {
    Char(u16),
    Class(usize),
    Any,    // `.` without s: fails on \n
    AnyNl,  // `.` with s: any code unit
    Split(usize, usize), // try first, then second
    Jump(usize),
    Save(usize), // record pos into a capture slot
    Backref(usize),
    Start,
    End,
    StartLine,
    EndLine,
    WordB,
    WordNB,
    Look { id: usize, negative: bool, rest: usize }, // subprogram at pc+1
    LookRet { id: usize, negative: bool },
    /// Unbounded-loop head. `checked` heads maintain the empty-iteration
    /// entry slot (`hs` indexes it past the capture slots).
    LoopHead { body: usize, exit: usize, greedy: bool, checked: bool, hs: usize },
    Match,
}

#[derive(Debug, Clone)]
struct Program {
    insts: Vec<Inst>,
    classes: Vec<ClassDef>,
    /// For each pc: true when neither Backref, checked LoopHead nor LookRet
    /// is reachable, so failed (pc, pos) states may be memoized soundly.
    safe: Vec<bool>,
    ngroups: usize,
    n_checked: usize,
    n_looks: usize,
}

const MAX_NEST: usize = 200;
const MAX_PROG: usize = 200_000;
const MAX_REPEAT: u32 = 10_000;

// ---------------------------------------------------------------------------
// Parser (operates on UTF-16 code units of the pattern)
// ---------------------------------------------------------------------------

struct Parser<'a> {
    p: &'a [u16],
    i: usize,
    depth: usize,
    group_count: usize,
    max_backref: u32,
    classes: Vec<ClassDef>,
    multiline: bool,
    extended: bool,
    /// (name, 1-based group index) for named capture groups, in pattern
    /// order.
    names: Vec<(String, usize)>,
}

impl<'a> Parser<'a> {
    fn new(p: &'a [u16], multiline: bool, extended: bool) -> Parser<'a> {
        Parser {
            p,
            i: 0,
            depth: 0,
            group_count: 0,
            max_backref: 0,
            classes: Vec::new(),
            multiline,
            extended,
            names: Vec::new(),
        }
    }

    fn peek(&self) -> Option<u16> {
        self.p.get(self.i).copied()
    }

    fn peek2(&self) -> Option<u16> {
        self.p.get(self.i + 1).copied()
    }

    fn bump(&mut self) -> Result<u16, String> {
        match self.p.get(self.i) {
            Some(&c) => {
                self.i += 1;
                Ok(c)
            }
            None => Err("unexpected end of pattern".to_string()),
        }
    }

    fn eat(&mut self, c: u16) -> bool {
        if self.peek() == Some(c) {
            self.i += 1;
            true
        } else {
            false
        }
    }

    /// In extended (`x`) mode, skips unescaped ASCII whitespace and `#`
    /// line comments. Never called inside character classes, where both
    /// are significant.
    fn skip_x(&mut self) {
        if !self.extended {
            return;
        }
        loop {
            let c = match self.peek() {
                Some(c) => c,
                None => return,
            };
            if c == 32 || (9..=13).contains(&c) {
                // ASCII whitespace: space, tab, LF, VT, FF, CR.
                self.i += 1;
            } else if c == HASH {
                self.i += 1; // '#'
                while let Some(cc) = self.peek() {
                    self.i += 1;
                    if cc == 10 {
                        break; // newline ends the comment
                    }
                }
            } else {
                return;
            }
        }
    }

    fn parse_alt(&mut self) -> Result<Ast, String> {
        let mut branches = vec![self.parse_seq()?];
        while self.eat(PIPE) {
            branches.push(self.parse_seq()?);
        }
        if branches.len() == 1 {
            Ok(branches.pop().unwrap())
        } else {
            Ok(Ast::Alt(branches))
        }
    }

    fn parse_seq(&mut self) -> Result<Ast, String> {
        let mut items: Vec<Ast> = Vec::new();
        loop {
            self.skip_x();
            match self.peek() {
                None | Some(PIPE) | Some(RPAREN) => break,
                _ => {}
            }
            let atom = self.parse_atom()?;
            // In extended mode, whitespace between an atom and its
            // quantifier is also ignored (`a *` means `a*`).
            self.skip_x();
            let atom = self.parse_quantifier(atom)?;
            items.push(atom);
        }
        if items.is_empty() {
            Ok(Ast::Empty)
        } else if items.len() == 1 {
            Ok(items.pop().unwrap())
        } else {
            Ok(Ast::Seq(items))
        }
    }

    fn parse_quantifier(&mut self, atom: Ast) -> Result<Ast, String> {
        let (min, max): (u32, Option<u32>) = match self.peek() {
            Some(STAR) => {
                self.i += 1;
                (0, None)
            }
            Some(PLUS) => {
                self.i += 1;
                (1, None)
            }
            Some(QUEST) => {
                self.i += 1;
                (0, Some(1))
            }
            Some(LBRACE) => {
                // Try {n}, {n,} or {n,m}; otherwise the `{` is a literal
                // and will be re-parsed as an atom on the next round.
                let save = self.i;
                self.i += 1;
                match self.parse_brace() {
                    Ok(q) => q,
                    Err(_) => {
                        self.i = save;
                        return Ok(atom);
                    }
                }
            }
            _ => return Ok(atom),
        };
        let greedy = !self.eat(QUEST);
        match atom {
            Ast::AssertStart
            | Ast::AssertEnd
            | Ast::AssertStartLine
            | Ast::AssertEndLine
            | Ast::WordB
            | Ast::WordNB
            | Ast::Backref(_) => return Err("nothing to repeat".to_string()),
            _ => {}
        }
        if let Some(m) = max {
            if m < min {
                return Err("min repetition greater than max".to_string());
            }
            if m > MAX_REPEAT {
                return Err("repetition count too large".to_string());
            }
        }
        if min > MAX_REPEAT {
            return Err("repetition count too large".to_string());
        }
        Ok(Ast::Repeat { node: Box::new(atom), min, max, greedy })
    }

    /// Parses the body of a `{...}` quantifier; the `{` is already consumed.
    fn parse_brace(&mut self) -> Result<(u32, Option<u32>), String> {
        if self.peek() == Some(COMMA) {
            self.i += 1;
            if self.peek() == Some(RBRACE) {
                self.i += 1;
                return Ok((0, None));
            }
            let m = self.parse_decimal()?;
            if !self.eat(RBRACE) {
                return Err("unterminated quantifier".to_string());
            }
            return Ok((0, Some(m)));
        }
        let n = self.parse_decimal()?;
        if self.eat(RBRACE) {
            return Ok((n, Some(n)));
        }
        if self.eat(COMMA) {
            if self.peek() == Some(RBRACE) {
                self.i += 1;
                return Ok((n, None));
            }
            let m = self.parse_decimal()?;
            if !self.eat(RBRACE) {
                return Err("unterminated quantifier".to_string());
            }
            return Ok((n, Some(m)));
        }
        Err("unterminated quantifier".to_string())
    }

    fn parse_decimal(&mut self) -> Result<u32, String> {
        let mut n: u32 = 0;
        let mut digits = 0;
        while let Some(c) = self.peek() {
            if (ZERO..=NINE).contains(&c) {
                digits += 1;
                // Saturate instead of erroring: oversized counts are
                // rejected by the range checks in parse_quantifier, so a
                // malformed `{...}` still falls back to a literal `{`.
                n = n.saturating_mul(10).saturating_add((c - ZERO) as u32);
                self.i += 1;
            } else {
                break;
            }
        }
        if digits == 0 {
            return Err("quantifier digits expected".to_string());
        }
        Ok(n)
    }

    fn parse_atom(&mut self) -> Result<Ast, String> {
        match self.peek() {
            Some(STAR) | Some(PLUS) | Some(QUEST) => {
                return Err("nothing to repeat".to_string());
            }
            _ => {}
        }
        let c = self.bump()?;
        match c {
            LPAREN => self.parse_group(),
            LBRACK => {
                let idx = self.parse_class()?;
                Ok(Ast::Class(idx))
            }
            DOT => Ok(Ast::Any),
            CARET => Ok(if self.multiline { Ast::AssertStartLine } else { Ast::AssertStart }),
            DOLLAR => Ok(if self.multiline { Ast::AssertEndLine } else { Ast::AssertEnd }),
            BSLASH => self.parse_escape(),
            LBRACE => Ok(Ast::Char(LBRACE)), // literal (not a quantifier here)
            _ => Ok(Ast::Char(c as u16)),
        }
    }

    fn parse_group(&mut self) -> Result<Ast, String> {
        if self.depth >= MAX_NEST {
            return Err("pattern too deeply nested".to_string());
        }
        self.depth += 1;
        let r = self.parse_group_body();
        self.depth -= 1;
        r
    }

    fn parse_group_body(&mut self) -> Result<Ast, String> {
        self.skip_x();
        if self.peek() == Some(QUEST) {
            self.i += 1;
            // (?#...) is an ignored comment group: zero-width, no capture.
            // It must be recognized before the extended-mode skip, or the
            // '#' would be eaten as a line comment.
            if self.peek() == Some(HASH) {
                self.i += 1;
                loop {
                    match self.peek() {
                        None => return Err("unclosed comment group".to_string()),
                        Some(BSLASH) => {
                            self.i += 1;
                            if self.bump().is_err() {
                                return Err("unclosed comment group".to_string());
                            }
                        }
                        Some(RPAREN) => {
                            self.i += 1;
                            break;
                        }
                        Some(_) => {
                            self.i += 1;
                        }
                    }
                }
                return Ok(Ast::Empty);
            }
            self.skip_x();
            match self.peek() {
                Some(COLON) => {
                    self.i += 1;
                    let body = self.parse_alt()?;
                    if !self.eat(RPAREN) {
                        return Err("unclosed group".to_string());
                    }
                    return Ok(Ast::Group { index: None, body: Box::new(body) });
                }
                Some(EQ) => {
                    self.i += 1;
                    let body = self.parse_alt()?;
                    if !self.eat(RPAREN) {
                        return Err("unclosed group".to_string());
                    }
                    return Ok(Ast::Look { negative: false, body: Box::new(body) });
                }
                Some(BANG) => {
                    self.i += 1;
                    let body = self.parse_alt()?;
                    if !self.eat(RPAREN) {
                        return Err("unclosed group".to_string());
                    }
                    return Ok(Ast::Look { negative: true, body: Box::new(body) });
                }
                Some(CUP_P) => {
                    // (?P<name>...) named capture group.
                    self.i += 1;
                    if !self.eat(LT) {
                        return Err("expected '<' after (?P".to_string());
                    }
                    let name = self.parse_group_name()?;
                    return self.finish_named_group(name);
                }
                Some(LT) => {
                    // (?<name>...) named capture group, unless this is a
                    // lookbehind ((?<= / (?<! which stays unsupported.
                    if matches!(self.peek2(), Some(EQ) | Some(BANG)) {
                        return Err("lookbehind is not supported".to_string());
                    }
                    self.i += 1;
                    let name = self.parse_group_name()?;
                    return self.finish_named_group(name);
                }
                _ => {
                    return Err("inline flags are not supported".to_string())
                }
            }
        }
        self.group_count += 1;
        let index = self.group_count;
        let body = self.parse_alt()?;
        if !self.eat(RPAREN) {
            return Err("unclosed group".to_string());
        }
        Ok(Ast::Group { index: Some(index), body: Box::new(body) })
    }

    /// Parses a capture-group name (a letter, then word characters) up to
    /// the closing `>`.
    fn parse_group_name(&mut self) -> Result<String, String> {
        let mut name = String::new();
        let first = self.peek().ok_or_else(|| "unterminated group name".to_string())?;
        if !is_name_start(first) {
            return Err("invalid group name".to_string());
        }
        while let Some(c) = self.peek() {
            if c == GT {
                break;
            }
            if !is_name_char(c) {
                return Err("invalid character in group name".to_string());
            }
            name.push(char::from_u32(c as u32).unwrap_or('\u{FFFD}'));
            self.i += 1;
        }
        if !self.eat(GT) {
            return Err("unterminated group name".to_string());
        }
        Ok(name)
    }

    /// Completes a named capture group; numbering matches anonymous groups.
    fn finish_named_group(&mut self, name: String) -> Result<Ast, String> {
        self.group_count += 1;
        let index = self.group_count;
        let body = self.parse_alt()?;
        if !self.eat(RPAREN) {
            return Err("unclosed group".to_string());
        }
        self.names.push((name, index));
        Ok(Ast::Group { index: Some(index), body: Box::new(body) })
    }

    fn parse_escape(&mut self) -> Result<Ast, String> {
        let c = self.bump()?;
        match c {
            CB => Ok(Ast::WordB),
            CUP_B => Ok(Ast::WordNB),
            CD => Ok(Ast::Class(self.add_shorthand(false, Shorthand::D))),
            CUP_D => Ok(Ast::Class(self.add_shorthand(true, Shorthand::D))),
            CW => Ok(Ast::Class(self.add_shorthand(false, Shorthand::W))),
            CUP_W => Ok(Ast::Class(self.add_shorthand(true, Shorthand::W))),
            CS => Ok(Ast::Class(self.add_shorthand(false, Shorthand::S))),
            CUP_S => Ok(Ast::Class(self.add_shorthand(true, Shorthand::S))),
            CN => Ok(Ast::Char(10)),
            CR => Ok(Ast::Char(13)),
            CT => Ok(Ast::Char(9)),
            CF => Ok(Ast::Char(12)),
            CV => Ok(Ast::Char(11)),
            ZERO => Ok(Ast::Char(0)),
            ONE..=NINE => {
                let mut n = (c - ZERO) as u32;
                while let Some(d) = self.peek() {
                    if (ZERO..=NINE).contains(&d) {
                        let v = n * 10 + (d - ZERO) as u32;
                        if v > 99 {
                            break;
                        }
                        n = v;
                        self.i += 1;
                    } else {
                        break;
                    }
                }
                self.max_backref = self.max_backref.max(n);
                Ok(Ast::Backref(n))
            }
            CX => {
                let v = self.parse_hex(2)?;
                Ok(Ast::Char(v))
            }
            CU => {
                let v = self.parse_hex(4)?;
                Ok(Ast::Char(v))
            }
            CP | CUP_P => Err("unicode property escapes are not supported".to_string()),
            // Identity escapes for metacharacters and anything else.
            other => Ok(Ast::Char(other as u16)),
        }
    }

    fn hex_val(c: u16) -> Option<u32> {
        if (ZERO..=NINE).contains(&c) {
            Some((c - ZERO) as u32)
        } else if ((b'a' as u16)..=(b'f' as u16)).contains(&c) {
            Some((c - b'a' as u16 + 10) as u32)
        } else if ((b'A' as u16)..=(b'F' as u16)).contains(&c) {
            Some((c - b'A' as u16 + 10) as u32)
        } else {
            None
        }
    }

    fn parse_hex(&mut self, n: usize) -> Result<u16, String> {
        let mut v: u32 = 0;
        for _ in 0..n {
            let c = self.peek().ok_or_else(|| "invalid hexadecimal escape".to_string())?;
            let d = Self::hex_val(c).ok_or_else(|| "invalid hexadecimal escape".to_string())?;
            v = v * 16 + d;
            self.i += 1;
        }
        Ok(v as u16)
    }

    fn shorthand_ranges(kind: Shorthand) -> &'static [(u16, u16)] {
        match kind {
            Shorthand::D => &[(48, 57)],
            Shorthand::W => &[(48, 57), (65, 90), (95, 95), (97, 122)],
            Shorthand::S => &[(9, 13), (32, 32)],
        }
    }

    fn add_shorthand(&mut self, negated: bool, kind: Shorthand) -> usize {
        self.classes.push(ClassDef {
            negated,
            ranges: Self::shorthand_ranges(kind).to_vec(),
        });
        self.classes.len() - 1
    }

    fn parse_class(&mut self) -> Result<usize, String> {
        if self.depth >= MAX_NEST {
            return Err("pattern too deeply nested".to_string());
        }
        self.depth += 1;
        let r = self.parse_class_inner();
        self.depth -= 1;
        r
    }

    fn parse_class_inner(&mut self) -> Result<usize, String> {
        let negated = self.eat(CARET);
        let mut ranges: Vec<(u16, u16)> = Vec::new();
        let mut first = true;
        loop {
            if self.peek() == Some(RBRACK) && !first {
                self.i += 1;
                break;
            }
            if self.peek().is_none() {
                return Err("unclosed character class".to_string());
            }
            first = false;
            if self.peek() == Some(BSLASH) {
                let save = self.i;
                self.i += 1;
                let mut handled = true;
                match self.peek() {
                    Some(CD) => {
                        self.i += 1;
                        ranges.extend_from_slice(Self::shorthand_ranges(Shorthand::D));
                    }
                    Some(CUP_D) => {
                        self.i += 1;
                        let mut comp = Vec::new();
                        complement(Self::shorthand_ranges(Shorthand::D), &mut comp);
                        ranges.extend(comp);
                    }
                    Some(CW) => {
                        self.i += 1;
                        ranges.extend_from_slice(Self::shorthand_ranges(Shorthand::W));
                    }
                    Some(CUP_W) => {
                        self.i += 1;
                        let mut comp = Vec::new();
                        complement(Self::shorthand_ranges(Shorthand::W), &mut comp);
                        ranges.extend(comp);
                    }
                    Some(CS) => {
                        self.i += 1;
                        ranges.extend_from_slice(Self::shorthand_ranges(Shorthand::S));
                    }
                    Some(CUP_S) => {
                        self.i += 1;
                        let mut comp = Vec::new();
                        complement(Self::shorthand_ranges(Shorthand::S), &mut comp);
                        ranges.extend(comp);
                    }
                    Some(CB) => {
                        // Inside a class, \b is backspace.
                        self.i += 1;
                        ranges.push((8, 8));
                    }
                    _ => handled = false,
                }
                if handled {
                    continue;
                }
                self.i = save; // parse_class_char consumes the backslash itself
            }
            let lo = self.parse_class_char()?;
            if self.peek() == Some(MINUS) && self.peek2().is_some() && self.peek2() != Some(RBRACK) {
                self.i += 1; // consume '-'
                let hi = self.parse_class_char()?;
                if hi < lo {
                    return Err("invalid character class range".to_string());
                }
                ranges.push((lo, hi));
            } else {
                ranges.push((lo, lo));
            }
        }
        self.classes.push(ClassDef { negated, ranges });
        Ok(self.classes.len() - 1)
    }

    fn parse_class_char(&mut self) -> Result<u16, String> {
        let c = self.bump()?;
        if c == BSLASH {
            let e = self.bump()?;
            Ok(match e {
                CN => 10,
                CR => 13,
                CT => 9,
                CF => 12,
                CV => 11,
                ZERO => 0,
                CX => self.parse_hex(2)?,
                CU => self.parse_hex(4)?,
                other => other as u16,
            })
        } else {
            Ok(c as u16)
        }
    }
}

/// Appends the complement of a sorted, disjoint range list over u16.
fn complement(ranges: &[(u16, u16)], out: &mut Vec<(u16, u16)>) {
    let mut cur: u32 = 0;
    for &(lo, hi) in ranges {
        if (lo as u32) > cur {
            out.push((cur as u16, (lo as u32 - 1) as u16));
        }
        cur = hi as u32 + 1;
        if cur > 0xFFFF {
            return;
        }
    }
    if cur <= 0xFFFF {
        out.push((cur as u16, 0xFFFF));
    }
}

// ---------------------------------------------------------------------------
// Case folding (ASCII + Latin-1), used for the i flag
// ---------------------------------------------------------------------------

fn fold_lower(c: u16) -> u16 {
    if (b'A' as u16..=b'Z' as u16).contains(&c) {
        return c + 32;
    }
    if (0xC0..=0xD6).contains(&c) || (0xD8..=0xDE).contains(&c) {
        return c + 32;
    }
    c
}

fn fold_upper(c: u16) -> u16 {
    if (b'a' as u16..=b'z' as u16).contains(&c) {
        return c - 32;
    }
    if (0xE0..=0xF6).contains(&c) || (0xF8..=0xFE).contains(&c) {
        return c - 32;
    }
    c
}

fn ci_eq(a: u16, b: u16) -> bool {
    a == b || fold_lower(a) == fold_lower(b)
}

fn class_contains(ranges: &[(u16, u16)], c: u16) -> bool {
    ranges.iter().any(|&(lo, hi)| c >= lo && c <= hi)
}

fn class_match(def: &ClassDef, c: u16, insensitive: bool) -> bool {
    let mut hit = class_contains(&def.ranges, c);
    if !hit && insensitive {
        hit = class_contains(&def.ranges, fold_upper(c))
            || class_contains(&def.ranges, fold_lower(c));
    }
    hit != def.negated
}

// ---------------------------------------------------------------------------
// Compiler: AST -> instruction program
// ---------------------------------------------------------------------------

struct Compiler {
    out: Vec<Inst>,
    classes: Vec<ClassDef>,
    n_checked: usize,
    n_looks: usize,
    dot_all: bool,
}

impl Compiler {
    fn new(dot_all: bool, classes: Vec<ClassDef>) -> Compiler {
        Compiler {
            out: Vec::new(),
            classes,
            n_checked: 0,
            n_looks: 0,
            dot_all,
        }
    }

    fn emit(&mut self, inst: Inst) -> Result<usize, String> {
        if self.out.len() >= MAX_PROG {
            return Err("pattern too complex".to_string());
        }
        self.out.push(inst);
        Ok(self.out.len() - 1)
    }

    fn compile(&mut self, ast: &Ast) -> Result<(), String> {
        self.emit(Inst::Save(0))?;
        self.compile_node(ast)?;
        self.emit(Inst::Save(1))?;
        self.emit(Inst::Match)?;
        Ok(())
    }

    fn compile_node(&mut self, node: &Ast) -> Result<(), String> {
        match node {
            Ast::Empty => Ok(()),
            Ast::Char(c) => {
                self.emit(Inst::Char(*c))?;
                Ok(())
            }
            Ast::Class(idx) => {
                self.emit(Inst::Class(*idx))?;
                Ok(())
            }
            Ast::Any => {
                self.emit(if self.dot_all { Inst::AnyNl } else { Inst::Any })?;
                Ok(())
            }
            Ast::AssertStart => {
                self.emit(Inst::Start)?;
                Ok(())
            }
            Ast::AssertEnd => {
                self.emit(Inst::End)?;
                Ok(())
            }
            Ast::AssertStartLine => {
                self.emit(Inst::StartLine)?;
                Ok(())
            }
            Ast::AssertEndLine => {
                self.emit(Inst::EndLine)?;
                Ok(())
            }
            Ast::WordB => {
                self.emit(Inst::WordB)?;
                Ok(())
            }
            Ast::WordNB => {
                self.emit(Inst::WordNB)?;
                Ok(())
            }
            Ast::Backref(n) => {
                self.emit(Inst::Backref(*n as usize))?;
                Ok(())
            }
            Ast::Seq(items) => {
                for it in items {
                    self.compile_node(it)?;
                }
                Ok(())
            }
            Ast::Alt(branches) => self.compile_alt(branches),
            Ast::Group { index, body } => {
                if let Some(idx) = index {
                    self.emit(Inst::Save(2 * idx))?;
                    self.compile_node(body)?;
                    self.emit(Inst::Save(2 * idx + 1))?;
                } else {
                    self.compile_node(body)?;
                }
                Ok(())
            }
            Ast::Look { negative, body } => {
                let id = self.n_looks;
                self.n_looks += 1;
                let look_pc = self.emit(Inst::Look { id, negative: *negative, rest: 0 })?;
                self.compile_node(body)?;
                self.emit(Inst::LookRet { id, negative: *negative })?;
                let rest = self.out.len();
                self.out[look_pc] = Inst::Look { id, negative: *negative, rest };
                Ok(())
            }
            Ast::Repeat { node: body, min, max, greedy } => {
                self.compile_repeat(body, *min, *max, *greedy)
            }
        }
    }

    fn compile_alt(&mut self, branches: &[Ast]) -> Result<(), String> {
        if branches.len() == 1 {
            return self.compile_node(&branches[0]);
        }
        let split_pc = self.emit(Inst::Split(0, 0))?;
        self.compile_node(&branches[0])?;
        let jump_pc = self.emit(Inst::Jump(0))?;
        let rest_pc = self.out.len();
        self.compile_alt(&branches[1..])?;
        let end = self.out.len();
        self.out[split_pc] = Inst::Split(split_pc + 1, rest_pc);
        self.out[jump_pc] = Inst::Jump(end);
        Ok(())
    }

    fn compile_repeat(
        &mut self,
        body: &Ast,
        min: u32,
        max: Option<u32>,
        greedy: bool,
    ) -> Result<(), String> {
        match max {
            None => {
                // `min` mandatory copies, then an unbounded loop.
                for _ in 0..min {
                    self.compile_node(body)?;
                }
                let head = self.out.len();
                let checked = nullable(body);
                let hs = if checked {
                    let h = self.n_checked;
                    self.n_checked += 1;
                    h
                } else {
                    0
                };
                self.emit(Inst::LoopHead { body: 0, exit: 0, greedy, checked, hs })?;
                let body_start = self.out.len();
                self.compile_node(body)?;
                self.emit(Inst::Jump(head))?;
                let exit = self.out.len();
                self.out[head] = Inst::LoopHead { body: body_start, exit, greedy, checked, hs };
                Ok(())
            }
            Some(max) => {
                // `min` mandatory copies, then (max - min) nested optionals.
                for _ in 0..min {
                    self.compile_node(body)?;
                }
                let extra = (max - min) as usize;
                let mut split_pcs = Vec::new();
                for _ in 0..extra {
                    let sp = self.emit(Inst::Split(0, 0))?;
                    split_pcs.push(sp);
                    self.compile_node(body)?;
                }
                let exit = self.out.len();
                for &sp in &split_pcs {
                    self.out[sp] = if greedy {
                        Inst::Split(sp + 1, exit)
                    } else {
                        Inst::Split(exit, sp + 1)
                    };
                }
                Ok(())
            }
        }
    }
}

/// Backward reachability from instructions that read path-dependent state
/// (Backref capture slots, checked LoopHead entry slots, LookRet lookahead
/// slots). Those PCs are excluded from failure memoization.
fn compute_safe(insts: &[Inst]) -> Vec<bool> {
    let n = insts.len();
    let mut unsafe_pcs = vec![false; n];
    let mut rev: Vec<Vec<usize>> = vec![Vec::new(); n];
    for pc in 0..n {
        let succ: Vec<usize> = match insts[pc] {
            Inst::Split(a, b) => vec![a, b],
            Inst::Jump(t) => vec![t],
            Inst::Look { .. } => vec![pc + 1],
            Inst::LookRet { .. } => vec![pc + 1],
            Inst::LoopHead { body, exit, .. } => vec![body, exit],
            Inst::Match => vec![],
            _ => vec![pc + 1],
        };
        for s in succ {
            if s < n {
                rev[s].push(pc);
            }
        }
    }
    let mut stack: Vec<usize> = Vec::new();
    for pc in 0..n {
        let seed = matches!(insts[pc], Inst::Backref(_))
            || matches!(insts[pc], Inst::LookRet { .. })
            || matches!(insts[pc], Inst::LoopHead { checked: true, .. });
        if seed {
            unsafe_pcs[pc] = true;
            stack.push(pc);
        }
    }
    while let Some(pc) = stack.pop() {
        for &p in &rev[pc] {
            if !unsafe_pcs[p] {
                unsafe_pcs[p] = true;
                stack.push(p);
            }
        }
    }
    unsafe_pcs.iter().map(|u| !u).collect()
}

// ---------------------------------------------------------------------------
// VM
// ---------------------------------------------------------------------------

#[derive(Debug, Clone)]
enum Choice {
    Alt { pc: usize, pos: usize, trail_len: usize, log_len: usize },
    LookSentinel {
        id: usize,
        negative: bool,
        /// Set when a negative lookahead's subprogram matched (the LookRet
        /// path), so a later pop of this sentinel is *not* subprogram
        /// exhaustion and must keep failing instead of succeeding.
        resolved: bool,
        pos: usize,
        rest: usize,
        trail_len: usize,
        log_len: usize,
    },
}

struct VmState {
    /// Capture slots: [0,1] whole match, [2g, 2g+1] group g, then one entry
    /// slot per checked loop head.
    slots: Vec<Option<(u32, u32)>>,
    undo: Vec<(usize, Option<(u32, u32)>)>,
    choices: Vec<Choice>,
    trail: Vec<(usize, u32)>,
    look_slot: Vec<u32>,
}

impl VmState {
    fn new(nslots: usize, nlooks: usize) -> VmState {
        VmState {
            slots: vec![None; nslots],
            undo: Vec::new(),
            choices: Vec::new(),
            trail: Vec::new(),
            look_slot: vec![0; nlooks],
        }
    }

    fn reset(&mut self) {
        for s in self.slots.iter_mut() {
            *s = None;
        }
        self.undo.clear();
        self.choices.clear();
        self.trail.clear();
    }

    fn restore_log(&mut self, len: usize) {
        while self.undo.len() > len {
            let (slot, old) = self.undo.pop().unwrap();
            self.slots[slot] = old;
        }
    }
}

fn is_line_term(c: u16) -> bool {
    c == 10 || c == 13 || c == 0x2028 || c == 0x2029
}

fn is_word(c: u16) -> bool {
    (c >= ZERO as u16 && c <= NINE as u16)
        || (c >= b'A' as u16 && c <= b'Z' as u16)
        || (c >= b'a' as u16 && c <= b'z' as u16)
        || c == b'_' as u16
}

fn slice_u16(text: &[u16], s: usize, e: usize) -> String {
    let s = s.min(text.len());
    let e = e.min(text.len()).max(s);
    String::from_utf16(&text[s..e]).unwrap_or_default()
}

impl Regex {
    fn run_attempt(
        &self,
        text: &[u16],
        start: usize,
        memo: &mut HashSet<(u32, u32)>,
        st: &mut VmState,
    ) -> Option<(usize, Vec<Option<(usize, usize)>>)> {
        let prog = &self.prog;
        let entry_base = 2 * (prog.ngroups + 1);
        st.reset();
        let mut pc: usize = 0;
        let mut pos: usize = start;
        let len = text.len();

        macro_rules! fail {
            () => {
                loop {
                    let ch = match st.choices.pop() {
                        Some(ch) => ch,
                        None => {
                            for &(tpc, tpos) in st.trail.iter() {
                                if prog.safe[tpc] {
                                    memo.insert((tpc as u32, tpos));
                                }
                            }
                            st.trail.clear();
                            return None;
                        }
                    };
                    let (tlen, llen) = match ch {
                        Choice::Alt { trail_len, log_len, .. } => (trail_len, log_len),
                        Choice::LookSentinel { trail_len, log_len, .. } => (trail_len, log_len),
                    };
                    let tlen = tlen.min(st.trail.len());
                    for &(tpc, tpos) in st.trail[tlen..].iter() {
                        if prog.safe[tpc] {
                            memo.insert((tpc as u32, tpos));
                        }
                    }
                    st.trail.truncate(tlen);
                    st.restore_log(llen);
                    match ch {
                        Choice::Alt { pc: npc, pos: npos, .. } => {
                            pc = npc;
                            pos = npos;
                            break;
                        }
                        Choice::LookSentinel { negative, resolved, pos: lpos, rest, .. } => {
                            if negative && !resolved {
                                // Subprogram exhausted: the negative
                                // lookahead succeeds; resume after it.
                                pos = lpos;
                                pc = rest;
                                break;
                            }
                            // Lookahead failed (or a negative lookahead's
                            // subprogram matched): keep popping.
                        }
                    }
                }
            };
        }

        'vm: loop {
            // Failure memoization for path-independent regions.
            if prog.safe[pc] {
                if memo.contains(&((pc as u32), (pos as u32))) {
                    fail!();
                    continue 'vm;
                }
                st.trail.push((pc, pos as u32));
            }
            match prog.insts[pc] {
                Inst::Char(c) => {
                    if pos < len {
                        let ok = if self.insensitive {
                            ci_eq(c, text[pos])
                        } else {
                            text[pos] == c
                        };
                        if ok {
                            pos += 1;
                            pc += 1;
                            continue;
                        }
                    }
                    fail!();
                }
                Inst::Class(idx) => {
                    if pos < len && class_match(&prog.classes[idx], text[pos], self.insensitive) {
                        pos += 1;
                        pc += 1;
                        continue;
                    }
                    fail!();
                }
                Inst::Any => {
                    if pos < len && text[pos] != 10 {
                        pos += 1;
                        pc += 1;
                        continue;
                    }
                    fail!();
                }
                Inst::AnyNl => {
                    if pos < len {
                        pos += 1;
                        pc += 1;
                        continue;
                    }
                    fail!();
                }
                Inst::Split(a, b) => {
                    st.choices.push(Choice::Alt {
                        pc: b,
                        pos,
                        trail_len: st.trail.len(),
                        log_len: st.undo.len(),
                    });
                    pc = a;
                }
                Inst::Jump(t) => {
                    pc = t;
                }
                Inst::Save(slot) => {
                    st.undo.push((slot, st.slots[slot]));
                    st.slots[slot] = Some((pos as u32, pos as u32));
                    pc += 1;
                }
                Inst::Backref(g) => {
                    let span = match (st.slots[2 * g], st.slots[2 * g + 1]) {
                        (Some((s, _)), Some((_, e))) => Some((s as usize, e as usize)),
                        _ => None,
                    };
                    match span {
                        Some((s, e)) => {
                            let glen = e - s;
                            if pos + glen <= len
                                && text[pos..pos + glen]
                                    .iter()
                                    .zip(text[s..s + glen].iter())
                                    .all(|(a, b)| {
                                        if self.insensitive {
                                            ci_eq(*a, *b)
                                        } else {
                                            a == b
                                        }
                                    })
                            {
                                pos += glen;
                                pc += 1;
                                continue;
                            }
                        }
                        None => {
                            // Unmatched group: backreference matches empty.
                            pc += 1;
                            continue;
                        }
                    }
                    fail!();
                }
                Inst::Start => {
                    if pos == 0 {
                        pc += 1;
                        continue;
                    }
                    fail!();
                }
                Inst::End => {
                    if pos == len {
                        pc += 1;
                        continue;
                    }
                    fail!();
                }
                Inst::StartLine => {
                    if pos == 0 || is_line_term(text[pos - 1]) {
                        pc += 1;
                        continue;
                    }
                    fail!();
                }
                Inst::EndLine => {
                    if pos == len || is_line_term(text[pos]) {
                        pc += 1;
                        continue;
                    }
                    fail!();
                }
                Inst::WordB => {
                    let prev = pos > 0 && is_word(text[pos - 1]);
                    let cur = pos < len && is_word(text[pos]);
                    if prev != cur {
                        pc += 1;
                        continue;
                    }
                    fail!();
                }
                Inst::WordNB => {
                    let prev = pos > 0 && is_word(text[pos - 1]);
                    let cur = pos < len && is_word(text[pos]);
                    if prev == cur {
                        pc += 1;
                        continue;
                    }
                    fail!();
                }
                Inst::Look { id, negative, rest } => {
                    st.look_slot[id] = pos as u32;
                    st.choices.push(Choice::LookSentinel {
                        id,
                        negative,
                        resolved: false,
                        pos,
                        rest,
                        trail_len: st.trail.len(),
                        log_len: st.undo.len(),
                    });
                    pc += 1; // fall into the subprogram
                }
                Inst::LookRet { id, negative } => {
                    if negative {
                        // Subprogram matched: the negative lookahead fails.
                        // Mark this lookahead's sentinel resolved so that
                        // backtracking cannot mistake its pop for
                        // subprogram exhaustion (which would wrongly make
                        // the negative lookahead succeed).
                        for ch in st.choices.iter_mut().rev() {
                            if let Choice::LookSentinel { id: sid, resolved, .. } = ch {
                                if *sid == id {
                                    *resolved = true;
                                    break;
                                }
                            }
                        }
                        fail!();
                    } else {
                        // Restore position to the lookahead start; captures
                        // made inside persist (ECMAScript semantics).
                        pos = st.look_slot[id] as usize;
                        pc += 1;
                    }
                }
                Inst::LoopHead { body, exit, greedy, checked, hs } => {
                    if checked {
                        let slot = entry_base + hs;
                        // An iteration that consumed nothing ends the loop.
                        if st.slots[slot].map(|x| x.0) == Some(pos as u32) {
                            pc = exit;
                            continue;
                        }
                        st.undo.push((slot, st.slots[slot]));
                        st.slots[slot] = Some((pos as u32, pos as u32));
                    }
                    let log_len = st.undo.len();
                    if greedy {
                        st.choices.push(Choice::Alt {
                            pc: exit,
                            pos,
                            trail_len: st.trail.len(),
                            log_len,
                        });
                        pc = body;
                    } else {
                        st.choices.push(Choice::Alt {
                            pc: body,
                            pos,
                            trail_len: st.trail.len(),
                            log_len,
                        });
                        pc = exit;
                    }
                }
                Inst::Match => {
                    let s0 = st.slots[0].map(|x| x.0).unwrap_or(start as u32) as usize;
                    let e1 = st.slots[1].map(|x| x.1).unwrap_or(pos as u32) as usize;
                    let ng = prog.ngroups;
                    let mut caps = Vec::with_capacity(ng + 1);
                    caps.push(Some((s0, e1)));
                    for g in 1..=ng {
                        caps.push(match (st.slots[2 * g], st.slots[2 * g + 1]) {
                            (Some((s, _)), Some((_, e))) => Some((s as usize, e as usize)),
                            _ => None,
                        });
                    }
                    return Some((e1, caps));
                }
            }
        }
    }

    fn scan_u16<F>(
        &self,
        text: &[u16],
        from: usize,
        mut f: F,
    ) where
        F: FnMut(usize, usize, &[Option<(usize, usize)>]) -> bool,
    {
        if from > text.len() {
            return;
        }
        let mut memo: HashSet<(u32, u32)> = HashSet::new();
        let nslots = 2 * (self.prog.ngroups + 1) + self.prog.n_checked;
        let mut st = VmState::new(nslots, self.prog.n_looks);
        let mut start = from;
        while start <= text.len() {
            match self.run_attempt(text, start, &mut memo, &mut st) {
                Some((end, caps)) => {
                    if !f(start, end, &caps) {
                        return;
                    }
                    start = if end == start { start + 1 } else { end };
                }
                None => start += 1,
            }
        }
    }

    fn scan<F>(&self, text: &str, from: usize, f: F)
    where
        F: FnMut(usize, usize, &[Option<(usize, usize)>]) -> bool,
    {
        let u16s: Vec<u16> = text.encode_utf16().collect();
        self.scan_u16(&u16s, from, f)
    }
}

// ---------------------------------------------------------------------------
// Public API
// ---------------------------------------------------------------------------

impl Regex {
    /// Compiles a pattern with the flags `g`, `i`, `m`, `s`, `x` (in any
    /// combination, no duplicates). Returns `Err` with a human-readable
    /// message for unsupported syntax or flags. `flags()` on the result
    /// returns the canonical order `g`, `i`, `m`, `s`, `x`.
    pub fn compile(pattern: &str, flags: &str) -> Result<Regex, String> {
        let mut global = false;
        let mut insensitive = false;
        let mut multiline = false;
        let mut dot_all = false;
        let mut extended = false;
        for f in flags.chars() {
            let slot = match f {
                'g' => &mut global,
                'i' => &mut insensitive,
                'm' => &mut multiline,
                's' => &mut dot_all,
                'x' => &mut extended,
                _ => return Err(format!("unsupported flag: {}", f)),
            };
            if *slot {
                return Err(format!("duplicate flag: {}", f));
            }
            *slot = true;
        }
        let mut canonical = String::new();
        for (f, on) in [
            ('g', global),
            ('i', insensitive),
            ('m', multiline),
            ('s', dot_all),
            ('x', extended),
        ] {
            if on {
                canonical.push(f);
            }
        }

        let pat: Vec<u16> = pattern.encode_utf16().collect();
        let mut parser = Parser::new(&pat, multiline, extended);
        let ast = parser.parse_alt()?;
        if parser.i != parser.p.len() {
            return Err("unmatched )".to_string());
        }
        if parser.max_backref > parser.group_count as u32 {
            return Err("invalid backreference".to_string());
        }

        let names = std::mem::take(&mut parser.names);
        let mut comp = Compiler::new(dot_all, std::mem::take(&mut parser.classes));
        comp.compile(&ast)?;
        let safe = compute_safe(&comp.out);
        let prog = Program {
            insts: comp.out,
            classes: comp.classes,
            safe,
            ngroups: parser.group_count,
            n_checked: comp.n_checked,
            n_looks: comp.n_looks,
        };
        Ok(Regex {
            pattern: pattern.to_string(),
            flags: canonical,
            global,
            insensitive,
            multiline,
            dot_all,
            extended,
            names,
            prog,
        })
    }

    pub fn pattern(&self) -> &str {
        &self.pattern
    }

    pub fn flags(&self) -> &str {
        &self.flags
    }

    pub fn is_global(&self) -> bool {
        self.global
    }

    pub fn group_count(&self) -> usize {
        self.prog.ngroups
    }

    /// True when the extended (`x`) flag is set.
    pub fn is_extended(&self) -> bool {
        self.extended
    }

    /// (name, 1-based capture group index) for each named capture group,
    /// in pattern order. The indices match `Match::captures`.
    pub fn capture_names(&self) -> Vec<(String, usize)> {
        self.names.clone()
    }

    /// Leftmost match starting at or after UTF-16 code unit index `from`.
    /// Returns `None` when `from` is past the end of `text`. All indices in
    /// the result are UTF-16 code units.
    pub fn find_at(&self, text: &str, from: usize) -> Option<Match> {
        let mut found: Option<Match> = None;
        self.scan(text, from, |s, e, caps| {
            found = Some(Match { start: s, end: e, captures: caps.to_vec() });
            false
        });
        found
    }

    /// Named helper for behavior tests: every non-overlapping match in
    /// `text`, in order, with UTF-16 spans and capture groups.
    pub fn find_all(&self, text: &str) -> Vec<Match> {
        let mut out = Vec::new();
        self.scan(text, 0, |s, e, caps| {
            out.push(Match { start: s, end: e, captures: caps.to_vec() });
            true
        });
        out
    }

    /// `String.replace` semantics: replaces the first match, or every match
    /// when the `g` flag is set. The template supports `$&`, `` $` ``, `$'`,
    /// `$1..$99` and `$$` (see [`Regex::expand`]).
    pub fn replace(&self, text: &str, template: &str) -> String {
        let u16s: Vec<u16> = text.encode_utf16().collect();
        let mut out = String::new();
        let mut last = 0usize;
        let global = self.global;
        self.scan_u16(&u16s, 0, |s, e, caps| {
            let m = Match { start: s, end: e, captures: caps.to_vec() };
            out.push_str(&slice_u16(&u16s, last, s));
            out.push_str(&self.expand_u16(template, &u16s, &m));
            last = e;
            global
        });
        out.push_str(&slice_u16(&u16s, last, u16s.len()));
        out
    }

    /// Callback-based replacement: the callback receives a [`Match`] with
    /// UTF-16 spans and returns the replacement text. Honors the `g` flag
    /// like [`Regex::replace`].
    pub fn replace_with<F: Fn(&Match) -> String>(&self, text: &str, f: F) -> String {
        let u16s: Vec<u16> = text.encode_utf16().collect();
        let mut out = String::new();
        let mut last = 0usize;
        let global = self.global;
        self.scan_u16(&u16s, 0, |s, e, caps| {
            let m = Match { start: s, end: e, captures: caps.to_vec() };
            out.push_str(&slice_u16(&u16s, last, s));
            out.push_str(&f(&m));
            last = e;
            global
        });
        out.push_str(&slice_u16(&u16s, last, u16s.len()));
        out
    }

    /// Expands a replacement template against `text` and a match: `$&`
    /// (whole match), `` $` `` (text before), `$'` (text after), `$1..$99`
    /// (capture groups, empty when the group did not participate), `$$`
    /// (literal dollar). A `$` followed by anything else is literal; `$0`
    /// is literal. Unmatched group references expand to the empty string.
    pub fn expand(&self, template: &str, text: &str, m: &Match) -> String {
        let u16s: Vec<u16> = text.encode_utf16().collect();
        self.expand_u16(template, &u16s, m)
    }

    fn expand_u16(&self, template: &str, text: &[u16], m: &Match) -> String {
        let tchars: Vec<char> = template.chars().collect();
        let mut out = String::new();
        let mut i = 0;
        while i < tchars.len() {
            if tchars[i] != '$' {
                out.push(tchars[i]);
                i += 1;
                continue;
            }
            if i + 1 >= tchars.len() {
                out.push('$');
                i += 1;
                continue;
            }
            match tchars[i + 1] {
                '$' => {
                    out.push('$');
                    i += 2;
                }
                '&' => {
                    out.push_str(&slice_u16(text, m.start, m.end));
                    i += 2;
                }
                '`' => {
                    out.push_str(&slice_u16(text, 0, m.start));
                    i += 2;
                }
                '\'' => {
                    out.push_str(&slice_u16(text, m.end, text.len()));
                    i += 2;
                }
                d if d.is_ascii_digit() => {
                    let d1 = (d as u32 - '0' as u32) as usize;
                    let group_count = m.captures.len().saturating_sub(1);
                    if d1 > group_count {
                        out.push('$');
                        out.push(d);
                        i += 2;
                        continue;
                    }
                    let mut grp_index = d1;
                    let mut second_char: Option<char> = None;
                    if i + 2 < tchars.len() && tchars[i + 2].is_ascii_digit() {
                        let d2 = (tchars[i + 2] as u32 - '0' as u32) as usize;
                        let two = d1 * 10 + d2;
                        if two <= group_count && two != 0 {
                            grp_index = two;
                            second_char = Some(tchars[i + 2]);
                        }
                    }
                    if grp_index == 0 {
                        out.push('$');
                        out.push(d);
                        i += 2;
                        continue;
                    }
                    if let Some(Some((s, e))) = m.captures.get(grp_index) {
                        out.push_str(&slice_u16(text, *s, *e));
                    }
                    // Two-digit codes with a leading zero append the second
                    // digit after the group's replacement text (Flash/Ruffle).
                    if d1 == 0 {
                        if let Some(c) = second_char {
                            out.push(c);
                        }
                    }
                    i += if second_char.is_some() { 3 } else { 2 };
                }
                _ => {
                    out.push('$');
                    i += 1;
                }
            }
        }
        out
    }
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

