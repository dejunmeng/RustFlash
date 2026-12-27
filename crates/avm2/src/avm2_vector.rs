//! AS3 `Vector.<T>` data model and coercion rules, mirroring
//! Ruffle's `core/src/avm2/vector.rs`, `object/vector_object.rs`
//! and `globals/vector.rs`.
//!
//! Pure Rust, no external crates, standalone testable with
//! `rustc --edition 2021 --test src/avm2_vector.rs`.
//!
//! Values are represented by [`VecValue`]: an element is either a
//! primitive, an object identified by its class name, or a nested
//! [`Vector`]. Custom-class membership is decided through a
//! caller-supplied `is_subclass(child, parent)` predicate (the VM
//! passes its class-hierarchy check); [`Vector::coerce_exact`]
//! provides the equality-only variant for tests and simple hosts.
//!
//! Coercion follows Ruffle's `Value::coerce_to_type` followed by
//! `VectorObject::set_element`'s fold-in: after coercion, an
//! `Undefined` or `Null` result is replaced by the vector's default
//! value (0 for numeric kinds, `null` otherwise). Primitive kinds
//! coerce by wrapping (ToInt32 / ToUint32), parsing strings as
//! numbers, and never reject primitives; objects assigned into
//! primitive kinds are rejected (Ruffle would attempt `valueOf` /
//! `toString` side effects, which a pure model cannot reproduce).
//! `Vector.<*>` accepts everything unchanged. `splice` deliberately
//! does not check fixedness, matching Ruffle's bug-compatibility
//! note. `join` / `toString` render `null` / `undefined` elements
//! as `"null"`.

use std::cmp::Ordering;
use std::fmt;

/// Element type of a `Vector.<T>`.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum VectorKind {
    /// `Vector.<int>`
    Int,
    /// `Vector.<uint>`
    UInt,
    /// `Vector.<Number>`
    Number,
    /// `Vector.<String>`
    String,
    /// `Vector.<Boolean>`
    Boolean,
    /// `Vector.<Object>`
    Object,
    /// `Vector.<*>`
    Star,
    /// `Vector.<Some.Class>`; the payload is the (qualified) class name.
    Custom(String),
    /// `Vector.<Vector.<...>>`
    Vector(Box<VectorKind>),
}

impl VectorKind {
    /// Canonical Flash type name, e.g. `Vector.<int>` or
    /// `Vector.<Vector.<Number>>`.
    pub fn type_name(&self) -> String {
        match self {
            VectorKind::Int => "Vector.<int>".to_string(),
            VectorKind::UInt => "Vector.<uint>".to_string(),
            VectorKind::Number => "Vector.<Number>".to_string(),
            VectorKind::String => "Vector.<String>".to_string(),
            VectorKind::Boolean => "Vector.<Boolean>".to_string(),
            VectorKind::Object => "Vector.<Object>".to_string(),
            VectorKind::Star => "Vector.<*>".to_string(),
            VectorKind::Custom(name) => format!("Vector.<{}>", name),
            VectorKind::Vector(inner) => format!("Vector.<{}>", inner.type_name()),
        }
    }

    /// Whether the kind is a builtin numeric type (`int`, `uint`,
    /// `Number`); these have default value 0 and an empty
    /// `pop`/`shift` returns 0.
    pub fn is_numeric(&self) -> bool {
        matches!(self, VectorKind::Int | VectorKind::UInt | VectorKind::Number)
    }

    /// AMF3 marker byte for this kind, if AMF3 has a dedicated
    /// vector type for it: `0x0C` VectorInt, `0x0D` VectorUInt,
    /// `0x0E` VectorDouble, `0x11` VectorObject (any non-primitive,
    /// including `Object` and `Custom`).
    pub fn amf3_marker(&self) -> Option<u8> {
        match self {
            VectorKind::Int => Some(0x0C),
            VectorKind::UInt => Some(0x0D),
            VectorKind::Number => Some(0x0E),
            VectorKind::Object | VectorKind::Custom(_) => Some(0x11),
            _ => None,
        }
    }

    /// Whether this kind maps to an AMF3 primitive vector
    /// (int / uint / double).
    pub fn is_amf3_primitive(&self) -> bool {
        matches!(self, VectorKind::Int | VectorKind::UInt | VectorKind::Number)
    }
}

/// Parse a vector type name such as `Vector.<int>`,
/// `Vector.<Vector.<String>>` or `Vector.<com.example.Foo>`.
/// Bare names (`int`, `Number`, `*`, a class name) are accepted and
/// wrapped as the corresponding `Vector.<T>` kind.
pub fn parse_vector_type_name(name: &str) -> Result<VectorKind, String> {
    let name = name.trim();
    let inner = if let Some(rest) = name.strip_prefix("Vector.<") {
        if !rest.ends_with('>') {
            return Err(format!("unbalanced Vector type name: {:?}", name));
        }
        &rest[..rest.len() - 1]
    } else {
        name
    };
    parse_type_name(inner)
}

fn parse_type_name(name: &str) -> Result<VectorKind, String> {
    match name {
        "int" => Ok(VectorKind::Int),
        "uint" => Ok(VectorKind::UInt),
        "Number" => Ok(VectorKind::Number),
        "String" => Ok(VectorKind::String),
        "Boolean" => Ok(VectorKind::Boolean),
        "Object" => Ok(VectorKind::Object),
        "*" => Ok(VectorKind::Star),
        _ if name.starts_with("Vector.<") && name.ends_with('>') => {
            let inner = &name["Vector.<".len()..name.len() - 1];
            Ok(VectorKind::Vector(Box::new(parse_type_name(inner)?)))
        }
        _ if !name.is_empty() => Ok(VectorKind::Custom(name.to_string())),
        _ => Err(format!("empty vector element type in {:?}", name)),
    }
}

/// AMF3 marker byte to [`VectorKind`]. `0x11` (VectorObject) maps to
/// [`VectorKind::Object`]; the caller resolves the actual class name
/// from the AMF3 class-name reference and should rebuild the kind
/// with [`VectorKind::Custom`] when needed.
pub fn kind_from_amf3_marker(marker: u8) -> Option<VectorKind> {
    match marker {
        0x0C => Some(VectorKind::Int),
        0x0D => Some(VectorKind::UInt),
        0x0E => Some(VectorKind::Number),
        0x11 => Some(VectorKind::Object),
        _ => None,
    }
}

/// An element value stored in a [`Vector`].
#[derive(Clone, Debug, PartialEq)]
pub enum VecValue {
    Undefined,
    Null,
    Bool(bool),
    Number(f64),
    Str(String),
    /// An object instance, identified by its (qualified) class name.
    Object(String),
    /// A nested vector value.
    Vector(Box<Vector>),
}

impl VecValue {
    /// Flash-style string conversion used by `join` / `toString`
    /// (and by `Vector.<String>` coercion). `Null` becomes `"null"`,
    /// `Undefined` becomes `"undefined"`, vectors become their
    /// `to_string`.
    pub fn to_display_string(&self) -> String {
        match self {
            VecValue::Undefined => "undefined".to_string(),
            VecValue::Null => "null".to_string(),
            VecValue::Bool(b) => b.to_string(),
            VecValue::Number(n) => format_number(*n),
            VecValue::Str(s) => s.clone(),
            VecValue::Object(class) => format!("[object {}]", short_class_name(class)),
            VecValue::Vector(v) => v.to_string(),
        }
    }

    /// Strict equality (`===`): numbers compare by value with NaN
    /// unequal to itself; vectors compare by identity of kind and
    /// element-wise strict equality.
    pub fn strict_eq(&self, other: &VecValue) -> bool {
        match (self, other) {
            (VecValue::Number(a), VecValue::Number(b)) => a == b,
            (VecValue::Str(a), VecValue::Str(b)) => a == b,
            (VecValue::Bool(a), VecValue::Bool(b)) => a == b,
            (VecValue::Object(a), VecValue::Object(b)) => a == b,
            (VecValue::Undefined, VecValue::Undefined) => true,
            (VecValue::Null, VecValue::Null) => true,
            (VecValue::Vector(a), VecValue::Vector(b)) => {
                a.kind == b.kind
                    && a.elems.len() == b.elems.len()
                    && a.elems
                        .iter()
                        .zip(b.elems.iter())
                        .all(|(x, y)| x.strict_eq(y))
            }
            _ => false,
        }
    }
}

fn short_class_name(class: &str) -> &str {
    class.rsplit("::").next().unwrap_or(class)
}

/// Format an `f64` the way Flash prints numbers: integers below
/// 1e21 print without a decimal point, non-finite values use the
/// Flash spellings.
pub fn format_number(n: f64) -> String {
    if n.is_nan() {
        return "NaN".to_string();
    }
    if n == f64::INFINITY {
        return "Infinity".to_string();
    }
    if n == f64::NEG_INFINITY {
        return "-Infinity".to_string();
    }
    if n.fract() == 0.0 && n.abs() < 1e21 {
        return format!("{}", n as i64);
    }
    let s = format!("{:e}", n);
    // Normalize Rust's `1.5e20` form to Flash's `1.5e+20`.
    if let Some(pos) = s.find('e') {
        let (mant, exp) = s.split_at(pos + 1);
        let exp: i32 = exp.parse().unwrap_or(0);
        return format!("{}{:+}", mant, exp);
    }
    s
}

/// Parse a string as a number the way Flash's ToNumber does for
/// the cases this model supports: trimmed, `f64` parsing with
/// Flash spellings, otherwise NaN.
fn string_to_number(s: &str) -> f64 {
    let trimmed = s.trim();
    if trimmed.is_empty() {
        return 0.0;
    }
    match trimmed {
        "Infinity" | "+Infinity" | "inf" | "+inf" => f64::INFINITY,
        "-Infinity" | "-inf" => f64::NEG_INFINITY,
        "NaN" => f64::NAN,
        _ => trimmed.parse::<f64>().unwrap_or(f64::NAN),
    }
}

fn to_number_value(value: &VecValue) -> Option<f64> {
    match value {
        VecValue::Number(n) => Some(*n),
        VecValue::Bool(b) => Some(if *b { 1.0 } else { 0.0 }),
        VecValue::Null => Some(0.0),
        VecValue::Undefined => Some(f64::NAN),
        VecValue::Str(s) => Some(string_to_number(s)),
        VecValue::Object(_) | VecValue::Vector(_) => None,
    }
}

/// ECMA-262 ToInt32.
fn to_int32(n: f64) -> i32 {
    if !n.is_finite() || n == 0.0 {
        return 0;
    }
    let int = n.trunc() as i64;
    (int.rem_euclid(1 << 32) as u32) as i32
}

/// ECMA-262 ToUint32.
fn to_uint32(n: f64) -> u32 {
    if !n.is_finite() {
        return 0;
    }
    (n.trunc() as i64).rem_euclid(1 << 32) as u32
}

fn to_boolean(value: &VecValue) -> bool {
    match value {
        VecValue::Undefined | VecValue::Null => false,
        VecValue::Bool(b) => *b,
        VecValue::Number(n) => *n != 0.0 && !n.is_nan(),
        VecValue::Str(s) => !s.is_empty(),
        VecValue::Object(_) | VecValue::Vector(_) => true,
    }
}

/// Errors raised by vector operations.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum VectorError {
    /// A length-changing operation on a fixed vector (Ruffle 1126).
    FixedLength,
    /// Index outside the current length (Ruffle 1125).
    IndexOutOfBounds { index: usize, length: usize },
    /// Value failed the vector's element-type coercion (Ruffle 1034).
    TypeMismatch { kind: VectorKind, value: String },
    /// Concatenating vectors of different kinds.
    KindMismatch { expected: VectorKind, found: VectorKind },
}

impl fmt::Display for VectorError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            VectorError::FixedLength => {
                write!(f, "Error #1126: Cannot change the length of a fixed-size Vector.")
            }
            VectorError::IndexOutOfBounds { index, length } => write!(
                f,
                "Error #1125: The index ({}) is out of bounds ({}).",
                index, length
            ),
            VectorError::TypeMismatch { kind, value } => write!(
                f,
                "Error #1034: Type Coercion failed: cannot convert {} to {}.",
                value,
                kind.type_name()
            ),
            VectorError::KindMismatch { expected, found } => write!(
                f,
                "Cannot concatenate {} with {}.",
                expected.type_name(),
                found.type_name()
            ),
        }
    }
}

impl std::error::Error for VectorError {}

/// A typed `Vector.<T>` storage.
#[derive(Clone, Debug, PartialEq)]
pub struct Vector {
    kind: VectorKind,
    fixed: bool,
    elems: Vec<VecValue>,
}

impl Vector {
    /// Create a vector of `length` default elements (0 for numeric
    /// kinds, `null` otherwise).
    pub fn new(kind: VectorKind, fixed: bool, length: usize) -> Vector {
        let default = default_value(&kind);
        Vector {
            kind,
            fixed,
            elems: vec![default; length],
        }
    }

    /// Create a vector from values that are already coerced for
    /// `kind` (no checks are performed).
    pub fn from_coerced_values(kind: VectorKind, fixed: bool, elems: Vec<VecValue>) -> Vector {
        Vector { kind, fixed, elems }
    }

    /// Create a vector by coercing each initial value for `kind`.
    pub fn from_values<F>(
        kind: VectorKind,
        fixed: bool,
        values: &[VecValue],
        is_subclass: &F,
    ) -> Result<Vector, VectorError>
    where
        F: Fn(&str, &str) -> bool,
    {
        let mut elems = Vec::with_capacity(values.len());
        for value in values {
            elems.push(coerce_value(&kind, value, is_subclass)?);
        }
        Ok(Vector { kind, fixed, elems })
    }

    pub fn kind(&self) -> &VectorKind {
        &self.kind
    }

    pub fn is_fixed(&self) -> bool {
        self.fixed
    }

    pub fn set_fixed(&mut self, fixed: bool) {
        self.fixed = fixed;
    }

    pub fn length(&self) -> usize {
        self.elems.len()
    }

    pub fn is_in_range(&self, pos: usize) -> bool {
        pos < self.elems.len()
    }

    /// The default element value for this vector's kind.
    pub fn default_value(&self) -> VecValue {
        default_value(&self.kind)
    }

    /// Convert a signed parameter index into a position in
    /// `[0, length]`: negatives count from the end, clamped at 0.
    pub fn clamp_parameter_index(&self, pos: i32) -> usize {
        if pos < 0 {
            (pos + self.elems.len() as i32).max(0) as usize
        } else {
            (pos as usize).min(self.elems.len())
        }
    }

    fn check_fixed(&self) -> Result<(), VectorError> {
        if self.fixed {
            Err(VectorError::FixedLength)
        } else {
            Ok(())
        }
    }

    /// Read an element, erroring when out of bounds.
    pub fn get(&self, pos: usize) -> Result<&VecValue, VectorError> {
        self.elems.get(pos).ok_or(VectorError::IndexOutOfBounds {
            index: pos,
            length: self.elems.len(),
        })
    }

    /// Read an element, returning `None` when out of bounds.
    pub fn get_optional(&self, pos: usize) -> Option<&VecValue> {
        self.elems.get(pos)
    }

    pub fn iter(&self) -> std::slice::Iter<'_, VecValue> {
        self.elems.iter()
    }

    /// Coerce `value` for this vector's kind using the
    /// caller-supplied `is_subclass(child, parent)` predicate.
    pub fn coerce<F>(&self, value: &VecValue, is_subclass: &F) -> Result<VecValue, VectorError>
    where
        F: Fn(&str, &str) -> bool,
    {
        coerce_value(&self.kind, value, is_subclass)
    }

    /// Coerce `value` for this vector's kind, accepting custom
    /// classes only on exact class-name match.
    pub fn coerce_exact(&self, value: &VecValue) -> Result<VecValue, VectorError> {
        self.coerce(value, &|child, parent| child == parent)
    }

    /// Store `value` at `pos` after coercion. When `pos == length`
    /// and the vector is not fixed, the vector grows by one (the
    /// Ruffle `VectorStorage::set` behaviour).
    pub fn set<F>(&mut self, pos: usize, value: &VecValue, is_subclass: &F) -> Result<(), VectorError>
    where
        F: Fn(&str, &str) -> bool,
    {
        let coerced = coerce_value(&self.kind, value, is_subclass)?;
        if !self.fixed && pos == self.elems.len() {
            self.elems.push(self.default_value());
        }
        match self.elems.get_mut(pos) {
            Some(slot) => {
                *slot = coerced;
                Ok(())
            }
            None => Err(VectorError::IndexOutOfBounds {
                index: pos,
                length: self.elems.len(),
            }),
        }
    }

    /// Append a coerced value; returns the new length.
    pub fn push<F>(&mut self, value: &VecValue, is_subclass: &F) -> Result<usize, VectorError>
    where
        F: Fn(&str, &str) -> bool,
    {
        self.check_fixed()?;
        let coerced = coerce_value(&self.kind, value, is_subclass)?;
        self.elems.push(coerced);
        Ok(self.elems.len())
    }

    /// Remove and return the last element. On an empty vector this
    /// returns 0 for numeric kinds and `undefined` otherwise
    /// (Ruffle's empty-pop behaviour).
    pub fn pop(&mut self) -> Result<VecValue, VectorError> {
        self.check_fixed()?;
        if let Some(value) = self.elems.pop() {
            Ok(value)
        } else if self.kind.is_numeric() {
            Ok(VecValue::Number(0.0))
        } else {
            Ok(VecValue::Undefined)
        }
    }

    /// Insert a coerced value at the front; returns the new length.
    pub fn unshift<F>(&mut self, value: &VecValue, is_subclass: &F) -> Result<usize, VectorError>
    where
        F: Fn(&str, &str) -> bool,
    {
        self.check_fixed()?;
        let coerced = coerce_value(&self.kind, value, is_subclass)?;
        self.elems.insert(0, coerced);
        Ok(self.elems.len())
    }

    /// Remove and return the first element (same empty behaviour as
    /// [`pop`](Self::pop)).
    pub fn shift(&mut self) -> Result<VecValue, VectorError> {
        self.check_fixed()?;
        if self.elems.is_empty() {
            return Ok(if self.kind.is_numeric() {
                VecValue::Number(0.0)
            } else {
                VecValue::Undefined
            });
        }
        Ok(self.elems.remove(0))
    }

    /// Insert a coerced value at `position` (negative positions
    /// count from the end, clamped at 0; positions at or beyond the
    /// end append).
    pub fn insert<F>(
        &mut self,
        position: i32,
        value: &VecValue,
        is_subclass: &F,
    ) -> Result<(), VectorError>
    where
        F: Fn(&str, &str) -> bool,
    {
        self.check_fixed()?;
        let coerced = coerce_value(&self.kind, value, is_subclass)?;
        let position = self.clamp_parameter_index(position);
        if position >= self.elems.len() {
            self.elems.push(coerced);
        } else {
            self.elems.insert(position, coerced);
        }
        Ok(())
    }

    /// Remove and return the element at `position`. Negative
    /// positions count from the end and clamp at 0 without an
    /// bounds error; out-of-range non-negative positions error.
    pub fn remove_at(&mut self, position: i32) -> Result<VecValue, VectorError> {
        self.check_fixed()?;
        let position = if position < 0 {
            (position + self.elems.len() as i32).max(0) as usize
        } else {
            position as usize
        };
        if position >= self.elems.len() {
            Err(VectorError::IndexOutOfBounds {
                index: position,
                length: self.elems.len(),
            })
        } else {
            Ok(self.elems.remove(position))
        }
    }

    /// Replace `delete_count` elements starting at `start` with the
    /// coerced `items`; returns the removed elements. Unlike the
    /// other mutators this does **not** check fixedness (Ruffle's
    /// documented bug compatibility). A negative `delete_count`
    /// counts the end position from the end of the vector.
    pub fn splice<F>(
        &mut self,
        start: i32,
        delete_count: i32,
        items: &[VecValue],
        is_subclass: &F,
    ) -> Result<Vec<VecValue>, VectorError>
    where
        F: Fn(&str, &str) -> bool,
    {
        let start = self.clamp_parameter_index(start);
        let end = std::cmp::max(
            start,
            std::cmp::min(
                if delete_count < 0 {
                    self.clamp_parameter_index(delete_count)
                } else {
                    start + delete_count as usize
                },
                self.elems.len(),
            ),
        );
        let mut coerced = Vec::with_capacity(items.len());
        for item in items {
            coerced.push(coerce_value(&self.kind, item, is_subclass)?);
        }
        let removed: Vec<VecValue> = self.elems.splice(start..end, coerced).collect();
        Ok(removed)
    }

    /// Sub-vector from `start` to `end` (both clamped like
    /// `clamp_parameter_index`); the result is never fixed.
    pub fn slice(&self, start: i32, end: i32) -> Vector {
        let from = self.clamp_parameter_index(start);
        let to = self.clamp_parameter_index(end);
        let elems = if to > from {
            self.elems[from..to].to_vec()
        } else {
            Vec::new()
        };
        Vector {
            kind: self.kind.clone(),
            fixed: false,
            elems,
        }
    }

    /// Reverse the elements in place.
    pub fn reverse(&mut self) {
        self.elems.reverse();
    }

    /// Sort the elements. `comparator` (when given) decides the
    /// order; otherwise `numeric` compares by numeric value and
    /// the default compares by string form. `descending` reverses
    /// non-equal comparisons. With `unique`, the sort is discarded
    /// when any two elements compare equal (Ruffle's UNIQUE_SORT).
    pub fn sort(
        &mut self,
        comparator: Option<&dyn Fn(&VecValue, &VecValue) -> Ordering>,
        numeric: bool,
        descending: bool,
        unique: bool,
    ) {
        let mut any_equal = false;
        let mut cmp = |a: &VecValue, b: &VecValue| -> Ordering {
            let ord = if let Some(comparator) = comparator {
                comparator(a, b)
            } else if numeric {
                let na = to_number_value(a).unwrap_or(f64::NAN);
                let nb = to_number_value(b).unwrap_or(f64::NAN);
                na.partial_cmp(&nb).unwrap_or(Ordering::Equal)
            } else {
                a.to_display_string().cmp(&b.to_display_string())
            };
            if ord == Ordering::Equal {
                any_equal = true;
            }
            if descending && ord != Ordering::Equal {
                ord.reverse()
            } else {
                ord
            }
        };
        let mut sorted = self.elems.clone();
        sorted.sort_by(|a, b| cmp(a, b));
        if !unique || !any_equal {
            self.elems = sorted;
        }
    }

    /// Normalize a `from_index` argument: NaN means "unbounded"
    /// (`len`, clamped by the caller), negatives count from the
    /// end and clamp at 0, large values saturate.
    fn normalize_from_index(from_index: f64, len: usize) -> usize {
        if from_index.is_nan() {
            len
        } else if from_index < 0.0 {
            (len as i32).saturating_add(from_index as i32).max(0) as usize
        } else {
            from_index as usize
        }
    }

    /// Index of the first element strictly equal to `value`,
    /// starting at `from_index` (negative counts from the end,
    /// clamped at 0; NaN means from the start). Returns -1 when
    /// not found.
    pub fn index_of(&self, value: &VecValue, from_index: f64) -> i32 {
        let from = if from_index.is_nan() {
            0
        } else {
            Self::normalize_from_index(from_index, self.elems.len())
        };
        self.elems
            .iter()
            .skip(from)
            .position(|item| item.strict_eq(value))
            .map_or(-1, |offset| (from + offset) as i32)
    }

    /// Index of the last element strictly equal to `value`,
    /// searching backwards from `from_index` (negative counts from
    /// the end, clamped at 0; NaN means the whole vector).
    /// Returns -1 when not found.
    pub fn last_index_of(&self, value: &VecValue, from_index: f64) -> i32 {
        let from = Self::normalize_from_index(from_index, self.elems.len());
        let upto = from.min(self.elems.len().saturating_sub(1));
        if self.elems.is_empty() {
            return -1;
        }
        (0..=upto)
            .rev()
            .find(|&i| self.elems[i].strict_eq(value))
            .map_or(-1, |i| i as i32)
    }

    /// Join elements with `separator`; `null` and `undefined`
    /// elements render as `"null"` (Ruffle's `Vector.join`).
    pub fn join(&self, separator: &str) -> String {
        self.elems
            .iter()
            .map(|item| match item {
                VecValue::Null | VecValue::Undefined => "null".to_string(),
                other => other.to_display_string(),
            })
            .collect::<Vec<_>>()
            .join(separator)
    }

    /// `Vector.toString()` is `join(",")`.
    pub fn to_string(&self) -> String {
        self.join(",")
    }

    /// Concatenate this vector with `others` (all must share this
    /// vector's kind); elements are cloned as-is (assumed coerced).
    pub fn concat(&self, others: &[&Vector]) -> Result<Vector, VectorError> {
        let mut elems = self.elems.clone();
        for other in others {
            if other.kind != self.kind {
                return Err(VectorError::KindMismatch {
                    expected: self.kind.clone(),
                    found: other.kind.clone(),
                });
            }
            elems.extend(other.elems.iter().cloned());
        }
        Ok(Vector {
            kind: self.kind.clone(),
            fixed: false,
            elems,
        })
    }
}

impl fmt::Display for Vector {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.to_string())
    }
}

fn default_value(kind: &VectorKind) -> VecValue {
    if kind.is_numeric() {
        VecValue::Number(0.0)
    } else {
        VecValue::Null
    }
}

fn mismatch(kind: &VectorKind, value: &VecValue) -> VectorError {
    VectorError::TypeMismatch {
        kind: kind.clone(),
        value: describe_value(value),
    }
}

fn describe_value(value: &VecValue) -> String {
    match value {
        VecValue::Object(class) => format!("[object {}]", short_class_name(class)),
        VecValue::Vector(v) => v.kind.type_name(),
        other => other.to_display_string(),
    }
}

/// Coerce `value` for `kind`, folding `Undefined`/`Null` into the
/// kind's default for object-like kinds (the `set_element`
/// behaviour). See the module docs for the full rule set.
fn coerce_value<F>(kind: &VectorKind, value: &VecValue, is_subclass: &F) -> Result<VecValue, VectorError>
where
    F: Fn(&str, &str) -> bool,
{
    match kind {
        VectorKind::Int => {
            let n = to_number_value(value).ok_or_else(|| mismatch(kind, value))?;
            Ok(VecValue::Number(to_int32(n) as f64))
        }
        VectorKind::UInt => {
            let n = to_number_value(value).ok_or_else(|| mismatch(kind, value))?;
            Ok(VecValue::Number(to_uint32(n) as f64))
        }
        VectorKind::Number => {
            let n = to_number_value(value).ok_or_else(|| mismatch(kind, value))?;
            Ok(VecValue::Number(n))
        }
        VectorKind::String => {
            if matches!(value, VecValue::Object(_) | VecValue::Vector(_)) {
                return Err(mismatch(kind, value));
            }
            Ok(VecValue::Str(value.to_display_string()))
        }
        VectorKind::Boolean => Ok(VecValue::Bool(to_boolean(value))),
        VectorKind::Object => Ok(match value {
            VecValue::Undefined | VecValue::Null => VecValue::Null,
            other => other.clone(),
        }),
        VectorKind::Star => Ok(value.clone()),
        VectorKind::Custom(parent) => match value {
            VecValue::Undefined | VecValue::Null => Ok(VecValue::Null),
            VecValue::Object(child) if is_subclass(child, parent) => Ok(value.clone()),
            _ => Err(mismatch(kind, value)),
        },
        VectorKind::Vector(inner) => match value {
            VecValue::Undefined | VecValue::Null => Ok(VecValue::Null),
            VecValue::Vector(inner_vector) if inner_vector.kind == **inner => Ok(value.clone()),
            _ => Err(mismatch(kind, value)),
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn n(x: f64) -> VecValue {
        VecValue::Number(x)
    }
    fn s(x: &str) -> VecValue {
        VecValue::Str(x.to_string())
    }
    fn obj(class: &str) -> VecValue {
        VecValue::Object(class.to_string())
    }
    fn exact(child: &str, parent: &str) -> bool {
        child == parent
    }
    fn hierarchy(child: &str, parent: &str) -> bool {
        child == parent
            || (child == "Subclass" && parent == "Superclass")
            || (child == "Subclass" && parent == "Object")
    }

    #[test]
    fn type_name_parse_roundtrip() {
        for name in [
            "Vector.<int>",
            "Vector.<uint>",
            "Vector.<Number>",
            "Vector.<String>",
            "Vector.<Boolean>",
            "Vector.<Object>",
            "Vector.<*>",
            "Vector.<Vector.<int>>",
            "Vector.<Vector.<Vector.<String>>>",
            "Vector.<com.example.Foo>",
        ] {
            assert_eq!(parse_vector_type_name(name).unwrap().type_name(), name, "{name}");
        }
        assert_eq!(parse_vector_type_name("int").unwrap(), VectorKind::Int);
        assert!(parse_vector_type_name("Vector.<int").is_err());
        assert!(parse_vector_type_name("Vector.<>").is_err());
    }

    #[test]
    fn amf3_marker_mapping() {
        assert_eq!(VectorKind::Int.amf3_marker(), Some(0x0C));
        assert_eq!(VectorKind::UInt.amf3_marker(), Some(0x0D));
        assert_eq!(VectorKind::Number.amf3_marker(), Some(0x0E));
        assert_eq!(VectorKind::Object.amf3_marker(), Some(0x11));
        assert_eq!(VectorKind::Custom("Foo".into()).amf3_marker(), Some(0x11));
        assert_eq!(VectorKind::String.amf3_marker(), None);
        assert_eq!(VectorKind::Vector(Box::new(VectorKind::Int)).amf3_marker(), None);
        assert_eq!(kind_from_amf3_marker(0x0C), Some(VectorKind::Int));
        assert_eq!(kind_from_amf3_marker(0x11), Some(VectorKind::Object));
        assert_eq!(kind_from_amf3_marker(0x05), None);
    }

    #[test]
    fn numeric_coercion_corpus() {
        let mut ints = Vector::new(VectorKind::Int, false, 2);
        assert_eq!(ints.set(0, &s("5"), &exact).unwrap(), ());
        assert_eq!(ints.set(1, &s("not a number"), &exact).unwrap(), ());
        assert_eq!(ints.get(0).unwrap(), &n(5.0));
        assert_eq!(ints.get(1).unwrap(), &n(0.0));
        ints.set(0, &n(-5.7), &exact).unwrap();
        assert_eq!(ints.get(0).unwrap(), &n(-5.0));
        ints.set(0, &VecValue::Null, &exact).unwrap();
        assert_eq!(ints.get(0).unwrap(), &n(0.0));
        ints.set(0, &VecValue::Undefined, &exact).unwrap();
        assert_eq!(ints.get(0).unwrap(), &n(0.0));

        let mut uints = Vector::new(VectorKind::UInt, false, 4);
        uints.set(0, &s("5"), &exact).unwrap();
        uints.set(1, &s("not a number"), &exact).unwrap();
        uints.set(2, &n(-5.0), &exact).unwrap();
        uints.set(3, &VecValue::Bool(false), &exact).unwrap();
        assert_eq!(uints.get(2).unwrap(), &n(4294967291.0));

        let mut numbers = Vector::new(VectorKind::Number, false, 4);
        numbers.set(0, &s("5"), &exact).unwrap();
        numbers.set(1, &s("NaN"), &exact).unwrap();
        numbers.set(2, &n(-5.0), &exact).unwrap();
        numbers.set(3, &VecValue::Bool(true), &exact).unwrap();
        assert!(matches!(numbers.get(1), Ok(VecValue::Number(x)) if x.is_nan()));
        assert_eq!(numbers.get(3).unwrap(), &n(1.0));
        numbers.set(0, &VecValue::Null, &exact).unwrap();
        assert_eq!(numbers.get(0).unwrap(), &n(0.0));
        numbers.set(0, &VecValue::Undefined, &exact).unwrap();
        assert!(matches!(numbers.get(0), Ok(VecValue::Number(x)) if x.is_nan()));

        let mut strings = Vector::new(VectorKind::String, false, 4);
        strings.set(0, &n(5.0), &exact).unwrap();
        strings.set(1, &n(f64::NAN), &exact).unwrap();
        strings.set(2, &s("actually imma string"), &exact).unwrap();
        strings.set(3, &VecValue::Bool(true), &exact).unwrap();
        assert_eq!(strings.get(0).unwrap(), &s("5"));
        assert_eq!(strings.get(1).unwrap(), &s("NaN"));
        assert_eq!(strings.get(3).unwrap(), &s("true"));
    }

    #[test]
    fn boolean_coercion_corpus() {
        let mut v = Vector::new(VectorKind::Boolean, false, 4);
        v.set(0, &n(1.0), &exact).unwrap();
        v.set(1, &n(f64::NAN), &exact).unwrap();
        v.set(2, &s("false"), &exact).unwrap();
        v.set(3, &VecValue::Bool(true), &exact).unwrap();
        assert_eq!(v.get(0).unwrap(), &VecValue::Bool(true));
        assert_eq!(v.get(1).unwrap(), &VecValue::Bool(false));
        assert_eq!(v.get(2).unwrap(), &VecValue::Bool(true)); // non-empty string
    }

    #[test]
    fn object_and_custom_coercion() {
        let mut objs = Vector::new(VectorKind::Object, false, 2);
        assert_eq!(objs.default_value(), VecValue::Null);
        objs.set(0, &obj("LegacyClass"), &exact).unwrap();
        objs.set(1, &VecValue::Undefined, &exact).unwrap();
        assert_eq!(objs.get(1).unwrap(), &VecValue::Null);

        let mut typed = Vector::new(VectorKind::Custom("Superclass".into()), false, 2);
        typed.set(0, &obj("Superclass"), &hierarchy).unwrap();
        typed.set(1, &obj("Subclass"), &hierarchy).unwrap();
        typed.set(0, &VecValue::Null, &hierarchy).unwrap();
        assert_eq!(typed.get(0).unwrap(), &VecValue::Null);
        assert!(typed.set(0, &obj("Unrelated"), &hierarchy).is_err());
        assert!(typed.set(0, &n(5.0), &hierarchy).is_err());
    }

    #[test]
    fn nested_vector_coercion() {
        let inner = Vector::from_coerced_values(VectorKind::Int, false, vec![n(1.0), n(2.0)]);
        let mut outer = Vector::new(
            VectorKind::Vector(Box::new(VectorKind::Int)),
            false,
            1,
        );
        outer.set(0, &VecValue::Vector(Box::new(inner.clone())), &exact).unwrap();
        assert_eq!(outer.get(0).unwrap(), &VecValue::Vector(Box::new(inner)));
        let wrong = Vector::new(VectorKind::UInt, false, 1);
        assert!(outer
            .set(0, &VecValue::Vector(Box::new(wrong)), &exact)
            .is_err());
    }

    #[test]
    fn defaults_and_fixed() {
        let ints = Vector::new(VectorKind::Int, false, 3);
        assert_eq!(ints.get(2).unwrap(), &n(0.0));
        let objs = Vector::new(VectorKind::Object, true, 2);
        assert_eq!(objs.get(0).unwrap(), &VecValue::Null);
        let mut fixed = Vector::new(VectorKind::Int, true, 2);
        assert_eq!(fixed.push(&n(1.0), &exact), Err(VectorError::FixedLength));
        assert_eq!(fixed.pop(), Err(VectorError::FixedLength));
        assert_eq!(fixed.shift(), Err(VectorError::FixedLength));
        // pos == len on a fixed vector: no extension, out of bounds.
        assert_eq!(fixed.set(2, &n(9.0), &exact), Err(VectorError::IndexOutOfBounds { index: 2, length: 2 }));
        assert_eq!(fixed.get(2), Err(VectorError::IndexOutOfBounds { index: 2, length: 2 }));
        // splice ignores fixedness (bug compatibility)
        let removed = fixed.splice(0, 1, &[n(7.0)], &exact).unwrap();
        assert_eq!(removed, vec![n(0.0)]);
        assert_eq!(fixed.get(0).unwrap(), &n(7.0));
    }

    #[test]
    fn push_pop_shift_unshift() {
        let mut v = Vector::new(VectorKind::Number, false, 0);
        assert_eq!(v.push(&n(1.0), &exact).unwrap(), 1);
        v.push(&n(2.0), &exact).unwrap();
        assert_eq!(v.unshift(&n(0.0), &exact).unwrap(), 3);
        assert_eq!(v.pop().unwrap(), n(2.0));
        assert_eq!(v.shift().unwrap(), n(0.0));
        assert_eq!(v.length(), 1);
        let mut empty_nums = Vector::new(VectorKind::Number, false, 0);
        assert_eq!(empty_nums.pop().unwrap(), n(0.0));
        assert_eq!(empty_nums.shift().unwrap(), n(0.0));
        let mut empty_objs = Vector::new(VectorKind::Object, false, 0);
        assert_eq!(empty_objs.pop().unwrap(), VecValue::Undefined);
    }

    #[test]
    fn insert_and_remove_at() {
        let mut v = Vector::from_coerced_values(
            VectorKind::Number,
            false,
            vec![n(1.0), n(2.0), n(3.0)],
        );
        v.insert(1, &n(99.0), &exact).unwrap();
        assert_eq!(v.to_string(), "1,99,2,3");
        v.insert(-1, &n(50.0), &exact).unwrap(); // before last
        assert_eq!(v.to_string(), "1,99,2,50,3");
        v.insert(100, &n(4.0), &exact).unwrap(); // append
        assert_eq!(v.length(), 6);
        assert_eq!(v.remove_at(-1).unwrap(), n(4.0));
        assert_eq!(v.remove_at(-100).unwrap(), n(1.0)); // clamps to 0
        assert!(matches!(
            v.remove_at(100),
            Err(VectorError::IndexOutOfBounds { .. })
        ));
    }

    #[test]
    fn splice_semantics() {
        let mut v = Vector::from_coerced_values(
            VectorKind::Number,
            false,
            vec![n(1.0), n(2.0), n(3.0), n(4.0)],
        );
        let removed = v.splice(1, 2, &[n(9.0)], &exact).unwrap();
        assert_eq!(removed, vec![n(2.0), n(3.0)]);
        assert_eq!(v.to_string(), "1,9,4");
        // Negative delete_count: end counts from the end.
        let removed = v.splice(0, -1, &[], &exact).unwrap();
        assert_eq!(removed, vec![n(1.0), n(9.0)]);
        assert_eq!(v.to_string(), "4");
    }

    #[test]
    fn index_and_last_index_of() {
        let v = Vector::from_coerced_values(
            VectorKind::Number,
            false,
            vec![n(1.0), n(2.0), n(1.0), n(3.0)],
        );
        assert_eq!(v.index_of(&n(1.0), 0.0), 0);
        assert_eq!(v.index_of(&n(1.0), 1.0), 2);
        assert_eq!(v.index_of(&n(1.0), -1.0), -1);
        assert_eq!(v.index_of(&n(9.0), 0.0), -1);
        assert_eq!(v.last_index_of(&n(1.0), f64::NAN), 2);
        assert_eq!(v.last_index_of(&n(1.0), 1.0), 0);
        assert_eq!(v.last_index_of(&n(1.0), -1.0), 2); // from == len-1
        assert_eq!(v.last_index_of(&n(9.0), f64::NAN), -1);
    }

    #[test]
    fn slice_join_tostring_reverse_sort() {
        let v = Vector::from_coerced_values(
            VectorKind::Number,
            false,
            vec![n(3.0), n(1.0), n(2.0)],
        );
        assert_eq!(v.slice(1, 3).to_string(), "1,2");
        assert_eq!(v.slice(-2, 100).to_string(), "1,2");
        assert_eq!(v.join("-"), "3-1-2");
        assert_eq!(v.to_string(), "3,1,2");

        let mut r = v.clone();
        r.reverse();
        assert_eq!(r.to_string(), "2,1,3");

        let mut sorted = v.clone();
        sorted.sort(None, true, false, false);
        assert_eq!(sorted.to_string(), "1,2,3");
        let mut desc = v.clone();
        desc.sort(None, true, true, false);
        assert_eq!(desc.to_string(), "3,2,1");

        let mut strs = Vector::from_coerced_values(
            VectorKind::String,
            false,
            vec![s("b"), s("a")],
        );
        strs.sort(None, false, false, false);
        assert_eq!(strs.to_string(), "a,b");

        // UNIQUE_SORT discards when duplicates compare equal.
        let mut dup = Vector::from_coerced_values(
            VectorKind::Number,
            false,
            vec![n(2.0), n(1.0), n(1.0)],
        );
        dup.sort(None, true, false, true);
        assert_eq!(dup.to_string(), "2,1,1");
    }

    #[test]
    fn set_grows_by_one_only() {
        let mut v = Vector::new(VectorKind::Number, false, 2);
        v.set(2, &n(9.0), &exact).unwrap();
        assert_eq!(v.length(), 3);
        assert_eq!(v.get(2).unwrap(), &n(9.0));
        assert!(matches!(
            v.set(5, &n(9.0), &exact),
            Err(VectorError::IndexOutOfBounds { .. })
        ));
    }

    #[test]
    fn join_renders_null_and_concat() {
        let v = Vector::from_coerced_values(
            VectorKind::Star,
            false,
            vec![VecValue::Null, VecValue::Undefined, n(1.0)],
        );
        assert_eq!(v.join(","), "null,null,1");
        let a = Vector::from_coerced_values(VectorKind::Int, false, vec![n(1.0)]);
        let b = Vector::from_coerced_values(VectorKind::Int, false, vec![n(2.0)]);
        let c = Vector::from_coerced_values(VectorKind::UInt, false, vec![n(3.0)]);
        assert_eq!(a.concat(&[&b]).unwrap().to_string(), "1,2");
        assert!(a.concat(&[&c]).is_err());
    }
}
