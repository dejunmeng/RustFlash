//! Flash `ByteArray.readMultiByte` / `writeMultiByte` charset codec for the
//! RustFlash AVM2 runtime — a neutral, dependency-free mirror of Ruffle's
//! behavior.
//!
//! # What Ruffle does (the behavior mirrored here)
//!
//! Ruffle resolves the charset label with `encoding_rs::Encoding::for_label`
//! and **falls back to UTF-8 for any label it does not know**
//! (`byte_array.rs`: `for_label(...).unwrap_or(UTF_8)`), then:
//!
//! * `readMultiByte(len, charSet)` — decodes the `len` bytes with the
//!   resolved encoding using encoding_rs's **lossy** decoder (invalid /
//!   incomplete sequences become U+FFFD; decoding never fails), then
//!   **truncates the result at the first NUL character** (Flash behavior,
//!   pinned by the `bytearray_string_null` corpus test).
//! * `writeMultiByte(value, charSet)` — encodes the string with the resolved
//!   encoding. UTF-16 is special-cased: Ruffle emits raw UTF-16 code units in
//!   the labeled byte order with **no BOM** (encoding_rs's UTF-16 encoder is
//!   broken — it emits UTF-8 — hence the manual loop). encoding_rs encoders
//!   are lossy too: unmappable characters become the ASCII string
//!   `&#<decimal code point>;` (e.g. `"Ā"` in windows-1252 → `&#256;`).
//!
//! This module provides exactly those pipelines ([`read_multibyte`] /
//! [`write_multibyte`]) plus strict variants that report unknown labels
//! ([`decode_charset`] / [`encode_charset`] → `Err(CharsetError::UnknownCharset)`).
//!
//! # Charset labels
//!
//! [`normalize_charset_name`] replicates encoding_rs's `for_label` matching:
//! leading/trailing `{0x09, 0x0A, 0x0C, 0x0D, 0x20}` are stripped, the label
//! **ends at the first interior whitespace** (interior whitespace is *not*
//! collapsed — `"utf 8"` is unknown), characters are limited to
//! `a-z 0-9 - _ : .` (uppercase folded), and labels longer than 19 characters
//! never match. 93 labels for the 14 supported encodings are embedded.
//!
//! Per the WHATWG Encoding Standard (followed by encoding_rs), the legacy
//! labels `us-ascii`, `ascii`, `iso-8859-1`, `latin1`, `l1`, `ANSI_X3.4-1968`
//! and friends all resolve to **windows-1252** — so `readMultiByte(n,
//! "iso-8859-1")` decodes `0x80..=0x9F` as cp1252 punctuation, and the five
//! undefined cp1252 slots (`0x81 0x8D 0x8F 0x90 0x9D`) become C1 control
//! characters U+0081/U+008D/U+008F/U+0090/U+009D — *not* U+FFFD. This is
//! Ruffle/WHATWG behavior; the Flash player itself used true Latin-1 there.
//!
//! # Supported encodings
//!
//! * `UTF-8` (`utf-8`, `utf8`, `unicode-1-1-utf-8`, ...) — WHATWG lossy decoder.
//! * `UTF-16LE` (`utf-16`, `utf-16le`, `unicode`, `ucs-2`, `unicodefeff`, ...) —
//!   BOM sniffing on decode; encode = raw code units, no BOM.
//! * `UTF-16BE` (`utf-16be`, `unicodefffe`).
//! * `windows-1252` (17 labels incl. `cp1252`, `iso-8859-1`, `latin1`,
//!   `us-ascii`, `ascii`, `l1`, `ANSI_X3.4-1968`).
//! * `windows-1251` (`cp1251`, `x-cp1251`), `ISO-8859-2` (`latin2`, `l2`, ...),
//!   `ISO-8859-15` (`l9`, ...), `KOI8-R` (`koi`, `koi8`, ...),
//!   `KOI8-U` (`koi8-ru`), `macintosh` (`mac`, `x-mac-roman`).
//! * `Shift_JIS` (`shift_jis`, `sjis`, `ms932`, `ms_kanji`, `windows-31j`,
//!   `csshiftjis`, `x-sjis`, `shift-jis`).
//! * `GBK` (`gbk`, `gb2312`, `gb_2312`, `gb_2312-80`, `csgb2312`, `chinese`,
//!   `x-gbk`, `iso-ir-58`, and **`gb18030` routed here** — see Limitations).
//! * `Big5` (`big5`, `csbig5`, `cn-big5`, `big5-hkscs`, `x-x-big5`).
//! * `EUC-KR` (`euc-kr`, `ksc5601`, `ksc_5601`, `ks_c_5601-1987`,
//!   `ks_c_5601-1989`, `korean`, `windows-949`, `iso-ir-149`, ...).
//!
//! Labels resolving to other encoding_rs encodings (`euc-jp`, the ISO-2022
//! family, `replacement`, windows-1250/1253..1258, ISO-8859-3..16, IBM866,
//! ...) are treated as **unknown** here and take the UTF-8 fallback path —
//! see Limitations.
//!
//! # Codec semantics (verified against encoding_rs 0.8.44, the crate Ruffle
//! # uses, and the Flash corpus tests `bytearray`, `bytearray_string_null`,
//! # `bytearray_utf16`)
//!
//! * **UTF-8**: the WHATWG lossy decoder — one U+FFFD per *maximal invalid
//!   subpart*; in-range overlong forms are **accepted** (`E0 A0 80` → U+0800,
//!   `ED 9F BF` → U+D7FF); surrogate-form (`ED A0 80`) and out-of-range
//!   (`F5..FF`) forms are rejected; a truncated sequence yields one U+FFFD
//!   and parsing resumes at the first unconsumed byte.
//! * **UTF-16**: a leading `FF FE` switches to LE and `FE FF` to BE regardless
//!   of the label, and the BOM is consumed; mid-stream BOMs are ordinary
//!   U+FEFF characters; a lone surrogate (lead without trail, or trail alone)
//!   yields one U+FFFD each; a trailing odd byte yields one U+FFFD — but when
//!   it follows a pending lone lead surrogate the two together yield exactly
//!   one U+FFFD (the odd byte is swallowed; encoding_rs `Malformed(3, 0)`).
//!   Encoding writes raw code units in the labeled order, no BOM.
//! * **Single-byte charsets**: every byte 0x00-0xFF is valid (no U+FFFD on
//!   decode); encoding is the exact inverse; unmappable characters →
//!   `&#<decimal>;`.
//! * **Shift-JIS / GBK / Big5 / EUC-KR**: lead bytes per charset (SJIS
//!   `0x81-0x9F` + `0xE0-0xFC`; the others `0x81-0xFE`; note Big5 here uses
//!   encoding_rs's full `0x81-0xFE` lead space, not the ISO-registered
//!   `0xA1-0xF9`); trail slots `0x40-0x7E` and `0x80-0xFE` (0x7F excluded).
//!   A mapped pair yields its character; otherwise: if the trail byte is
//!   `< 0x80` the lead becomes one U+FFFD and the trail byte is **reprocessed
//!   as fresh input**, else both bytes are consumed as one U+FFFD. A truncated
//!   lead (end of input) yields one U+FFFD. Non-lead high bytes use the
//!   charset's single-byte table (SJIS: `0x80` → U+0080, `0xA1-0xDF` →
//!   half-width katakana U+FF61-U+FF9F; GBK: `0x80` → U+20AC; the others:
//!   U+FFFD).
//! * **GBK/GB18030 four-byte**: encoding_rs decodes GBK with the full GB18030
//!   decoder: after a lead byte, a second byte in `0x30-0x39` starts a
//!   four-byte sequence. The pointer `(b1-0x81)*12600 + (b2-0x30)*1260 +
//!   (b3-0x81)*10 + (b4-0x30)` selects: `≤ 39419` → BMP via a 206-entry
//!   range table (pointer 7457 is special-cased to U+E7C7); `189000..=
//!   1237575` → contiguous astral U+10000..U+10FFFF; anything else is a gap
//!   → one U+FFFD (consume 4). Partial-sequence rules mirror encoding_rs
//!   exactly (EOF-after-second → one U+FFFD consume 2; invalid third → one
//!   U+FFFD, trail reprocessed; valid third + EOF → one U+FFFD consume 3;
//!   invalid fourth → one U+FFFD, trail reprocessed, third becomes the new
//!   lead). The GBK *encoder* never emits four-byte sequences — everything
//!   unmappable becomes `&#N;`.
//! * **Leading BOMs (all charsets)**: encoding_rs's `Encoding::decode()`
//!   sniffs the start of the input for *every* encoding: `FF FE` switches the
//!   whole decode to UTF-16LE, `FE FF` to UTF-16BE (BOM consumed, remainder
//!   not re-sniffed), and a leading `EF BB BF` switches the whole decode to
//!   UTF-8 (BOM consumed) — later BOMs are ordinary U+FEFF characters.
//! * **Big5 extras**: four pairs decode to two-character sequences (`Ê`/`ê` +
//!   combining macron/caron); 1713 pairs decode to supplementary-plane
//!   characters, of which exactly 291 re-encode to the same pair (the rest
//!   are decode-only → `&#N;`); and 2415 BMP characters decode but do not
//!   re-encode (exclusion list).
//! * **SJIS extras**: `U+E000..=U+E757` (EUDC) decode from pairs but never
//!   encode (→ `&#N;`); 373 characters have a canonical encoding pair that
//!   differs from the first decoding pair (correction list); encoder specials
//!   `U+00A5`→`0x5C`, `U+203E`→`0x7E`, `U+2212`→`0x81 0x7C`. Note that
//!   encoding_rs's Shift-JIS maps `[8E,A3]` to U+74BD and cannot encode
//!   U+74FD (which the Flash player's CP932 encodes as `[8E,A3]`) —
//!   Ruffle inherits this divergence; the corpus `bytearray` test only pins
//!   the first six bytes, which agree.
//! * **GBK extras**: 18 user-defined-area characters encode but never decode
//!   (special list); `U+20AC` encodes to the single byte `0x80` (special).
//!
//! # Attribution / provenance
//!
//! Decode tables were generated by enumerating `encoding_rs` 0.8.44 and are
//! derived from the Unicode Consortium's mapping data; encoding_rs is
//! dual-licensed MIT/Apache-2.0. Behavior (label matching, UTF-8 fallback,
//! replacement characters, the `&#N;` encode fallback, NUL truncation, BOM
//! handling) mirrors Ruffle's `byte_array.rs` and the Flash player corpus.
//!
//! # Limitations / documented deviations
//!
//! * `gb18030` labels route to the GBK codec, which implements the full
//!   GB18030 decoder (four-byte included), so the routing is exact — both
//!   labels decode identically, matching encoding_rs where `gb18030` and
//!   `gbk` share one decoder.
//! * Labels for encodings not implemented here (`euc-jp`, ISO-2022-*,
//!   windows-1250/1253-1258, ISO-8859-3..16, IBM866, the `replacement`
//!   encoding, ...) resolve to unknown → UTF-8 fallback. Ruffle would decode
//!   them with the real encoding instead. None appear in Flash ByteArray
//!   usage or the corpus.
//! * The ISO-2022 `replacement` labels (`hz-gb-2312`, `iso-2022-kr`, ...)
//!   would decode to all-U+FFFD under Ruffle; here they are unknown → UTF-8.
//! * Encode tables for the CJK charsets are built lazily on first use
//!   (`OnceLock`); decode tables are static.
//! * NUL truncation lives in [`read_multibyte`] (the ByteArray layer's
//!   behavior), not in the strict [`decode_charset`].

include!("avm2_charset/codec.rs");
include!("avm2_charset/tables.rs");
include!("avm2_charset/tests.rs");
