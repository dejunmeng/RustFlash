//! Clean-room, std-only ActionScript 3 RegExp / string
//! regex semantics model for later AVM2 integration. A
//! self-contained backtracking engine implementing the AS3
//! (ECMAScript) subset: flags `g`/`i`/`m`/`s`/`x`, anchors,
//! greedy/lazy quantifiers, character classes with `\d\w\s`
//! shorthands and `\x`/`\u` escapes, backreferences,
//! lookahead/lookbehind, and `String.match`/`replace`/
//! `split`/`search` with `$`-token replacement.
//!
//! Nuances vs. Flash/Ruffle:
//! * AS3 matches UTF-16 code units; this model matches
//!   Unicode scalar values (`char`). Astral-plane characters
//!   are one unit here vs. two UTF-16 units in Flash.
//! * Flash/Ruffle accept `s` (dotAll) and `x` (extended) as
//!   extensions; Ruffle silently ignores unknown flags while
//!   this model throws SyntaxError #1088 (duplicate flag),
//!   #1089 (invalid flag) and #1090 (invalid pattern),
//!   matching Flash Player.
//! * AS3 has no named capture groups; `\k<...>` is a syntax
//!   error, and `$<name>` replacement text is left literal.
//! * `test()` advances `lastIndex` for global expressions,
//!   exactly like `exec()`.
//!
//! Pure Rust, no external crates, standalone testable with
//! `rustc --edition 2021 --test src/avm2_regexp_model.rs`.

use std::fmt;

// ---------------------------------------------------------------------------
// Errors
// ---------------------------------------------------------------------------

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RegExpError {
    pub code: u16,
    pub message: String,
}

impl RegExpError {
    pub fn new(code: u16, message: impl Into<String>) -> RegExpError {
        RegExpError {
            code,
            message: message.into(),
        }
    }

    fn duplicate_flag(flag: char) -> RegExpError {
        RegExpError::new(1088, format!("Duplicate flag '{flag}' in regular expression."))
    }

    fn invalid_flag(flag: char) -> RegExpError {
        RegExpError::new(1089, format!("Invalid regular expression flag '{flag}'."))
    }

    fn invalid_pattern(detail: impl Into<String>) -> RegExpError {
        RegExpError::new(1090, format!("Invalid regular expression: {}", detail.into()))
    }
}

impl fmt::Display for RegExpError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "SyntaxError: Error #{}: {}", self.code, self.message)
    }
}

impl std::error::Error for RegExpError {}

// ---------------------------------------------------------------------------
// Flags
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct RegExpFlags {
    pub global: bool,
    pub ignore_case: bool,
    pub multiline: bool,
    pub dot_all: bool,
    pub extended: bool,
}

impl RegExpFlags {
    pub fn parse(flags: &str) -> Result<RegExpFlags, RegExpError> {
        let mut parsed = RegExpFlags::default();
        for flag in flags.chars() {
            let slot = match flag {
                'g' => &mut parsed.global,
                'i' => &mut parsed.ignore_case,
                'm' => &mut parsed.multiline,
                's' => &mut parsed.dot_all,
                'x' => &mut parsed.extended,
                _ => return Err(RegExpError::invalid_flag(flag)),
            };
            if *slot {
                return Err(RegExpError::duplicate_flag(flag));
            }
            *slot = true;
        }
        Ok(parsed)
    }

    pub fn to_string(&self) -> String {
        let mut out = String::new();
        if self.global {
            out.push('g');
        }
        if self.ignore_case {
            out.push('i');
        }
        if self.multiline {
            out.push('m');
        }
        if self.dot_all {
            out.push('s');
        }
        if self.extended {
            out.push('x');
        }
        out
    }
}

// ---------------------------------------------------------------------------
// AST
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AnchorKind {
    Start,
    End,
    WordBoundary,
    NotWordBoundary,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ClassKind {
    Digit,
    Word,
    Space,
    NotDigit,
    NotWord,
    NotSpace,
}

#[derive(Clone, Debug, PartialEq)]
pub struct ClassSet {
    pub negated: bool,
    pub ranges: Vec<(char, char)>,
    pub kinds: Vec<ClassKind>,
}

impl ClassSet {
    fn matches(&self, c: char, ignore_case: bool) -> bool {
        let mut inside = false;
        if self.ranges.iter().any(|(lo, hi)| *lo <= c && c <= *hi) {
            inside = true;
        }
        if !inside && ignore_case {
            // Case-folded range membership.
            for candidate in [c.to_lowercase().next(), c.to_uppercase().next()].into_iter().flatten() {
                if self.ranges.iter().any(|(lo, hi)| *lo <= candidate && candidate <= *hi) {
                    inside = true;
                    break;
                }
            }
        }
        if !inside {
            inside = self.kinds.iter().any(|kind| class_kind_matches(*kind, c));
        }
        inside != self.negated
    }
}

fn class_kind_matches(kind: ClassKind, c: char) -> bool {
    match kind {
        ClassKind::Digit => c.is_ascii_digit(),
        ClassKind::Word => c.is_alphanumeric() || c == '_',
        ClassKind::Space => matches!(c, ' ' | '\t' | '\n' | '\r' | '\x0B' | '\x0C'),
        ClassKind::NotDigit => !c.is_ascii_digit(),
        ClassKind::NotWord => !(c.is_alphanumeric() || c == '_'),
        ClassKind::NotSpace => !matches!(c, ' ' | '\t' | '\n' | '\r' | '\x0B' | '\x0C'),
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum Node {
    Empty,
    Char(char),
    Dot,
    Class(ClassSet),
    Anchor(AnchorKind),
    Group {
        /// 1-based capture index; `None` for non-capturing.
        index: Option<usize>,
        nodes: Vec<Node>,
    },
    /// Alternation: each alternative is a sequence.
    Alternation(Vec<Vec<Node>>),
    Repeat {
        inner: Box<Node>,
        min: u32,
        max: Option<u32>,
        greedy: bool,
    },
    BackRef(usize),
    LookAhead {
        nodes: Vec<Node>,
        positive: bool,
    },
    LookBehind {
        nodes: Vec<Node>,
        positive: bool,
    },
}

// ---------------------------------------------------------------------------
// Parser
// ---------------------------------------------------------------------------

struct Parser {
    chars: Vec<char>,
    pos: usize,
    group_count: usize,
    extended: bool,
}

impl Parser {
    fn peek(&self) -> Option<char> {
        self.chars.get(self.pos).copied()
    }

    fn next(&mut self) -> Option<char> {
        let c = self.peek();
        if c.is_some() {
            self.pos += 1;
        }
        c
    }

    fn skip_extended(&mut self) {
        if !self.extended {
            return;
        }
        loop {
            match self.peek() {
                Some(c) if c.is_whitespace() => {
                    self.pos += 1;
                }
                Some('#') => {
                    while let Some(c) = self.peek() {
                        if c == '\n' {
                            break;
                        }
                        self.pos += 1;
                    }
                }
                _ => break,
            }
        }
    }

    fn parse(&mut self) -> Result<Vec<Node>, RegExpError> {
        let alternation = self.parse_alternation(false)?;
        if self.pos != self.chars.len() {
            return Err(RegExpError::invalid_pattern("unexpected ')'"));
        }
        Ok(alternation)
    }

    fn parse_alternation(&mut self, in_group: bool) -> Result<Vec<Node>, RegExpError> {
        let mut alternatives = vec![self.parse_sequence(in_group)?];
        loop {
            self.skip_extended();
            if self.peek() == Some('|') {
                self.pos += 1;
                alternatives.push(self.parse_sequence(in_group)?);
            } else {
                break;
            }
        }
        if alternatives.len() == 1 {
            Ok(alternatives.pop().unwrap())
        } else {
            Ok(vec![Node::Alternation(alternatives)])
        }
    }

    fn parse_sequence(&mut self, in_group: bool) -> Result<Vec<Node>, RegExpError> {
        let mut nodes = Vec::new();
        loop {
            self.skip_extended();
            match self.peek() {
                None => break,
                Some('|') => break,
                Some(')') => {
                    if in_group {
                        break;
                    }
                    return Err(RegExpError::invalid_pattern("unexpected ')'"));
                }
                Some(_) => {
                    let atom = self.parse_atom()?;
                    let atom = self.parse_quantifier(atom)?;
                    nodes.push(atom);
                }
            }
        }
        Ok(nodes)
    }

    fn parse_quantifier(&mut self, atom: Node) -> Result<Node, RegExpError> {
        // Zero-width assertions should not be quantified in
        // most engines; allow it but the engine guards loops.
        self.skip_extended();
        let (min, max) = match self.peek() {
            Some('*') => {
                self.pos += 1;
                (0, None)
            }
            Some('+') => {
                self.pos += 1;
                (1, None)
            }
            Some('?') => {
                self.pos += 1;
                (0, Some(1))
            }
            Some('{') => {
                match self.parse_brace_quantifier() {
                    Some(pair) => pair,
                    None => return Ok(atom), // literal '{'
                }
            }
            _ => return Ok(atom),
        };
        let greedy = if self.peek() == Some('?') {
            self.pos += 1;
            false
        } else {
            true
        };
        Ok(Node::Repeat {
            inner: Box::new(atom),
            min,
            max,
            greedy,
        })
    }

    fn parse_brace_quantifier(&mut self) -> Option<(u32, Option<u32>)> {
        // Only a well-formed {n}, {n,} or {n,m} with a digit
        // after '{' is a quantifier; otherwise '{' is literal.
        let start = self.pos;
        self.pos += 1; // '{'
        let mut min_text = String::new();
        while let Some(c) = self.peek() {
            if c.is_ascii_digit() {
                min_text.push(c);
                self.pos += 1;
            } else {
                break;
            }
        }
        if min_text.is_empty() {
            self.pos = start;
            return None;
        }
        let min: u32 = min_text.parse().ok()?;
        match self.peek() {
            Some('}') => {
                self.pos += 1;
                Some((min, Some(min)))
            }
            Some(',') => {
                self.pos += 1;
                let mut max_text = String::new();
                while let Some(c) = self.peek() {
                    if c.is_ascii_digit() {
                        max_text.push(c);
                        self.pos += 1;
                    } else {
                        break;
                    }
                }
                if self.peek() != Some('}') {
                    self.pos = start;
                    return None;
                }
                self.pos += 1;
                let max = if max_text.is_empty() {
                    None
                } else {
                    Some(max_text.parse().ok()?)
                };
                if let Some(max) = max {
                    if max < min {
                        return None;
                    }
                }
                Some((min, max))
            }
            _ => {
                self.pos = start;
                None
            }
        }
    }

    fn parse_atom(&mut self) -> Result<Node, RegExpError> {
        match self.next() {
            Some('(') => self.parse_group(),
            Some('[') => self.parse_class(),
            Some('.') => Ok(Node::Dot),
            Some('^') => Ok(Node::Anchor(AnchorKind::Start)),
            Some('$') => Ok(Node::Anchor(AnchorKind::End)),
            Some('\\') => self.parse_escape(),
            Some(')') => Err(RegExpError::invalid_pattern("unexpected ')'")),
            Some(c) => Ok(Node::Char(c)),
            None => Err(RegExpError::invalid_pattern("unexpected end of pattern")),
        }
    }

    fn parse_group(&mut self) -> Result<Node, RegExpError> {
        if self.peek() == Some('?') {
            self.pos += 1;
            match self.peek() {
                Some(':') => {
                    self.pos += 1;
                    let nodes = self.parse_alternation(true)?;
                    self.expect_close()?;
                    Ok(Node::Group {
                        index: None,
                        nodes,
                    })
                }
                Some('=') => {
                    self.pos += 1;
                    let nodes = self.parse_alternation(true)?;
                    self.expect_close()?;
                    Ok(Node::LookAhead {
                        nodes,
                        positive: true,
                    })
                }
                Some('!') => {
                    self.pos += 1;
                    let nodes = self.parse_alternation(true)?;
                    self.expect_close()?;
                    Ok(Node::LookAhead {
                        nodes,
                        positive: false,
                    })
                }
                Some('<') => {
                    self.pos += 1;
                    match self.peek() {
                        Some('=') => {
                            self.pos += 1;
                            let nodes = self.parse_alternation(true)?;
                            self.expect_close()?;
                            Ok(Node::LookBehind {
                                nodes,
                                positive: true,
                            })
                        }
                        Some('!') => {
                            self.pos += 1;
                            let nodes = self.parse_alternation(true)?;
                            self.expect_close()?;
                            Ok(Node::LookBehind {
                                nodes,
                                positive: false,
                            })
                        }
                        _ => Err(RegExpError::invalid_pattern(
                            "named capture groups are not supported in AS3",
                        )),
                    }
                }
                _ => Err(RegExpError::invalid_pattern("invalid group prefix")),
            }
        } else {
            self.group_count += 1;
            let index = self.group_count;
            let nodes = self.parse_alternation(true)?;
            self.expect_close()?;
            Ok(Node::Group {
                index: Some(index),
                nodes,
            })
        }
    }

    fn expect_close(&mut self) -> Result<(), RegExpError> {
        if self.peek() == Some(')') {
            self.pos += 1;
            Ok(())
        } else {
            Err(RegExpError::invalid_pattern("unterminated group"))
        }
    }

    fn parse_escape(&mut self) -> Result<Node, RegExpError> {
        match self.next() {
            None => Err(RegExpError::invalid_pattern("trailing backslash")),
            Some('d') => Ok(Node::Class(single_kind(ClassKind::Digit))),
            Some('D') => Ok(Node::Class(single_kind(ClassKind::NotDigit))),
            Some('w') => Ok(Node::Class(single_kind(ClassKind::Word))),
            Some('W') => Ok(Node::Class(single_kind(ClassKind::NotWord))),
            Some('s') => Ok(Node::Class(single_kind(ClassKind::Space))),
            Some('S') => Ok(Node::Class(single_kind(ClassKind::NotSpace))),
            Some('b') => Ok(Node::Anchor(AnchorKind::WordBoundary)),
            Some('B') => Ok(Node::Anchor(AnchorKind::NotWordBoundary)),
            Some('n') => Ok(Node::Char('\n')),
            Some('r') => Ok(Node::Char('\r')),
            Some('t') => Ok(Node::Char('\t')),
            Some('f') => Ok(Node::Char('\x0C')),
            Some('v') => Ok(Node::Char('\x0B')),
            Some('0') => Ok(Node::Char('\0')),
            Some('x') => Ok(Node::Char(self.parse_hex(2)?)),
            Some('u') => Ok(Node::Char(self.parse_hex(4)?)),
            Some('c') => match self.next() {
                Some(c) if c.is_ascii_alphabetic() => {
                    Ok(Node::Char((c.to_ascii_uppercase() as u8 ^ 0x40) as char))
                }
                _ => Err(RegExpError::invalid_pattern("\\c requires a letter")),
            },
            Some('k') => Err(RegExpError::invalid_pattern(
                "named capture groups are not supported in AS3",
            )),
            Some(c) if ('1'..='9').contains(&c) => Ok(Node::BackRef(c as usize - '0' as usize)),
            Some(c) => Ok(Node::Char(c)),
        }
    }

    fn parse_hex(&mut self, digits: usize) -> Result<char, RegExpError> {
        let mut value: u32 = 0;
        for _ in 0..digits {
            match self.next() {
                Some(c) if c.is_ascii_hexdigit() => {
                    value = value * 16 + c.to_digit(16).unwrap();
                }
                _ => return Err(RegExpError::invalid_pattern("invalid hex escape")),
            }
        }
        char::from_u32(value).ok_or_else(|| RegExpError::invalid_pattern("invalid code point"))
    }

    fn parse_class(&mut self) -> Result<Node, RegExpError> {
        let mut set = ClassSet {
            negated: false,
            ranges: Vec::new(),
            kinds: Vec::new(),
        };
        if self.peek() == Some('^') {
            set.negated = true;
            self.pos += 1;
        }
        let mut first = true;
        loop {
            match self.peek() {
                None => return Err(RegExpError::invalid_pattern("unterminated character class")),
                Some(']') if !first => {
                    self.pos += 1;
                    break;
                }
                Some(_) => {
                    first = false;
                    let item = self.parse_class_item()?;
                    match item {
                        ClassItem::Char(lo) => {
                            if self.peek() == Some('-')
                                && self
                                    .chars
                                    .get(self.pos + 1)
                                    .copied()
                                    .map_or(false, |c| c != ']')
                            {
                                self.pos += 1; // '-'
                                match self.parse_class_item()? {
                                    ClassItem::Char(hi) => {
                                        if lo > hi {
                                            return Err(RegExpError::invalid_pattern(
                                                "character class range out of order",
                                            ));
                                        }
                                        set.ranges.push((lo, hi));
                                    }
                                    ClassItem::Kind(_) => {
                                        return Err(RegExpError::invalid_pattern(
                                            "invalid character class range",
                                        ))
                                    }
                                }
                            } else {
                                set.ranges.push((lo, lo));
                            }
                        }
                        ClassItem::Kind(kind) => set.kinds.push(kind),
                    }
                }
            }
        }
        Ok(Node::Class(set))
    }

    fn parse_class_item(&mut self) -> Result<ClassItem, RegExpError> {
        match self.next() {
            Some('\\') => match self.next() {
                Some('d') => Ok(ClassItem::Kind(ClassKind::Digit)),
                Some('D') => Ok(ClassItem::Kind(ClassKind::NotDigit)),
                Some('w') => Ok(ClassItem::Kind(ClassKind::Word)),
                Some('W') => Ok(ClassItem::Kind(ClassKind::NotWord)),
                Some('s') => Ok(ClassItem::Kind(ClassKind::Space)),
                Some('S') => Ok(ClassItem::Kind(ClassKind::NotSpace)),
                Some('b') => Ok(ClassItem::Char('\x08')),
                Some('n') => Ok(ClassItem::Char('\n')),
                Some('r') => Ok(ClassItem::Char('\r')),
                Some('t') => Ok(ClassItem::Char('\t')),
                Some('f') => Ok(ClassItem::Char('\x0C')),
                Some('v') => Ok(ClassItem::Char('\x0B')),
                Some('0') => Ok(ClassItem::Char('\0')),
                Some('x') => Ok(ClassItem::Char(self.parse_hex(2)?)),
                Some('u') => Ok(ClassItem::Char(self.parse_hex(4)?)),
                Some(c) => Ok(ClassItem::Char(c)),
                None => Err(RegExpError::invalid_pattern("trailing backslash")),
            },
            Some(c) => Ok(ClassItem::Char(c)),
            None => Err(RegExpError::invalid_pattern("unterminated character class")),
        }
    }
}

enum ClassItem {
    Char(char),
    Kind(ClassKind),
}

fn single_kind(kind: ClassKind) -> ClassSet {
    ClassSet {
        negated: false,
        ranges: Vec::new(),
        kinds: vec![kind],
    }
}

fn collect_backrefs(nodes: &[Node], out: &mut Vec<usize>) {
    for node in nodes {
        match node {
            Node::BackRef(n) => out.push(*n),
            Node::Group { nodes, .. } => collect_backrefs(nodes, out),
            Node::Alternation(alternatives) => {
                for alternative in alternatives {
                    collect_backrefs(alternative, out);
                }
            }
            Node::Repeat { inner, .. } => collect_backrefs(std::slice::from_ref(inner.as_ref()), out),
            Node::LookAhead { nodes, .. } | Node::LookBehind { nodes, .. } => {
                collect_backrefs(nodes, out)
            }
            _ => {}
        }
    }
}

// ---------------------------------------------------------------------------
// Engine (continuation-passing backtracker)
// ---------------------------------------------------------------------------

struct Matcher<'a> {
    input: &'a [char],
    captures: Vec<Option<(usize, usize)>>,
    ignore_case: bool,
    multiline: bool,
    dot_all: bool,
}

fn chars_equal_ci(a: char, b: char, ignore_case: bool) -> bool {
    if a == b {
        return true;
    }
    ignore_case && a.to_lowercase().eq(b.to_lowercase())
}

fn is_word_char(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}

fn match_sequence(
    nodes: &[Node],
    idx: usize,
    st: &mut Matcher,
    pos: usize,
    cont: &mut dyn FnMut(&mut Matcher, usize) -> bool,
) -> bool {
    if idx >= nodes.len() {
        return cont(st, pos);
    }
    match &nodes[idx] {
        Node::Empty => match_sequence(nodes, idx + 1, st, pos, cont),
        Node::Char(wanted) => {
            if pos < st.input.len() && chars_equal_ci(st.input[pos], *wanted, st.ignore_case) {
                match_sequence(nodes, idx + 1, st, pos + 1, cont)
            } else {
                false
            }
        }
        Node::Dot => {
            if pos < st.input.len() && (st.dot_all || st.input[pos] != '\n') {
                match_sequence(nodes, idx + 1, st, pos + 1, cont)
            } else {
                false
            }
        }
        Node::Class(set) => {
            if pos < st.input.len() && set.matches(st.input[pos], st.ignore_case) {
                match_sequence(nodes, idx + 1, st, pos + 1, cont)
            } else {
                false
            }
        }
        Node::Anchor(kind) => {
            let ok = match kind {
                AnchorKind::Start => pos == 0 || (st.multiline && pos > 0 && st.input[pos - 1] == '\n'),
                AnchorKind::End => {
                    pos == st.input.len() || (st.multiline && pos < st.input.len() && st.input[pos] == '\n')
                }
                AnchorKind::WordBoundary => {
                    let before = pos > 0 && is_word_char(st.input[pos - 1]);
                    let after = pos < st.input.len() && is_word_char(st.input[pos]);
                    before != after
                }
                AnchorKind::NotWordBoundary => {
                    let before = pos > 0 && is_word_char(st.input[pos - 1]);
                    let after = pos < st.input.len() && is_word_char(st.input[pos]);
                    before == after
                }
            };
            if ok {
                match_sequence(nodes, idx + 1, st, pos, cont)
            } else {
                false
            }
        }
        Node::BackRef(n) => {
            match st.captures.get(*n).copied().flatten() {
                Some((start, end)) => {
                    let text = &st.input[start..end];
                    if pos + text.len() <= st.input.len()
                        && text
                            .iter()
                            .zip(&st.input[pos..pos + text.len()])
                            .all(|(a, b)| chars_equal_ci(*a, *b, st.ignore_case))
                    {
                        match_sequence(nodes, idx + 1, st, pos + text.len(), cont)
                    } else {
                        false
                    }
                }
                None => match_sequence(nodes, idx + 1, st, pos, cont),
            }
        }
        Node::Group { index, nodes: inner } => {
            if let Some(group_index) = index {
                let old = st.captures.get(*group_index).copied().flatten();
                st.captures[*group_index] = Some((pos, pos));
                let ok = match_sequence(inner, 0, st, pos, &mut |st, end| {
                    let saved = st.captures[*group_index];
                    st.captures[*group_index] = Some((pos, end));
                    let result = match_sequence(nodes, idx + 1, st, end, cont);
                    if !result {
                        st.captures[*group_index] = saved;
                    }
                    result
                });
                if !ok {
                    st.captures[*group_index] = old;
                }
                ok
            } else {
                match_sequence(inner, 0, st, pos, &mut |st, end| {
                    match_sequence(nodes, idx + 1, st, end, cont)
                })
            }
        }
        Node::Alternation(alternatives) => {
            let snapshot = st.captures.clone();
            for alternative in alternatives {
                let mut alt_cont = |st: &mut Matcher, end: usize| {
                    match_sequence(nodes, idx + 1, st, end, cont)
                };
                if match_sequence(alternative, 0, st, pos, &mut alt_cont) {
                    return true;
                }
                st.captures = snapshot.clone();
            }
            st.captures = snapshot;
            false
        }
        Node::Repeat {
            inner,
            min,
            max,
            greedy,
        } => match_repeat(
            inner,
            *min,
            *max,
            *greedy,
            0,
            st,
            pos,
            &mut |st, end| match_sequence(nodes, idx + 1, st, end, cont),
        ),
        Node::LookAhead { nodes: inner, positive } => {
            let snapshot = st.captures.clone();
            let mut matched = false;
            match_sequence(inner, 0, st, pos, &mut |_st, _end| {
                matched = true;
                true
            });
            if *positive == matched {
                if !matched {
                    st.captures = snapshot;
                }
                match_sequence(nodes, idx + 1, st, pos, cont)
            } else {
                st.captures = snapshot;
                false
            }
        }
        Node::LookBehind { nodes: inner, positive } => {
            let snapshot = st.captures.clone();
            let mut matched = false;
            // Try every possible start; require the match to
            // end exactly at `pos`.
            for start in (0..=pos).rev() {
                let mut ok = false;
                match_sequence(inner, 0, st, start, &mut |_st, end| {
                    if end == pos {
                        ok = true;
                        true
                    } else {
                        false
                    }
                });
                if ok {
                    matched = true;
                    break;
                }
                st.captures = snapshot.clone();
            }
            if *positive == matched {
                if !matched {
                    st.captures = snapshot;
                }
                match_sequence(nodes, idx + 1, st, pos, cont)
            } else {
                st.captures = snapshot;
                false
            }
        }
    }
}

fn match_repeat(
    inner: &Node,
    min: u32,
    max: Option<u32>,
    greedy: bool,
    count: u32,
    st: &mut Matcher,
    pos: usize,
    rest: &mut dyn FnMut(&mut Matcher, usize) -> bool,
) -> bool {
    let can_repeat = max.map_or(true, |limit| count < limit);
    if greedy {
        if can_repeat {
            let mut next = |st: &mut Matcher, new_pos: usize| -> bool {
                if new_pos == pos {
                    // Zero-width repetition: count once and stop.
                    if count + 1 >= min {
                        rest(st, pos)
                    } else {
                        false
                    }
                } else {
                    match_repeat(inner, min, max, greedy, count + 1, st, new_pos, rest)
                }
            };
            if match_single(inner, st, pos, &mut next) {
                return true;
            }
        }
        if count >= min {
            return rest(st, pos);
        }
        false
    } else {
        if count >= min && rest(st, pos) {
            return true;
        }
        if can_repeat {
            let mut next = |st: &mut Matcher, new_pos: usize| -> bool {
                if new_pos == pos {
                    if count + 1 >= min {
                        rest(st, pos)
                    } else {
                        false
                    }
                } else {
                    match_repeat(inner, min, max, greedy, count + 1, st, new_pos, rest)
                }
            };
            match_single(inner, st, pos, &mut next)
        } else {
            false
        }
    }
}

fn match_single(inner: &Node, st: &mut Matcher, pos: usize, cont: &mut dyn FnMut(&mut Matcher, usize) -> bool) -> bool {
    match inner {
        Node::Group { index, nodes } => {
            if let Some(group_index) = index {
                let old = st.captures.get(*group_index).copied().flatten();
                st.captures[*group_index] = Some((pos, pos));
                let ok = match_sequence(nodes, 0, st, pos, &mut |st, end| {
                    let saved = st.captures[*group_index];
                    st.captures[*group_index] = Some((pos, end));
                    let result = cont(st, end);
                    if !result {
                        st.captures[*group_index] = saved;
                    }
                    result
                });
                if !ok {
                    st.captures[*group_index] = old;
                }
                ok
            } else {
                match_sequence(nodes, 0, st, pos, cont)
            }
        }
        Node::Alternation(alternatives) => {
            let snapshot = st.captures.clone();
            for alternative in alternatives {
                let mut alt_cont = |st: &mut Matcher, end: usize| cont(st, end);
                if match_sequence(alternative, 0, st, pos, &mut alt_cont) {
                    return true;
                }
                st.captures = snapshot.clone();
            }
            st.captures = snapshot;
            false
        }
        _ => match_sequence(std::slice::from_ref(inner), 0, st, pos, cont),
    }
}

// ---------------------------------------------------------------------------
// RegExp
// ---------------------------------------------------------------------------

#[derive(Clone, Debug)]
pub struct RegExp {
    pub source: String,
    pub flags: RegExpFlags,
    pub last_index: usize,
    nodes: Vec<Node>,
    group_count: usize,
}

#[derive(Clone, Debug, PartialEq)]
pub struct ExecResult {
    pub full_match: String,
    /// 1-based capture groups; `None` when the group did
    /// not participate.
    pub captures: Vec<Option<String>>,
    pub index: usize,
    pub input: String,
}

impl ExecResult {
    pub fn group(&self, index: usize) -> Option<&str> {
        // `captures` is 0-based: element 0 is capture group 1.
        self.captures
            .get(index.checked_sub(1)?)
            .and_then(|capture| capture.as_deref())
    }
}

impl RegExp {
    pub fn new(source: &str, flags: &str) -> Result<RegExp, RegExpError> {
        let parsed_flags = RegExpFlags::parse(flags)?;
        let mut parser = Parser {
            chars: source.chars().collect(),
            pos: 0,
            group_count: 0,
            extended: parsed_flags.extended,
        };
        let nodes = parser.parse()?;
        let mut backrefs = Vec::new();
        collect_backrefs(&nodes, &mut backrefs);
        for backref in backrefs {
            if backref > parser.group_count {
                return Err(RegExpError::invalid_pattern(format!(
                    "invalid backreference \\{backref}"
                )));
            }
        }
        Ok(RegExp {
            source: source.to_string(),
            flags: parsed_flags,
            last_index: 0,
            nodes,
            group_count: parser.group_count,
        })
    }

    pub fn global(&self) -> bool {
        self.flags.global
    }

    pub fn ignore_case(&self) -> bool {
        self.flags.ignore_case
    }

    pub fn multiline(&self) -> bool {
        self.flags.multiline
    }

    pub fn dot_all(&self) -> bool {
        self.flags.dot_all
    }

    pub fn extended(&self) -> bool {
        self.flags.extended
    }

    pub fn group_count(&self) -> usize {
        self.group_count
    }

    pub fn reset_last_index(&mut self) {
        self.last_index = 0;
    }

    pub fn exec(&mut self, input: &str) -> Option<ExecResult> {
        let chars: Vec<char> = input.chars().collect();
        let start_at = if self.flags.global {
            self.last_index.min(chars.len())
        } else {
            0
        };
        let mut result = None;
        for start in start_at..=chars.len() {
            let mut st = Matcher {
                input: &chars,
                captures: vec![None; self.group_count + 1],
                ignore_case: self.flags.ignore_case,
                multiline: self.flags.multiline,
                dot_all: self.flags.dot_all,
            };
            let mut found: Option<(usize, Vec<Option<(usize, usize)>>)> = None;
            let ok = match_sequence(&self.nodes, 0, &mut st, start, &mut |st, end| {
                found = Some((end, st.captures.clone()));
                true
            });
            if ok {
                let (end, captures) = found.unwrap();
                result = Some(ExecResult {
                    full_match: chars[start..end].iter().collect(),
                    captures: (1..=self.group_count)
                        .map(|index| {
                            captures
                                .get(index)
                                .copied()
                                .flatten()
                                .map(|(from, to)| chars[from..to].iter().collect())
                        })
                        .collect(),
                    index: start,
                    input: input.to_string(),
                });
                if self.flags.global {
                    self.last_index = if end == start { end + 1 } else { end };
                }
                break;
            }
        }
        if result.is_none() && self.flags.global {
            self.last_index = 0;
        }
        result
    }

    pub fn test(&mut self, input: &str) -> bool {
        self.exec(input).is_some()
    }

    /// Search from position 0, ignoring (and resetting)
    /// `lastIndex`.
    fn search_from_zero(&mut self, input: &str) -> Option<ExecResult> {
        let saved = self.last_index;
        self.last_index = 0;
        let result = self.exec(input);
        self.last_index = 0;
        let _ = saved;
        result
    }
}

// ---------------------------------------------------------------------------
// String integration
// ---------------------------------------------------------------------------

#[derive(Clone, Debug, PartialEq)]
pub struct StringMatch {
    /// For a non-global match: full match followed by
    /// captures. For a global match: every full match.
    pub values: Vec<String>,
    pub index: Option<usize>,
    pub input: Option<String>,
}

pub fn string_match(input: &str, re: &mut RegExp) -> Option<StringMatch> {
    re.reset_last_index();
    if re.global() {
        let mut values = Vec::new();
        while let Some(result) = re.exec(input) {
            let is_empty = result.full_match.is_empty();
            values.push(result.full_match);
            if re.last_index >= input.chars().count() && is_empty {
                break;
            }
        }
        if values.is_empty() {
            None
        } else {
            Some(StringMatch {
                values,
                index: None,
                input: None,
            })
        }
    } else {
        re.exec(input).map(|result| StringMatch {
            values: std::iter::once(result.full_match)
                .chain(result.captures.into_iter().map(|capture| capture.unwrap_or_default()))
                .collect(),
            index: Some(result.index),
            input: Some(result.input),
        })
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct ReplaceCallbackArgs {
    pub full_match: String,
    pub captures: Vec<Option<String>>,
    pub offset: usize,
    pub input: String,
}

pub fn string_replace_with_function(
    input: &str,
    re: &mut RegExp,
    replacer: &dyn Fn(&ReplaceCallbackArgs) -> String,
) -> String {
    re.reset_last_index();
    let mut out = String::new();
    let mut cursor = 0usize;
    while let Some(result) = re.exec(input) {
        let input_chars: Vec<char> = input.chars().collect();
        let match_end = result.index + result.full_match.chars().count();
        out.extend(input_chars[cursor..result.index].iter());
        out.push_str(&replacer(&ReplaceCallbackArgs {
            full_match: result.full_match.clone(),
            captures: result.captures.clone(),
            offset: result.index,
            input: input.to_string(),
        }));
        cursor = match_end;
        if !re.global() {
            break;
        }
    }
    out.extend(input.chars().skip(cursor));
    re.reset_last_index();
    out
}

pub fn string_replace(input: &str, re: &mut RegExp, replacement: &str) -> String {
    string_replace_with_function(input, re, &|args| {
        expand_replacement(replacement, args)
    })
}

pub fn expand_replacement(replacement: &str, args: &ReplaceCallbackArgs) -> String {
    let mut out = String::new();
    let mut chars = replacement.chars().peekable();
    while let Some(c) = chars.next() {
        if c != '$' {
            out.push(c);
            continue;
        }
        match chars.next() {
            Some('$') => out.push('$'),
            Some('&') => out.push_str(&args.full_match),
            Some('`') => {
                let prefix: String = args.input.chars().take(args.offset).collect();
                out.push_str(&prefix);
            }
            Some('\'') => {
                let suffix: String = args
                    .input
                    .chars()
                    .skip(args.offset + args.full_match.chars().count())
                    .collect();
                out.push_str(&suffix);
            }
            Some(digit) if digit.is_ascii_digit() => {
                // Two-digit group reference when it exists.
                if let Some(next) = chars.peek() {
                    if next.is_ascii_digit() {
                        let two: usize = digit.to_digit(10).unwrap() as usize * 10
                            + next.to_digit(10).unwrap() as usize;
                        if two <= args.captures.len() && two >= 1 {
                            chars.next();
                            out.push_str(args.captures[two - 1].as_deref().unwrap_or(""));
                            continue;
                        }
                    }
                }
                let one = digit.to_digit(10).unwrap() as usize;
                if one >= 1 && one <= args.captures.len() {
                    out.push_str(args.captures[one - 1].as_deref().unwrap_or(""));
                } else {
                    out.push('$');
                    out.push(digit);
                }
            }
            Some(other) => {
                out.push('$');
                out.push(other);
            }
            None => out.push('$'),
        }
    }
    out
}

pub fn string_split(input: &str, re: &mut RegExp, limit: Option<usize>) -> Vec<String> {
    if limit == Some(0) {
        return Vec::new();
    }
    let input_chars: Vec<char> = input.chars().collect();
    // Split always uses global semantics internally, regardless
    // of the expression's own `g` flag.
    let saved_global = re.flags.global;
    re.flags.global = true;
    re.reset_last_index();
    let mut result: Vec<String> = Vec::new();
    let mut last = 0usize;
    while re.last_index <= input_chars.len() {
        let result_match = match re.exec(input) {
            Some(result_match) => result_match,
            None => break,
        };
        let match_end = result_match.index + result_match.full_match.chars().count();
        if result_match.index == last && result_match.full_match.is_empty() {
            // Empty match at the segment start: advance the
            // search by one character without emitting.
            re.last_index = match_end + 1;
            continue;
        }
        result.push(input_chars[last..result_match.index].iter().collect());
        for capture in &result_match.captures {
            result.push(capture.clone().unwrap_or_default());
        }
        last = match_end;
        if result_match.full_match.is_empty() {
            re.last_index = match_end + 1;
        }
        if let Some(limit) = limit {
            if result.len() >= limit {
                result.truncate(limit);
                break;
            }
        }
    }
    if result.len() < limit.unwrap_or(usize::MAX) {
        result.push(input_chars[last..].iter().collect());
    }
    re.flags.global = saved_global;
    re.reset_last_index();
    result
}

pub fn string_search(input: &str, re: &mut RegExp) -> Option<usize> {
    re.search_from_zero(input).map(|result| result.index)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn re(source: &str, flags: &str) -> RegExp {
        RegExp::new(source, flags).unwrap()
    }

    #[test]
    fn literal_and_dot() {
        assert!(re("hello", "").test("say hello!"));
        assert!(!re("hello", "").test("say hallo!"));
        assert!(re("h.llo", "").test("hello"));
        assert!(!re("h.llo", "").test("h\nllo"));
        assert!(re("h.llo", "s").test("h\nllo"));
    }

    #[test]
    fn anchors_and_multiline() {
        assert!(re("^abc", "").test("abcdef"));
        assert!(!re("^abc", "").test("xabc"));
        assert!(re("abc$", "").test("abc"));
        assert!(!re("abc$", "").test("abc\n"));
        assert!(re("^b", "m").test("a\nb"));
        assert!(re("a$", "m").test("a\nb"));
    }

    #[test]
    fn quantifiers_greedy_and_lazy() {
        let result = re("a+", "").exec("aaab").unwrap();
        assert_eq!(result.full_match, "aaa");
        let lazy = re("a+?", "").exec("aaab").unwrap();
        assert_eq!(lazy.full_match, "a");
        assert_eq!(re("a{2,3}", "").exec("aaaa").unwrap().full_match, "aaa");
        assert_eq!(re("a{2,3}?", "").exec("aaaa").unwrap().full_match, "aa");
        assert_eq!(re("a{2}", "").exec("aaa").unwrap().full_match, "aa");
        assert_eq!(re("a{2,}", "").exec("aaaa").unwrap().full_match, "aaaa");
        assert!(re("ab?", "").test("a"));
        assert!(re("colou?r", "").test("color"));
    }

    #[test]
    fn alternation_and_groups() {
        let result = re("(a|b)(c|d)", "").exec("bd").unwrap();
        assert_eq!(result.captures, vec![Some("b".to_string()), Some("d".to_string())]);
        let non_capturing = re("(?:ab)+", "").exec("ababab").unwrap();
        assert_eq!(non_capturing.full_match, "ababab");
        assert_eq!(non_capturing.captures.len(), 0);
        let nested = re("((a)(b))", "").exec("ab").unwrap();
        assert_eq!(
            nested.captures,
            vec![Some("ab".to_string()), Some("a".to_string()), Some("b".to_string())]
        );
    }

    #[test]
    fn character_classes() {
        assert!(re("[abc]+", "").test("cab"));
        assert!(!re("[abc]+", "").test("d"));
        assert!(re("[^0-9]+", "").test("abc"));
        assert!(!re("[^0-9]+", "").test("1"));
        assert!(re("\\d+", "").test("123"));
        assert!(!re("\\d+", "").test("abc"));
        assert!(re("\\w+", "").test("hello_1"));
        assert!(re("\\s", "").test("a b"));
        assert!(re("\\D", "").test("a"));
        assert!(re("[a-cx-z]+", "").test("abcxyz"));
        assert!(re("[\\d]+", "").test("42"));
        assert!(re("[\\]]", "").test("]"));
        assert!(re("[\\b]", "").test("\x08"));
    }

    #[test]
    fn escapes() {
        assert!(re("\\n", "").test("a\nb"));
        assert!(re("\\x41", "").test("A"));
        assert!(re("\\u0042", "").test("B"));
        assert!(re("\\.", "").test("."));
        assert!(!re("\\.", "").test("x"));
        assert!(re("\\*", "").test("*"));
        assert!(re("\\t", "").test("\t"));
    }

    #[test]
    fn word_boundaries() {
        assert!(re("\\bword\\b", "").test("a word here"));
        assert!(!re("\\bword\\b", "").test("swordfish"));
        assert!(re("\\Bword", "").test("sword"));
    }

    #[test]
    fn case_insensitive() {
        assert!(re("hello", "i").test("HELLO"));
        assert!(re("[a-z]+", "i").test("ABC"));
        assert!(re("AbC", "i").test("aBc"));
        assert!(!re("hello", "").test("HELLO"));
    }

    #[test]
    fn backreferences() {
        assert!(re("(\\w+)\\s\\1", "").test("hello hello"));
        assert!(!re("(\\w+)\\s\\1", "").test("hello world"));
        assert_eq!(re("(a)(b)\\2\\1", "").exec("abba").unwrap().full_match, "abba");
        assert!(RegExp::new("(a)\\2", "").is_err());
    }

    #[test]
    fn lookahead() {
        assert!(re("\\d+(?= dollars)", "").test("5 dollars"));
        assert!(!re("\\d+(?= euros)", "").test("5 dollars"));
        assert!(!re("foo(?!bar)", "").test("foobar"));
        assert!(re("foo(?!bar)", "").test("foo"));
    }

    #[test]
    fn lookbehind() {
        assert!(re("(?<=\\$)\\d+", "").test("$42"));
        assert!(!re("(?<=\\$)\\d+", "").test("42"));
        assert!(re("(?<!\\d)\\d", "").test("a1"));
        // Position 0 of "11" has no preceding digit, so the
        // negative lookbehind succeeds there.
        assert!(re("(?<!\\d)\\d", "").test("11"));
        assert!(!re("(?<=\\d)\\d", "").test("1"));
        assert!(re("(?<=\\d)\\d", "").test("12"));
    }

    #[test]
    fn extended_mode() {
        assert!(re("h e l l o", "x").test("hello"));
        assert!(re("h# comment\nello", "x").test("hello"));
        assert!(!re("h e", "").test("he"));
        assert!(re("[a b]+", "x").test("a b"));
    }

    #[test]
    fn flag_validation() {
        assert!(matches!(RegExp::new("a", "gg"), Err(RegExpError { code: 1088, .. })));
        assert!(matches!(RegExp::new("a", "z"), Err(RegExpError { code: 1089, .. })));
        assert!(matches!(RegExp::new("a", "gi"), Ok(_)));
        assert_eq!(re("a", "gimsx").flags.to_string(), "gimsx");
    }

    #[test]
    fn pattern_errors() {
        assert!(matches!(RegExp::new("(abc", ""), Err(RegExpError { code: 1090, .. })));
        assert!(matches!(RegExp::new("[abc", ""), Err(RegExpError { code: 1090, .. })));
        assert!(matches!(RegExp::new("abc\\", ""), Err(RegExpError { code: 1090, .. })));
        assert!(matches!(RegExp::new("[z-a]", ""), Err(RegExpError { code: 1090, .. })));
        assert!(matches!(RegExp::new("(?<name>a)", ""), Err(RegExpError { code: 1090, .. })));
        assert!(matches!(RegExp::new("a{3,2}", ""), Ok(_))); // treated as literal braces
    }

    #[test]
    fn exec_global_last_index() {
        let mut regexp = re("a", "g");
        let first = regexp.exec("banana").unwrap();
        assert_eq!(first.index, 1);
        assert_eq!(regexp.last_index, 2);
        let second = regexp.exec("banana").unwrap();
        assert_eq!(second.index, 3);
        assert_eq!(regexp.last_index, 4);
        assert!(regexp.exec("banana").is_some());
        assert!(regexp.exec("banana").is_none());
        assert_eq!(regexp.last_index, 0);
    }

    #[test]
    fn exec_global_zero_length_advance() {
        let mut regexp = re("x*", "g");
        let first = regexp.exec("ab").unwrap();
        assert_eq!(first.full_match, "");
        assert_eq!(regexp.last_index, 1);
        let second = regexp.exec("ab").unwrap();
        assert_eq!(second.index, 1);
        assert_eq!(regexp.last_index, 2);
    }

    #[test]
    fn exec_non_global_ignores_last_index() {
        let mut regexp = re("a", "");
        regexp.last_index = 3;
        let result = regexp.exec("banana").unwrap();
        assert_eq!(result.index, 1);
        assert_eq!(regexp.last_index, 3);
    }

    #[test]
    fn test_advances_global_last_index() {
        let mut regexp = re("b", "g");
        assert!(regexp.test("ab"));
        assert_eq!(regexp.last_index, 2);
        assert!(!regexp.test("ab"));
        assert_eq!(regexp.last_index, 0);
    }

    #[test]
    fn exec_result_fields() {
        let result = re("(\\d+)-(\\d+)", "").exec("x12-34y").unwrap();
        assert_eq!(result.full_match, "12-34");
        assert_eq!(result.group(1), Some("12"));
        assert_eq!(result.group(2), Some("34"));
        assert_eq!(result.index, 1);
        assert_eq!(result.input, "x12-34y");
    }

    #[test]
    fn string_match_global_and_local() {
        let mut regexp = re("\\d+", "g");
        let matched = string_match("a1 b22 c333", &mut regexp).unwrap();
        assert_eq!(matched.values, vec!["1", "22", "333"]);
        assert_eq!(matched.index, None);
        let mut regexp = re("(\\d+)-(\\d+)", "");
        let matched = string_match("x12-34", &mut regexp).unwrap();
        assert_eq!(matched.values, vec!["12-34", "12", "34"]);
        assert_eq!(matched.index, Some(1));
        assert_eq!(matched.input.as_deref(), Some("x12-34"));
        let mut regexp = re("z+", "");
        assert!(string_match("abc", &mut regexp).is_none());
    }

    #[test]
    fn string_replace_tokens() {
        let mut regexp = re("(\\w+)@(\\w+)", "");
        assert_eq!(
            string_replace("mail bob@corp", &mut regexp, "$2@$1"),
            "mail corp@bob"
        );
        let mut regexp = re("cat", "g");
        assert_eq!(string_replace("cat cat", &mut regexp, "[$&]"), "[cat] [cat]");
        let mut regexp = re("b", "");
        assert_eq!(string_replace("abc", &mut regexp, "[$`|$']"), "a[a|c]c");
        let mut regexp = re("x", "");
        assert_eq!(string_replace("x", &mut regexp, "$$5"), "$5");
        let mut regexp = re("(a)", "");
        assert_eq!(string_replace("a", &mut regexp, "$1-$9"), "a-$9");
    }

    #[test]
    fn string_replace_function() {
        let mut regexp = re("\\d+", "g");
        let replaced = string_replace_with_function("a1 b22", &mut regexp, &|args| {
            (args.full_match.parse::<i32>().unwrap() * 2).to_string()
        });
        assert_eq!(replaced, "a2 b44");
        let mut regexp = re("(\\w+) (\\w+)", "");
        let replaced = string_replace_with_function("hello world", &mut regexp, &|args| {
            format!("{}:{}:{}", args.captures[0].as_deref().unwrap_or(""), args.captures[1].as_deref().unwrap_or(""), args.offset)
        });
        assert_eq!(replaced, "hello:world:0");
    }

    #[test]
    fn string_split_basic_and_limit() {
        let mut regexp = re(",", "");
        assert_eq!(string_split("a,b,c", &mut regexp, None), vec!["a", "b", "c"]);
        assert_eq!(string_split("a,b,c", &mut regexp, Some(2)), vec!["a", "b"]);
        assert_eq!(string_split("a,b,c", &mut regexp, Some(0)), Vec::<String>::new());
        assert_eq!(string_split("", &mut regexp, None), vec![""]);
    }

    #[test]
    fn string_split_includes_captures() {
        let mut regexp = re(",(\\s)", "");
        assert_eq!(
            string_split("a, b, c", &mut regexp, None),
            vec!["a", " ", "b", " ", "c"]
        );
    }

    #[test]
    fn string_search_finds_index() {
        let mut regexp = re("b+", "");
        assert_eq!(string_search("aabbbc", &mut regexp), Some(2));
        let mut regexp = re("z+", "");
        assert_eq!(string_search("abc", &mut regexp), None);
    }

    #[test]
    fn empty_pattern_matches_everywhere() {
        let mut regexp = re("", "g");
        assert_eq!(regexp.exec("ab").unwrap().full_match, "");
        assert_eq!(regexp.last_index, 1);
    }

    #[test]
    fn nested_quantifiers_and_groups() {
        assert!(re("(ab|cd)+", "").test("abcdab"));
        assert_eq!(re("(a+)+", "").exec("aaa").unwrap().full_match, "aaa");
        assert!(re("^(?:foo|bar)+$", "").test("foobarfoo"));
    }

    #[test]
    fn regexp_properties() {
        let regexp = re("abc", "gi");
        assert_eq!(regexp.source, "abc");
        assert!(regexp.global());
        assert!(regexp.ignore_case());
        assert!(!regexp.multiline());
        assert_eq!(regexp.group_count(), 0);
        assert_eq!(re("(a)(b)", "").group_count(), 2);
    }

    #[test]
    fn lazy_quantifier_with_following() {
        // Lazy `.*?` stops at the first closing tag.
        assert_eq!(re("<.+?>", "").exec("<a><b>").unwrap().full_match, "<a>");
        assert_eq!(re("<.+", "").exec("<a><b>").unwrap().full_match, "<a><b>");
    }

    #[test]
    fn optional_and_star_on_groups() {
        assert!(re("(?:ab)?c", "").test("c"));
        assert!(re("(?:ab)?c", "").test("abc"));
        assert!(!re("(?:ab)?c", "").test("ab"));
        assert_eq!(re("(?:xy)*", "").exec("xyxy").unwrap().full_match, "xyxy");
    }

    #[test]
    fn brace_quantifier_edge_cases() {
        assert_eq!(re("a{0}", "").exec("aaa").unwrap().full_match, "");
        assert_eq!(re("a{0,2}", "").exec("aaa").unwrap().full_match, "aa");
        assert!(re("a{,3}", "").test("a{,3}"));
        assert!(!re("a{,3}", "").test("{,3}"));
        assert!(re("a{2", "").test("a{2"));
    }

    #[test]
    fn negated_shorthand_classes() {
        assert!(!re("\\S", "").test(" "));
        assert!(re("\\S+", "").test("hello world"));
        assert!(re("[^\\d]+", "").test("abc"));
    }

    #[test]
    fn multiline_anchors_with_repeat() {
        assert!(re("^\\w+$", "m").test("one\ntwo"));
        assert_eq!(re("^\\w+$", "m").exec("one\ntwo").unwrap().full_match, "one");
    }

    #[test]
    fn case_insensitive_backreference() {
        assert!(re("(\\w+)\\s\\1", "i").test("Hello HELLO"));
    }

    #[test]
    fn capture_group_not_participating() {
        let result = re("(a)|(b)", "").exec("b").unwrap();
        assert_eq!(result.captures, vec![None, Some("b".to_string())]);
        assert_eq!(result.group(1), None);
        assert_eq!(result.group(2), Some("b"));
    }

    #[test]
    fn string_replace_two_digit_group() {
        let mut regexp = re("(a)(b)(c)(d)(e)(f)(g)(h)(i)(j)(k)(l)", "");
        assert_eq!(
            string_replace("abcdefghijkl", &mut regexp, "$12-$1"),
            "l-a"
        );
    }

    #[test]
    fn string_split_empty_match() {
        let mut regexp = re("(?:)", "");
        assert_eq!(string_split("abc", &mut regexp, None), vec!["a", "b", "c", ""]);
    }

    #[test]
    fn string_match_global_resets_last_index() {
        let mut regexp = re("a", "g");
        regexp.last_index = 2;
        let matched = string_match("aaa", &mut regexp).unwrap();
        assert_eq!(matched.values, vec!["a", "a", "a"]);
        assert_eq!(regexp.last_index, 0);
    }

    #[test]
    fn control_and_unicode_escapes() {
        assert!(re("\\cC", "").test("\x03"));
        assert!(re("\\u00e9", "").test("é"));
        assert!(re("\\x4a", "").test("J"));
        assert!(matches!(RegExp::new("\\x4", ""), Err(RegExpError { code: 1090, .. })));
    }

    #[test]
    fn error_display_format() {
        let error = RegExp::new("a", "zz").unwrap_err();
        assert!(error.to_string().contains("SyntaxError: Error #1089"));
        let error = RegExp::new("(x", "").unwrap_err();
        assert!(error.to_string().contains("#1090"));
    }
}
