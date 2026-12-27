//! Pure, VM-agnostic model of AS3 `flash.utils.Dictionary`.
//!
//! Pure Rust, no external crates, standalone testable with
//! `rustc --edition 2021 --test src/avm2_dictionary.rs`.
//! (This file is intentionally not wired into the crate; once a
//! `[[test]]` entry or `mod` declaration is added, the same tests
//! run under `cargo test avm2_dictionary`.)
//!
//! Key identity rules, following the task spec and the Ruffle
//! `dictionary_*` corpus where they agree:
//!
//! * Object keys are identified by identity only: two
//!   [`DictKey::Object`] keys match when their ids are equal, and
//!   an object key never collides with the string produced by its
//!   `toString`.
//! * Primitive keys keep their kind: a string `"1"`, a number `1`,
//!   a boolean, `null` and `undefined` are distinct keys. (Real
//!   Flash coerces primitive keys through `toString`, so `d[13]`
//!   and `d["13"]` collide there; this model deliberately keeps
//!   them apart — use [`DictKey::to_string_key`] when the VM wants
//!   the Flash string-coercion behaviour.)
//! * All numeric kinds normalise to a single f64 key: `int` 1,
//!   `uint` 1 and `Number` 1.0 are the same key, `-0.0` equals
//!   `0.0`, and every NaN canonicalises to one key (so `d[NaN]`
//!   matches itself, unlike `===`).
//!
//! Entries are kept in insertion order. Re-setting an existing
//! key replaces its value without moving it; deleting and
//! re-inserting moves the key to the end. `for..in` enumerates
//! keys and `for each..in` enumerates values, both in insertion
//! order (Flash/Ruffle use unspecified hash-bucket order).
//!
//! `weakKeys` is stored as a flag only; weak-reference garbage
//! collection is the host runtime's job.
//!
//! Adapter note: map a VM `Value` into a key by its kind —
//! objects (including QName and String instances, which are
//! objects) become [`DictKey::object`] with the VM's object id
//! (e.g. an `ObjId` as `u64` or a tagged-Value handle), `int`
//! becomes [`DictKey::number`] with `i32 as f64`, `uint` with
//! `u32 as f64`, `Number` as-is, strings [`DictKey::string`],
//! booleans [`DictKey::bool`], and `null` / `undefined` the
//! corresponding unit variants.

use std::collections::hash_map::DefaultHasher;
use std::hash::{Hash, Hasher};

/// The canonical NaN bit pattern used for every NaN key.
const CANONICAL_NAN_BITS: u64 = 0x7FF8_0000_0000_0000;

/// A `Dictionary` key with Flash-flavoured identity rules.
///
/// `Number` equality and hashing use the canonical bit pattern
/// (see [`DictKey::number`]), so `-0.0` equals `0.0` and all NaNs
/// are equal.
#[derive(Clone, Debug)]
pub enum DictKey {
    /// An object, identified by its host-supplied identity id.
    Object(u64),
    /// Any numeric key (`int`, `uint` or `Number`), normalised to
    /// an f64.
    Number(f64),
    /// A string key.
    Str(String),
    /// A boolean key.
    Bool(bool),
    /// The `null` key.
    Null,
    /// The `undefined` key.
    Undefined,
}

impl DictKey {
    /// An object key by identity.
    pub fn object(id: u64) -> DictKey {
        DictKey::Object(id)
    }

    /// A numeric key. `-0.0` canonicalises to `0.0` and every NaN
    /// (any payload, either sign) canonicalises to one NaN key.
    pub fn number(value: f64) -> DictKey {
        if value.is_nan() {
            DictKey::Number(f64::from_bits(CANONICAL_NAN_BITS))
        } else if value == 0.0 {
            DictKey::Number(0.0)
        } else {
            DictKey::Number(value)
        }
    }

    /// A string key.
    pub fn string(value: impl Into<String>) -> DictKey {
        DictKey::Str(value.into())
    }

    /// A boolean key.
    pub fn bool(value: bool) -> DictKey {
        DictKey::Bool(value)
    }

    /// The `null` key.
    pub fn null() -> DictKey {
        DictKey::Null
    }

    /// The `undefined` key.
    pub fn undefined() -> DictKey {
        DictKey::Undefined
    }

    /// The Flash `toString` form of a primitive key, for VMs that
    /// want the Flash behaviour of coercing primitive keys (and
    /// `hasOwnProperty` arguments) to strings. Returns `None` for
    /// object keys, whose string form depends on the object's
    /// class and is the VM's to supply.
    pub fn to_string_key(&self) -> Option<String> {
        match self {
            DictKey::Object(_) => None,
            DictKey::Number(n) => Some(format_number_key(*n)),
            DictKey::Str(s) => Some(s.clone()),
            DictKey::Bool(true) => Some("true".to_string()),
            DictKey::Bool(false) => Some("false".to_string()),
            DictKey::Null => Some("null".to_string()),
            DictKey::Undefined => Some("undefined".to_string()),
        }
    }

    /// Canonical bit pattern used for `Number` equality/hashing.
    fn number_bits(value: f64) -> u64 {
        if value.is_nan() {
            CANONICAL_NAN_BITS
        } else if value == 0.0 {
            0.0f64.to_bits()
        } else {
            value.to_bits()
        }
    }
}

impl PartialEq for DictKey {
    fn eq(&self, other: &Self) -> bool {
        match (self, other) {
            (DictKey::Number(a), DictKey::Number(b)) => {
                DictKey::number_bits(*a) == DictKey::number_bits(*b)
            }
            (DictKey::Object(a), DictKey::Object(b)) => a == b,
            (DictKey::Str(a), DictKey::Str(b)) => a == b,
            (DictKey::Bool(a), DictKey::Bool(b)) => a == b,
            (DictKey::Null, DictKey::Null) => true,
            (DictKey::Undefined, DictKey::Undefined) => true,
            _ => false,
        }
    }
}

impl Eq for DictKey {}

impl Hash for DictKey {
    fn hash<H: Hasher>(&self, state: &mut H) {
        match self {
            DictKey::Number(n) => DictKey::number_bits(*n).hash(state),
            DictKey::Object(id) => id.hash(state),
            DictKey::Str(s) => s.hash(state),
            DictKey::Bool(b) => b.hash(state),
            DictKey::Null => 0u8.hash(state),
            DictKey::Undefined => 1u8.hash(state),
        }
    }
}

impl Default for DictKey {
    fn default() -> Self {
        DictKey::Undefined
    }
}

/// Flash-style number rendering for key string forms: integers
/// without a decimal point, NaN/Infinity spelled out.
fn format_number_key(n: f64) -> String {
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

/// An insertion-ordered `flash.utils.Dictionary` holding values
/// of type `V` under [`DictKey`]s.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Dictionary<V> {
    entries: Vec<(DictKey, V)>,
    weak_keys: bool,
}

impl<V> Dictionary<V> {
    /// Create an empty dictionary; `weak_keys` records whether
    /// object keys are weakly held (GC behaviour is the host's).
    pub fn new(weak_keys: bool) -> Dictionary<V> {
        Dictionary {
            entries: Vec::new(),
            weak_keys,
        }
    }

    /// Whether this dictionary was created with `weakKeys = true`.
    pub fn weak_keys(&self) -> bool {
        self.weak_keys
    }

    /// Number of entries.
    pub fn len(&self) -> usize {
        self.entries.len()
    }

    /// Whether the dictionary has no entries.
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// Look up `key`; returns `None` when absent (Flash yields
    /// `undefined`).
    pub fn get(&self, key: &DictKey) -> Option<&V> {
        self.entries
            .iter()
            .find(|(entry_key, _)| entry_key == key)
            .map(|(_, value)| value)
    }

    /// Whether `key` is present (the `in` operator).
    pub fn has(&self, key: &DictKey) -> bool {
        self.get(key).is_some()
    }

    /// `hasOwnProperty` semantics: only string keys count as own
    /// properties, so this is true only for [`DictKey::Str`]
    /// entries. (In Flash the argument is coerced to a string
    /// first; use [`DictKey::to_string_key`] to reproduce that.)
    pub fn has_own_property(&self, key: &DictKey) -> bool {
        matches!(key, DictKey::Str(_)) && self.has(key)
    }

    /// Insert or replace the value for `key`, returning the
    /// previous value if one existed. Replacing keeps the key's
    /// insertion position.
    pub fn set(&mut self, key: DictKey, value: V) -> Option<V> {
        for entry in self.entries.iter_mut() {
            if entry.0 == key {
                return Some(std::mem::replace(&mut entry.1, value));
            }
        }
        self.entries.push((key, value));
        None
    }

    /// Remove `key`, returning its value if present.
    pub fn remove(&mut self, key: &DictKey) -> Option<V> {
        let position = self.entries.iter().position(|(k, _)| k == key)?;
        Some(self.entries.remove(position).1)
    }

    /// Flash `delete` semantics: always returns `true`, whether
    /// or not the key existed.
    pub fn delete(&mut self, key: &DictKey) -> bool {
        let _ = self.remove(key);
        true
    }

    /// Remove all entries (the `weak_keys` flag is preserved).
    pub fn clear(&mut self) {
        self.entries.clear();
    }

    /// Alias for [`Dictionary::clear`].
    pub fn reset(&mut self) {
        self.clear();
    }

    /// Keys in insertion order (the `for..in` sequence).
    pub fn keys(&self) -> impl Iterator<Item = &DictKey> {
        self.entries.iter().map(|(key, _)| key)
    }

    /// Values in insertion order (the `for each..in` sequence).
    pub fn values(&self) -> impl Iterator<Item = &V> {
        self.entries.iter().map(|(_, value)| value)
    }

    /// `(key, value)` pairs in insertion order.
    pub fn entries(&self) -> impl Iterator<Item = (&DictKey, &V)> {
        self.entries.iter().map(|(key, value)| (key, value))
    }

    /// Iterate over `(key, value)` pairs in insertion order.
    pub fn iter(&self) -> impl Iterator<Item = (&DictKey, &V)> {
        self.entries()
    }
}

impl<V> Default for Dictionary<V> {
    fn default() -> Self {
        Dictionary::new(false)
    }
}

impl<V> FromIterator<(DictKey, V)> for Dictionary<V> {
    fn from_iter<I: IntoIterator<Item = (DictKey, V)>>(iter: I) -> Dictionary<V> {
        let mut dictionary = Dictionary::new(false);
        for (key, value) in iter {
            dictionary.set(key, value);
        }
        dictionary
    }
}

/// Hash a key with the default hasher (convenience for hosts that
/// need a bucket index for `DictKey`).
pub fn hash_dict_key(key: &DictKey) -> u64 {
    let mut hasher = DefaultHasher::new();
    key.hash(&mut hasher);
    hasher.finish()
}

#[cfg(test)]
mod tests {
    use super::*;

    type StringDict = Dictionary<String>;

    fn dict_with(pairs: &[(&str, &str)]) -> StringDict {
        let mut dict = Dictionary::new(false);
        for (k, v) in pairs {
            dict.set(DictKey::string(*k), (*v).to_string());
        }
        dict
    }

    #[test]
    fn basic_get_set_has() {
        let mut dict = dict_with(&[("key", "5")]);
        assert_eq!(dict.get(&DictKey::string("key")).map(String::as_str), Some("5"));
        assert!(dict.has(&DictKey::string("key")));
        assert!(!dict.has(&DictKey::string("missing")));
        assert_eq!(dict.get(&DictKey::string("missing")), None);
        assert_eq!(dict.set(DictKey::string("key"), "6".to_string()), Some("5".to_string()));
        assert_eq!(dict.set(DictKey::string("new"), "x".to_string()), None);
        assert_eq!(dict.len(), 2);
        assert!(!dict.is_empty());
    }

    #[test]
    fn object_identity_keys() {
        let mut dict = Dictionary::<i32>::new(false);
        dict.set(DictKey::object(1), 23);
        dict.set(DictKey::object(2), 42);
        assert_eq!(dict.get(&DictKey::object(1)), Some(&23));
        assert_eq!(dict.get(&DictKey::object(2)), Some(&42));
        assert_eq!(dict.get(&DictKey::object(3)), None);
        // An object key never collides with a string key, even
        // one with the same "toString" form.
        dict.set(DictKey::string("[object Test]"), 99);
        assert_eq!(dict.get(&DictKey::object(1)), Some(&23));
        assert_eq!(dict.len(), 3);
    }

    #[test]
    fn primitive_kinds_are_distinct() {
        let mut dict = Dictionary::<&str>::new(false);
        dict.set(DictKey::string("1"), "string one");
        dict.set(DictKey::number(1.0), "number one");
        dict.set(DictKey::bool(true), "bool true");
        dict.set(DictKey::null(), "null");
        dict.set(DictKey::undefined(), "undefined");
        assert_eq!(dict.len(), 5);
        assert_eq!(dict.get(&DictKey::string("1")), Some(&"string one"));
        assert_eq!(dict.get(&DictKey::number(1.0)), Some(&"number one"));
        assert_eq!(dict.get(&DictKey::bool(true)), Some(&"bool true"));
        assert_eq!(dict.get(&DictKey::null()), Some(&"null"));
        assert_eq!(dict.get(&DictKey::undefined()), Some(&"undefined"));
    }

    #[test]
    fn numeric_keys_normalize_across_int_uint_number() {
        let mut dict = Dictionary::<i32>::new(false);
        // int 1, uint 1 and Number 1.0 are one key.
        dict.set(DictKey::number(1i32 as f64), 10);
        assert_eq!(dict.get(&DictKey::number(1u32 as f64)), Some(&10));
        assert_eq!(dict.get(&DictKey::number(1.0)), Some(&10));
        dict.set(DictKey::number(1.0), 20);
        assert_eq!(dict.len(), 1);
        // -0.0 equals 0.0.
        dict.set(DictKey::number(-0.0), 30);
        assert_eq!(dict.get(&DictKey::number(0.0)), Some(&30));
        // Distinct numbers stay distinct.
        dict.set(DictKey::number(1.123), 40);
        assert_eq!(dict.len(), 3);
        // uint max and int min are distinct keys.
        dict.set(DictKey::number(u32::MAX as f64), 50);
        dict.set(DictKey::number(i32::MIN as f64), 60);
        assert_eq!(dict.len(), 5);
    }

    #[test]
    fn nan_is_a_single_key() {
        let mut dict = Dictionary::<&str>::new(false);
        dict.set(DictKey::number(f64::NAN), "first");
        // A different NaN bit pattern still matches.
        let other_nan = f64::from_bits(0xFFF8_0000_0000_0001);
        assert_eq!(dict.get(&DictKey::number(other_nan)), Some(&"first"));
        dict.set(DictKey::number(f64::NAN), "second");
        assert_eq!(dict.len(), 1);
        assert_eq!(dict.get(&DictKey::number(f64::NAN)), Some(&"second"));
    }

    #[test]
    fn delete_always_true_remove_returns_value() {
        let mut dict = dict_with(&[("key", "5"), ("other", "6")]);
        assert!(dict.delete(&DictKey::string("key")));
        assert_eq!(dict.get(&DictKey::string("key")), None);
        // Deleting a missing key still returns true.
        assert!(dict.delete(&DictKey::string("key")));
        assert!(dict.delete(&DictKey::object(999)));
        assert_eq!(dict.remove(&DictKey::string("other")), Some("6".to_string()));
        assert_eq!(dict.remove(&DictKey::string("other")), None);
        assert!(dict.is_empty());
    }

    #[test]
    fn insertion_order_and_reinsertion() {
        let mut dict = dict_with(&[("a", "1"), ("b", "2"), ("c", "3")]);
        // Re-setting keeps the position.
        dict.set(DictKey::string("b"), "two".to_string());
        assert_eq!(
            dict.keys().map(|k| format!("{k:?}")).collect::<Vec<_>>(),
            vec![
                "Str(\"a\")".to_string(),
                "Str(\"b\")".to_string(),
                "Str(\"c\")".to_string(),
            ]
        );
        // Delete + re-insert moves to the end.
        dict.delete(&DictKey::string("a"));
        dict.set(DictKey::string("a"), "one".to_string());
        let keys: Vec<&DictKey> = dict.keys().collect();
        assert_eq!(keys[2], &DictKey::string("a"));
        assert_eq!(
            dict.values().cloned().collect::<Vec<_>>(),
            vec!["two".to_string(), "3".to_string(), "one".to_string()]
        );
        assert_eq!(
            dict.entries().map(|(_, v)| v.clone()).collect::<Vec<_>>(),
            vec!["two".to_string(), "3".to_string(), "one".to_string()]
        );
    }

    #[test]
    fn has_own_property_only_string_keys() {
        let mut dict = Dictionary::<i32>::new(false);
        dict.set(DictKey::object(1), 23);
        dict.set(DictKey::string("key"), 6);
        dict.set(DictKey::number(13.0), 13);
        assert!(!dict.has_own_property(&DictKey::object(1)));
        assert!(dict.has_own_property(&DictKey::string("key")));
        assert!(!dict.has_own_property(&DictKey::number(13.0)));
        // The Flash coercion path: an object argument coerced via
        // toString would be checked as a string key.
        assert!(dict.has_own_property(&DictKey::string("key")));
    }

    #[test]
    fn weak_keys_flag_and_clear_reset() {
        let mut weak = Dictionary::<i32>::new(true);
        assert!(weak.weak_keys());
        weak.set(DictKey::object(1), 1);
        weak.clear();
        assert!(weak.is_empty());
        assert!(weak.weak_keys()); // flag survives clear
        weak.set(DictKey::object(2), 2);
        weak.reset();
        assert!(weak.is_empty());
        assert!(!Dictionary::<i32>::default().weak_keys());
    }

    #[test]
    fn to_string_key_flash_forms() {
        assert_eq!(DictKey::number(13.0).to_string_key().as_deref(), Some("13"));
        assert_eq!(DictKey::number(1.123).to_string_key().as_deref(), Some("1.123"));
        assert_eq!(DictKey::number(f64::NAN).to_string_key().as_deref(), Some("NaN"));
        assert_eq!(DictKey::bool(true).to_string_key().as_deref(), Some("true"));
        assert_eq!(DictKey::null().to_string_key().as_deref(), Some("null"));
        assert_eq!(DictKey::undefined().to_string_key().as_deref(), Some("undefined"));
        assert_eq!(DictKey::string("key").to_string_key().as_deref(), Some("key"));
        assert_eq!(DictKey::object(7).to_string_key(), None);
    }

    #[test]
    fn from_iter_preserves_order_and_deduplicates() {
        let dict: Dictionary<i32> = [
            (DictKey::string("a"), 1),
            (DictKey::number(1.0), 2),
            (DictKey::string("a"), 3),
        ]
        .into_iter()
        .collect();
        assert_eq!(dict.len(), 2);
        assert_eq!(dict.get(&DictKey::string("a")), Some(&3));
        assert_eq!(dict.get(&DictKey::number(1.0)), Some(&2));
    }

    #[test]
    fn key_hash_and_eq_agree_for_numbers() {
        use std::collections::HashMap;
        let mut map = HashMap::new();
        map.insert(DictKey::number(1i32 as f64), "int");
        assert_eq!(map.get(&DictKey::number(1u32 as f64)), Some(&"int"));
        assert_eq!(map.get(&DictKey::number(1.0)), Some(&"int"));
        map.insert(DictKey::number(-0.0), "neg zero");
        assert_eq!(map.get(&DictKey::number(0.0)), Some(&"neg zero"));
        assert_ne!(hash_dict_key(&DictKey::number(1.0)), hash_dict_key(&DictKey::number(2.0)));
        assert_eq!(hash_dict_key(&DictKey::number(1.0)), hash_dict_key(&DictKey::number(1i32 as f64)));
    }
}
