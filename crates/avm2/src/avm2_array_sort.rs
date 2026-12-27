//! Pure model of AS3 `Array.prototype.sort` / `sortOn`, ported
//! from Ruffle's `core/src/avm2/globals/array.rs`
//! (`parse_sort_args`, `sort`, `sort_on`, `sort_inner`, `qsort`,
//! `sort_postprocess` and the comparators).
//!
//! Pure Rust, no external crates, standalone testable with
//! `rustc --edition 2021 --test src/avm2_array_sort.rs`.
//!
//! The data model is [`SortValue`]; everything that touches AS3
//! semantics (string/number coercion, user comparator calls,
//! `sortOn` field reads, `{name, options}` field specs) goes
//! through the [`SortHost`] trait, which the VM layer implements.
//! [`sort`] / [`sort_on`] parse their `FunctionArgs`-equivalent
//! `&[SortArg]` themselves, including the #1034 `TypeError`s.
//!
//! Ported details worth noting:
//!
//! * `SortOptions` is a `u8` bitmask: `CASE_INSENSITIVE=1`,
//!   `DESCENDING=2`, `UNIQUE_SORT=4`, `RETURN_INDEXED_ARRAY=8`,
//!   `NUMERIC=16`. A numeric first argument is run through
//!   `ToInt32` and then truncated to its low byte, so `sort(272)`
//!   is numeric and `sort(256)` is the default string sort.
//! * A user comparator's return value is coerced with `ToInt32`
//!   on SWF < 13 and with `ToNumber` on SWF >= 13 (so `0.5` means
//!   "equal" on SWF 12 but "greater" on SWF 13).
//! * `NUMERIC` comparisons on SWF < 11 use the avmplus integer
//!   overflow path for integer pairs: `(a << 3) | 6` compared by
//!   wrapping subtraction. On SWF >= 11 NaN sorts last and two
//!   NaNs compare equal.
//! * `undefined` elements always sort last (both undefined compare
//!   equal); any `Equal` comparison marks a `UNIQUE_SORT`
//!   violation, which makes the call return [`SortResult::Zero`]
//!   and leave the array untouched.
//! * `RETURN_INDEXED_ARRAY` returns the original indices in
//!   sorted order and does not modify the array.
//! * The sort itself is a faithful port of avmplus's quicksort
//!   (`qsort`), so duplicate ordering matches Ruffle's.
//! * `sortOn` reads a missing field as `undefined` (Ruffle
//!   currently errors here; its own TODO says Flash treats it as
//!   undefined). Field lists also accept `{name, options}` objects
//!   via [`SortHost::field_spec`], which Ruffle's
//!   `extract_field_names` does not support.
//!
//! Approximations: string comparison is Rust byte order on the
//! host's `to_string` output (Ruffle compares UTF-16 code units);
//! case-insensitive comparison lowercases both strings first.

use std::cmp::Ordering;
use std::fmt;

/// `CASE_INSENSITIVE` sort option bit.
pub const CASE_INSENSITIVE: u8 = 1 << 0;
/// `DESCENDING` sort option bit.
pub const DESCENDING: u8 = 1 << 1;
/// `UNIQUE_SORT` sort option bit.
pub const UNIQUE_SORT: u8 = 1 << 2;
/// `RETURN_INDEXED_ARRAY` sort option bit.
pub const RETURN_INDEXED_ARRAY: u8 = 1 << 3;
/// `NUMERIC` sort option bit.
pub const NUMERIC: u8 = 1 << 4;

/// A `u8` bitmask of sort options, with Ruffle's truncation
/// behaviour on construction from numbers.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Default)]
pub struct SortOptions(u8);

impl SortOptions {
    pub fn empty() -> SortOptions {
        SortOptions(0)
    }

    /// Raw bits.
    pub fn bits(self) -> u8 {
        self.0
    }

    /// Whether `bit` (one of the module constants) is set.
    pub fn contains(self, bit: u8) -> bool {
        self.0 & bit != 0
    }

    /// Union of two option sets.
    pub fn union(self, other: SortOptions) -> SortOptions {
        SortOptions(self.0 | other.0)
    }

    /// Intersection of two option sets.
    pub fn intersect(self, other: SortOptions) -> SortOptions {
        SortOptions(self.0 & other.0)
    }

    /// `from_bits_truncate`: keep only the low byte.
    pub fn from_bits_truncate(bits: u8) -> SortOptions {
        SortOptions(bits)
    }

    /// From a number argument: `ToInt32` first, then truncate to
    /// the low byte (Ruffle's `as_i32() as u8`).
    pub fn from_number(value: f64) -> SortOptions {
        SortOptions(to_int32(value) as u8)
    }
}

/// ECMA-262 `ToInt32`.
fn to_int32(value: f64) -> i32 {
    if !value.is_finite() {
        return 0;
    }
    ((value.trunc() as i64).rem_euclid(1 << 32) as u32) as i32
}

/// ECMA-262 `ToUint32`.
fn to_uint32(value: f64) -> u32 {
    if !value.is_finite() {
        return 0;
    }
    (value.trunc() as i64).rem_euclid(1 << 32) as u32
}

/// A value an `Array` element can hold, for sorting purposes.
#[derive(Clone, Debug, PartialEq)]
pub enum SortValue {
    Number(f64),
    Bool(bool),
    Str(String),
    Null,
    Undefined,
    /// An object by host identity id.
    Object(u64),
    /// An array of values (for `sortOn` field/options lists).
    Array(Vec<SortValue>),
}

impl SortValue {
    /// The debug representation Ruffle's `as_debug_string` uses
    /// for #1034 messages: strings are quoted, objects print as
    /// `ClassName@00000000000`, everything else via `toString`.
    pub fn debug_string(&self) -> String {
        match self {
            SortValue::Str(s) => format!("\"{s}\""),
            SortValue::Object(id) => format!("Object@{id:011}"),
            SortValue::Array(_) => "Array@00000000000".to_string(),
            other => format_number_or_primitive(other),
        }
    }

    /// Whether the value is a number.
    pub fn is_number(&self) -> bool {
        matches!(self, SortValue::Number(_))
    }
}

fn format_number_or_primitive(value: &SortValue) -> String {
    match value {
        SortValue::Number(n) => format_number(*n),
        SortValue::Bool(true) => "true".to_string(),
        SortValue::Bool(false) => "false".to_string(),
        SortValue::Null => "null".to_string(),
        SortValue::Undefined => "undefined".to_string(),
        _ => String::new(),
    }
}

fn format_number(n: f64) -> String {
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
    format!("{n}")
}

/// Error raised while parsing or running a sort.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SortError {
    /// TypeError #1034, with the Ruffle debug formatting of the
    /// offending value.
    TypeCoercion {
        debug: String,
        target: &'static str,
    },
    /// The host failed a coercion, call, or property read.
    Host(String),
}

impl SortError {
    fn type_coercion(value: &SortValue, target: &'static str) -> SortError {
        SortError::TypeCoercion {
            debug: value.debug_string(),
            target,
        }
    }
}

impl fmt::Display for SortError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            SortError::TypeCoercion { debug, target } => write!(
                f,
                "TypeError: Error #1034: Type Coercion failed: cannot convert {debug} to {target}."
            ),
            SortError::Host(message) => write!(f, "{message}"),
        }
    }
}

impl std::error::Error for SortError {}

/// Host services the sort needs from the AS3 runtime.
pub trait SortHost {
    /// AS3 `toString` coercion of a value.
    fn to_string(&mut self, value: &SortValue) -> Result<String, SortError>;
    /// AS3 `ToNumber` coercion of a value; must fail with
    /// [`SortError::TypeCoercion`] to `"Number"` when the value
    /// cannot be converted (e.g. an object without a numeric
    /// `valueOf`).
    fn to_number(&mut self, value: &SortValue) -> Result<f64, SortError>;
    /// Read a named field of an element (`sortOn`); missing fields
    /// and non-object elements yield `SortValue::Undefined`.
    fn get_property(&mut self, value: &SortValue, field: &str) -> Result<SortValue, SortError>;
    /// Invoke the user comparator with `(a, b)` and return its raw
    /// result; only called when a comparator was supplied.
    fn call_compare(&mut self, a: &SortValue, b: &SortValue) -> Result<SortValue, SortError>;
    /// If `value` is an object usable as a `sortOn` field spec
    /// (`{name, options}`), return it; otherwise `None`.
    fn field_spec(&mut self, value: &SortValue) -> Result<Option<FieldSpec>, SortError> {
        let _ = value;
        Ok(None)
    }
}

/// One `sortOn` field: a name plus an optional per-field options
/// override (from the `{name, options}` object form).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FieldSpec {
    pub name: String,
    pub options: Option<SortOptions>,
}

/// One argument to `sort` / `sortOn`, in `FunctionArgs` terms.
/// `Function` marks a callable comparator (its identity is
/// irrelevant to parsing; the host invokes it).
#[derive(Clone, Debug, PartialEq)]
pub enum SortArg {
    Missing,
    Function,
    Value(SortValue),
}

impl SortArg {
    fn as_value(&self) -> Option<&SortValue> {
        match self {
            SortArg::Value(value) => Some(value),
            _ => None,
        }
    }
}

/// The parsed form of `sort`'s arguments.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SortPlan {
    /// Whether a user comparator was supplied.
    pub use_comparator: bool,
    pub options: SortOptions,
}

/// Parse `sort`'s arguments exactly like Ruffle's
/// `parse_sort_args`: no coercion of anything except numeric
/// options (via `ToInt32` then low-byte truncation), extra
/// arguments ignored.
pub fn parse_sort_args(args: &[SortArg]) -> Result<SortPlan, SortError> {
    let Some(first) = args.first() else {
        return Ok(SortPlan {
            use_comparator: false,
            options: SortOptions::empty(),
        });
    };
    match first {
        SortArg::Missing => Ok(SortPlan {
            use_comparator: false,
            options: SortOptions::empty(),
        }),
        SortArg::Value(value) if value.is_number() => {
            let SortValue::Number(number) = value else {
                unreachable!()
            };
            Ok(SortPlan {
                use_comparator: false,
                options: SortOptions::from_number(*number),
            })
        }
        SortArg::Function => {
            let options = match args.get(1) {
                None | Some(SortArg::Missing) => SortOptions::empty(),
                Some(SortArg::Value(value)) if value.is_number() => {
                    let SortValue::Number(number) = value else {
                        unreachable!()
                    };
                    SortOptions::from_number(*number)
                }
                Some(SortArg::Value(value)) => {
                    return Err(SortError::type_coercion(value, "Number"));
                }
                Some(SortArg::Function) => {
                    return Err(SortError::type_coercion(&SortValue::Object(0), "Number"));
                }
            };
            Ok(SortPlan {
                use_comparator: true,
                options,
            })
        }
        SortArg::Value(value) => Err(SortError::type_coercion(value, "Function")),
    }
}

/// The outcome of a sort, mirroring `sort_postprocess`: the array
/// was sorted in place, an index array was produced, or `0` was
/// returned because a `UNIQUE_SORT` violation occurred.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SortResult {
    Sorted,
    Indices(Vec<usize>),
    Zero,
}

/// Sort `values` in place according to `args` (see
/// [`parse_sort_args`]) and the SWF version.
pub fn sort<H: SortHost>(
    values: &mut Vec<SortValue>,
    args: &[SortArg],
    host: &mut H,
    swf_version: u8,
) -> Result<SortResult, SortError> {
    let plan = parse_sort_args(args)?;
    let mut indexed: Vec<(usize, SortValue)> = values
        .iter()
        .enumerate()
        .map(|(i, v)| (i, v.clone()))
        .collect();
    let unique_satisfied = if plan.use_comparator {
        sort_inner(&mut indexed, plan.options, &mut |a, b| {
            let order = host.call_compare(a, b)?;
            if swf_version < 13 {
                Ok(to_int32(host.to_number(&order)?).cmp(&0))
            } else {
                let order = host.to_number(&order)?;
                if order > 0.0 {
                    Ok(Ordering::Greater)
                } else if order < 0.0 {
                    Ok(Ordering::Less)
                } else {
                    Ok(Ordering::Equal)
                }
            }
        })?
    } else if plan.options.contains(NUMERIC) {
        sort_inner(&mut indexed, plan.options, &mut |a, b| {
            compare_numeric(host, a, b, swf_version)
        })?
    } else if plan.options.contains(CASE_INSENSITIVE) {
        sort_inner(&mut indexed, plan.options, &mut |a, b| {
            compare_string(host, a, b, true)
        })?
    } else {
        sort_inner(&mut indexed, plan.options, &mut |a, b| {
            compare_string(host, a, b, false)
        })?
    };
    sort_postprocess(values, plan.options, unique_satisfied, indexed)
}

fn sort_postprocess(
    values: &mut Vec<SortValue>,
    options: SortOptions,
    unique_satisfied: bool,
    indexed: Vec<(usize, SortValue)>,
) -> Result<SortResult, SortError> {
    if !unique_satisfied {
        return Ok(SortResult::Zero);
    }
    if options.contains(RETURN_INDEXED_ARRAY) {
        return Ok(SortResult::Indices(
            indexed.into_iter().map(|(i, _)| i).collect(),
        ));
    }
    let mut reordered = Vec::with_capacity(indexed.len());
    for (src, value) in indexed {
        // Preserve the original slot when it exists (holes in the
        // input stay holes); otherwise keep the value unless it is
        // `undefined`.
        if let Some(old) = values.get(src) {
            reordered.push(old.clone());
        } else if !matches!(value, SortValue::Undefined) {
            reordered.push(value);
        }
    }
    *values = reordered;
    Ok(SortResult::Sorted)
}

fn sort_inner<C>(
    values: &mut Vec<(usize, SortValue)>,
    options: SortOptions,
    sort_func: &mut C,
) -> Result<bool, SortError>
where
    C: FnMut(&SortValue, &SortValue) -> Result<Ordering, SortError>,
{
    let mut unique_sort_satisfied = true;
    qsort(values, &mut |(_, a), (_, b)| {
        if matches!(a, SortValue::Undefined) && matches!(b, SortValue::Undefined) {
            unique_sort_satisfied = false;
            return Ok(Ordering::Equal);
        }
        if matches!(a, SortValue::Undefined) {
            return Ok(Ordering::Greater);
        }
        if matches!(b, SortValue::Undefined) {
            return Ok(Ordering::Less);
        }
        sort_func(a, b).map(|cmp| {
            if cmp == Ordering::Equal {
                unique_sort_satisfied = false;
                Ordering::Equal
            } else if options.contains(DESCENDING) {
                cmp.reverse()
            } else {
                cmp
            }
        })
    })?;
    Ok(!options.contains(UNIQUE_SORT) || unique_sort_satisfied)
}

/// Port of avmplus's quicksort (Ruffle's `qsort`): middle pivot,
/// two-ended partition, recursion into the smaller partition
/// first. Not stable, by design.
fn qsort<T>(slice: &mut [T], cmp: &mut impl FnMut(&T, &T) -> Result<Ordering, SortError>) -> Result<(), SortError> {
    match slice {
        [] | [_] => return Ok(()),
        [a, b] => {
            if cmp(a, b)?.is_gt() {
                slice.swap(0, 1);
            }
            return Ok(());
        }
        [_, _, _] => {
            if cmp(&slice[0], &slice[1])?.is_gt() {
                slice.swap(0, 1);
            }
            if cmp(&slice[1], &slice[2])?.is_gt() {
                slice.swap(1, 2);
                if cmp(&slice[0], &slice[1])?.is_gt() {
                    slice.swap(0, 1);
                }
            }
            return Ok(());
        }
        _ => (),
    }

    slice.swap(0, slice.len() / 2);

    let mut left = 0usize;
    let mut right = slice.len();
    loop {
        loop {
            left += 1;
            if left >= slice.len() || cmp(&slice[left], &slice[0])?.is_gt() {
                break;
            }
        }
        loop {
            right -= 1;
            if right == 0 || cmp(&slice[right], &slice[0])?.is_lt() {
                break;
            }
        }
        if right < left {
            break;
        }
        slice.swap(left, right);
    }

    slice.swap(0, right);

    let (mut fst, mut snd) = slice.split_at_mut(left);
    fst = &mut fst[..right];
    if fst.len() >= snd.len() {
        std::mem::swap(&mut fst, &mut snd);
    }
    qsort(fst, cmp)?;
    qsort(snd, cmp)
}

fn compare_string<H: SortHost>(
    host: &mut H,
    a: &SortValue,
    b: &SortValue,
    case_insensitive: bool,
) -> Result<Ordering, SortError> {
    let string_a = host.to_string(a)?;
    let string_b = host.to_string(b)?;
    Ok(if case_insensitive {
        string_a.to_lowercase().cmp(&string_b.to_lowercase())
    } else {
        string_a.cmp(&string_b)
    })
}

/// Numeric comparison. On SWF < 11, integer pairs use the avmplus
/// overflow path (`(a << 3) | 6` compared by wrapping subtraction);
/// otherwise both values are coerced with `ToNumber` and NaN sorts
/// last (two NaNs compare equal).
fn compare_numeric<H: SortHost>(
    host: &mut H,
    a: &SortValue,
    b: &SortValue,
    swf_version: u8,
) -> Result<Ordering, SortError> {
    if swf_version < 11 {
        if let (SortValue::Number(a), SortValue::Number(b)) = (a, b) {
            if let (Some(a), Some(b)) = (as_integer(*a), as_integer(*b)) {
                let a_tagged = a.wrapping_shl(3) | 6;
                let b_tagged = b.wrapping_shl(3) | 6;
                return Ok(a_tagged.wrapping_sub(b_tagged).cmp(&0));
            }
        }
    }
    let num_a = host.to_number(a)?;
    let num_b = host.to_number(b)?;
    if num_a.is_nan() && num_b.is_nan() {
        Ok(Ordering::Equal)
    } else if num_a.is_nan() {
        Ok(Ordering::Greater)
    } else if num_b.is_nan() {
        Ok(Ordering::Less)
    } else {
        Ok(num_a.partial_cmp(&num_b).unwrap_or(Ordering::Equal))
    }
}

/// The i32 value when `n` is an integral f64 in i32 range.
fn as_integer(n: f64) -> Option<i32> {
    if n.is_finite() && n.fract() == 0.0 && (i32::MIN as f64..=i32::MAX as f64).contains(&n) {
        Some(n as i32)
    } else {
        None
    }
}

/// Parse `sortOn`'s field argument into field specs. A string is
/// one field; an array's elements are strings (coerced via
/// `to_string`) or `{name, options}` objects (via
/// [`SortHost::field_spec`]); anything else yields no fields.
fn extract_field_names<H: SortHost>(
    host: &mut H,
    arg: Option<&SortArg>,
) -> Result<Vec<FieldSpec>, SortError> {
    let Some(value) = arg.and_then(SortArg::as_value) else {
        return Ok(Vec::new());
    };
    match value {
        SortValue::Str(name) => Ok(vec![FieldSpec {
            name: name.clone(),
            options: None,
        }]),
        SortValue::Array(elements) => {
            let mut out = Vec::with_capacity(elements.len());
            for element in elements {
                if let Some(spec) = host.field_spec(element)? {
                    out.push(spec);
                } else {
                    out.push(FieldSpec {
                        name: host.to_string(element)?,
                        options: None,
                    });
                }
            }
            Ok(out)
        }
        other => Ok(vec![FieldSpec {
            name: host.to_string(other)?,
            options: None,
        }]),
    }
}

/// Parse `sortOn`'s options argument: a single value, or an array
/// of values, each coerced with `ToUint32` and truncated to the
/// low byte. A missing argument yields one empty option set.
fn extract_sort_options<H: SortHost>(
    host: &mut H,
    arg: Option<&SortArg>,
) -> Result<Vec<SortOptions>, SortError> {
    let Some(value) = arg.and_then(SortArg::as_value) else {
        return Ok(vec![SortOptions::empty()]);
    };
    let values: Vec<&SortValue> = match value {
        SortValue::Array(elements) => elements.iter().collect(),
        other => vec![other],
    };
    values
        .into_iter()
        .map(|value| {
            Ok(SortOptions::from_bits_truncate(
                to_uint32(host.to_number(value)?) as u8,
            ))
        })
        .collect()
}

/// Sort `values` in place according to `sortOn`'s arguments:
/// `field_arg` and `options_arg` (see the module docs). Only the
/// first options entry's `UNIQUE_SORT` / `RETURN_INDEXED_ARRAY`
/// bits drive the post-processing; each field compares with its
/// own options.
pub fn sort_on<H: SortHost>(
    values: &mut Vec<SortValue>,
    field_arg: Option<&SortArg>,
    options_arg: Option<&SortArg>,
    host: &mut H,
    swf_version: u8,
) -> Result<SortResult, SortError> {
    let fields = extract_field_names(host, field_arg)?;
    let mut options = extract_sort_options(host, options_arg)?;

    let first_option = options
        .first()
        .copied()
        .unwrap_or_else(SortOptions::empty)
        .intersect(SortOptions::from_bits_truncate(UNIQUE_SORT | RETURN_INDEXED_ARRAY));

    if options.len() < fields.len() {
        let fill = options.last().copied().unwrap_or_else(SortOptions::empty);
        options.resize(fields.len(), fill);
    }

    let mut indexed: Vec<(usize, SortValue)> = values
        .iter()
        .enumerate()
        .map(|(i, v)| (i, v.clone()))
        .collect();

    let unique_satisfied = sort_inner(&mut indexed, first_option, &mut |a, b| {
        for (index, field) in fields.iter().enumerate() {
            let field_options = field.options.unwrap_or(options[index]);
            let a_field = host.get_property(a, &field.name)?;
            let b_field = host.get_property(b, &field.name)?;
            let ord = if field_options.contains(NUMERIC) {
                compare_numeric(host, &a_field, &b_field, swf_version)?
            } else if field_options.contains(CASE_INSENSITIVE) {
                compare_string(host, &a_field, &b_field, true)?
            } else {
                compare_string(host, &a_field, &b_field, false)?
            };
            if ord != Ordering::Equal {
                return Ok(if field_options.contains(DESCENDING) {
                    ord.reverse()
                } else {
                    ord
                });
            }
        }
        Ok(Ordering::Equal)
    })?;

    sort_postprocess(values, first_option, unique_satisfied, indexed)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    fn num(n: f64) -> SortValue {
        SortValue::Number(n)
    }
    fn s(text: &str) -> SortValue {
        SortValue::Str(text.to_string())
    }
    fn arg(value: SortValue) -> SortArg {
        SortArg::Value(value)
    }

    struct TestHost {
        props: HashMap<(u64, String), SortValue>,
        compare: Option<fn(&SortValue, &SortValue) -> SortValue>,
    }

    impl TestHost {
        fn new() -> TestHost {
            TestHost {
                props: HashMap::new(),
                compare: None,
            }
        }
        fn with_prop(mut self, id: u64, field: &str, value: SortValue) -> TestHost {
            self.props.insert((id, field.to_string()), value);
            self
        }
    }

    impl SortHost for TestHost {
        fn to_string(&mut self, value: &SortValue) -> Result<String, SortError> {
            Ok(match value {
                SortValue::Number(n) => format_number(*n),
                SortValue::Bool(true) => "true".to_string(),
                SortValue::Bool(false) => "false".to_string(),
                SortValue::Null => "null".to_string(),
                SortValue::Undefined => "undefined".to_string(),
                SortValue::Str(text) => text.clone(),
                SortValue::Object(id) => format!("[object #{id}]"),
                SortValue::Array(elements) => {
                    let mut parts = Vec::new();
                    for element in elements {
                        parts.push(match element {
                            SortValue::Null | SortValue::Undefined => String::new(),
                            other => self.to_string(other)?,
                        });
                    }
                    parts.join(",")
                }
            })
        }

        fn to_number(&mut self, value: &SortValue) -> Result<f64, SortError> {
            match value {
                SortValue::Number(n) => Ok(*n),
                SortValue::Bool(true) => Ok(1.0),
                SortValue::Bool(false) => Ok(0.0),
                SortValue::Null => Ok(0.0),
                SortValue::Undefined => Ok(f64::NAN),
                SortValue::Str(text) => Ok(text.trim().parse::<f64>().unwrap_or(f64::NAN)),
                other => Err(SortError::type_coercion(other, "Number")),
            }
        }

        fn get_property(&mut self, value: &SortValue, field: &str) -> Result<SortValue, SortError> {
            if let SortValue::Object(id) = value {
                Ok(self
                    .props
                    .get(&(*id, field.to_string()))
                    .cloned()
                    .unwrap_or(SortValue::Undefined))
            } else {
                Ok(SortValue::Undefined)
            }
        }

        fn call_compare(&mut self, a: &SortValue, b: &SortValue) -> Result<SortValue, SortError> {
            let Some(compare) = self.compare else {
                return Err(SortError::Host("no comparator installed".to_string()));
            };
            Ok(compare(a, b))
        }

        fn field_spec(
            &mut self,
            value: &SortValue,
        ) -> Result<Option<FieldSpec>, SortError> {
            // Test objects encode a field spec as Object(id) whose
            // `name` property is a string and optional `options`
            // property is a number.
            if let SortValue::Object(id) = value {
                if let Some(SortValue::Str(name)) =
                    self.props.get(&(*id, "name".to_string()))
                {
                    let options = match self.props.get(&(*id, "options".to_string())) {
                        Some(SortValue::Number(n)) => {
                            Some(SortOptions::from_bits_truncate(to_uint32(*n) as u8))
                        }
                        _ => None,
                    };
                    return Ok(Some(FieldSpec {
                        name: name.clone(),
                        options,
                    }));
                }
            }
            Ok(None)
        }
    }

    #[test]
    fn default_string_sort() {
        let mut values = vec![num(3.0), num(20.0), num(1.0), num(10.0)];
        let mut host = TestHost::new();
        assert_eq!(sort(&mut values, &[], &mut host, 13).unwrap(), SortResult::Sorted);
        assert_eq!(values, vec![num(1.0), num(10.0), num(20.0), num(3.0)]);
    }

    #[test]
    fn numeric_option_and_truncation() {
        let mut values = vec![num(3.0), num(20.0), num(1.0), num(10.0)];
        let mut host = TestHost::new();
        sort(&mut values, &[arg(num(16.0))], &mut host, 13).unwrap();
        assert_eq!(values, vec![num(1.0), num(3.0), num(10.0), num(20.0)]);
        // 272 truncates to 16 (numeric); 256 truncates to 0.
        let mut values = vec![num(3.0), num(20.0), num(1.0), num(10.0)];
        sort(&mut values, &[arg(num(272.0))], &mut host, 13).unwrap();
        assert_eq!(values, vec![num(1.0), num(3.0), num(10.0), num(20.0)]);
        let mut values = vec![num(3.0), num(20.0), num(1.0), num(10.0)];
        sort(&mut values, &[arg(num(256.0))], &mut host, 13).unwrap();
        assert_eq!(values, vec![num(1.0), num(10.0), num(20.0), num(3.0)]);
        // Descending numeric.
        let mut values = vec![num(3.0), num(20.0), num(1.0), num(10.0)];
        sort(&mut values, &[arg(num(18.0))], &mut host, 13).unwrap();
        assert_eq!(values, vec![num(20.0), num(10.0), num(3.0), num(1.0)]);
    }

    #[test]
    fn case_insensitive_sort() {
        let mut values = vec![s("b"), s("A"), s("c"), s("B")];
        let mut host = TestHost::new();
        sort(&mut values, &[arg(num(1.0))], &mut host, 13).unwrap();
        assert_eq!(values, vec![s("A"), s("B"), s("b"), s("c")]);
        // Case-sensitive default: uppercase before lowercase.
        let mut values = vec![s("b"), s("A"), s("c"), s("B")];
        sort(&mut values, &[], &mut host, 13).unwrap();
        assert_eq!(values, vec![s("A"), s("B"), s("b"), s("c")]);
    }

    #[test]
    fn unique_sort_returns_zero_and_keeps_array() {
        let mut values = vec![num(3.0), num(1.0), num(3.0)];
        let mut host = TestHost::new();
        assert_eq!(
            sort(&mut values, &[arg(num(4.0))], &mut host, 13).unwrap(),
            SortResult::Zero
        );
        assert_eq!(values, vec![num(3.0), num(1.0), num(3.0)]);
        // Distinct values with UNIQUE_SORT sort normally.
        let mut values = vec![num(3.0), num(1.0)];
        assert_eq!(
            sort(&mut values, &[arg(num(4.0))], &mut host, 13).unwrap(),
            SortResult::Sorted
        );
        assert_eq!(values, vec![num(1.0), num(3.0)]);
    }

    #[test]
    fn return_indexed_array_leaves_array_untouched() {
        let mut values = vec![num(3.0), num(20.0), num(1.0), num(10.0)];
        let mut host = TestHost::new();
        assert_eq!(
            sort(&mut values, &[arg(num(8.0))], &mut host, 13).unwrap(),
            SortResult::Indices(vec![2, 3, 1, 0])
        );
        assert_eq!(values, vec![num(3.0), num(20.0), num(1.0), num(10.0)]);
        // -1: every bit set -> descending + numeric + indexed.
        let mut values = vec![num(3.0), num(20.0), num(1.0), num(10.0)];
        assert_eq!(
            sort(&mut values, &[arg(num(-1.0))], &mut host, 13).unwrap(),
            SortResult::Indices(vec![1, 3, 0, 2])
        );
        assert_eq!(values, vec![num(3.0), num(20.0), num(1.0), num(10.0)]);
    }

    #[test]
    fn undefined_sorts_last() {
        let mut values = vec![SortValue::Undefined, num(2.0), num(1.0)];
        let mut host = TestHost::new();
        sort(&mut values, &[arg(num(16.0))], &mut host, 13).unwrap();
        assert_eq!(values, vec![num(1.0), num(2.0), SortValue::Undefined]);
    }

    #[test]
    fn numeric_nan_sorts_last_on_swf11_plus() {
        let mut values = vec![num(f64::NAN), num(2.0), num(f64::NAN), num(1.0)];
        let mut host = TestHost::new();
        sort(&mut values, &[arg(num(16.0))], &mut host, 11).unwrap();
        assert_eq!(&values[..2], &[num(1.0), num(2.0)]);
        assert!(matches!(&values[2], SortValue::Number(n) if n.is_nan()));
        assert!(matches!(&values[3], SortValue::Number(n) if n.is_nan()));
    }

    #[test]
    fn swf10_integer_overflow_path() {
        // (i32::MAX << 3) | 6 wraps negative, so MAX sorts before
        // MIN on SWF < 11; on SWF >= 11 the plain order applies.
        let mut values = vec![num(i32::MAX as f64), num(i32::MIN as f64)];
        let mut host = TestHost::new();
        sort(&mut values, &[arg(num(16.0))], &mut host, 10).unwrap();
        assert_eq!(values, vec![num(i32::MAX as f64), num(i32::MIN as f64)]);
        let mut values = vec![num(i32::MAX as f64), num(i32::MIN as f64)];
        sort(&mut values, &[arg(num(16.0))], &mut host, 11).unwrap();
        assert_eq!(values, vec![num(i32::MIN as f64), num(i32::MAX as f64)]);
    }

    #[test]
    fn parse_sort_args_errors() {
        assert_eq!(
            parse_sort_args(&[arg(s("16"))]),
            Err(SortError::TypeCoercion {
                debug: "\"16\"".to_string(),
                target: "Function",
            })
        );
        assert_eq!(
            parse_sort_args(&[arg(SortValue::Undefined)]),
            Err(SortError::TypeCoercion {
                debug: "undefined".to_string(),
                target: "Function",
            })
        );
        assert_eq!(
            parse_sort_args(&[SortArg::Function, arg(s("2"))]),
            Err(SortError::TypeCoercion {
                debug: "\"2\"".to_string(),
                target: "Number",
            })
        );
        assert_eq!(
            parse_sort_args(&[SortArg::Function, arg(num(2.0))]),
            Ok(SortPlan {
                use_comparator: true,
                options: SortOptions(DESCENDING),
            })
        );
        assert_eq!(
            parse_sort_args(&[arg(num(16.0)), arg(num(2.0))]),
            Ok(SortPlan {
                use_comparator: false,
                options: SortOptions(NUMERIC),
            })
        );
        // Extra arguments are ignored.
        assert_eq!(
            parse_sort_args(&[arg(num(16.0)), arg(num(2.0)), arg(s("extra"))]),
            Ok(SortPlan {
                use_comparator: false,
                options: SortOptions(NUMERIC),
            })
        );
    }

    #[test]
    fn comparator_return_coercion_differs_by_version() {
        // Comparator always returns 0.5: ToInt32 -> 0 (equal) on
        // SWF 12, but > 0 (greater) on SWF 13.
        fn half(_a: &SortValue, _b: &SortValue) -> SortValue {
            num(0.5)
        }
        let mut host = TestHost::new();
        host.compare = Some(half);
        let mut values = vec![num(1.0), num(2.0)];
        sort(&mut values, &[SortArg::Function], &mut host, 12).unwrap();
        assert_eq!(values, vec![num(1.0), num(2.0)]); // equal: no swap
        let mut values = vec![num(1.0), num(2.0)];
        sort(&mut values, &[SortArg::Function], &mut host, 13).unwrap();
        assert_eq!(values, vec![num(2.0), num(1.0)]); // greater: swap
    }

    #[test]
    fn sort_on_numeric_and_return_indexed() {
        let mut host = TestHost::new()
            .with_prop(1, "numprop", num(3.0))
            .with_prop(2, "numprop", num(1.0))
            .with_prop(3, "numprop", num(2.0));
        let mut values = vec![SortValue::Object(1), SortValue::Object(2), SortValue::Object(3)];
        assert_eq!(
            sort_on(&mut values, Some(&arg(s("numprop"))), Some(&arg(num(16.0))), &mut host, 13)
                .unwrap(),
            SortResult::Sorted
        );
        assert_eq!(values, vec![SortValue::Object(2), SortValue::Object(3), SortValue::Object(1)]);
        // Per-field options array: first entry drives
        // RETURN_INDEXED_ARRAY, second is descending for strprop.
        let mut host = TestHost::new()
            .with_prop(1, "numprop", num(3.0))
            .with_prop(1, "strprop", s("b"))
            .with_prop(2, "numprop", num(1.0))
            .with_prop(2, "strprop", s("a"))
            .with_prop(3, "numprop", num(2.0))
            .with_prop(3, "strprop", s("c"));
        let mut values = vec![SortValue::Object(1), SortValue::Object(2), SortValue::Object(3)];
        assert_eq!(
            sort_on(
                &mut values,
                Some(&arg(SortValue::Array(vec![s("numprop"), s("strprop")]))),
                Some(&arg(SortValue::Array(vec![num(8.0), num(2.0)]))),
                &mut host,
                13,
            )
            .unwrap(),
            SortResult::Indices(vec![1, 2, 0])
        );
        assert_eq!(values, vec![SortValue::Object(1), SortValue::Object(2), SortValue::Object(3)]);
    }

    #[test]
    fn sort_on_field_spec_object_form() {
        // Field given as {name: "numprop", options: NUMERIC} via
        // the host's field_spec.
        let mut host = TestHost::new()
            .with_prop(10, "name", s("numprop"))
            .with_prop(10, "options", num(16.0))
            .with_prop(1, "numprop", num(3.0))
            .with_prop(2, "numprop", num(1.0));
        let mut values = vec![SortValue::Object(1), SortValue::Object(2)];
        assert_eq!(
            sort_on(
                &mut values,
                Some(&arg(SortValue::Array(vec![SortValue::Object(10)]))),
                None,
                &mut host,
                13,
            )
            .unwrap(),
            SortResult::Sorted
        );
        assert_eq!(values, vec![SortValue::Object(2), SortValue::Object(1)]);
    }
}
