// ---------------------------------------------------------------------------
// Values
// ---------------------------------------------------------------------------

/// An AVM2 dynamic value.
#[derive(Debug, Clone)]
pub enum Value {
    Undefined,
    Null,
    Bool(bool),
    Number(f64),
    String(Rc<str>),
    Object(ObjId),
}

/// Test convenience: structural equality (Number uses `==`, so NaN != NaN).
impl PartialEq for Value {
    fn eq(&self, other: &Self) -> bool {
        match (self, other) {
            (Value::Undefined, Value::Undefined) => true,
            (Value::Null, Value::Null) => true,
            (Value::Bool(a), Value::Bool(b)) => a == b,
            (Value::Number(a), Value::Number(b)) => a == b,
            (Value::String(a), Value::String(b)) => a == b,
            (Value::Object(a), Value::Object(b)) => a == b,
            _ => false,
        }
    }
}

fn fmt_number(n: f64) -> String {
    crate::avm2_number_format::number_to_string(n)
}

/// Compare two strings by UTF-16 code unit, matching AVM2 relational and
/// localeCompare ordering (non-BMP characters sort by their high surrogate).
pub(crate) fn compare_utf16(a: &str, b: &str) -> std::cmp::Ordering {
    let mut ai = a.encode_utf16();
    let mut bi = b.encode_utf16();
    loop {
        match (ai.next(), bi.next()) {
            (Some(x), Some(y)) => {
                if x != y {
                    return x.cmp(&y);
                }
            }
            (None, None) => return std::cmp::Ordering::Equal,
            (None, Some(_)) => return std::cmp::Ordering::Less,
            (Some(_), None) => return std::cmp::Ordering::Greater,
        }
    }
}

fn parse_number_str(s: &str) -> f64 {
    crate::avm2_number_parse::string_to_number(s)
}

/// Case-insensitive UTF-16 comparison used by Vector/Array sort option
/// `CASE_INSENSITIVE` (matches Ruffle's `str_cmp_ignore_case` for ASCII;
/// non-ASCII folds via simple lowercase mapping).
fn sort_cmp_ignore_case(a: &str, b: &str) -> Ordering {
    fn fold(u: u16) -> u16 {
        if (0x41..=0x5A).contains(&u) {
            u + 0x20
        } else if (0xC0..=0xD6).contains(&u) || (0xD8..=0xDE).contains(&u) {
            u + 0x20
        } else {
            u
        }
    }
    let mut ai = a.encode_utf16().map(fold);
    let mut bi = b.encode_utf16().map(fold);
    loop {
        match (ai.next(), bi.next()) {
            (Some(x), Some(y)) => {
                if x != y {
                    return x.cmp(&y);
                }
            }
            (None, None) => return Ordering::Equal,
            (None, Some(_)) => return Ordering::Less,
            (Some(_), None) => return Ordering::Greater,
        }
    }
}

/// Port of the avmplus QuickSort used by Ruffle for Array/Vector sort.
fn qsort_by<T, F>(slice: &mut [T], cmp: &mut F) -> Result<(), Avm2Error>
where
    F: FnMut(&T, &T) -> Result<Ordering, Avm2Error>,
{
    match slice {
        [] | [_] => return Ok(()),
        [a, b] => {
            if cmp(a, b)?.is_gt() {
                std::mem::swap(a, b);
            }
            return Ok(());
        }
        [a, b, c] => {
            if cmp(a, b)?.is_gt() {
                std::mem::swap(a, b);
            }
            if cmp(b, c)?.is_gt() {
                std::mem::swap(b, c);
                if cmp(a, b)?.is_gt() {
                    std::mem::swap(a, b);
                }
            }
            return Ok(());
        }
        _ => {}
    }
    slice.swap(0, slice.len() / 2);
    let mut left = 0usize;
    let mut right = slice.len();
    loop {
        loop {
            left += 1;
            if left >= slice.len() {
                break;
            }
            if cmp(&slice[left], &slice[0])?.is_gt() {
                break;
            }
        }
        loop {
            right -= 1;
            if right == 0 {
                break;
            }
            if cmp(&slice[right], &slice[0])?.is_lt() {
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
    qsort_by(fst, cmp)?;
    qsort_by(snd, cmp)
}

fn qsort_values<F>(slice: &mut [Value], cmp: &mut F) -> Result<(), Avm2Error>
where
    F: FnMut(&Value, &Value) -> Result<Ordering, Avm2Error>,
{
    qsort_by(slice, cmp)
}

/// Parse a string as an ECMAScript array index (`0 <= i < 2^32 - 1`).
/// Keys outside that range (including `"4294967295"` and `"01"`) are ordinary
/// string properties and do not affect `Array.length`.
fn array_index_from_key(name: &str) -> Option<usize> {
    if name.is_empty() || name.len() > 10 || !name.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    if name.len() > 1 && name.as_bytes()[0] == b'0' {
        return None;
    }
    let idx: u64 = name.parse().ok()?;
    if idx < u32::MAX as u64 {
        Some(idx as usize)
    } else {
        None
    }
}

fn to_int32(n: f64) -> i32 {
    if n.is_nan() || n.is_infinite() {
        return 0;
    }
    (n.trunc() as i64) as u32 as i32
}

fn to_uint32(n: f64) -> u32 {
    if n.is_nan() || n.is_infinite() {
        return 0;
    }
    (n.trunc() as i64) as u32
}

/// Internal representation of a null value whose static type is String.
/// AVM2 distinguishes this from an object-null during ToPrimitive proxy
/// dispatch even though both print as `null`.
const STRING_NULL_SENTINEL: &str = "\0RustFlash:StringNull";

fn string_null_value() -> Value {
    Value::String(Rc::from(STRING_NULL_SENTINEL))
}

fn is_string_null_string(s: &str) -> bool {
    s == STRING_NULL_SENTINEL
}

fn is_string_null_value(v: &Value) -> bool {
    matches!(v, Value::String(s) if is_string_null_string(s))
}

impl Value {
    pub fn as_number(&self) -> f64 {
        match self {
            Value::Number(n) => *n,
            Value::Bool(b) => f64::from(*b),
            Value::String(s) if is_string_null_string(s) => 0.0,
            Value::String(s) => parse_number_str(s),
            Value::Null => 0.0,
            Value::Undefined | Value::Object(_) => f64::NAN,
        }
    }

    pub fn as_int32(&self) -> i32 {
        match self {
            Value::Number(n) => to_int32(*n),
            Value::Bool(b) => i32::from(*b),
            Value::String(s) if is_string_null_string(s) => 0,
            Value::String(s) => to_int32(parse_number_str(s)),
            Value::Undefined | Value::Null | Value::Object(_) => 0,
        }
    }

    pub fn as_uint32(&self) -> u32 {
        match self {
            Value::Number(n) => to_uint32(*n),
            Value::Bool(b) => u32::from(*b),
            Value::String(s) if is_string_null_string(s) => 0,
            Value::String(s) => to_uint32(parse_number_str(s)),
            Value::Undefined | Value::Null | Value::Object(_) => 0,
        }
    }

    pub fn as_string(&self) -> String {
        match self {
            Value::String(s) if is_string_null_string(s) => "null".to_string(),
            Value::String(s) => s.to_string(),
            Value::Bool(b) => if *b { "true" } else { "false" }.to_string(),
            Value::Number(n) => fmt_number(*n),
            Value::Null => "null".to_string(),
            Value::Undefined => "undefined".to_string(),
            Value::Object(id) => format!("[object {}]", id.0),
        }
    }

    pub fn as_bool(&self) -> bool {
        match self {
            Value::Bool(b) => *b,
            Value::Number(n) => *n != 0.0 && !n.is_nan(),
            Value::String(s) if is_string_null_string(s) => false,
            Value::String(s) => !s.is_empty(),
            Value::Undefined | Value::Null => false,
            Value::Object(_) => true,
        }
    }

    /// Abstract equality (`==`): null/undefined unify, objects compare by
    /// reference, strings compare as strings, everything else numerically
    /// (numbers vs strings convert the string side).
    pub fn abstract_eq(a: &Value, b: &Value) -> bool {
        let a_nullish = matches!(a, Value::Null | Value::Undefined) || is_string_null_value(a);
        let b_nullish = matches!(b, Value::Null | Value::Undefined) || is_string_null_value(b);
        if a_nullish || b_nullish {
            return a_nullish && b_nullish;
        }
        match (a, b) {
            (Value::Undefined, Value::Undefined)
            | (Value::Null, Value::Null)
            | (Value::Undefined, Value::Null)
            | (Value::Null, Value::Undefined) => true,
            (Value::Object(x), Value::Object(y)) => x == y,
            (Value::Object(_), _) | (_, Value::Object(_)) => false,
            (Value::Null | Value::Undefined, _) | (_, Value::Null | Value::Undefined) => false,
            (Value::String(x), Value::String(y)) => x == y,
            (Value::Number(n), Value::String(s)) | (Value::String(s), Value::Number(n)) => {
                *n == parse_number_str(s)
            }
            _ => {
                let x = a.as_number();
                let y = b.as_number();
                x == y
            }
        }
    }

    /// Strict equality (`===`): the value kinds must match exactly.
    pub fn strict_eq(a: &Value, b: &Value) -> bool {
        match (a, b) {
            (Value::Undefined, Value::Undefined) => true,
            (Value::Null, Value::Null) => true,
            (Value::Bool(x), Value::Bool(y)) => x == y,
            (Value::Number(x), Value::Number(y)) => x == y,
            (Value::String(x), Value::String(y)) => x == y,
            (Value::Object(x), Value::Object(y)) => x == y,
            _ => false,
        }
    }

    /// `+`: string concatenation if either side is a string, else numeric.
    pub fn add(a: &Value, b: &Value) -> Value {
        if matches!(a, Value::String(_)) || matches!(b, Value::String(_)) {
            Value::String(Rc::from(format!("{}{}", a.as_string(), b.as_string())))
        } else {
            Value::Number(a.as_number() + b.as_number())
        }
    }

    pub fn sub(a: &Value, b: &Value) -> Value {
        Value::Number(a.as_number() - b.as_number())
    }

    pub fn mul(a: &Value, b: &Value) -> Value {
        Value::Number(a.as_number() * b.as_number())
    }

    pub fn div(a: &Value, b: &Value) -> Value {
        Value::Number(a.as_number() / b.as_number())
    }

    /// Remainder with the sign of the dividend (AS3 `%`); `x % 0` is NaN.
    pub fn rem(a: &Value, b: &Value) -> Value {
        Value::Number(a.as_number() % b.as_number())
    }

    pub fn neg(a: &Value) -> Value {
        Value::Number(-a.as_number())
    }

    pub fn not(a: &Value) -> Value {
        Value::Bool(!a.as_bool())
    }

    pub fn bit_and(a: &Value, b: &Value) -> Value {
        Value::Number(f64::from(a.as_int32() & b.as_int32()))
    }

    pub fn bit_or(a: &Value, b: &Value) -> Value {
        Value::Number(f64::from(a.as_int32() | b.as_int32()))
    }

    pub fn bit_xor(a: &Value, b: &Value) -> Value {
        Value::Number(f64::from(a.as_int32() ^ b.as_int32()))
    }

    /// Bitwise complement operates on int32 (result stays signed).
    pub fn bit_not(a: &Value) -> Value {
        Value::Number(f64::from(!a.as_int32()))
    }

    pub fn lshift(a: &Value, b: &Value) -> Value {
        Value::Number(f64::from((a.as_uint32() << (b.as_uint32() & 31)) as i32))
    }

    /// Signed right shift.
    pub fn rshift(a: &Value, b: &Value) -> Value {
        Value::Number(f64::from(a.as_int32() >> (b.as_uint32() & 31)))
    }

    pub fn urshift(a: &Value, b: &Value) -> Value {
        Value::Number(f64::from(a.as_uint32() >> (b.as_uint32() & 31)))
    }

    /// Relational comparison: strings compare lexicographically, everything
    /// else numerically. NaN yields `None` (relational ops are false).
    pub fn compare(a: &Value, b: &Value) -> Option<Ordering> {
        match (a, b) {
            (Value::String(x), Value::String(y)) => Some(compare_utf16(x, y)),
            _ => {
                let x = a.as_number();
                let y = b.as_number();
                if x.is_nan() || y.is_nan() {
                    None
                } else {
                    x.partial_cmp(&y)
                }
            }
        }
    }
}

