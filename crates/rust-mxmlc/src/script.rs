//! `<mx:Rust>`（兼容别名 `<mx:Script>`）裸 Rust 代码块分析。
//!
//! 代码生成器不再翻译 ActionScript：脚本块内容会被**原样嵌入**生成的 Rust
//! 模块。本模块只做三件轻量分析，帮助生成器把 MXML 与用户 Rust 接起来：
//! 1. 扫描 `fn` 签名，将 MXML 事件（`click` / `input` / `change` ...）接到
//!    匹配的 Rust 函数（自由函数 `fn on_click(state: &mut State, ...)`、
//!    `impl State` 方法 `self.on_click(...)`，或零参数函数 `fn on_click()`）；
//! 2. 根据裸 Rust 中对 `state.field` / `self.field` 的使用，补充或升级
//!    `State` 字段类型（`String` / `f64` / `bool` / `Vec<String>` / `Color`）；
//! 3. 忽略字符串与注释，避免把文本里的 `fn` 或 `state.x` 当成代码。

use crate::ir::EventPayload;
use std::collections::HashMap;

// ---------------------------------------------------------------------------
// Rust 类型与 State 字段 IR
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum RustTy {
    String,
    F64,
    Bool,
    VecString,
    Color,
}

impl RustTy {
    pub(crate) fn rust_type(self) -> &'static str {
        match self {
            RustTy::String => "String",
            RustTy::F64 => "f64",
            RustTy::Bool => "bool",
            RustTy::VecString => "Vec<String>",
            RustTy::Color => "rustflash_flex::core::Color",
        }
    }

    pub(crate) fn default_expr(self) -> &'static str {
        match self {
            RustTy::String => "String::new()",
            RustTy::F64 => "0.0",
            RustTy::Bool => "false",
            RustTy::VecString => "Vec::new()",
            RustTy::Color => "rustflash_flex::core::Color::default()",
        }
    }
}

#[derive(Clone, Debug)]
pub(crate) struct StateField {
    pub name: String,
    pub ty: RustTy,
    pub default_expr: String,
    pub note: String,
    /// 字段最初来自 MXML `{state.x}` 绑定；脚本可升级其类型。
    pub from_binding: bool,
}

impl StateField {
    pub(crate) fn from_binding_typed(name: &str, ty: RustTy) -> Self {
        Self {
            name: name.to_string(),
            ty,
            default_expr: ty.default_expr().to_string(),
            note: format!("Bound from `{{state.{name}}}`; adjust the field type if needed."),
            from_binding: true,
        }
    }
}

// ---------------------------------------------------------------------------
// 轻量 Rust 词法扫描（跳过注释与字符串）
// ---------------------------------------------------------------------------

#[derive(Clone, Debug, PartialEq, Eq)]
enum TokKind {
    Ident,
    Number,
    Str,
    Punct,
}

#[derive(Clone, Debug)]
struct Token {
    kind: TokKind,
    text: String,
}

fn lex_rust(src: &str) -> Vec<Token> {
    let chars: Vec<char> = src.chars().collect();
    let mut out = Vec::new();
    let mut i = 0usize;
    while i < chars.len() {
        let c = chars[i];
        if c.is_whitespace() {
            i += 1;
            continue;
        }
        if c == '/' && i + 1 < chars.len() && chars[i + 1] == '/' {
            i += 2;
            while i < chars.len() && chars[i] != '\n' {
                i += 1;
            }
            continue;
        }
        if c == '/' && i + 1 < chars.len() && chars[i + 1] == '*' {
            i += 2;
            let mut depth = 1usize;
            while i < chars.len() && depth > 0 {
                if chars[i] == '/' && i + 1 < chars.len() && chars[i + 1] == '*' {
                    depth += 1;
                    i += 2;
                } else if chars[i] == '*' && i + 1 < chars.len() && chars[i + 1] == '/' {
                    depth -= 1;
                    i += 2;
                } else {
                    i += 1;
                }
            }
            continue;
        }
        // Raw strings: r"..." / r#"..."# / br#"..."# / rb"..."#
        if let Some((end, prefix_len)) = raw_string_start(&chars, i) {
            let mut j = i + prefix_len;
            // prefix_len points just after the opening quote.
            let hashes = raw_hash_count(&chars, i);
            let close = format!("\"{}", "#".repeat(hashes));
            let close_chars: Vec<char> = close.chars().collect();
            while j < chars.len() {
                if starts_with_chars(&chars, j, &close_chars) {
                    j += close_chars.len();
                    break;
                }
                j += 1;
            }
            out.push(Token {
                kind: TokKind::Str,
                text: String::new(),
            });
            i = j.max(end);
            continue;
        }
        if c == '"' {
            i += 1;
            while i < chars.len() {
                if chars[i] == '\\' && i + 1 < chars.len() {
                    i += 2;
                } else if chars[i] == '"' {
                    i += 1;
                    break;
                } else {
                    i += 1;
                }
            }
            out.push(Token {
                kind: TokKind::Str,
                text: String::new(),
            });
            continue;
        }
        if c == '\'' {
            // Char literal vs lifetime.
            if let Some(end) = char_literal_end(&chars, i) {
                i = end;
                out.push(Token {
                    kind: TokKind::Str,
                    text: String::new(),
                });
                continue;
            }
            out.push(Token {
                kind: TokKind::Punct,
                text: "'".into(),
            });
            i += 1;
            continue;
        }
        if c == 'b' && i + 1 < chars.len() && chars[i + 1] == '"' {
            i += 2;
            while i < chars.len() {
                if chars[i] == '\\' && i + 1 < chars.len() {
                    i += 2;
                } else if chars[i] == '"' {
                    i += 1;
                    break;
                } else {
                    i += 1;
                }
            }
            out.push(Token {
                kind: TokKind::Str,
                text: String::new(),
            });
            continue;
        }
        if c.is_alphabetic() || c == '_' {
            let start = i;
            i += 1;
            while i < chars.len() && (chars[i].is_alphanumeric() || chars[i] == '_') {
                i += 1;
            }
            let text: String = chars[start..i].iter().collect();
            out.push(Token {
                kind: TokKind::Ident,
                text,
            });
            continue;
        }
        if c.is_ascii_digit() {
            let start = i;
            i += 1;
            while i < chars.len()
                && (chars[i].is_ascii_alphanumeric() || chars[i] == '_' || chars[i] == '.')
            {
                // Stop before a range operator `..`
                if chars[i] == '.' && i + 1 < chars.len() && chars[i + 1] == '.' {
                    break;
                }
                i += 1;
            }
            let text: String = chars[start..i].iter().collect();
            out.push(Token {
                kind: TokKind::Number,
                text,
            });
            continue;
        }
        const OPS: &[&str] = &[
            "<<=", ">>=", "...", "..=", "::", "->", "=>", "+=", "-=", "*=", "/=", "%=", "&=",
            "|=", "^=", "==", "!=", "<=", ">=", "&&", "||", "<<", ">>", "..", "++", "--", "??",
        ];
        let mut matched: Option<&str> = None;
        for op in OPS {
            let op_chars: Vec<char> = op.chars().collect();
            if starts_with_chars(&chars, i, &op_chars) {
                matched = Some(op);
                break;
            }
        }
        if let Some(op) = matched {
            out.push(Token {
                kind: TokKind::Punct,
                text: op.to_string(),
            });
            i += op.chars().count();
        } else {
            out.push(Token {
                kind: TokKind::Punct,
                text: c.to_string(),
            });
            i += 1;
        }
    }
    out
}

fn starts_with_chars(chars: &[char], i: usize, pat: &[char]) -> bool {
    if i + pat.len() > chars.len() {
        return false;
    }
    chars[i..i + pat.len()] == *pat
}

fn raw_hash_count(chars: &[char], i: usize) -> usize {
    let mut j = i;
    if chars.get(j) == Some(&'b') {
        j += 1;
    }
    if chars.get(j) == Some(&'r') {
        j += 1;
    } else if chars.get(j) == Some(&'b') {
        j += 1;
    }
    let mut hashes = 0usize;
    while chars.get(j) == Some(&'#') {
        hashes += 1;
        j += 1;
    }
    hashes
}

/// Returns `(end_index, opening_quote_index + 1)` when `i` starts a raw string.
fn raw_string_start(chars: &[char], i: usize) -> Option<(usize, usize)> {
    let mut j = i;
    if chars.get(j) == Some(&'b') {
        j += 1;
    }
    if chars.get(j) == Some(&'r') {
        j += 1;
    } else if chars.get(j) == Some(&'b') {
        // rb"..." form
        j += 1;
        if chars.get(j) != Some(&'r') {
            return None;
        }
        j += 1;
    } else {
        return None;
    }
    let mut hashes = 0usize;
    while chars.get(j) == Some(&'#') {
        hashes += 1;
        j += 1;
    }
    if chars.get(j) == Some(&'"') {
        let quote_plus_one = j + 1;
        Some((quote_plus_one, quote_plus_one.saturating_sub(i)))
    } else {
        let _ = hashes;
        None
    }
}

fn char_literal_end(chars: &[char], i: usize) -> Option<usize> {
    let mut j = i + 1;
    if j >= chars.len() {
        return None;
    }
    if chars[j] == '\\' {
        j += 1;
        let mut guard = 0;
        while j < chars.len() && chars[j] != '\'' && guard < 12 {
            j += 1;
            guard += 1;
        }
        if j < chars.len() && chars[j] == '\'' {
            return Some(j + 1);
        }
        return None;
    }
    if j + 1 < chars.len() && chars[j + 1] == '\'' && chars[j] != '\n' {
        return Some(j + 2);
    }
    None
}

// ---------------------------------------------------------------------------
// 函数签名扫描
// ---------------------------------------------------------------------------

#[derive(Clone, Debug)]
pub(crate) struct FnParamInfo {
    pub name: Option<String>,
    pub ty: Option<RustTy>,
    pub ty_text: String,
    pub receiver: bool,
    pub is_state: bool,
}

#[derive(Clone, Debug)]
pub(crate) struct RustFnSig {
    pub name: String,
    pub params: Vec<FnParamInfo>,
    /// State fields read or written by this function (plus called helpers).
    pub fields: Vec<String>,
    /// Conservative marker: function may mutate State in a way the lightweight
    /// scanner cannot attribute to specific fields (unknown free/self call).
    pub unknown: bool,
}

#[derive(Clone, Debug, Default)]
pub(crate) struct FieldUsage {
    pub fields: Vec<String>,
    pub unknown: bool,
}

#[derive(Clone, Debug, Default)]
pub(crate) struct RustScript {
    pub functions: Vec<RustFnSig>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum HandlerLookup {
    Missing,
    Incompatible(String),
    Ready { call_expr: String, uses_payload: bool },
}

impl RustScript {
    /// 分析全部脚本块：提取函数签名，并按 `state.field` / `self.field` 用法补充/升级 State 字段。
    pub(crate) fn analyze(
        scripts: &[String],
        state_fields: &mut Vec<StateField>,
    ) -> (Self, Vec<String>) {
        let mut warnings = Vec::new();
        let mut all_tokens: Vec<Vec<Token>> = Vec::new();
        for script in scripts {
            if script.trim().is_empty() {
                continue;
            }
            all_tokens.push(lex_rust(script));
        }

        let mut functions = Vec::new();
        let mut inferred: HashMap<String, RustTy> = HashMap::new();
        let mut order: Vec<String> = Vec::new();
        let mut direct_fields: Vec<Vec<String>> = Vec::new();
        let mut called_names: Vec<Vec<String>> = Vec::new();
        let mut unknown_calls: Vec<Vec<String>> = Vec::new();
        for tokens in &all_tokens {
            for mut span in scan_fns(tokens) {
                let mut fields_for_fn = Vec::new();
                let mut calls_for_fn = Vec::new();
                let mut unknown_for_fn: Vec<String> = Vec::new();
                if let Some((body_start, body_end)) = span.body {
                    let body = &tokens[body_start..body_end];
                    let mut local_hints: HashMap<String, RustTy> = HashMap::new();
                    for p in &span.sig.params {
                        if let (Some(name), Some(ty)) = (&p.name, p.ty) {
                            local_hints.insert(name.clone(), ty);
                        }
                    }
                    collect_let_hints(body, &mut local_hints);
                    for (name, ty) in scan_state_field_usages(body, &local_hints) {
                        if !fields_for_fn.contains(&name) {
                            fields_for_fn.push(name.clone());
                        }
                        match inferred.get(&name) {
                            None => {
                                inferred.insert(name.clone(), ty);
                                order.push(name);
                            }
                            Some(old) => {
                                if *old != ty {
                                    if *old == RustTy::String && ty != RustTy::String {
                                        inferred.insert(name, ty);
                                    } else if old != &RustTy::String && ty != RustTy::String {
                                        warnings.push(format!(
                                            "Rust script uses field `{name}` as both `{}` and `{}`; keeping `{}`",
                                            old.rust_type(),
                                            ty.rust_type(),
                                            old.rust_type()
                                        ));
                                    }
                                }
                            }
                        }
                    }
                    calls_for_fn = scan_called_functions(body);
                    unknown_for_fn = scan_unknown_call_candidates(body);
                    // Field analysis recognizes only `state.field` / `self.field`;
                    // a state parameter with another name cannot be attributed.
                    if span
                        .sig
                        .params
                        .iter()
                        .any(|p| p.is_state && !p.receiver && p.name.as_deref() != Some("state"))
                    {
                        unknown_for_fn.push("__untracked_state_param".to_string());
                    }
                }
                span.sig.fields = fields_for_fn.clone();
                span.sig.unknown = false;
                functions.push(span.sig);
                direct_fields.push(fields_for_fn);
                called_names.push(calls_for_fn);
                unknown_calls.push(unknown_for_fn);
            }
        }

        // Transitive closure over `<mx:Rust>` helper calls so a handler that
        // calls a local helper picks up the helper's touched State fields.
        let mut name_to_indices: HashMap<String, Vec<usize>> = HashMap::new();
        for (i, f) in functions.iter().enumerate() {
            name_to_indices.entry(f.name.clone()).or_default().push(i);
        }
        let mut fields_closure = direct_fields;
        let mut unknown_closure: Vec<bool> = vec![false; functions.len()];
        for (i, candidates) in unknown_calls.iter().enumerate() {
            for name in candidates {
                if !name_to_indices.contains_key(name) {
                    unknown_closure[i] = true;
                }
            }
        }
        for _ in 0..=functions.len() {
            let mut changed = false;
            for i in 0..functions.len() {
                let calls = called_names[i].clone();
                for call in calls {
                    if let Some(indices) = name_to_indices.get(&call) {
                        for &j in indices {
                            if j == i {
                                continue;
                            }
                            for field in fields_closure[j].clone() {
                                if !fields_closure[i].contains(&field) {
                                    fields_closure[i].push(field);
                                    changed = true;
                                }
                            }
                            if unknown_closure[j] && !unknown_closure[i] {
                                unknown_closure[i] = true;
                                changed = true;
                            }
                        }
                    }
                }
            }
            if !changed {
                break;
            }
        }
        for (i, f) in functions.iter_mut().enumerate() {
            f.fields = fields_closure[i].clone();
            f.unknown = unknown_closure[i];
        }

        for name in order {
            let Some(ty) = inferred.get(&name).copied() else {
                continue;
            };
            if let Some(existing) = state_fields.iter_mut().find(|f| f.name == name) {
                if existing.ty == ty {
                    continue;
                }
                if existing.from_binding && existing.ty == RustTy::String {
                    existing.ty = ty;
                    existing.default_expr = ty.default_expr().to_string();
                    existing.note = format!(
                        "Bound from `{{state.{name}}}`; type inferred from `<mx:Rust>` as `{}`.",
                        ty.rust_type()
                    );
                } else if existing.from_binding
                    && existing.ty == RustTy::VecString
                    && ty == RustTy::String
                {
                    // dataProvider binding already pinned Vec<String>; keep it.
                } else if existing.from_binding && ty == RustTy::String {
                    // Binding default String; keep existing more specific type.
                } else if existing.ty == RustTy::String {
                    existing.ty = ty;
                    existing.default_expr = ty.default_expr().to_string();
                } else if ty != RustTy::String {
                    warnings.push(format!(
                        "State field `{name}` is `{}` from MXML bindings but `<mx:Rust>` uses it as `{}`; keeping `{}`",
                        existing.ty.rust_type(),
                        ty.rust_type(),
                        existing.ty.rust_type()
                    ));
                }
            } else {
                state_fields.push(StateField {
                    name: name.clone(),
                    ty,
                    default_expr: ty.default_expr().to_string(),
                    note: format!("Referenced from `<mx:Rust>` as `{}`.", ty.rust_type()),
                    from_binding: false,
                });
            }
        }

        (Self { functions }, warnings)
    }

    /// Fields a resolved handler may touch, used by codegen to build directed
    /// per-message update masks. Returns `None` when no matching function exists.
    pub(crate) fn handler_fields(&self, handler: &str) -> Option<FieldUsage> {
        let snake = to_snake_case(handler);
        let candidates = if snake != handler {
            vec![handler.to_string(), snake]
        } else {
            vec![handler.to_string()]
        };
        for cand in &candidates {
            if let Some(sig) = self.functions.iter().rev().find(|f| &f.name == cand) {
                return Some(FieldUsage {
                    fields: sig.fields.clone(),
                    unknown: sig.unknown,
                });
            }
        }
        None
    }

    pub(crate) fn resolve(&self, handler: &str, payload: EventPayload) -> HandlerLookup {
        let snake = to_snake_case(handler);
        let candidates = if snake != handler {
            vec![handler.to_string(), snake]
        } else {
            vec![handler.to_string()]
        };
        let mut found: Option<&RustFnSig> = None;
        for cand in &candidates {
            if let Some(sig) = self.functions.iter().rev().find(|f| &f.name == cand) {
                found = Some(sig);
                break;
            }
        }
        let Some(sig) = found else {
            return HandlerLookup::Missing;
        };

        let first = sig.params.first();
        let (kind, rest): (FnCallKind, &[FnParamInfo]) = match first {
            Some(p) if p.receiver => (FnCallKind::Method, &sig.params[1..]),
            Some(p) if p.is_state => (FnCallKind::FreeWithState, &sig.params[1..]),
            Some(_) => (FnCallKind::Bare, &sig.params[..]),
            None => (FnCallKind::Bare, &sig.params[..]),
        };

        if payload == EventPayload::None {
            if !rest.is_empty() {
                return HandlerLookup::Incompatible(format!(
                    "event has no payload but `fn {}` declares {} extra parameter(s)",
                    sig.name,
                    rest.len()
                ));
            }
            let call_expr = match kind {
                FnCallKind::Method => format!("state.{}()", sig.name),
                FnCallKind::FreeWithState => format!("{}(state)", sig.name),
                FnCallKind::Bare => format!("{}()", sig.name),
            };
            return HandlerLookup::Ready {
                call_expr,
                uses_payload: false,
            };
        }

        if rest.len() > 1 {
            return HandlerLookup::Incompatible(format!(
                "`fn {}` declares {} payload parameters; typed_ui events carry at most one",
                sig.name,
                rest.len()
            ));
        }
        if rest.len() == 1 {
            let p = &rest[0];
            let Some(arg) = payload_arg(payload, p) else {
                return HandlerLookup::Incompatible(format!(
                    "cannot convert event payload to parameter type `{}` of `fn {}`",
                    p.ty_text, sig.name
                ));
            };
            let call_expr = match kind {
                FnCallKind::Method => format!("state.{}({})", sig.name, arg),
                FnCallKind::FreeWithState => format!("{}(state, {})", sig.name, arg),
                FnCallKind::Bare => format!("{}({})", sig.name, arg),
            };
            return HandlerLookup::Ready {
                call_expr,
                uses_payload: true,
            };
        }

        // Function accepts state/self only; drop unused payload in update().
        let call_expr = match kind {
            FnCallKind::Method => format!("state.{}()", sig.name),
            FnCallKind::FreeWithState => format!("{}(state)", sig.name),
            FnCallKind::Bare => format!("{}()", sig.name),
        };
        HandlerLookup::Ready {
            call_expr,
            uses_payload: false,
        }
    }
}

enum FnCallKind {
    Method,
    FreeWithState,
    Bare,
}

fn payload_arg(payload: EventPayload, p: &FnParamInfo) -> Option<String> {
    let ty = p.ty_text.to_ascii_lowercase();
    let stripped: String = ty.chars().filter(|c| !c.is_whitespace()).collect();
    match payload {
        EventPayload::None => None,
        EventPayload::String => {
            if stripped.contains("&str") || stripped == "str" || stripped.contains("&'") && stripped.contains("str") {
                Some("_value.as_str()".into())
            } else if stripped.contains("&string") {
                Some("&_value".into())
            } else if stripped.contains("string") || stripped.is_empty() {
                Some("_value".into())
            } else {
                Some("_value".into())
            }
        }
        EventPayload::Index => {
            if stripped.contains("f32") {
                Some("_value as f32".into())
            } else if stripped.contains("f64") {
                Some("_value as f64".into())
            } else if stripped.contains("&string") {
                Some("&_value.to_string()".into())
            } else if stripped.contains("string") {
                Some("_value.to_string()".into())
            } else if stripped.contains("&str") {
                Some("&_value.to_string()".into())
            } else {
                Some("_value".into())
            }
        }
        EventPayload::Number => {
            if stripped.contains("f32") {
                Some("_value as f32".into())
            } else if stripped.contains("&string") {
                Some("&format!(\"{}\", _value)".into())
            } else if stripped.contains("string") {
                Some("format!(\"{}\", _value)".into())
            } else if stripped.contains("&str") {
                Some("&format!(\"{}\", _value)".into())
            } else {
                Some("_value".into())
            }
        }
        EventPayload::Color => {
            if stripped.contains("&string") {
                Some("&format!(\"#{:08x}\", _value.to_argb())".into())
            } else if stripped.contains("string") {
                Some("format!(\"#{:08x}\", _value.to_argb())".into())
            } else if stripped.contains("&str") {
                Some("&format!(\"#{:08x}\", _value.to_argb())".into())
            } else {
                Some("_value".into())
            }
        }
    }
}

fn to_snake_case(name: &str) -> String {
    let mut out = String::new();
    for (i, ch) in name.chars().enumerate() {
        if ch.is_ascii_alphanumeric() || ch == '_' {
            if ch.is_ascii_uppercase() {
                if i > 0 && !out.ends_with('_') {
                    out.push('_');
                }
                out.push(ch.to_ascii_lowercase());
            } else {
                out.push(ch);
            }
        } else if !out.ends_with('_') {
            out.push('_');
        }
    }
    let mut out = out.trim_matches('_').to_string();
    if out.is_empty() {
        out = "value".into();
    }
    if is_rust_keyword(&out) {
        out.push('_');
    }
    out
}

fn is_rust_keyword(s: &str) -> bool {
    matches!(
        s,
        "as" | "break" | "const" | "continue" | "crate" | "else" | "enum" | "extern" | "false"
            | "fn" | "for" | "if" | "impl" | "in" | "let" | "loop" | "match" | "mod" | "move"
            | "mut" | "pub" | "ref" | "return" | "self" | "Self" | "static" | "struct" | "super"
            | "trait" | "true" | "type" | "unsafe" | "use" | "where" | "while" | "async" | "await"
            | "dyn" | "abstract" | "become" | "box" | "do" | "final" | "macro" | "override"
            | "priv" | "typeof" | "unsized" | "virtual" | "yield" | "try"
    )
}

struct FnSpan {
    sig: RustFnSig,
    body: Option<(usize, usize)>,
}

fn scan_called_functions(body: &[Token]) -> Vec<String> {
    let mut out = Vec::new();
    for i in 0..body.len().saturating_sub(1) {
        if body[i].kind == TokKind::Ident
            && body[i + 1].text == "("
            && !is_rust_keyword(&body[i].text)
            && !out.contains(&body[i].text)
        {
            out.push(body[i].text.clone());
        }
    }
    out
}

/// Conservative candidate list for calls that may mutate State indirectly.
/// Local `<mx:Rust>` helper names are resolved later against the collected
/// function table; remaining names force an all-fields dirty mask.
fn scan_unknown_call_candidates(body: &[Token]) -> Vec<String> {
    const ALLOWED_FREE: &[&str] = &[
        "Some", "Ok", "Err", "vec", "format", "rgb", "Box", "Rc", "Cell", "String",
        "Color", "Size",
    ];
    const ALLOWED_METHOD: &[&str] = &[
        "clone", "to_string", "len", "is_empty", "fmt", "default", "eq", "cmp",
    ];
    let mut out = Vec::new();
    for i in 0..body.len().saturating_sub(1) {
        if body[i].kind != TokKind::Ident || body[i + 1].text != "(" {
            continue;
        }
        let name = body[i].text.clone();
        if is_rust_keyword(&name) {
            continue;
        }
        let prev = if i > 0 { body[i - 1].text.as_str() } else { "" };
        let prev2 = if i > 1 { body[i - 2].text.as_str() } else { "" };
        let mut candidate = false;
        if prev == "." {
            if (prev2 == "self" || prev2 == "state" || prev2 == "Self")
                && !ALLOWED_METHOD.contains(&name.as_str())
            {
                candidate = true;
            }
        } else if prev == "::" {
            if prev2 == "State" || prev2 == "Self" {
                candidate = true;
            }
        } else if prev != "!" && !ALLOWED_FREE.contains(&name.as_str()) {
            let mut j = i + 2;
            let mut depth = 1i32;
            let mut mentions_state = false;
            while j < body.len() && depth > 0 {
                match body[j].text.as_str() {
                    "(" => depth += 1,
                    ")" => depth -= 1,
                    "state" | "self" => mentions_state = true,
                    _ => {}
                }
                j += 1;
            }
            if mentions_state {
                candidate = true;
            }
        }
        if candidate && !out.contains(&name) {
            out.push(name);
        }
    }
    out
}

fn scan_fns(tokens: &[Token]) -> Vec<FnSpan> {
    let mut out = Vec::new();
    let mut i = 0usize;
    while i + 1 < tokens.len() {
        if tokens[i].kind == TokKind::Ident && tokens[i].text == "fn" && tokens[i + 1].kind == TokKind::Ident {
            let name = tokens[i + 1].text.clone();
            let mut j = i + 2;
            // Skip optional generics `<...>` to reach the parameter list.
            if j < tokens.len() && tokens[j].text == "<" {
                let mut depth = 0i32;
                while j < tokens.len() {
                    match tokens[j].text.as_str() {
                        "<" => depth += 1,
                        ">" => depth -= 1,
                        ">>" => depth -= 2,
                        _ => {}
                    }
                    j += 1;
                    if depth <= 0 {
                        break;
                    }
                }
            }
            if j < tokens.len() && tokens[j].text == "(" {
                let start = j + 1;
                let mut depth = 1i32;
                j += 1;
                while j < tokens.len() && depth > 0 {
                    match tokens[j].text.as_str() {
                        "(" => depth += 1,
                        ")" => depth -= 1,
                        _ => {}
                    }
                    if depth == 0 {
                        break;
                    }
                    j += 1;
                }
                let end = j.min(tokens.len());
                let param_tokens = &tokens[start..end];
                let groups = split_top_level_commas(param_tokens);
                let params = groups
                    .into_iter()
                    .filter(|g| !g.is_empty())
                    .map(|g| analyze_param(&g))
                    .collect();
                let sig = RustFnSig {
                    name,
                    params,
                    fields: Vec::new(),
                    unknown: false,
                };
                // Find the body `{ ... }` after the signature (skip return type / where clause).
                let mut k = (end + 1).min(tokens.len());
                let mut body = None;
                while k < tokens.len() {
                    if tokens[k].text == ";" {
                        break;
                    }
                    if tokens[k].text == "{" {
                        let body_start = k + 1;
                        let mut brace_depth = 1i32;
                        k += 1;
                        while k < tokens.len() && brace_depth > 0 {
                            match tokens[k].text.as_str() {
                                "{" => brace_depth += 1,
                                "}" => brace_depth -= 1,
                                _ => {}
                            }
                            k += 1;
                        }
                        let body_end = if brace_depth == 0 { k - 1 } else { k };
                        body = Some((body_start, body_end));
                        break;
                    }
                    k += 1;
                }
                out.push(FnSpan { sig, body });
                i = end + 1;
                continue;
            }
        }
        i += 1;
    }
    out
}

fn split_top_level_commas(tokens: &[Token]) -> Vec<Vec<Token>> {
    let mut groups = Vec::new();
    let mut cur: Vec<Token> = Vec::new();
    let mut depth = 0i32;
    for t in tokens {
        match t.text.as_str() {
            "(" | "[" | "{" => depth += 1,
            ")" | "]" | "}" => depth -= 1,
            _ => {}
        }
        // Track angle brackets for generic types; ignore `->`, `<=`, `>=`, `<<`, `>>` weirdness
        // by only counting standalone `<`/`>`.
        if t.text == "<" {
            depth += 1;
        } else if t.text == ">" {
            depth -= 1;
        } else if t.text == ">>" {
            depth -= 2;
        }
        if t.text == "," && depth == 0 {
            groups.push(std::mem::take(&mut cur));
        } else {
            cur.push(t.clone());
        }
    }
    if !cur.is_empty() {
        groups.push(cur);
    }
    groups
}

fn analyze_param(tokens: &[Token]) -> FnParamInfo {
    let colon = tokens.iter().position(|t| t.text == ":");
    let left = if let Some(idx) = colon {
        &tokens[..idx]
    } else {
        tokens
    };
    let right = if let Some(idx) = colon {
        &tokens[idx + 1..]
    } else {
        &tokens[0..0]
    };
    let left_has_self = left.iter().any(|t| t.kind == TokKind::Ident && t.text == "self");
    let receiver = left_has_self && colon.map(|_| right.iter().all(|t| t.text != "Self")).unwrap_or(true);
    let name = left
        .iter()
        .rev()
        .find(|t| t.kind == TokKind::Ident && t.text != "mut" && t.text != "self")
        .map(|t| t.text.clone());
    let ty_text = right
        .iter()
        .map(|t| t.text.as_str())
        .collect::<Vec<_>>()
        .join(" ");
    let is_state = right.iter().any(|t| t.kind == TokKind::Ident && t.text == "State");
    let ty = infer_type_tokens(right);
    FnParamInfo {
        name,
        ty,
        ty_text,
        receiver,
        is_state,
    }
}

fn infer_type_tokens(tokens: &[Token]) -> Option<RustTy> {
    let mut found: Option<RustTy> = None;
    for t in tokens {
        if t.kind != TokKind::Ident {
            continue;
        }
        let ty = match t.text.as_str() {
            "f64" | "f32" | "f16" | "usize" | "isize" | "i8" | "i16" | "i32" | "i64"
            | "i128" | "u8" | "u16" | "u32" | "u64" | "u128" => Some(RustTy::F64),
            "bool" => Some(RustTy::Bool),
            "String" | "str" => Some(RustTy::String),
            "Vec" | "VecDeque" | "HashSet" | "BTreeSet" => Some(RustTy::VecString),
            "Color" => Some(RustTy::Color),
            _ => None,
        };
        if ty.is_some() {
            found = ty;
            break;
        }
    }
    found
}

fn collect_let_hints(tokens: &[Token], hints: &mut HashMap<String, RustTy>) {
    let mut i = 0usize;
    while i < tokens.len() {
        if tokens[i].kind == TokKind::Ident && tokens[i].text == "let" {
            let mut j = i + 1;
            if j < tokens.len() && tokens[j].kind == TokKind::Ident && tokens[j].text == "mut" {
                j += 1;
            }
            if j < tokens.len() && tokens[j].kind == TokKind::Ident {
                let name = tokens[j].text.clone();
                j += 1;
                if j < tokens.len() && tokens[j].text == ":" {
                    let start = j + 1;
                    let mut end = start;
                    while end < tokens.len() && tokens[end].text != "=" && tokens[end].text != ";" {
                        end += 1;
                    }
                    if let Some(ty) = infer_type_tokens(&tokens[start..end]) {
                        hints.insert(name, ty);
                    }
                } else if j < tokens.len() && tokens[j].text == "=" {
                    let start = j + 1;
                    let mut end = start;
                    while end < tokens.len() && tokens[end].text != ";" {
                        end += 1;
                    }
                    if let Some(ty) = infer_expr_tokens(&tokens[start..end], hints) {
                        hints.insert(name, ty);
                    }
                }
            }
        }
        i += 1;
    }
}

fn scan_state_field_usages(
    tokens: &[Token],
    hints: &HashMap<String, RustTy>,
) -> Vec<(String, RustTy)> {
    let mut found: Vec<(String, RustTy)> = Vec::new();
    let mut i = 0usize;
    while i + 2 < tokens.len() {
        let is_state = tokens[i].kind == TokKind::Ident
            && (tokens[i].text == "state" || tokens[i].text == "self");
        if is_state
            && tokens[i + 1].text == "."
            && tokens[i + 2].kind == TokKind::Ident
        {
            let field = tokens[i + 2].text.clone();
            // Method calls on State methods: `self.on_click(...)` are not fields.
            if i + 3 < tokens.len() && tokens[i + 3].text == "(" {
                i += 3;
                continue;
            }
            let ty = infer_field_usage_type(tokens, i, i + 3, &field, hints)
                .unwrap_or(RustTy::String);
            if let Some((_, old)) = found.iter().find(|(n, _)| n == &field) {
                if *old == RustTy::String && ty != RustTy::String {
                    if let Some(slot) = found.iter_mut().find(|(n, _)| n == &field) {
                        slot.1 = ty;
                    }
                }
            } else {
                found.push((field, ty));
            }
            i += 3;
            continue;
        }
        i += 1;
    }
    found
}

fn infer_field_usage_type(
    tokens: &[Token],
    field_start: usize,
    after_field: usize,
    field: &str,
    hints: &HashMap<String, RustTy>,
) -> Option<RustTy> {
    let prev = if field_start > 0 {
        Some(&tokens[field_start - 1])
    } else {
        None
    };
    let next = tokens.get(after_field);
    // `!self.enabled` or `if self.enabled {` / `if !state.flag`
    if let Some(p) = prev {
        if p.text == "!" {
            return Some(RustTy::Bool);
        }
    }
    let Some(next) = next else {
        return None;
    };
    match next.text.as_str() {
        "." => {
            let method = tokens.get(after_field + 1)?;
            if method.kind != TokKind::Ident {
                return None;
            }
            let args_start = after_field + 2;
            match method.text.as_str() {
                "push_str" | "to_uppercase" | "to_lowercase" | "trim" | "trim_end" | "trim_start"
                | "replace" | "clear" | "as_str" | "chars" | "split" | "lines" => {
                    Some(RustTy::String)
                }
                "push" => {
                    // Detect `.push(...to_string())` / `.push(String...)` => Vec<String>;
                    // `.push('x')` => String.
                    if args_start < tokens.len() && tokens[args_start].text == "(" {
                        let mut depth = 1i32;
                        let mut j = args_start + 1;
                        let mut arg_tokens = Vec::new();
                        while j < tokens.len() && depth > 0 {
                            match tokens[j].text.as_str() {
                                "(" => depth += 1,
                                ")" => depth -= 1,
                                _ => {}
                            }
                            if depth > 0 {
                                arg_tokens.push(tokens[j].clone());
                            }
                            j += 1;
                        }
                        if arg_tokens.iter().any(|t| {
                            t.kind == TokKind::Ident
                                && matches!(t.text.as_str(), "to_string" | "to_owned" | "String" | "format")
                        }) {
                            Some(RustTy::VecString)
                        } else {
                            Some(RustTy::String)
                        }
                    } else {
                        Some(RustTy::String)
                    }
                }
                "iter" | "retain" | "sort" | "sort_by" | "extend" | "extend_from_slice"
                | "as_slice" => Some(RustTy::VecString),
                "to_argb" | "to_rgb" | "to_hex" => Some(RustTy::Color),
                "len" => {
                    // `.len()` on a known Vec field or `.len()` used numerically.
                    hints.get(field).copied()
                }
                _ => None,
            }
        }
        "+=" | "-=" | "*=" | "/=" | "%=" | "&=" | "|=" | "^=" => {
            let rhs = collect_expr_until_boundary(tokens, after_field + 1);
            if matches!(next.text.as_str(), "&=" | "|=" | "^=") {
                Some(RustTy::Bool)
            } else {
                infer_expr_tokens(&rhs, hints)
            }
        }
        "=" => {
            let rhs = collect_expr_until_boundary(tokens, after_field + 1);
            infer_expr_tokens(&rhs, hints)
        }
        "==" | "!=" | "<" | ">" | "<=" | ">=" => {
            let rhs = collect_expr_until_boundary(tokens, after_field + 1);
            infer_expr_tokens(&rhs, hints)
        }
        "&&" | "||" => Some(RustTy::Bool),
        "+" | "-" | "*" | "/" | "%" => {
            let rhs = collect_expr_until_boundary(tokens, after_field + 1);
            infer_expr_tokens(&rhs, hints).or(Some(RustTy::F64))
        }
        "{" | ")" | "]" | ";" | "," => {
            // Bare boolean condition inside `if self.flag {` / `while state.running`.
            if condition_context(tokens, field_start) {
                Some(RustTy::Bool)
            } else {
                None
            }
        }
        _ => {
            if condition_context(tokens, field_start) && next.text != "." {
                None
            } else {
                None
            }
        }
    }
}

fn condition_context(tokens: &[Token], field_start: usize) -> bool {
    let mut i = field_start;
    while i > 0 {
        i -= 1;
        let t = &tokens[i];
        if matches!(t.text.as_str(), "(" | "{" | "}" | ";" | "=" | ",") {
            if t.text == ")" || t.text == "}" || t.text == ";" || t.text == "=" {
                return false;
            }
        }
        if t.kind == TokKind::Ident && matches!(t.text.as_str(), "if" | "while" | "assert") {
            return true;
        }
        if t.text == "&&" || t.text == "||" || t.text == "!" {
            return true;
        }
        if i == 0 || field_start - i > 12 {
            break;
        }
    }
    false
}

fn collect_expr_until_boundary(tokens: &[Token], start: usize) -> Vec<Token> {
    let mut out = Vec::new();
    let mut depth = 0i32;
    let mut i = start;
    while i < tokens.len() {
        let t = &tokens[i];
        match t.text.as_str() {
            "(" | "[" | "{" => depth += 1,
            ")" | "]" | "}" => {
                if depth == 0 {
                    break;
                }
                depth -= 1;
            }
            ";" | "," if depth == 0 => break,
            _ => {}
        }
        if depth == 0 && t.text == ";" {
            break;
        }
        out.push(t.clone());
        if out.len() > 64 {
            break;
        }
        i += 1;
    }
    out
}

fn infer_expr_tokens(tokens: &[Token], hints: &HashMap<String, RustTy>) -> Option<RustTy> {
    if tokens.is_empty() {
        return None;
    }
    let has_string_op = tokens.iter().any(|t| {
        t.kind == TokKind::Str
            || (t.kind == TokKind::Ident
                && matches!(
                    t.text.as_str(),
                    "to_string"
                        | "to_owned"
                        | "to_uppercase"
                        | "to_lowercase"
                        | "format"
                        | "String"
                        | "push_str"
                        | "replace"
                        | "trim"
                ))
    });
    if has_string_op {
        return Some(RustTy::String);
    }
    if tokens.iter().any(|t| {
        t.kind == TokKind::Ident && matches!(t.text.as_str(), "Color" | "rgb" | "rgba")
    }) {
        return Some(RustTy::Color);
    }
    if tokens.iter().any(|t| t.text == "!") {
        return Some(RustTy::Bool);
    }
    if tokens
        .iter()
        .any(|t| t.kind == TokKind::Ident && (t.text == "true" || t.text == "false"))
    {
        return Some(RustTy::Bool);
    }
    if tokens.iter().any(|t| t.text == "vec" || t.text == "Vec") {
        return Some(RustTy::VecString);
    }
    if tokens.iter().any(|t| t.text == "as") {
        if tokens.iter().any(|t| {
            t.kind == TokKind::Ident
                && matches!(t.text.as_str(), "f64" | "f32" | "usize" | "i32" | "u32" | "i64")
        }) {
            return Some(RustTy::F64);
        }
    }
    // A bare identifier inherits hints from function parameters / let bindings.
    if tokens.len() == 1 && tokens[0].kind == TokKind::Ident {
        if let Some(ty) = hints.get(&tokens[0].text) {
            return Some(*ty);
        }
    }
    // Common numeric ops / literals.
    let has_number = tokens.iter().any(|t| t.kind == TokKind::Number);
    let has_self_or_state = tokens
        .iter()
        .any(|t| t.kind == TokKind::Ident && (t.text == "state" || t.text == "self"));
    if has_number {
        return Some(RustTy::F64);
    }
    if has_self_or_state {
        // Field arithmetic without a literal: infer from known field hints if possible.
        if let Some(ty) = tokens.iter().find_map(|t| {
            if t.kind == TokKind::Ident {
                hints.get(&t.text).copied()
            } else {
                None
            }
        }) {
            return Some(ty);
        }
        return Some(RustTy::F64);
    }
    if tokens.iter().any(|t| t.kind == TokKind::Ident && t.text == "len") {
        return Some(RustTy::F64);
    }
    if let Some(t) = tokens.iter().find(|t| t.kind == TokKind::Ident) {
        if let Some(ty) = hints.get(&t.text) {
            return Some(*ty);
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lexer_skips_comments_and_strings() {
        let tokens = lex_rust(r##"
            // fn ignored() { state.fake += 1.0; }
            /* fn also_ignored() {} */
            let s = "fn fake() state.name";
            let r = r#"state.hidden = true;"#;
            pub fn real(state: &mut State) { state.count += 1.0; }
        "##);
        let names: Vec<&str> = tokens
            .iter()
            .filter(|t| t.kind == TokKind::Ident)
            .map(|t| t.text.as_str())
            .collect();
        assert!(names.contains(&"real"));
        assert!(!names.contains(&"ignored"));
        assert!(!names.contains(&"fake"));
        assert!(!names.contains(&"hidden"));
    }

    #[test]
    fn finds_free_method_and_payload_handlers() {
        let scripts = vec![r##"
            pub fn on_click(state: &mut State) { state.count += 1.0; }
            impl State {
                pub fn on_toggle(&mut self) { self.enabled = !self.enabled; }
                pub fn on_input(&mut self, value: String) { self.name = value; }
                pub fn on_pick(&mut self, index: usize) { self.picked = index as f64; }
            }
        "##.to_string()];
        let mut fields = Vec::new();
        let (script, _) = RustScript::analyze(&scripts, &mut fields);
        assert_eq!(
            script.resolve("on_click", EventPayload::None),
            HandlerLookup::Ready { call_expr: "on_click(state)".into(), uses_payload: false }
        );
        assert_eq!(
            script.resolve("onClick", EventPayload::None),
            HandlerLookup::Ready { call_expr: "on_click(state)".into(), uses_payload: false }
        );
        assert_eq!(
            script.resolve("on_toggle", EventPayload::None),
            HandlerLookup::Ready { call_expr: "state.on_toggle()".into(), uses_payload: false }
        );
        assert_eq!(
            script.resolve("on_input", EventPayload::String),
            HandlerLookup::Ready { call_expr: "state.on_input(_value)".into(), uses_payload: true }
        );
        assert_eq!(
            script.resolve("on_pick", EventPayload::Index),
            HandlerLookup::Ready { call_expr: "state.on_pick(_value)".into(), uses_payload: true }
        );
        let get = |n: &str| fields.iter().find(|f| f.name == n).map(|f| f.ty);
        assert_eq!(get("count"), Some(RustTy::F64));
        assert_eq!(get("enabled"), Some(RustTy::Bool));
        assert_eq!(get("name"), Some(RustTy::String));
        assert_eq!(get("picked"), Some(RustTy::F64));
    }

    #[test]
    fn infers_fields_from_payload_params_and_vec_ops() {
        let scripts = vec![r##"
            impl State {
                pub fn on_number(&mut self, value: f64) {
                    self.amount = value;
                }
            }
            pub fn on_items(state: &mut State) {
                state.items.push("C".to_string());
            }
        "##.to_string()];
        let mut fields = vec![StateField::from_binding_typed("items", RustTy::String)];
        let (_, warnings) = RustScript::analyze(&scripts, &mut fields);
        assert!(warnings.is_empty(), "warnings: {warnings:?}");
        assert_eq!(fields.iter().find(|f| f.name == "amount").unwrap().ty, RustTy::F64);
        assert_eq!(fields.iter().find(|f| f.name == "items").unwrap().ty, RustTy::VecString);
    }

    #[test]
    fn missing_or_incompatible_handlers_are_reported() {
        let scripts = vec![
            "pub fn on_click(state: &mut State, value: String) { let _ = (state, value); }"
                .to_string(),
        ];
        let mut fields = Vec::new();
        let (script, _) = RustScript::analyze(&scripts, &mut fields);
        assert_eq!(script.resolve("nope", EventPayload::None), HandlerLookup::Missing);
        assert!(matches!(
            script.resolve("on_click", EventPayload::None),
            HandlerLookup::Incompatible(_)
        ));
    }

    #[test]
    fn tracks_handler_fields_and_transitive_helpers() {
        let scripts = vec![
            r#"
pub fn on_click(state: &mut State) {
    helper_bump(state);
}
fn helper_bump(state: &mut State) {
    state.count += 1.0;
}
impl State {
    pub fn on_toggle(&mut self) {
        self.enabled = !self.enabled;
    }
    pub fn on_noop(&self) {
        println!("noop");
    }
}
"#
            .to_string(),
        ];
        let mut fields = Vec::new();
        let (script, _) = RustScript::analyze(&scripts, &mut fields);
        let click = script.handler_fields("on_click").unwrap();
        assert!(click.fields.contains(&"count".to_string()));
        assert!(!click.unknown);
        let toggle = script.handler_fields("on_toggle").unwrap();
        assert!(toggle.fields.contains(&"enabled".to_string()));
        let noop = script.handler_fields("on_noop").unwrap();
        assert!(noop.fields.is_empty());
        assert!(!noop.unknown);
    }

    #[test]
    fn flags_unknown_external_mutator_as_unknown() {
        let scripts = vec![r#"
pub fn on_click(state: &mut State) {
    external_mutator(state);
}
"#
        .to_string()];
        let mut fields = Vec::new();
        let (script, _) = RustScript::analyze(&scripts, &mut fields);
        let usage = script.handler_fields("on_click").unwrap();
        assert!(usage.unknown);
    }
}
