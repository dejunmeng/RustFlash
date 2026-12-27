//! Clean-room AGAL (Adobe Graphics Assembly Language) parser /
//! compiler model, ported from Adobe's `AGALMiniAssembler.as`
//! (the reference assembler shipped with the AVM2 corpus) and the
//! AGAL bytecode validation behaviour exercised by
//! `stage3d_agal_upload_errors`.
//!
//! Pure Rust, no external crates, standalone testable with
//! `rustc --edition 2021 --test src/avm2_agal.rs`.
//!
//! Bytecode layout (little-endian):
//!
//! * Header (7 bytes): `0xa0`, `u32` version, `0xa1`, type byte
//!   (0 = vertex, 1 = fragment).
//! * Each instruction is 24 bytes: `u32` opcode, then a 4-byte
//!   destination word (when the opcode has one), then up to two
//!   6-byte source words (a sampler source is 8 bytes, and the
//!   first source of a no-destination opcode is preceded by a
//!   zero `u32`), zero-padded to 24 bytes.
//! * Destination word: `u16` register index, `u8` write mask
//!   (x=1, y=2, z=4, w=8; default `0xf`), `u8` register type.
//! * Source word (8 bytes): `u16` register index, `u8` indirect
//!   offset, `u8` swizzle (2 bits per output component, x=0, y=1,
//!   z=2, w=3; default `0xe4`), `u8` register type, `u8`
//!   index-register type, `u16` index-select (bits 0-1), source
//!   modifier (bits 2-3: 0 none, 1 neg, 2 abs, 3 sat) and the
//!   indirect flag (bit 15). The MiniAssembler never emits
//!   modifiers and Ruffle's parser ignores bits 2-3, so this is
//!   the documented AGAL-spec encoding.
//!
//! Error messages for assembly failures reproduce
//! `AGALMiniAssembler` verbatim (including the trailing
//! `\n  at line {n} {source}`); upload validation errors use the
//! `Error #36xx` messages from Ruffle's `error_messages.rs`.
//! Nesting of `ife`/`ine`/`ifg`/`ifl` blocks is validated here
//! (max 4, balanced `eif`), where the MiniAssembler only tracks
//! the counter without checking it.

include!("avm2_agal/agal_codec.rs");
include!("avm2_agal/tests.rs");
