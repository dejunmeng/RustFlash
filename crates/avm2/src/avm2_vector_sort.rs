//! Flash `Vector.<T>.sort` algorithm and argument parsing for the RustFlash
//! AVM2 runtime — a neutral, dependency-free mirror of Ruffle's behavior.
//!
//! # What Ruffle does (the behavior mirrored here)
//!
//! `Vector.sort` (`core/src/avm2/globals/vector.rs`) shares its machinery with
//! `Array.sort` (`core/src/avm2/globals/array.rs`):
//!
//! * **Argument parsing** — Ruffle's `parse_sort_args`:
//!   * no argument → default options (string, case-sensitive);
//!   * a **number** argument → the options bitmask, converted with
//!     `SortOptions::from_bits_truncate(first.as_i32() as u8)` where
//!     `as_i32` is the ECMA wrapping conversion (`f64_to_wrapping_i32`:
//!     `ToUint32` → `as i32`);
//!   * a **function** argument → the user comparator; Ruffle's shared parser
//!     additionally accepts a second number argument (options) and raises
//!     `TypeError #1034` ("cannot convert X to Number") for a non-number
//!     second argument;
//!   * anything else → `TypeError #1034` "cannot convert {debug} to Function".
//! * **Argument-count enforcement** — the *VM* (not the parser): the corpus
//!   `vector_sort_arguments` shows `sort()` and `sort(cmp, 2)` both failing
//!   with `ArgumentError #1063` "... Expected 1, got 0/2." because the
//!   `Vector.sort` method descriptor declares exactly one parameter. This
//!   module's [`parse_sort_args`] therefore **requires exactly one argument**.
//!   (Ruffle's lenient shared parser remains reachable for `Array.sort`,
//!   whose method accepts a variable argument list — not modeled here.)
//! * **Sorting** — a port of the avmplus QuickSort ([`qsort`]): two- and
//!   three-element fast paths, the middle element as pivot (swapped to the
//!   front), a two-ended partition, and recursion into the *smaller*
//!   partition first. The comparison function is fallible (an AS3 exception
//!   aborts the sort) and need not define a total order (in which case the
//!   slice is permuted arbitrarily without error).
//! * **Vector-specific post-processing** (from `vector.rs::sort`):
//!   * `RETURNINDEXEDARRAY` (bit 8): the sort still *runs* (comparator side
//!     effects happen) but the result is **discarded** — the original storage
//!     is returned unchanged;
//!   * `UNIQUESORT` (bit 4): if any comparison returned `Equal`, the sorted
//!     copy is **not** written back — the original vector is kept;
//!   * otherwise the sorted snapshot replaces the storage wholesale
//!     (`replace_storage`), so reentrant mutations made through the comparator
//!     during the sort are overwritten at the end.
//!
//! # SortOptions bit values (verified against Ruffle's `bitflags!`)
//!
//! | bit | value | meaning |
//! |-----|-------|---------|
//! | `CASE_INSENSITIVE`     | `1 << 0` = 1  | compare lowercased (Flash case mapping) |
//! | `DESCENDING`           | `1 << 1` = 2  | reverse the (non-Equal) order |
//! | `UNIQUE_SORT`          | `1 << 2` = 4  | reject duplicates (keep original on violation) |
//! | `RETURN_INDEXED_ARRAY` | `1 << 3` = 8  | sort but discard the result |
//! | `NUMERIC`              | `1 << 4` = 16 | compare numerically (NaN sorts last) |
//!
//! Bits above 4 are truncated away (`from_bits_truncate` keeps `0x1F`).
//!
//! # Comparison semantics
//!
//! * **User comparator**: the return value is coerced to Number, then
//!   `> 0` → Greater, `< 0` → Less, anything else (including **NaN**) →
//!   Equal.
//! * **NUMERIC** ([`compare_numeric_slow`]): coerce both to Number; NaN-vs-NaN
//!   → Equal, lone NaN → Greater (NaN sorts last ascending), otherwise
//!   partial comparison. With `compat = true` (SWF < 11) and both values
//!   integer-valued, avmplus's buggy atom trick applies instead:
//!   `((a << 3) | 6) - ((b << 3) | 6)` with 32-bit wrapping — e.g.
//!   `compare_numeric_compat_int(0x20000000, 1)` → **Less** (the SWF<11 sort
//!   bug, Mozilla bug 524122), where modern semantics give Greater.
//! * **Strings, case-sensitive**: compared as **UTF-16 code unit sequences**
//!   (AVM2 string order — *not* Unicode code point order; e.g. U+E000 sorts
//!   *after* U+10000 because its lead unit D800-range surrogate... see the
//!   `utf16_order` test).
//! * **Strings, case-insensitive**: each UTF-16 code unit is mapped through
//!   the Flash Player's case table (`swf_to_lowercase`, embedded below — it
//!   differs from Rust's `to_lowercase`: U+0130 "İ" maps to "i", not "i̇")
//!   and the mapped unit sequences are compared.
//! * **DESCENDING** reverses every non-Equal comparison result *after* the
//!   Equal/UNIQUESORT check, so Equal stays Equal.
//!
//! # Error messages (corpus-aligned)
//!
//! * `#1063`: `Error #1063: Argument count mismatch on {qualifier}::sort().
//!   Expected 1, got {n}.` — Flash uses the qualifier `Vector$int/http://...`,
//!   Ruffle `Vector.<int>/http://...`; this module takes the qualifier as a
//!   host-provided string.
//! * `#1034`: `Error #1034: Type Coercion failed: cannot convert {debug} to
//!   Function.` — Ruffle's `as_debug_string` renders strings *quoted*
//!   (`"16"`), objects as `{ClassName}@00000000000` (zeroed address, the
//!   object's own `toString` is **not** called), and everything else via
//!   `coerce_to_string` (`true`, `null`, `undefined`). Flash differs for
//!   arrays (`[]@0x..` vs Ruffle `Array@0x..`) and class objects (`Number$`
//!   vs `Number$@0x..`). The debug string is host-provided ([`SortArg::Other`]).
//!
//! # Provenance
//!
//! Algorithm and semantics ported (read-only study) from Ruffle
//! (`core/src/avm2/globals/vector.rs`, `array.rs`, `wstr/src/utils.rs`);
//! Ruffle is dual-licensed MIT/Apache-2.0. The Flash case-mapping table was
//! extracted through this repo's `src/string_case_tables.rs` (from Ruffle's
//! `wstr/src/tables.rs`) and is stored here packed as `(key << 16) | value`
//! u32 pairs, 713 entries covering code units ≥ 0x80 (ASCII uses the
//! `to_ascii_lowercase` fast path, exactly like Ruffle).
//!
//! # Limitations / documented deviations
//!
//! * The SWF<11 compat atom trick uses 32-bit wrapping arithmetic (matching
//!   Ruffle's release-mode `i32` bits) rather than avmplus's platform intptr;
//!   on 64-bit avmplus, integers ≥ 2^28 can order differently. Not covered by
//!   any corpus test (all corpus SWFs are ≥ 11).
//! * `Array.sort` differences are out of scope: its `sort_inner` sorts
//!   `(index, value)` pairs, puts `Undefined` last, treats two `Undefined`
//!   values as a UNIQUESORT violation, and (SWF < 13) coerces comparator
//!   results with `coerce_to_i32` instead of `coerce_to_number`.
//! * Holes: Ruffle iterates the raw vector storage, so holes sort as values.
//!   The host maps a hole to [`SortValue::Undefined`] (string modes compare
//!   `"undefined"`, NUMERIC mode coerces to NaN); no special-casing happens
//!   in Vector sort.
//! * `vector_sort` clones the snapshot when the result may be discarded
//!   (RETURN_INDEXED_ARRAY or UNIQUE_SORT set) so the original order can be
//!   returned; otherwise it sorts in place.
//! * The `this` binding of the comparator (the vector itself, per Ruffle) and
//!   all AS3 coercions are the host's responsibility ([`SortHost`]).

use std::cmp::Ordering;
use std::fmt;

// ---------------------------------------------------------------------------
// Errors
// ---------------------------------------------------------------------------

/// Errors produced by argument parsing and by host callback failures.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SortError {
    /// `ArgumentError #1063` — `Vector.sort` takes exactly one argument.
    ArgumentCount {
        /// Declaring-class qualifier, e.g. `Vector$int/http://adobe.com/AS3/2006/builtin`.
        qualifier: String,
        /// Number of arguments actually passed.
        got: usize,
    },
    /// `TypeError #1034` — the first argument was neither a number nor a function.
    TypeCoercion {
        /// Host-provided debug string for the offending value
        /// (e.g. `"\"16\""`, `"true"`, `"Object@0"`, `"Number$"`).
        debug: String,
        /// Target class name for the message (`Function` from the parser).
        target: String,
    },
    /// A host callback (comparator call / toString / toNumber coercion) failed
    /// with an AS3 exception. The message is whatever the host chooses; the
    /// sort aborts immediately and the caller must not write the snapshot back.
    Host(String),
}

impl fmt::Display for SortError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            SortError::ArgumentCount { qualifier, got } => write!(
                f,
                "Error #1063: Argument count mismatch on {}::sort(). Expected 1, got {}.",
                qualifier, got
            ),
            SortError::TypeCoercion { debug, target } => write!(
                f,
                "Error #1034: Type Coercion failed: cannot convert {} to {}.",
                debug, target
            ),
            SortError::Host(msg) => f.write_str(msg),
        }
    }
}

impl std::error::Error for SortError {}

// ---------------------------------------------------------------------------
// Sort options
// ---------------------------------------------------------------------------

/// The `Vector.sort` / `Array.sort` options bitmask (Ruffle `SortOptions`).
///
/// Bits are the AS3 `Array` constants; values above bit 4 are truncated.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SortOptions(u8);

impl SortOptions {
    /// `Array.CASEINSENSITIVE` — request case-insensitive string sort.
    pub const CASE_INSENSITIVE: SortOptions = SortOptions(1 << 0);
    /// `Array.DESCENDING` — reverse the sort order.
    pub const DESCENDING: SortOptions = SortOptions(1 << 1);
    /// `Array.UNIQUESORT` — reject sorts with equivalent values (keep the original).
    pub const UNIQUE_SORT: SortOptions = SortOptions(1 << 2);
    /// `Array.RETURNINDEXEDARRAY` — sort, but discard the result.
    pub const RETURN_INDEXED_ARRAY: SortOptions = SortOptions(1 << 3);
    /// `Array.NUMERIC` — request numeric sort.
    pub const NUMERIC: SortOptions = SortOptions(1 << 4);

    /// All defined bits (`0x1F`).
    const KNOWN_BITS: u8 = (1 << 0) | (1 << 1) | (1 << 2) | (1 << 3) | (1 << 4);

    /// The empty option set (default: string, case-sensitive).
    pub const fn empty() -> SortOptions {
        SortOptions(0)
    }

    /// Ruffle's `SortOptions::from_bits_truncate`: undefined bits are dropped.
    pub const fn from_bits_truncate(bits: u8) -> SortOptions {
        SortOptions(bits & Self::KNOWN_BITS)
    }

    /// The raw (truncated) bits.
    pub const fn bits(self) -> u8 {
        self.0
    }

    /// Whether every bit of `other` is set in `self`.
    pub const fn contains(self, other: SortOptions) -> bool {
        self.0 & other.0 == other.0
    }

    /// Whether no bits are set.
    pub const fn is_empty(self) -> bool {
        self.0 == 0
    }

    /// Ruffle's options-from-number conversion:
    /// `from_bits_truncate(first.as_i32() as u8)` where `as_i32` is the ECMA
    /// wrapping conversion (`f64_to_wrapping_i32` = ToUint32 then `as i32`).
    ///
    /// Corpus-verified consequences: `16.7` → 16 (trunc), `-1` → 255 → all
    /// five bits, `NaN`/`±Infinity` → 0 (ToUint32 of non-finite is 0 — note
    /// this is *not* Rust's saturating `as i32`), `4294967312` → 16 (mod 2^32),
    /// `1e10` → 0 (mod 2^32 = 1410065408, low byte 0), `256` → 0, `272` → 16.
    pub fn from_number(n: f64) -> SortOptions {
        let u = if n.is_finite() {
            n.trunc().rem_euclid(4_294_967_296.0) as u32
        } else {
            0
        };
        SortOptions::from_bits_truncate(u as i32 as u8)
    }
}

impl std::ops::BitOr for SortOptions {
    type Output = SortOptions;
    fn bitor(self, rhs: SortOptions) -> SortOptions {
        SortOptions(self.0 | rhs.0)
    }
}

impl std::ops::BitOrAssign for SortOptions {
    fn bitor_assign(&mut self, rhs: SortOptions) {
        self.0 |= rhs.0;
    }
}

// ---------------------------------------------------------------------------
// Argument parsing
// ---------------------------------------------------------------------------

/// One argument of a `sort(...)` call, in neutral form.
///
/// The host classifies each AS3 value: numbers (the options bitmask), the
/// comparator function (an opaque host id), or anything else (which raises
/// `#1034` carrying the host-provided debug string).
#[derive(Debug, Clone)]
pub enum SortArg<'a> {
    /// A number argument: the options bitmask (converted per [`SortOptions::from_number`]).
    Number(f64),
    /// A function argument: the user comparator. The id is passed back to
    /// [`SortHost::call_comparator`]; the host maps it to the AS3 function.
    Comparator(usize),
    /// Any other value: raises `TypeError #1034`. The string is the value's
    /// debug rendering (Ruffle: strings quoted, objects `{Class}@00000000000`,
    /// the rest via `coerce_to_string`).
    Other(&'a str),
}

/// The result of [`parse_sort_args`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParsedSortArgs {
    /// The comparator function id, if a function was passed.
    pub comparator: Option<usize>,
    /// The parsed options bitmask (empty for the comparator form and for no
    /// meaningful number).
    pub options: SortOptions,
}

/// Parse `Vector.sort` arguments — requires **exactly one** argument, matching
/// the VM-level enforcement Ruffle's caller exhibits (corpus: `sort()` and
/// `sort(cmp, 2)` both raise `ArgumentError #1063` "Expected 1, got 0/2").
///
/// * one number → options bitmask, no comparator;
/// * one function → comparator, empty options;
/// * anything else → `SortError::TypeCoercion` (`#1034`, target `Function`).
pub fn parse_sort_args(args: &[SortArg], method_qualifier: &str) -> Result<ParsedSortArgs, SortError> {
    if args.len() != 1 {
        return Err(SortError::ArgumentCount {
            qualifier: method_qualifier.to_string(),
            got: args.len(),
        });
    }
    match &args[0] {
        SortArg::Number(n) => Ok(ParsedSortArgs {
            comparator: None,
            options: SortOptions::from_number(*n),
        }),
        SortArg::Comparator(id) => Ok(ParsedSortArgs {
            comparator: Some(*id),
            options: SortOptions::empty(),
        }),
        SortArg::Other(debug) => Err(SortError::TypeCoercion {
            debug: (*debug).to_string(),
            target: "Function".to_string(),
        }),
    }
}

// ---------------------------------------------------------------------------
// Values
// ---------------------------------------------------------------------------

/// A neutral element of the vector being sorted.
///
/// The host maps AS3 values into this model; `Object(id)` carries an opaque
/// id the host resolves for coercions and debug strings. Vector holes map to
/// `Undefined` (Ruffle iterates raw storage, so holes sort as values).
#[derive(Clone, Debug)]
pub enum SortValue {
    Undefined,
    Null,
    Bool(bool),
    /// AS3 `int` (also `uint` values that fit; the host decides).
    Int(i32),
    Number(f64),
    Str(String),
    /// Opaque host object (including class objects and arrays).
    Object(usize),
}

impl PartialEq for SortValue {
    fn eq(&self, other: &Self) -> bool {
        match (self, other) {
            (SortValue::Undefined, SortValue::Undefined) => true,
            (SortValue::Null, SortValue::Null) => true,
            (SortValue::Bool(a), SortValue::Bool(b)) => a == b,
            (SortValue::Int(a), SortValue::Int(b)) => a == b,
            // strict f64 equality: NaN != NaN (matches AS3 `===` semantics)
            (SortValue::Number(a), SortValue::Number(b)) => a == b,
            (SortValue::Str(a), SortValue::Str(b)) => a == b,
            (SortValue::Object(a), SortValue::Object(b)) => a == b,
            _ => false,
        }
    }
}

// ---------------------------------------------------------------------------
// Host trait
// ---------------------------------------------------------------------------

/// Injects the AS3 side of sorting: the comparator call and the coercions the
/// comparison modes need. Every method may fail with an AS3 exception
/// (`SortError::Host`), which aborts the sort (the caller must not write the
/// snapshot back — the original vector stays untouched, exactly like Ruffle).
pub trait SortHost {
    /// Call the comparator function (id from [`ParsedSortArgs::comparator`])
    /// with `(a, b)` and `this` = the vector being sorted, then coerce the
    /// return value to Number. The sign → [`Ordering`] mapping (and the
    /// NaN → Equal rule) lives in this module, not here.
    fn call_comparator(
        &mut self,
        comparator: usize,
        a: &SortValue,
        b: &SortValue,
    ) -> Result<f64, SortError>;

    /// AS3 `coerce_to_string` (string comparison modes).
    fn to_string(&mut self, v: &SortValue) -> Result<String, SortError>;

    /// AS3 `coerce_to_number` (NUMERIC mode). Ruffle yields NaN for
    /// non-numeric strings; Flash can raise `#1034` — the host decides.
    fn to_number(&mut self, v: &SortValue) -> Result<f64, SortError>;
}

// ---------------------------------------------------------------------------
// Flash case mapping (for CASE_INSENSITIVE)
// ---------------------------------------------------------------------------

/// Flash Player UCS2 lowercase mappings for code units ≥ 0x80, packed as
/// `(key << 16) | value` u32 pairs, sorted by key. Extracted (via this repo's
/// `src/string_case_tables.rs`, from Ruffle's `wstr/src/tables.rs`) from
/// Ruffle's LOWERCASE_TABLE; ASCII is handled by the fast path below, exactly
/// like Ruffle's `swf_to_lowercase`.
static LOWERCASE_PACKED: [u32; 713] = [0x00C000E0, 0x00C100E1, 0x00C200E2, 0x00C300E3, 0x00C400E4, 0x00C500E5, 0x00C600E6, 0x00C700E7, 
0x00C800E8, 0x00C900E9, 0x00CA00EA, 0x00CB00EB, 0x00CC00EC, 0x00CD00ED, 0x00CE00EE, 0x00CF00EF, 
0x00D000F0, 0x00D100F1, 0x00D200F2, 0x00D300F3, 0x00D400F4, 0x00D500F5, 0x00D600F6, 0x00D800F8, 
0x00D900F9, 0x00DA00FA, 0x00DB00FB, 0x00DC00FC, 0x00DD00FD, 0x00DE00FE, 0x01000101, 0x01020103, 
0x01040105, 0x01060107, 0x01080109, 0x010A010B, 0x010C010D, 0x010E010F, 0x01100111, 0x01120113, 
0x01140115, 0x01160117, 0x01180119, 0x011A011B, 0x011C011D, 0x011E011F, 0x01200121, 0x01220123, 
0x01240125, 0x01260127, 0x01280129, 0x012A012B, 0x012C012D, 0x012E012F, 0x01300069, 0x01320133, 
0x01340135, 0x01360137, 0x0139013A, 0x013B013C, 0x013D013E, 0x013F0140, 0x01410142, 0x01430144, 
0x01450146, 0x01470148, 0x014A014B, 0x014C014D, 0x014E014F, 0x01500151, 0x01520153, 0x01540155, 
0x01560157, 0x01580159, 0x015A015B, 0x015C015D, 0x015E015F, 0x01600161, 0x01620163, 0x01640165, 
0x01660167, 0x01680169, 0x016A016B, 0x016C016D, 0x016E016F, 0x01700171, 0x01720173, 0x01740175, 
0x01760177, 0x017800FF, 0x0179017A, 0x017B017C, 0x017D017E, 0x01810253, 0x01820183, 0x01840185, 
0x01860254, 0x01870188, 0x01890256, 0x018A0257, 0x018B018C, 0x018E01DD, 0x018F0259, 0x0190025B, 
0x01910192, 0x01930260, 0x01940263, 0x01960269, 0x01970268, 0x01980199, 0x019C026F, 0x019D0272, 
0x019F0275, 0x01A001A1, 0x01A201A3, 0x01A401A5, 0x01A60280, 0x01A701A8, 0x01A90283, 0x01AC01AD, 
0x01AE0288, 0x01AF01B0, 0x01B1028A, 0x01B2028B, 0x01B301B4, 0x01B501B6, 0x01B70292, 0x01B801B9, 
0x01BC01BD, 0x01C401C6, 0x01C501C6, 0x01C701C9, 0x01C801C9, 0x01CA01CC, 0x01CB01CC, 0x01CD01CE, 
0x01CF01D0, 0x01D101D2, 0x01D301D4, 0x01D501D6, 0x01D701D8, 0x01D901DA, 0x01DB01DC, 0x01DE01DF, 
0x01E001E1, 0x01E201E3, 0x01E401E5, 0x01E601E7, 0x01E801E9, 0x01EA01EB, 0x01EC01ED, 0x01EE01EF, 
0x01F101F3, 0x01F201F3, 0x01F401F5, 0x01F60195, 0x01F701BF, 0x01F801F9, 0x01FA01FB, 0x01FC01FD, 
0x01FE01FF, 0x02000201, 0x02020203, 0x02040205, 0x02060207, 0x02080209, 0x020A020B, 0x020C020D, 
0x020E020F, 0x02100211, 0x02120213, 0x02140215, 0x02160217, 0x02180219, 0x021A021B, 0x021C021D, 
0x021E021F, 0x02220223, 0x02240225, 0x02260227, 0x02280229, 0x022A022B, 0x022C022D, 0x022E022F, 
0x02300231, 0x02320233, 0x038603AC, 0x038803AD, 0x038903AE, 0x038A03AF, 0x038C03CC, 0x038E03CD, 
0x038F03CE, 0x039103B1, 0x039203B2, 0x039303B3, 0x039403B4, 0x039503B5, 0x039603B6, 0x039703B7, 
0x039803B8, 0x039903B9, 0x039A03BA, 0x039B03BB, 0x039C03BC, 0x039D03BD, 0x039E03BE, 0x039F03BF, 
0x03A003C0, 0x03A103C1, 0x03A203C2, 0x03A303C3, 0x03A403C4, 0x03A503C5, 0x03A603C6, 0x03A703C7, 
0x03A803C8, 0x03A903C9, 0x03AA03CA, 0x03AB03CB, 0x03D803D9, 0x03DA03DB, 0x03DC03DD, 0x03DE03DF, 
0x03E003E1, 0x03E203E3, 0x03E403E5, 0x03E603E7, 0x03E803E9, 0x03EA03EB, 0x03EC03ED, 0x03EE03EF, 
0x03F403B8, 0x04000450, 0x04010451, 0x04020452, 0x04030453, 0x04040454, 0x04050455, 0x04060456, 
0x04070457, 0x04080458, 0x04090459, 0x040A045A, 0x040B045B, 0x040C045C, 0x040D045D, 0x040E045E, 
0x040F045F, 0x04100430, 0x04110431, 0x04120432, 0x04130433, 0x04140434, 0x04150435, 0x04160436, 
0x04170437, 0x04180438, 0x04190439, 0x041A043A, 0x041B043B, 0x041C043C, 0x041D043D, 0x041E043E, 
0x041F043F, 0x04200440, 0x04210441, 0x04220442, 0x04230443, 0x04240444, 0x04250445, 0x04260446, 
0x04270447, 0x04280448, 0x04290449, 0x042A044A, 0x042B044B, 0x042C044C, 0x042D044D, 0x042E044E, 
0x042F044F, 0x04600461, 0x04620463, 0x04640465, 0x04660467, 0x04680469, 0x046A046B, 0x046C046D, 
0x046E046F, 0x04700471, 0x04720473, 0x04740475, 0x04760477, 0x04780479, 0x047A047B, 0x047C047D, 
0x047E047F, 0x04800481, 0x048A048B, 0x048C048D, 0x048E048F, 0x04900491, 0x04920493, 0x04940495, 
0x04960497, 0x04980499, 0x049A049B, 0x049C049D, 0x049E049F, 0x04A004A1, 0x04A204A3, 0x04A404A5, 
0x04A604A7, 0x04A804A9, 0x04AA04AB, 0x04AC04AD, 0x04AE04AF, 0x04B004B1, 0x04B204B3, 0x04B404B5, 
0x04B604B7, 0x04B804B9, 0x04BA04BB, 0x04BC04BD, 0x04BE04BF, 0x04C104C2, 0x04C304C4, 0x04C704C8, 
0x04CB04CC, 0x04D004D1, 0x04D204D3, 0x04D404D5, 0x04D604D7, 0x04D804D9, 0x04DA04DB, 0x04DC04DD, 
0x04DE04DF, 0x04E004E1, 0x04E204E3, 0x04E404E5, 0x04E604E7, 0x04E804E9, 0x04EA04EB, 0x04EC04ED, 
0x04EE04EF, 0x04F004F1, 0x04F204F3, 0x04F404F5, 0x04F604F7, 0x04F804F9, 0x05310561, 0x05320562, 
0x05330563, 0x05340564, 0x05350565, 0x05360566, 0x05370567, 0x05380568, 0x05390569, 0x053A056A, 
0x053B056B, 0x053C056C, 0x053D056D, 0x053E056E, 0x053F056F, 0x05400570, 0x05410571, 0x05420572, 
0x05430573, 0x05440574, 0x05450575, 0x05460576, 0x05470577, 0x05480578, 0x05490579, 0x054A057A, 
0x054B057B, 0x054C057C, 0x054D057D, 0x054E057E, 0x054F057F, 0x05500580, 0x05510581, 0x05520582, 
0x05530583, 0x05540584, 0x05550585, 0x05560586, 0x10A010D0, 0x10A110D1, 0x10A210D2, 0x10A310D3, 
0x10A410D4, 0x10A510D5, 0x10A610D6, 0x10A710D7, 0x10A810D8, 0x10A910D9, 0x10AA10DA, 0x10AB10DB, 
0x10AC10DC, 0x10AD10DD, 0x10AE10DE, 0x10AF10DF, 0x10B010E0, 0x10B110E1, 0x10B210E2, 0x10B310E3, 
0x10B410E4, 0x10B510E5, 0x10B610E6, 0x10B710E7, 0x10B810E8, 0x10B910E9, 0x10BA10EA, 0x10BB10EB, 
0x10BC10EC, 0x10BD10ED, 0x10BE10EE, 0x10BF10EF, 0x10C010F0, 0x10C110F1, 0x10C210F2, 0x10C310F3, 
0x10C410F4, 0x10C510F5, 0x1E001E01, 0x1E021E03, 0x1E041E05, 0x1E061E07, 0x1E081E09, 0x1E0A1E0B, 
0x1E0C1E0D, 0x1E0E1E0F, 0x1E101E11, 0x1E121E13, 0x1E141E15, 0x1E161E17, 0x1E181E19, 0x1E1A1E1B, 
0x1E1C1E1D, 0x1E1E1E1F, 0x1E201E21, 0x1E221E23, 0x1E241E25, 0x1E261E27, 0x1E281E29, 0x1E2A1E2B, 
0x1E2C1E2D, 0x1E2E1E2F, 0x1E301E31, 0x1E321E33, 0x1E341E35, 0x1E361E37, 0x1E381E39, 0x1E3A1E3B, 
0x1E3C1E3D, 0x1E3E1E3F, 0x1E401E41, 0x1E421E43, 0x1E441E45, 0x1E461E47, 0x1E481E49, 0x1E4A1E4B, 
0x1E4C1E4D, 0x1E4E1E4F, 0x1E501E51, 0x1E521E53, 0x1E541E55, 0x1E561E57, 0x1E581E59, 0x1E5A1E5B, 
0x1E5C1E5D, 0x1E5E1E5F, 0x1E601E61, 0x1E621E63, 0x1E641E65, 0x1E661E67, 0x1E681E69, 0x1E6A1E6B, 
0x1E6C1E6D, 0x1E6E1E6F, 0x1E701E71, 0x1E721E73, 0x1E741E75, 0x1E761E77, 0x1E781E79, 0x1E7A1E7B, 
0x1E7C1E7D, 0x1E7E1E7F, 0x1E801E81, 0x1E821E83, 0x1E841E85, 0x1E861E87, 0x1E881E89, 0x1E8A1E8B, 
0x1E8C1E8D, 0x1E8E1E8F, 0x1E901E91, 0x1E921E93, 0x1E941E95, 0x1EA01EA1, 0x1EA21EA3, 0x1EA41EA5, 
0x1EA61EA7, 0x1EA81EA9, 0x1EAA1EAB, 0x1EAC1EAD, 0x1EAE1EAF, 0x1EB01EB1, 0x1EB21EB3, 0x1EB41EB5, 
0x1EB61EB7, 0x1EB81EB9, 0x1EBA1EBB, 0x1EBC1EBD, 0x1EBE1EBF, 0x1EC01EC1, 0x1EC21EC3, 0x1EC41EC5, 
0x1EC61EC7, 0x1EC81EC9, 0x1ECA1ECB, 0x1ECC1ECD, 0x1ECE1ECF, 0x1ED01ED1, 0x1ED21ED3, 0x1ED41ED5, 
0x1ED61ED7, 0x1ED81ED9, 0x1EDA1EDB, 0x1EDC1EDD, 0x1EDE1EDF, 0x1EE01EE1, 0x1EE21EE3, 0x1EE41EE5, 
0x1EE61EE7, 0x1EE81EE9, 0x1EEA1EEB, 0x1EEC1EED, 0x1EEE1EEF, 0x1EF01EF1, 0x1EF21EF3, 0x1EF41EF5, 
0x1EF61EF7, 0x1EF81EF9, 0x1F081F00, 0x1F091F01, 0x1F0A1F02, 0x1F0B1F03, 0x1F0C1F04, 0x1F0D1F05, 
0x1F0E1F06, 0x1F0F1F07, 0x1F181F10, 0x1F191F11, 0x1F1A1F12, 0x1F1B1F13, 0x1F1C1F14, 0x1F1D1F15, 
0x1F281F20, 0x1F291F21, 0x1F2A1F22, 0x1F2B1F23, 0x1F2C1F24, 0x1F2D1F25, 0x1F2E1F26, 0x1F2F1F27, 
0x1F381F30, 0x1F391F31, 0x1F3A1F32, 0x1F3B1F33, 0x1F3C1F34, 0x1F3D1F35, 0x1F3E1F36, 0x1F3F1F37, 
0x1F481F40, 0x1F491F41, 0x1F4A1F42, 0x1F4B1F43, 0x1F4C1F44, 0x1F4D1F45, 0x1F591F51, 0x1F5B1F53, 
0x1F5D1F55, 0x1F5F1F57, 0x1F681F60, 0x1F691F61, 0x1F6A1F62, 0x1F6B1F63, 0x1F6C1F64, 0x1F6D1F65, 
0x1F6E1F66, 0x1F6F1F67, 0x1F881F80, 0x1F891F81, 0x1F8A1F82, 0x1F8B1F83, 0x1F8C1F84, 0x1F8D1F85, 
0x1F8E1F86, 0x1F8F1F87, 0x1F981F90, 0x1F991F91, 0x1F9A1F92, 0x1F9B1F93, 0x1F9C1F94, 0x1F9D1F95, 
0x1F9E1F96, 0x1F9F1F97, 0x1FA81FA0, 0x1FA91FA1, 0x1FAA1FA2, 0x1FAB1FA3, 0x1FAC1FA4, 0x1FAD1FA5, 
0x1FAE1FA6, 0x1FAF1FA7, 0x1FB81FB0, 0x1FB91FB1, 0x1FBA1F70, 0x1FBB1F71, 0x1FBC1FB3, 0x1FC81F72, 
0x1FC91F73, 0x1FCA1F74, 0x1FCB1F75, 0x1FCC1FC3, 0x1FD81FD0, 0x1FD91FD1, 0x1FDA1F76, 0x1FDB1F77, 
0x1FE81FE0, 0x1FE91FE1, 0x1FEA1F7A, 0x1FEB1F7B, 0x1FEC1FE5, 0x1FF81F78, 0x1FF91F79, 0x1FFA1F7C, 
0x1FFB1F7D, 0x1FFC1FF3, 0x212603C9, 0x212A006B, 0x212B00E5, 0x21602170, 0x21612171, 0x21622172, 
0x21632173, 0x21642174, 0x21652175, 0x21662176, 0x21672177, 0x21682178, 0x21692179, 0x216A217A, 
0x216B217B, 0x216C217C, 0x216D217D, 0x216E217E, 0x216F217F, 0x24B624D0, 0x24B724D1, 0x24B824D2, 
0x24B924D3, 0x24BA24D4, 0x24BB24D5, 0x24BC24D6, 0x24BD24D7, 0x24BE24D8, 0x24BF24D9, 0x24C024DA, 
0x24C124DB, 0x24C224DC, 0x24C324DD, 0x24C424DE, 0x24C524DF, 0x24C624E0, 0x24C724E1, 0x24C824E2, 
0x24C924E3, 0x24CA24E4, 0x24CB24E5, 0x24CC24E6, 0x24CD24E7, 0x24CE24E8, 0x24CF24E9, 0xFF21FF41, 
0xFF22FF42, 0xFF23FF43, 0xFF24FF44, 0xFF25FF45, 0xFF26FF46, 0xFF27FF47, 0xFF28FF48, 0xFF29FF49, 
0xFF2AFF4A, 0xFF2BFF4B, 0xFF2CFF4C, 0xFF2DFF4D, 0xFF2EFF4E, 0xFF2FFF4F, 0xFF30FF50, 0xFF31FF51, 
0xFF32FF52, 0xFF33FF53, 0xFF34FF54, 0xFF35FF55, 0xFF36FF56, 0xFF37FF57, 0xFF38FF58, 0xFF39FF59, 
0xFF3AFF5A, 
// 713 entries
];
/// Flash `swf_to_lowercase` for one UCS2 code unit (Ruffle `wstr::utils`):
/// ASCII fast path + binary search in the packed table.
fn swf_to_lowercase(c: u16) -> u16 {
    if c < 0x80 {
        return (c as u8).to_ascii_lowercase() as u16;
    }
    match LOWERCASE_PACKED.binary_search_by(|&e| (e >> 16).cmp(&(c as u32))) {
        Ok(i) => (LOWERCASE_PACKED[i] & 0xFFFF) as u16,
        Err(_) => c,
    }
}

/// Materialize a string as UTF-16 code units (AVM2 string order).
fn to_utf16_units(s: &str) -> Vec<u16> {
    let mut v = Vec::with_capacity(s.len());
    for c in s.chars() {
        let mut buf = [0u16; 2];
        v.extend_from_slice(c.encode_utf16(&mut buf));
    }
    v
}

/// Compare two strings as Flash does for `sort(0)`: UTF-16 code unit order.
/// (Not Unicode code point order — they differ for strings mixing U+E000..
/// U+FFFF BMP characters with supplementary-plane characters.)
fn cmp_utf16(a: &str, b: &str) -> Ordering {
    to_utf16_units(a).cmp(&to_utf16_units(b))
}

/// Compare as `sort(Array.CASEINSENSITIVE)`: map every UTF-16 code unit
/// through the Flash case table, then compare unit sequences (Ruffle's
/// `str_cmp_ignore_case`).
fn cmp_units_ignore_case(a: &str, b: &str) -> Ordering {
    let ma: Vec<u16> = to_utf16_units(a).into_iter().map(swf_to_lowercase).collect();
    let mb: Vec<u16> = to_utf16_units(b).into_iter().map(swf_to_lowercase).collect();
    ma.cmp(&mb)
}

// ---------------------------------------------------------------------------
// Comparison modes
// ---------------------------------------------------------------------------

/// `sort(0)`-style comparison: coerce both values to string (host) and
/// compare in UTF-16 code unit order.
pub fn compare_string_case_sensitive(
    host: &mut impl SortHost,
    a: &SortValue,
    b: &SortValue,
) -> Result<Ordering, SortError> {
    let sa = host.to_string(a)?;
    let sb = host.to_string(b)?;
    Ok(cmp_utf16(&sa, &sb))
}

/// `sort(Array.CASEINSENSITIVE)` comparison: Flash-case-folded unit compare.
pub fn compare_string_case_insensitive(
    host: &mut impl SortHost,
    a: &SortValue,
    b: &SortValue,
) -> Result<Ordering, SortError> {
    let sa = host.to_string(a)?;
    let sb = host.to_string(b)?;
    Ok(cmp_units_ignore_case(&sa, &sb))
}

/// The NUMERIC comparison's NaN rules (avmplus `compare_numbers`):
/// NaN == NaN → Equal; a lone NaN → Greater (NaN sorts last ascending);
/// otherwise the partial order.
fn nan_order(a: f64, b: f64) -> Ordering {
    if a.is_nan() && b.is_nan() {
        Ordering::Equal
    } else if a.is_nan() {
        Ordering::Greater
    } else if b.is_nan() {
        Ordering::Less
    } else {
        // both non-NaN (possibly ±Infinity) — partial_cmp is always Some
        a.partial_cmp(&b).unwrap_or(Ordering::Equal)
    }
}

/// `sort(Array.NUMERIC)` comparison (SWF ≥ 11 semantics): coerce to number
/// (host), then the NaN rules above.
pub fn compare_numeric(
    host: &mut impl SortHost,
    a: &SortValue,
    b: &SortValue,
) -> Result<Ordering, SortError> {
    let na = host.to_number(a)?;
    let nb = host.to_number(b)?;
    Ok(nan_order(na, nb))
}

/// The SWF < 11 integer atom trick (avmplus `atomFromIntptrValue`, Mozilla
/// bug 524122): `(a << 3 | 6) - (b << 3 | 6)` with 32-bit wrapping. Produces
/// wrong orderings for large integers — e.g. `(0x20000000, 1)` compares Less
/// although 2^29 > 1. Uses wrapping arithmetic so it never panics (Ruffle's
/// release-mode `i32` shift has identical bits).
pub fn compare_numeric_compat_int(a: i32, b: i32) -> Ordering {
    let x = a.wrapping_mul(8) | 6;
    let y = b.wrapping_mul(8) | 6;
    x.wrapping_sub(y).cmp(&0)
}

/// Ruffle's `Value::normalize` restricted to what the compat path needs:
/// `Int` stays; `Number` becomes an integer only when it is integral and
/// fits i32 (like Ruffle's `fits_in_value_integer_i32` promotion).
fn normalize_int(v: &SortValue) -> Option<i32> {
    match v {
        SortValue::Int(i) => Some(*i),
        SortValue::Number(f) if f.fract() == 0.0 && *f >= i32::MIN as f64 && *f <= i32::MAX as f64 => {
            Some(*f as i32)
        }
        _ => None,
    }
}

/// `compare_numeric_slow`: with `compat` (SWF < 11) and both values
/// integer-valued, the buggy atom trick applies; otherwise the modern
/// coerce-to-number path.
pub fn compare_numeric_slow(
    host: &mut impl SortHost,
    a: &SortValue,
    b: &SortValue,
    compat: bool,
) -> Result<Ordering, SortError> {
    if compat {
        if let (Some(x), Some(y)) = (normalize_int(a), normalize_int(b)) {
            return Ok(compare_numeric_compat_int(x, y));
        }
    }
    compare_numeric(host, a, b)
}

// ---------------------------------------------------------------------------
// qsort (avmplus QuickSort port)
// ---------------------------------------------------------------------------

/// A port of the avmplus QuickSort that Ruffle uses for `Array.sort` and
/// `Vector.sort` (https://github.com/adobe/avmplus/blob/master/core/ArrayClass.cpp#L637):
///
/// * empty / one-element slices are trivially sorted;
/// * two elements: swap when out of order;
/// * three elements: the insertion-sort network above;
/// * otherwise: the **middle** element becomes the pivot (swapped to the
///   front), a two-ended partition moves greater elements left / smaller
///   elements right, and the pivot lands at its final position;
/// * both partitions are sorted, the **smaller one first** (Ruffle swaps them
///   when equal-or-larger).
///
/// The comparison function is fallible (an error aborts immediately, leaving
/// pending partitions unsorted — exactly like Ruffle's `?` propagation) and
/// need not define a total order; with an inconsistent comparator the slice
/// is permuted arbitrarily without error.
///
/// Comparisons always read the **live** slice (elements move as the partition
/// proceeds). Ruffle's recursion is reproduced exactly with an explicit LIFO
/// worklist: the smaller partition is processed first, and a partition's whole
/// subtree completes before the larger partition starts, so the comparator
/// call sequence — observable through reentrant side effects — matches the
/// recursive port. Unlike recursion, deep pathological inputs cannot overflow
/// the stack.
pub fn qsort<T, E>(
    slice: &mut [T],
    cmp: &mut impl FnMut(&T, &T) -> Result<Ordering, E>,
) -> Result<(), E> {
    let mut stack: Vec<(usize, usize)> = Vec::new();
    let mut range = (0usize, slice.len());
    loop {
        let (start, end) = range;
        let len = end - start;

        if len <= 1 {
            match stack.pop() {
                Some(r) => {
                    range = r;
                    continue;
                }
                None => return Ok(()),
            }
        }

        if len == 2 {
            // Fast path for two elements.
            if cmp(&slice[start], &slice[start + 1])?.is_gt() {
                slice.swap(start, start + 1);
            }
            match stack.pop() {
                Some(r) => range = r,
                None => return Ok(()),
            }
            continue;
        }

        if len == 3 {
            // Fast path for three elements.
            let (a, b, c) = (start, start + 1, start + 2);
            if cmp(&slice[a], &slice[b])?.is_gt() {
                slice.swap(a, b);
            }
            if cmp(&slice[b], &slice[c])?.is_gt() {
                slice.swap(b, c);
                if cmp(&slice[a], &slice[b])?.is_gt() {
                    slice.swap(a, b);
                }
            }
            match stack.pop() {
                Some(r) => range = r,
                None => return Ok(()),
            }
            continue;
        }

        // len >= 4: select the middle element as the pivot, move it to the
        // front, then partition from both ends.
        let mid = start + len / 2;
        slice.swap(start, mid);

        let mut left = 0usize;
        let mut right = len;
        loop {
            // Find an element greater than the pivot from the left.
            loop {
                left += 1;
                if left >= len || cmp(&slice[start + left], &slice[start])?.is_gt() {
                    break;
                }
            }
            // Find an element lower than the pivot from the right.
            loop {
                right -= 1;
                if right == 0 || cmp(&slice[start + right], &slice[start])?.is_lt() {
                    break;
                }
            }
            if right < left {
                break;
            }
            slice.swap(start + left, start + right);
        }

        // Put the pivot in its final position.
        slice.swap(start, start + right);

        // [start..start+right) lower, pivot at start+right, [start+left..end) higher.
        // Process the smaller partition first (Ruffle swaps on `>=`), pushing
        // the larger one for later — the LIFO order reproduces the recursive
        // call sequence exactly.
        let fst_len = right;
        let snd_len = len - left;
        if fst_len >= snd_len {
            if fst_len > 0 {
                stack.push((start, start + right));
            }
            if snd_len > 0 {
                range = (start + left, end);
                continue;
            }
        } else {
            if snd_len > 0 {
                stack.push((start + left, end));
            }
            if fst_len > 0 {
                range = (start, start + right);
                continue;
            }
        }
        match stack.pop() {
            Some(r) => range = r,
            None => return Ok(()),
        }
    }
}

// ---------------------------------------------------------------------------
// The full Vector.sort pipeline
// ---------------------------------------------------------------------------

/// What [`vector_sort`] decided the storage should end up as.
#[derive(Clone, Debug)]
pub struct VectorSortOutput {
    /// The final storage contents: the sorted snapshot, or — when the result
    /// is discarded (`RETURN_INDEXED_ARRAY`, or a `UNIQUESORT` violation) —
    /// the **original** order.
    pub values: Vec<SortValue>,
    /// Whether the caller should write the contents back into the vector.
    /// `false` means Ruffle leaves the original storage untouched (the sort
    /// still ran, so comparator side effects happened).
    pub replace_storage: bool,
    /// Whether no comparison ever returned `Equal` (only meaningful when
    /// `UNIQUESORT` is set; reported regardless, like Ruffle's flag).
    pub unique_satisfied: bool,
}

/// The `Vector.<T>.sort` pipeline over an already-snapshotted storage
/// (Ruffle: `let mut values: Vec<_> = vector.storage().iter().collect();`).
///
/// Dispatch (exactly Ruffle's): user comparator → its Number return's sign
/// (NaN → Equal); else `NUMERIC` → [`compare_numeric_slow`]; else
/// `CASE_INSENSITIVE` → Flash-folded unit compare; else case-sensitive unit
/// compare. `DESCENDING` reverses every non-Equal result *after* the
/// Equal/UNIQUESORT check.
///
/// Post-processing (exactly Ruffle's): `RETURN_INDEXED_ARRAY` → discard
/// (original order, `replace_storage = false`); `UNIQUESORT` violation →
/// discard; otherwise → sorted snapshot with `replace_storage = true` (the
/// caller replaces the whole storage, so reentrant mutations made during the
/// sort are overwritten — Ruffle's `replace_storage` semantics).
///
/// A host error aborts the sort immediately (`Err`): the caller must not
/// write anything back, leaving the original vector untouched.
pub fn vector_sort(
    values: Vec<SortValue>,
    host: &mut impl SortHost,
    parsed: &ParsedSortArgs,
    numeric_compat: bool,
) -> Result<VectorSortOutput, SortError> {
    let options = parsed.options;
    let comparator = parsed.comparator;

    // Ruffle keeps the original in storage and sorts a copy; when the result
    // may be discarded we need the original order back, so snapshot it here.
    let may_discard = options.contains(SortOptions::RETURN_INDEXED_ARRAY)
        || options.contains(SortOptions::UNIQUE_SORT);
    let original = if may_discard { Some(values.clone()) } else { None };

    let mut values = values;
    let mut unique_satisfied = true;

    qsort(&mut values, &mut |a, b| {
        let cmp = if let Some(id) = comparator {
            let order = host.call_comparator(id, a, b)?;
            if order > 0.0 {
                Ordering::Greater
            } else if order < 0.0 {
                Ordering::Less
            } else {
                // includes NaN: neither > nor < → Equal
                Ordering::Equal
            }
        } else if options.contains(SortOptions::NUMERIC) {
            compare_numeric_slow(host, a, b, numeric_compat)?
        } else if options.contains(SortOptions::CASE_INSENSITIVE) {
            compare_string_case_insensitive(host, a, b)?
        } else {
            compare_string_case_sensitive(host, a, b)?
        };
        Ok(if cmp == Ordering::Equal {
            unique_satisfied = false;
            Ordering::Equal
        } else if options.contains(SortOptions::DESCENDING) {
            cmp.reverse()
        } else {
            cmp
        })
    })?;

    if options.contains(SortOptions::RETURN_INDEXED_ARRAY) {
        // NOTE: RETURNINDEXEDARRAY does NOT actually return anything useful.
        // The actual sorting still happens, but the results are discarded.
        return Ok(VectorSortOutput {
            values: original.unwrap_or_default(),
            replace_storage: false,
            unique_satisfied,
        });
    }

    if options.contains(SortOptions::UNIQUE_SORT) && !unique_satisfied {
        return Ok(VectorSortOutput {
            values: original.unwrap_or_default(),
            replace_storage: false,
            unique_satisfied,
        });
    }

    Ok(VectorSortOutput {
        values,
        replace_storage: true,
        unique_satisfied,
    })
}

// ===========================================================================
// Tests
// ===========================================================================

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;
    use std::rc::Rc;

    // ---- mock host ----

    struct MockHost {
        comparator: Option<Box<dyn Fn(&SortValue, &SortValue) -> Result<f64, SortError>>>,
        fail_at_call: Option<usize>,
        calls: usize,
    }

    impl MockHost {
        fn new() -> MockHost {
            MockHost {
                comparator: None,
                fail_at_call: None,
                calls: 0,
            }
        }
        fn with_cmp(
            f: impl Fn(&SortValue, &SortValue) -> Result<f64, SortError> + 'static,
        ) -> MockHost {
            MockHost {
                comparator: Some(Box::new(f)),
                ..MockHost::new()
            }
        }
    }

    impl SortHost for MockHost {
        fn call_comparator(
            &mut self,
            _comparator: usize,
            a: &SortValue,
            b: &SortValue,
        ) -> Result<f64, SortError> {
            self.calls += 1;
            if let Some(n) = self.fail_at_call {
                if self.calls == n {
                    return Err(SortError::Host("boom".to_string()));
                }
            }
            match &self.comparator {
                Some(f) => f(a, b),
                None => panic!("MockHost without comparator"),
            }
        }
        fn to_string(&mut self, v: &SortValue) -> Result<String, SortError> {
            Ok(as3_string(v))
        }
        fn to_number(&mut self, v: &SortValue) -> Result<f64, SortError> {
            Ok(as3_number(v))
        }
    }

    /// AS3-flavoured coercions for the mock (integers render identically to
    /// Flash's Number.toString for the values used in these tests).
    fn as3_string(v: &SortValue) -> String {
        match v {
            SortValue::Undefined => "undefined".to_string(),
            SortValue::Null => "null".to_string(),
            SortValue::Bool(true) => "true".to_string(),
            SortValue::Bool(false) => "false".to_string(),
            SortValue::Int(i) => i.to_string(),
            SortValue::Number(f) => {
                if f.fract() == 0.0 && f.is_finite() && f.abs() < 1e15 {
                    format!("{}", *f as i64)
                } else {
                    format!("{}", f)
                }
            }
            SortValue::Str(s) => s.clone(),
            SortValue::Object(id) => format!("Object@{}", id),
        }
    }

    fn as3_number(v: &SortValue) -> f64 {
        match v {
            SortValue::Undefined => f64::NAN,
            SortValue::Null => 0.0,
            SortValue::Bool(true) => 1.0,
            SortValue::Bool(false) => 0.0,
            SortValue::Int(i) => *i as f64,
            SortValue::Number(f) => *f,
            SortValue::Str(s) => s.trim().parse::<f64>().unwrap_or(f64::NAN),
            SortValue::Object(_) => f64::NAN,
        }
    }

    fn s(v: &str) -> SortValue {
        SortValue::Str(v.to_string())
    }
    fn iv(v: i32) -> SortValue {
        SortValue::Int(v)
    }
    fn nv(v: f64) -> SortValue {
        SortValue::Number(v)
    }

    fn parse(options: SortOptions) -> ParsedSortArgs {
        ParsedSortArgs {
            comparator: None,
            options,
        }
    }

    fn run(values: Vec<SortValue>, options: SortOptions) -> VectorSortOutput {
        let mut host = MockHost::new();
        vector_sort(values, &mut host, &parse(options), false).unwrap()
    }

    fn run_str(input: &[&str], options: SortOptions) -> Vec<String> {
        let values: Vec<SortValue> = input.iter().map(|x| s(x)).collect();
        let out = run(values, options);
        assert!(out.replace_storage);
        out.values
            .iter()
            .map(|v| match v {
                SortValue::Str(x) => x.clone(),
                other => panic!("expected Str, got {:?}", other),
            })
            .collect()
    }

    fn as_ints(values: &[SortValue]) -> Vec<i32> {
        values
            .iter()
            .map(|v| match v {
                SortValue::Int(i) => *i,
                other => panic!("expected Int, got {:?}", other),
            })
            .collect()
    }

    // ---- SortOptions ----

    #[test]
    fn options_bits() {
        assert_eq!(SortOptions::CASE_INSENSITIVE.bits(), 1);
        assert_eq!(SortOptions::DESCENDING.bits(), 2);
        assert_eq!(SortOptions::UNIQUE_SORT.bits(), 4);
        assert_eq!(SortOptions::RETURN_INDEXED_ARRAY.bits(), 8);
        assert_eq!(SortOptions::NUMERIC.bits(), 16);
        assert_eq!(SortOptions::empty().bits(), 0);
        assert!(SortOptions::empty().is_empty());
        assert_eq!(SortOptions::from_bits_truncate(255).bits(), 31);
        assert_eq!(SortOptions::from_bits_truncate(0x21).bits(), 1);
        assert_eq!(SortOptions::from_bits_truncate(0xE0).bits(), 0);
        let combined = SortOptions::NUMERIC | SortOptions::DESCENDING;
        assert!(combined.contains(SortOptions::NUMERIC));
        assert!(combined.contains(SortOptions::DESCENDING));
        assert!(!combined.contains(SortOptions::UNIQUE_SORT));
    }

    #[test]
    fn options_from_number_corpus() {
        // corpus: vector_sort_arguments output.ruffle.txt
        assert_eq!(SortOptions::from_number(16.0), SortOptions::NUMERIC);
        assert_eq!(SortOptions::from_number(16.7), SortOptions::NUMERIC);
        assert_eq!(SortOptions::from_number(272.0), SortOptions::NUMERIC);
        assert_eq!(SortOptions::from_number(-16.0), SortOptions::NUMERIC);
        assert_eq!(SortOptions::from_number(4294967312.0), SortOptions::NUMERIC);
        assert_eq!(SortOptions::from_number(256.0), SortOptions::empty());
        assert_eq!(SortOptions::from_number(0.0), SortOptions::empty());
        // ECMA ToUint32: non-finite → 0 (NOT Rust's saturating `as i32`)
        assert_eq!(SortOptions::from_number(f64::NAN), SortOptions::empty());
        assert_eq!(SortOptions::from_number(f64::INFINITY), SortOptions::empty());
        assert_eq!(SortOptions::from_number(f64::NEG_INFINITY), SortOptions::empty());
        // 1e10 mod 2^32 = 1410065408, low byte 0
        assert_eq!(SortOptions::from_number(1e10), SortOptions::empty());
        // -1 → ToUint32 0xFFFFFFFF → i32 -1 → u8 255 → all five bits
        let all = SortOptions::from_number(-1.0);
        assert_eq!(all.bits(), 31);
        assert!(all.contains(SortOptions::RETURN_INDEXED_ARRAY));
        assert!(all.contains(SortOptions::NUMERIC));
    }

    // ---- argument parsing ----

    #[test]
    fn parse_arg_count_errors() {
        let qual = "Vector$int/http://adobe.com/AS3/2006/builtin";
        let e = parse_sort_args(&[], qual).unwrap_err();
        assert_eq!(
            e.to_string(),
            "Error #1063: Argument count mismatch on Vector$int/http://adobe.com/AS3/2006/builtin::sort(). Expected 1, got 0."
        );
        let args2 = [SortArg::Number(1.0), SortArg::Number(2.0)];
        let e = parse_sort_args(&args2, qual).unwrap_err();
        assert!(e.to_string().ends_with("Expected 1, got 2."));
        // Ruffle's qualifier spelling differs from Flash's
        let e = parse_sort_args(&[], "Vector.<int>/http://adobe.com/AS3/2006/builtin").unwrap_err();
        assert_eq!(
            e.to_string(),
            "Error #1063: Argument count mismatch on Vector.<int>/http://adobe.com/AS3/2006/builtin::sort(). Expected 1, got 0."
        );
    }

    #[test]
    fn parse_number_and_function_args() {
        let p = parse_sort_args(&[SortArg::Number(16.0)], "q").unwrap();
        assert_eq!(p, ParsedSortArgs { comparator: None, options: SortOptions::NUMERIC });
        let p = parse_sort_args(&[SortArg::Number(0.0)], "q").unwrap();
        assert_eq!(p.options, SortOptions::empty());
        let p = parse_sort_args(&[SortArg::Number(-1.0)], "q").unwrap();
        assert_eq!(p.options.bits(), 31);
        let p = parse_sort_args(&[SortArg::Comparator(9)], "q").unwrap();
        assert_eq!(p, ParsedSortArgs { comparator: Some(9), options: SortOptions::empty() });
    }

    #[test]
    fn parse_other_arg_1034_messages() {
        for (debug, expected) in [
            ("\"16\"", "Error #1034: Type Coercion failed: cannot convert \"16\" to Function."),
            ("\"abc\"", "Error #1034: Type Coercion failed: cannot convert \"abc\" to Function."),
            ("true", "Error #1034: Type Coercion failed: cannot convert true to Function."),
            ("null", "Error #1034: Type Coercion failed: cannot convert null to Function."),
            ("undefined", "Error #1034: Type Coercion failed: cannot convert undefined to Function."),
            ("Object@0", "Error #1034: Type Coercion failed: cannot convert Object@0 to Function."),
            ("[]@0", "Error #1034: Type Coercion failed: cannot convert []@0 to Function."),
            ("Number$", "Error #1034: Type Coercion failed: cannot convert Number$ to Function."),
        ] {
            let e = parse_sort_args(&[SortArg::Other(debug)], "q").unwrap_err();
            assert_eq!(e.to_string(), expected, "debug string {}", debug);
            assert!(matches!(e, SortError::TypeCoercion { .. }));
        }
    }

    // ---- qsort fast paths and order fingerprints ----

    #[test]
    fn qsort_two_element_fastpath() {
        assert_eq!(run_str(&["true", "false"], SortOptions::empty()), ["false", "true"]);
        assert_eq!(
            run_str(&["true", "false"], SortOptions::DESCENDING),
            ["true", "false"]
        );
        let out = run(vec![iv(2), iv(1)], SortOptions::NUMERIC);
        assert_eq!(as_ints(&out.values), [1, 2]);
        let out = run(vec![iv(1), iv(2)], SortOptions::NUMERIC);
        assert_eq!(as_ints(&out.values), [1, 2]);
        // empty and single element
        let out = run(vec![], SortOptions::empty());
        assert!(out.values.is_empty() && out.replace_storage && out.unique_satisfied);
        let out = run(vec![s("x")], SortOptions::empty());
        assert_eq!(out.values, vec![s("x")]);
    }

    #[test]
    fn qsort_three_element_fastpath() {
        assert_eq!(run_str(&["3", "1", "3"], SortOptions::empty()), ["1", "3", "3"]);
        assert_eq!(run_str(&["3", "3", "1"], SortOptions::empty()), ["1", "3", "3"]);
        assert_eq!(run_str(&["1", "3", "2"], SortOptions::empty()), ["1", "2", "3"]);
    }

    #[test]
    fn qsort_five_element_numeric() {
        // corpus: b_int = [5,16,8,24,8] after NUMERIC (first mutating sort)
        let out = run(
            vec![iv(5), iv(16), iv(8), iv(24), iv(8)],
            SortOptions::NUMERIC,
        );
        assert_eq!(as_ints(&out.values), [5, 8, 8, 16, 24]);
    }

    #[test]
    fn qsort_fingerprint_all_equal_numeric() {
        // corpus (output.ruffle.txt): NUMERIC on ["b","A","c","B"] coerces
        // every string to NaN → all comparisons Equal → the qsort permutation
        // is [c, A, b, B]. This pins the exact algorithm (pivot middle,
        // partition, no recursion for n=4).
        let input = vec![s("b"), s("A"), s("c"), s("B")];
        let out = run(input, SortOptions::NUMERIC);
        assert_eq!(
            out.values,
            vec![s("c"), s("A"), s("b"), s("B")]
        );
        // corpus sort(18) = NUMERIC|DESCENDING: Equal results are not
        // reversed → same permutation
        let out = run(
            vec![s("b"), s("A"), s("c"), s("B")],
            SortOptions::NUMERIC | SortOptions::DESCENDING,
        );
        assert_eq!(out.values, vec![s("c"), s("A"), s("b"), s("B")]);
    }

    #[test]
    fn string_sort_modes() {
        // corpus: [3,20,1,10] string sorts
        assert_eq!(
            run_str(&["3", "20", "1", "10"], SortOptions::empty()),
            ["1", "10", "20", "3"]
        );
        assert_eq!(
            run_str(&["3", "20", "1", "10"], SortOptions::DESCENDING),
            ["3", "20", "10", "1"]
        );
        // corpus: [b,A,c,B] case-sensitive / case-insensitive
        assert_eq!(
            run_str(&["b", "A", "c", "B"], SortOptions::empty()),
            ["A", "B", "b", "c"]
        );
        assert_eq!(
            run_str(&["b", "A", "c", "B"], SortOptions::CASE_INSENSITIVE),
            ["A", "B", "b", "c"]
        );
        assert_eq!(
            run_str(&["b", "A", "c", "B"], SortOptions::DESCENDING),
            ["c", "b", "B", "A"]
        );
    }

    #[test]
    fn descending_inverts_non_equal() {
        // comparator mode + DESCENDING
        let mut host = MockHost::with_cmp(|a, b| {
            Ok(as3_number(a) - as3_number(b))
        });
        let parsed = ParsedSortArgs { comparator: Some(0), options: SortOptions::DESCENDING };
        let out = vector_sort(
            vec![iv(3), iv(20), iv(1), iv(10)],
            &mut host,
            &parsed,
            false,
        )
        .unwrap();
        assert_eq!(as_ints(&out.values), [20, 10, 3, 1]);
    }

    #[test]
    fn comparator_mode_and_return_mapping() {
        // corpus: sort(cmp) with cmp = x - y on [3,20,1,10] → [1,3,10,20]
        let mut host = MockHost::with_cmp(|a, b| Ok(as3_number(a) - as3_number(b)));
        let parsed = ParsedSortArgs { comparator: Some(3), options: SortOptions::empty() };
        let out = vector_sort(vec![iv(3), iv(20), iv(1), iv(10)], &mut host, &parsed, false).unwrap();
        assert_eq!(as_ints(&out.values), [1, 3, 10, 20]);
        assert!(host.calls > 0);

        // return-value → Ordering mapping, two-element vectors:
        //   +2.5 → Greater → swap; -0.5 → Less → keep; NaN/0 → Equal → keep
        for (ret, expected) in [
            (2.5_f64, vec![iv(2), iv(1)]),
            (-0.5, vec![iv(1), iv(2)]),
            (f64::NAN, vec![iv(1), iv(2)]),
            (0.0, vec![iv(1), iv(2)]),
        ] {
            let mut host = MockHost::with_cmp(move |_a, _b| Ok(ret));
            let parsed = ParsedSortArgs { comparator: Some(0), options: SortOptions::empty() };
            let out = vector_sort(vec![iv(1), iv(2)], &mut host, &parsed, false).unwrap();
            assert_eq!(out.values, expected, "return {}", ret);
        }
    }

    // ---- numeric / NaN ----

    #[test]
    fn numeric_nan_order() {
        // corpus: b_number = [5,NaN,-5,0,NaN]; NUMERIC → NaN last
        let out = run(
            vec![iv(5), nv(f64::NAN), iv(-5), iv(0), nv(f64::NAN)],
            SortOptions::NUMERIC,
        );
        assert_eq!(as_ints(&out.values[..3]), [-5, 0, 5]);
        assert!(matches!(out.values[3], SortValue::Number(f) if f.is_nan()));
        assert!(matches!(out.values[4], SortValue::Number(f) if f.is_nan()));

        // corpus: DESCENDING → NaN first
        let out = run(
            vec![iv(5), nv(f64::NAN), iv(-5), iv(0), nv(f64::NAN)],
            SortOptions::NUMERIC | SortOptions::DESCENDING,
        );
        assert!(matches!(out.values[0], SortValue::Number(f) if f.is_nan()));
        assert!(matches!(out.values[1], SortValue::Number(f) if f.is_nan()));
        assert_eq!(as_ints(&out.values[2..]), [5, 0, -5]);
    }

    #[test]
    fn numeric_strings_coerce() {
        // Ruffle: NUMERIC on strings coerces (non-numeric → NaN, no error —
        // unlike Flash, which raises #1034; see test.toml known_failure).
        // All-NaN input → the qsort permutation fingerprint from the corpus.
        let out = run(
            vec![s("b"), s("A"), s("c"), s("B")],
            SortOptions::NUMERIC,
        );
        assert_eq!(out.values, vec![s("c"), s("A"), s("b"), s("B")]);
        // numeric strings sort by value
        let out = run(
            vec![s("986"), s("4"), s("13"), s("12.5"), s("1")],
            SortOptions::NUMERIC,
        );
        assert_eq!(
            out.values,
            vec![s("1"), s("4"), s("12.5"), s("13"), s("986")]
        );
    }

    #[test]
    fn compat_numeric_atom_trick() {
        // the SWF<11 bug: large integers compare wrong
        assert_eq!(compare_numeric_compat_int(0x20000000, 1), Ordering::Less); // 2^29 > 1 in truth!
        // note: the wrapping subtraction itself overflows here and flips the
        // result back to Greater — that IS the bug behavior (Ruffle wraps too)
        assert_eq!(compare_numeric_compat_int(0x10000000, 0x0FFFFFFF), Ordering::Greater);
        assert_eq!(compare_numeric_compat_int(1, 2), Ordering::Less);
        assert_eq!(compare_numeric_compat_int(2, 1), Ordering::Greater);
        assert_eq!(compare_numeric_compat_int(3, 3), Ordering::Equal);
        assert_eq!(compare_numeric_compat_int(-1, 1), Ordering::Less);

        // through compare_numeric_slow: compat applies to integer-valued values
        let mut host = MockHost::new();
        assert_eq!(
            compare_numeric_slow(&mut host, &iv(0x20000000), &iv(1), true).unwrap(),
            Ordering::Less
        );
        assert_eq!(
            compare_numeric_slow(&mut host, &iv(0x20000000), &iv(1), false).unwrap(),
            Ordering::Greater
        );
        // Number that normalizes to an integer also takes the compat path
        assert_eq!(
            compare_numeric_slow(&mut host, &nv(536870912.0), &nv(1.0), true).unwrap(),
            Ordering::Less
        );
        // non-integer values never take the compat path
        assert_eq!(
            compare_numeric_slow(&mut host, &nv(2.5), &nv(1.5), true).unwrap(),
            Ordering::Greater
        );
        // strings are not integers → coerce path (Ruffle: NaN for "b")
        assert_eq!(
            compare_numeric_slow(&mut host, &s("b"), &s("A"), true).unwrap(),
            Ordering::Equal
        );
    }

    // ---- case-insensitive / UTF-16 order ----

    #[test]
    fn case_insensitive_non_ascii() {
        let mut host = MockHost::new();
        // À (U+00C0) folds to à (U+00E0) — NOT to "a"
        assert_eq!(
            compare_string_case_insensitive(&mut host, &s("\u{00C0}"), &s("\u{00E0}")).unwrap(),
            Ordering::Equal
        );
        assert_eq!(
            compare_string_case_insensitive(&mut host, &s("\u{00C0}"), &s("a")).unwrap(),
            Ordering::Greater
        );
        // İ (U+0130) folds to plain "i" in Flash (differs from Rust's to_lowercase!)
        assert_eq!(
            compare_string_case_insensitive(&mut host, &s("\u{0130}"), &s("i")).unwrap(),
            Ordering::Equal
        );
        // fullwidth folding
        assert_eq!(
            compare_string_case_insensitive(&mut host, &s("\u{FF21}"), &s("\u{FF41}")).unwrap(),
            Ordering::Equal
        );
        // CJK passes through
        assert_eq!(
            compare_string_case_insensitive(&mut host, &s("\u{4E2D}"), &s("\u{4E2D}")).unwrap(),
            Ordering::Equal
        );
        // case-insensitive sort with a unique folded order
        assert_eq!(
            run_str(&["b", "A", "C"], SortOptions::CASE_INSENSITIVE),
            ["A", "b", "C"]
        );
    }

    #[test]
    fn utf16_order_not_codepoint_order() {
        let mut host = MockHost::new();
        // U+E000 vs U+10000: UTF-16 units E000 vs D83D... → E000 > D800-range
        // → Greater, while code point order would say Less.
        assert_eq!(
            compare_string_case_sensitive(&mut host, &s("\u{E000}"), &s("\u{10000}")).unwrap(),
            Ordering::Greater
        );
        // sanity: BMP ordering matches code point order
        assert_eq!(
            compare_string_case_sensitive(&mut host, &s("a"), &s("b")).unwrap(),
            Ordering::Less
        );
    }

    // ---- UNIQUESORT / RETURNINDEXEDARRAY ----

    #[test]
    fn unique_sort_restores_original() {
        // corpus: [3,1,3] with UNIQUESORT (string) → original kept
        let out = run_str_out(&["3", "1", "3"], SortOptions::UNIQUE_SORT);
        assert!(!out.replace_storage);
        assert_eq!(out.values, vec![s("3"), s("1"), s("3")]);
        // corpus: [5,16,8,24,8] NUMERIC|UNIQUE → duplicate 8s → original kept
        let out = run(
            vec![iv(5), iv(16), iv(8), iv(24), iv(8)],
            SortOptions::NUMERIC | SortOptions::UNIQUE_SORT,
        );
        assert!(!out.replace_storage);
        assert!(!out.unique_satisfied);
        assert_eq!(as_ints(&out.values), [5, 16, 8, 24, 8]);
        // corpus sort(5): [b,A,c,B] UNIQUE|CASE_INSENSITIVE → b/B fold-equal → original
        let out = run_str_out(
            &["b", "A", "c", "B"],
            SortOptions::UNIQUE_SORT | SortOptions::CASE_INSENSITIVE,
        );
        assert!(!out.replace_storage);
        assert_eq!(out.values, vec![s("b"), s("A"), s("c"), s("B")]);
        // no duplicates → sorted, replaced
        let out = run_str_out(&["3", "20", "1", "10"], SortOptions::UNIQUE_SORT);
        assert_eq!(out.values, vec![s("1"), s("10"), s("20"), s("3")]);
        assert!(out.replace_storage);
        assert!(out.unique_satisfied);
    }

    fn run_str_out(input: &[&str], options: SortOptions) -> VectorSortOutput {
        let values: Vec<SortValue> = input.iter().map(|x| s(x)).collect();
        run(values, options)
    }

    #[test]
    fn return_indexed_array_discards_but_runs() {
        // corpus sort(8): everything unchanged
        let out = run_str_out(&["3", "20", "1", "10"], SortOptions::RETURN_INDEXED_ARRAY);
        assert!(!out.replace_storage);
        assert_eq!(out.values, vec![s("3"), s("20"), s("1"), s("10")]);
        let out = run_str_out(&["b", "A", "c", "B"], SortOptions::RETURN_INDEXED_ARRAY);
        assert!(!out.replace_storage);
        assert_eq!(out.values, vec![s("b"), s("A"), s("c"), s("B")]);

        // the sort still RUNS with a comparator: calls happen, result discarded
        let mut host = MockHost::with_cmp(|a, b| Ok(as3_number(a) - as3_number(b)));
        let parsed = ParsedSortArgs {
            comparator: Some(0),
            options: SortOptions::RETURN_INDEXED_ARRAY,
        };
        let out = vector_sort(
            vec![iv(3), iv(20), iv(1), iv(10)],
            &mut host,
            &parsed,
            false,
        )
        .unwrap();
        assert!(host.calls > 0, "RETURNINDEXEDARRAY must still run the sort");
        assert!(!out.replace_storage);
        assert_eq!(as_ints(&out.values), [3, 20, 1, 10]);

        // corpus sort(24) = NUMERIC|RETURN_INDEXED_ARRAY → unchanged
        let out = run_str_out(
            &["3", "20", "1", "10"],
            SortOptions::NUMERIC | SortOptions::RETURN_INDEXED_ARRAY,
        );
        assert!(!out.replace_storage);
        assert_eq!(out.values, vec![s("3"), s("20"), s("1"), s("10")]);
    }

    // ---- error abort ----

    #[test]
    fn comparator_error_aborts_sort() {
        let mut host = MockHost::with_cmp(|a, b| Ok(as3_number(a) - as3_number(b)));
        host.fail_at_call = Some(2);
        let parsed = ParsedSortArgs { comparator: Some(0), options: SortOptions::empty() };
        let e = vector_sort(vec![iv(3), iv(20), iv(1), iv(10)], &mut host, &parsed, false).unwrap_err();
        assert_eq!(e, SortError::Host("boom".to_string()));
        assert_eq!(host.calls, 2);

        // string mode: to_number failure would surface the same way; here a
        // direct qsort error check:
        let mut v = vec![4, 3, 2, 1];
        let mut calls = 0;
        let r = qsort(&mut v, &mut |a: &i32, b: &i32| {
            calls += 1;
            if calls == 3 {
                Err(SortError::Host("nope".into()))
            } else {
                Ok(a.cmp(b))
            }
        });
        assert!(r.is_err());
    }

    // ---- reentrancy / holes ----

    #[test]
    fn reentrant_comparator_mutations_are_overwritten() {
        // Simulate a comparator that mutates the backing vector (push/pop)
        // during the sort: Ruffle sorts a snapshot and replaces the storage
        // wholesale at the end, so the mutations are lost.
        let extern_vec: Rc<RefCell<Vec<SortValue>>> = Rc::new(RefCell::new(Vec::new()));
        let ev = extern_vec.clone();
        let mut host = MockHost::with_cmp(move |a, b| {
            // reentrant mutation: append to the "vector"
            ev.borrow_mut().push(s("pushed"));
            if ev.borrow().len() > 50 {
                ev.borrow_mut().pop();
            }
            Ok(as3_number(a) - as3_number(b))
        });
        let parsed = ParsedSortArgs { comparator: Some(0), options: SortOptions::empty() };
        let out = vector_sort(
            vec![iv(3), iv(20), iv(1), iv(10)],
            &mut host,
            &parsed,
            false,
        )
        .unwrap();
        // the sorted snapshot is returned and replaces the storage:
        assert_eq!(as_ints(&out.values), [1, 3, 10, 20]);
        assert!(out.replace_storage);
        // the "vector" accumulated junk from the reentrant pushes — the
        // caller's replace_storage would wipe it (Ruffle semantics):
        assert!(!extern_vec.borrow().is_empty());
    }

    #[test]
    fn holes_sort_as_values() {
        // Vector holes are Undefined (Ruffle iterates raw storage).
        // String mode: "undefined" sorts by its characters.
        let out = run(
            vec![s("b"), SortValue::Undefined, s("a")],
            SortOptions::empty(),
        );
        assert_eq!(
            out.values,
            vec![s("a"), s("b"), SortValue::Undefined]
        );
        // NUMERIC mode: Undefined → NaN → last
        let out = run(
            vec![nv(2.0), SortValue::Undefined, nv(1.0)],
            SortOptions::NUMERIC,
        );
        assert!(matches!(out.values[2], SortValue::Undefined));
        assert_eq!(as3_number(&out.values[0]), 1.0);
        assert_eq!(as3_number(&out.values[1]), 2.0);
    }

    // ---- qsort robustness ----

    #[test]
    fn qsort_large_and_degenerate() {
        // 1000-element reverse-sorted input: the worklist must fully sort
        // without stack issues.
        let mut v: Vec<i32> = (0..1000).rev().collect();
        qsort(&mut v, &mut |a: &i32, b: &i32| -> Result<Ordering, SortError> { Ok(a.cmp(b)) }).unwrap();
        assert!(v.windows(2).all(|w| w[0] <= w[1]));
        assert_eq!(v[0], 0);
        assert_eq!(v[999], 999);

        // 10000 all-equal elements: arbitrary permutation, no error
        let mut v = vec![7_i32; 10000];
        qsort(&mut v, &mut |a: &i32, b: &i32| -> Result<Ordering, SortError> { Ok(a.cmp(b)) }).unwrap();
        assert!(v.iter().all(|&x| x == 7));

        // an inconsistent comparator must not error or loop forever
        let mut v: Vec<i32> = (0..64).collect();
        qsort(&mut v, &mut |_a: &i32, _b: &i32| -> Result<Ordering, SortError> { Ok(Ordering::Less) }).unwrap();
        assert_eq!(v.len(), 64);
    }
}