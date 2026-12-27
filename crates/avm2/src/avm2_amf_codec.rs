//! Clean-room AMF0 + AMF3 encode/decode model for the RustFlash AVM2 runtime.
//!
//! This module is a neutral, `std`-only codec that models the byte-level
//! semantics of `flash.utils.ByteArray.writeObject` / `readObject` (and, by
//! extension, the NetConnection/LocalConnection remoting serializers that sit
//! on top of the same value mapping).  It deliberately contains **no** AVM2
//! types: the host (the AVM layer) converts between its own object graph and
//! the neutral [`AmfGraph`] produced/consumed here.
//!
//! # Byte-level ground truth
//!
//! The wire formats below were derived from, and unit-tested against, the
//! Flash Player trace corpora in `tools/ruffle_ref/tests/tests/swfs/avm2`:
//!
//! * `bytearray_readobject_amf0` / `bytearray_readobject_amf3` — per-marker
//!   decode vectors (the `TESTS` arrays are reproduced verbatim in the tests).
//! * `amf0_date_xml_reference` — AMF0 reference-table semantics: Flash Player
//!   gives Date and XMLDocument reference indices even though the AMF0 spec
//!   does not list them; the container itself takes index 0; out-of-range
//!   references raise `RangeError` #2006 on read.
//! * `amf_array_serialization` — AMF0/AMF3 array wire shapes.
//! * `amf_vector` — AMF3 vector encoding: `VectorInt`/`VectorUInt` elements
//!   are raw big-endian 4-byte values, `VectorDouble` raw 8-byte values; the
//!   `VectorObject` type name is the class alias or `""`.
//! * `amf_function` — Functions serialize to AMF0 Undefined (`0x06`) / AMF3
//!   Undefined (`0x00`); Functions inside `Vector.<Object>` become `Null`;
//!   Functions inside `Array` are dropped by the host serializer.
//! * `amf_invalid_date` — AMF0 Date = `0x0B` + f64 + u16 tz; AMF3 Date =
//!   `0x08` + U29 length + f64 (the f64 sits at byte offset 2).
//! * `amf_xml` / `amf_xmllist` — AMF3 XML = `0x07`/`0x0B` + U29 byte length +
//!   raw UTF-8; AMF0 XML = `0x0F` + u32 length + UTF-8.  An XMLList with a
//!   registered class alias serializes as an object carrying that class-def
//!   name (`0a 03 05 58 4c` for alias `"XL"`).
//! * `bytearray_amf3_shared_references` — AMF3 identity references: a shared
//!   object appearing in several containers is written once and referenced
//!   thereafter; decode restores the sharing.
//! * `number_autoconv_amf` — AMF3 `Integer` uses the quirky variable-length
//!   signed encoding reproduced by [`write_int`] / [`read_int_signed`]; AMF0
//!   has no Integer marker and carries every number as f64.
//!
//! # Identity vs. content reference tables
//!
//! Flash Player assigns AMF3 object references by *identity* (the same object
//! written twice yields a reference).  The reference implementation
//! (`flash-lso`) additionally de-duplicates Date/ByteArray/Vector/Dictionary
//! payloads by *content*; that behaviour is not observable in the corpora and
//! is **not** replicated here — this module uses pure node-identity reference
//! tables for every referenceable kind, which is what the corpora pin down.
//! Strings (AMF3) and class definitions (AMF3 traits) remain content-based,
//! exactly as on the wire.
//!
//! # Deliberate deviations / limitations
//!
//! * AMF0 arrays are always written as ECMAArray (`0x08`).  The StrictArray
//!   (`0x0A`) shapes seen in `amf_array_serialization` come from the
//!   NetConnection remoting serializer, not from `ByteArray.writeObject`;
//!   both are *read* here.
//! * AMF0 has no representation for ByteArray/Vector/Dictionary/External, so
//!   encoding those in AMF0 emits the Unsupported marker (`0x0D`), matching
//!   the reference implementation.  AMF3 `Unsupported` decodes/encodes as
//!   Undefined.
//! * AMF3 strings are written as U29 `(len << 1) | 1` plus raw UTF-8 bytes
//!   (no UTF-16 path), matching both the reference implementation and the
//!   ASCII corpora.
//! * The AMF0 XML marker decodes to `Xml { is_string: true }`, mirroring the
//!   reference implementation.
//! * Externalizable payloads are passed through as opaque bytes; decoding
//!   requires a registered [`AmfExternalDecoder`].
//! * Nesting deeper than [`MAX_DEPTH`] (256) is rejected to keep malformed
//!   input from exhausting the stack.
//! * `-0.0` keeps its sign bit in Number/VectorDouble payloads (raw f64
//!   bits); the corpora show the host layer is what normalizes `-0.0` in
//!   some vector paths.

include!("avm2_amf_codec/graph_codec.rs");
include!("avm2_amf_codec/tests.rs");
