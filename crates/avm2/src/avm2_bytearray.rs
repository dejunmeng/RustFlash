//! Pure-Rust data operations for AVM2 `flash.utils.ByteArray`.
//!
//! This module is intentionally self-contained: it does not depend on
//! the rest of the crate, so it can be compiled and tested standalone
//! with `rustc --test src/avm2_bytearray.rs` (plus `--extern
//! miniz_oxide=...` for the zlib wrappers, since `miniz_oxide` is a
//! dependency of the crate but is not visible to a bare `rustc`
//! invocation). When this module is registered in the crate, the zlib
//! wrappers use `miniz_oxide::deflate::compress_to_vec_zlib` /
//! `miniz_oxide::inflate::decompress_to_vec_zlib` (and the raw
//! `compress_to_vec` / `decompress_to_vec` for `deflate` / `inflate`).
//!
//! Semantics follow Flash `ByteArray`:
//!
//! * Multi-byte numbers are big-endian by default; set
//!   [`ByteArrayData::endian`] to [`Endian::LittleEndian`] to switch.
//!   The only exception is the `readUTF` / `writeUTF` length prefix,
//!   which in Ruffle (and here) is written with the current endianness
//!   via the unsigned-short helpers.
//! * Reads past the end of the data fail with an `Err(String)` and do
//!   not advance `position`. Writes past the end pad the gap with
//!   zero bytes.
//! * `readMultiByte` / `writeMultiByte` never truncate at NUL bytes;
//!   embedded `'\0'` characters are preserved.
//! * `readObject` / `writeObject` are AMF hooks only: they return an
//!   error for now and reserve [`ByteArrayData::object_encoding`]
//!   (0 = AMF0, 3 = AMF3) for the future AMF implementation.

use std::fmt;

/// Byte order used for multi-byte numeric reads and writes.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Endian {
    /// Big-endian, the Flash `ByteArray` default (`Endian.BIG_ENDIAN`).
    #[default]
    BigEndian,
    /// Little-endian (`Endian.LITTLE_ENDIAN`).
    LittleEndian,
}

/// A mutable byte buffer with a read/write cursor, modelling the data
/// side of `flash.utils.ByteArray` without any AVM2 object machinery.
#[derive(Clone, Debug, Default)]
pub struct ByteArrayData {
    /// The underlying bytes. `length()` is `bytes.len()`.
    pub bytes: Vec<u8>,
    /// Current read/write cursor.
    pub position: usize,
    /// Byte order for multi-byte numeric operations.
    pub endian: Endian,
    /// AMF encoding used by the (not yet implemented) object hooks:
    /// 0 for AMF0, 3 for AMF3.
    pub object_encoding: u32,
}

impl fmt::Display for Endian {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Endian::BigEndian => f.write_str("BIG_ENDIAN"),
            Endian::LittleEndian => f.write_str("LITTLE_ENDIAN"),
        }
    }
}

impl ByteArrayData {
    /// Create an empty buffer at position 0, big-endian, AMF0.
    pub fn new() -> Self {
        Self::default()
    }

    /// Create a buffer holding `bytes`, with the cursor at 0.
    pub fn from_bytes(bytes: Vec<u8>) -> Self {
        Self {
            bytes,
            position: 0,
            endian: Endian::BigEndian,
            object_encoding: 0,
        }
    }

    /// Number of bytes in the buffer.
    pub fn length(&self) -> usize {
        self.bytes.len()
    }

    /// Resize the buffer: truncate, or pad with zero bytes. The cursor
    /// is clamped to the new length.
    pub fn set_length(&mut self, length: usize) {
        self.bytes.resize(length, 0);
        if self.position > length {
            self.position = length;
        }
    }

    /// Current read/write cursor.
    pub fn position(&self) -> usize {
        self.position
    }

    /// Move the cursor. Positions beyond the end are allowed; a later
    /// write pads the gap with zero bytes.
    pub fn set_position(&mut self, position: usize) {
        self.position = position;
    }

    /// Current byte order.
    pub fn endian(&self) -> Endian {
        self.endian
    }

    /// Change the byte order for subsequent multi-byte operations.
    pub fn set_endian(&mut self, endian: Endian) {
        self.endian = endian;
    }

    /// Clear all bytes and reset the cursor to 0. Endianness and
    /// `object_encoding` are preserved.
    pub fn clear(&mut self) {
        self.bytes.clear();
        self.position = 0;
    }

    /// Borrow the underlying bytes.
    pub fn as_slice(&self) -> &[u8] {
        &self.bytes
    }

    /// Mutably borrow the underlying bytes.
    pub fn as_mut_slice(&mut self) -> &mut [u8] {
        &mut self.bytes
    }

    /// Decode the whole buffer as UTF-8, replacing invalid sequences
    /// with U+FFFD (lossy, lenient). Mirrors `ByteArray.toString()`.
    pub fn to_string(&self) -> String {
        String::from_utf8_lossy(&self.bytes).into_owned()
    }

    // -- low-level helpers -------------------------------------------------

    fn take(&mut self, len: usize) -> Result<Vec<u8>, String> {
        let available = self.bytes.len().saturating_sub(self.position);
        if len > available {
            return Err(format!(
                "ByteArray read out of bounds: need {len} bytes at position {}, length is {}",
                self.position,
                self.bytes.len()
            ));
        }
        let out = self.bytes[self.position..self.position + len].to_vec();
        self.position += len;
        Ok(out)
    }

    fn write_raw(&mut self, data: &[u8]) -> Result<(), String> {
        if self.position > self.bytes.len() {
            self.bytes.resize(self.position, 0);
        }
        let end = self.position + data.len();
        if end > self.bytes.len() {
            self.bytes.resize(end, 0);
        }
        self.bytes[self.position..end].copy_from_slice(data);
        self.position = end;
        Ok(())
    }

    // -- raw bytes ----------------------------------------------------------

    /// Read `len` bytes and advance the cursor.
    pub fn read_bytes(&mut self, len: usize) -> Result<Vec<u8>, String> {
        self.take(len)
    }

    /// Read `len` bytes at an absolute offset without moving the cursor.
    pub fn read_bytes_at(&mut self, offset: usize, len: usize) -> Result<Vec<u8>, String> {
        let end = offset
            .checked_add(len)
            .ok_or_else(|| "ByteArray read offset overflow".to_string())?;
        if end > self.bytes.len() {
            return Err(format!(
                "ByteArray read out of bounds: need {len} bytes at offset {offset}, length is {}",
                self.bytes.len()
            ));
        }
        Ok(self.bytes[offset..end].to_vec())
    }

    /// Write `data` at the cursor and advance past it.
    pub fn write_bytes(&mut self, data: &[u8]) -> Result<(), String> {
        self.write_raw(data)
    }

    /// Write `data[offset..offset + len]` at the cursor.
    pub fn write_bytes_from(&mut self, data: &[u8], offset: usize, len: usize) -> Result<(), String> {
        let end = offset
            .checked_add(len)
            .ok_or_else(|| "ByteArray write offset overflow".to_string())?;
        if end > data.len() {
            return Err(format!(
                "ByteArray write out of bounds: need {len} bytes at offset {offset}, source length is {}",
                data.len()
            ));
        }
        self.write_raw(&data[offset..end])
    }

    // -- single-byte values -------------------------------------------------

    /// Read a signed byte (`readByte`).
    pub fn read_byte(&mut self) -> Result<i8, String> {
        Ok(i8::from(self.take(1)?[0] as i8))
    }

    /// Read an unsigned byte (`readUnsignedByte`).
    pub fn read_unsigned_byte(&mut self) -> Result<u8, String> {
        Ok(self.take(1)?[0])
    }

    /// Write a signed byte (`writeByte`).
    pub fn write_byte(&mut self, value: i8) -> Result<(), String> {
        self.write_raw(&[value as u8])
    }

    /// Write an unsigned byte.
    pub fn write_unsigned_byte(&mut self, value: u8) -> Result<(), String> {
        self.write_raw(&[value])
    }

    /// Read a boolean (`readBoolean`): any non-zero byte is `true`.
    pub fn read_boolean(&mut self) -> Result<bool, String> {
        Ok(self.take(1)?[0] != 0)
    }

    /// Write a boolean (`writeBoolean`) as a single 0/1 byte.
    pub fn write_boolean(&mut self, value: bool) -> Result<(), String> {
        self.write_raw(&[u8::from(value)])
    }

    // -- 16-bit values ------------------------------------------------------

    /// Read a signed 16-bit integer in the current endianness (`readShort`).
    pub fn read_short(&mut self) -> Result<i16, String> {
        let b = self.take(2)?;
        Ok(match self.endian {
            Endian::BigEndian => i16::from_be_bytes([b[0], b[1]]),
            Endian::LittleEndian => i16::from_le_bytes([b[0], b[1]]),
        })
    }

    /// Write a signed 16-bit integer (`writeShort`).
    pub fn write_short(&mut self, value: i16) -> Result<(), String> {
        let bytes = match self.endian {
            Endian::BigEndian => value.to_be_bytes(),
            Endian::LittleEndian => value.to_le_bytes(),
        };
        self.write_raw(&bytes)
    }

    /// Read an unsigned 16-bit integer (`readUnsignedShort`).
    pub fn read_unsigned_short(&mut self) -> Result<u16, String> {
        let b = self.take(2)?;
        Ok(match self.endian {
            Endian::BigEndian => u16::from_be_bytes([b[0], b[1]]),
            Endian::LittleEndian => u16::from_le_bytes([b[0], b[1]]),
        })
    }

    /// Write an unsigned 16-bit integer (`writeUnsignedShort`).
    pub fn write_unsigned_short(&mut self, value: u16) -> Result<(), String> {
        let bytes = match self.endian {
            Endian::BigEndian => value.to_be_bytes(),
            Endian::LittleEndian => value.to_le_bytes(),
        };
        self.write_raw(&bytes)
    }

    // -- 32-bit integers ----------------------------------------------------

    /// Read a signed 32-bit integer (`readInt`).
    pub fn read_int(&mut self) -> Result<i32, String> {
        let b = self.take(4)?;
        Ok(match self.endian {
            Endian::BigEndian => i32::from_be_bytes([b[0], b[1], b[2], b[3]]),
            Endian::LittleEndian => i32::from_le_bytes([b[0], b[1], b[2], b[3]]),
        })
    }

    /// Write a signed 32-bit integer (`writeInt`).
    pub fn write_int(&mut self, value: i32) -> Result<(), String> {
        let bytes = match self.endian {
            Endian::BigEndian => value.to_be_bytes(),
            Endian::LittleEndian => value.to_le_bytes(),
        };
        self.write_raw(&bytes)
    }

    /// Read an unsigned 32-bit integer (`readUnsignedInt`).
    pub fn read_unsigned_int(&mut self) -> Result<u32, String> {
        let b = self.take(4)?;
        Ok(match self.endian {
            Endian::BigEndian => u32::from_be_bytes([b[0], b[1], b[2], b[3]]),
            Endian::LittleEndian => u32::from_le_bytes([b[0], b[1], b[2], b[3]]),
        })
    }

    /// Write an unsigned 32-bit integer (`writeUnsignedInt`).
    pub fn write_unsigned_int(&mut self, value: u32) -> Result<(), String> {
        let bytes = match self.endian {
            Endian::BigEndian => value.to_be_bytes(),
            Endian::LittleEndian => value.to_le_bytes(),
        };
        self.write_raw(&bytes)
    }

    // -- floating point -----------------------------------------------------

    /// Read a 32-bit float (`readFloat`).
    pub fn read_float(&mut self) -> Result<f32, String> {
        let b = self.take(4)?;
        Ok(match self.endian {
            Endian::BigEndian => f32::from_be_bytes([b[0], b[1], b[2], b[3]]),
            Endian::LittleEndian => f32::from_le_bytes([b[0], b[1], b[2], b[3]]),
        })
    }

    /// Write a 32-bit float (`writeFloat`).
    pub fn write_float(&mut self, value: f32) -> Result<(), String> {
        let bytes = match self.endian {
            Endian::BigEndian => value.to_be_bytes(),
            Endian::LittleEndian => value.to_le_bytes(),
        };
        self.write_raw(&bytes)
    }

    /// Read a 64-bit float (`readDouble`).
    pub fn read_double(&mut self) -> Result<f64, String> {
        let b = self.take(8)?;
        Ok(match self.endian {
            Endian::BigEndian => f64::from_be_bytes([b[0], b[1], b[2], b[3], b[4], b[5], b[6], b[7]]),
            Endian::LittleEndian => f64::from_le_bytes([b[0], b[1], b[2], b[3], b[4], b[5], b[6], b[7]]),
        })
    }

    /// Write a 64-bit float (`writeDouble`).
    pub fn write_double(&mut self, value: f64) -> Result<(), String> {
        let bytes = match self.endian {
            Endian::BigEndian => value.to_be_bytes(),
            Endian::LittleEndian => value.to_le_bytes(),
        };
        self.write_raw(&bytes)
    }

    // -- UTF-8 strings --------------------------------------------------------

    /// Write a UTF-8 string with no length prefix (`writeUTFBytes`).
    pub fn write_utf_bytes(&mut self, value: &str) -> Result<(), String> {
        self.write_raw(value.as_bytes())
    }

    /// Read `len` bytes and decode them as UTF-8, replacing invalid
    /// sequences with U+FFFD (`readUTFBytes`).
    pub fn read_utf_bytes(&mut self, len: usize) -> Result<String, String> {
        Ok(String::from_utf8_lossy(&self.take(len)?).into_owned())
    }

    /// Write a UTF-8 string prefixed by its byte length as an unsigned
    /// short (`writeUTF`). Fails when the encoded form exceeds 65535
    /// bytes.
    pub fn write_utf(&mut self, value: &str) -> Result<(), String> {
        let len = u16::try_from(value.len())
            .map_err(|_| "ByteArray writeUTF: string too long for u16 length prefix".to_string())?;
        self.write_unsigned_short(len)?;
        self.write_raw(value.as_bytes())
    }

    /// Read a length-prefixed UTF-8 string (`readUTF`).
    pub fn read_utf(&mut self) -> Result<String, String> {
        let len = self.read_unsigned_short()? as usize;
        self.read_utf_bytes(len)
    }

    // -- multi-byte (charset) strings ----------------------------------------

    /// Read `len` bytes and decode them with `charset`
    /// (`readMultiByte`). Supported charsets: `utf-8`, `utf-16le`,
    /// `utf-16be`, `utf-16` (BOM-aware, little-endian by default) and
    /// `iso-8859-1` / `latin1` / `windows-1252` (Latin-1 mapping).
    /// Embedded NUL bytes are preserved.
    pub fn read_multi_byte(&mut self, len: usize, charset: &str) -> Result<String, String> {
        let raw = self.take(len)?;
        decode_charset(&raw, charset)
    }

    /// Encode `value` with `charset` and write the bytes
    /// (`writeMultiByte`). See [`ByteArrayData::read_multi_byte`] for
    /// the supported charsets; `utf-16` encodes as little-endian
    /// without a BOM. Characters that cannot be represented in
    /// Latin-1 are written as `?`.
    pub fn write_multi_byte(&mut self, value: &str, charset: &str) -> Result<(), String> {
        let raw = encode_charset(value, charset)?;
        self.write_raw(&raw)
    }

    // -- AMF object hooks (TODO) ---------------------------------------------

    /// AMF hook for `writeObject`. Not implemented yet; `object_encoding`
    /// selects AMF0 (0) or AMF3 (3) once an AMF writer is wired in.
    pub fn write_object(&mut self, _value: &str) -> Result<(), String> {
        Err("writeObject not implemented: AMF hook TODO".to_string())
    }

    /// AMF hook for `readObject`. Not implemented yet; see
    /// [`ByteArrayData::write_object`].
    pub fn read_object(&mut self) -> Result<String, String> {
        Err("readObject not implemented: AMF hook TODO".to_string())
    }

    // -- compression ----------------------------------------------------------

    /// Replace the buffer contents with their zlib (RFC 1950) compressed
    /// form and reset the cursor to 0 (`compress`).
    pub fn compress(&mut self) -> Result<(), String> {
        let compressed = miniz_oxide::deflate::compress_to_vec_zlib(&self.bytes, 6);
        self.bytes = compressed;
        self.position = 0;
        Ok(())
    }

    /// Replace the buffer contents with their zlib decompressed form and
    /// reset the cursor to 0 (`uncompress` / `decompress`).
    pub fn uncompress(&mut self) -> Result<(), String> {
        let decompressed = miniz_oxide::inflate::decompress_to_vec_zlib(&self.bytes)
            .map_err(|e| format!("ByteArray uncompress failed: {e:?}"))?;
        self.bytes = decompressed;
        self.position = 0;
        Ok(())
    }

    /// Alias for [`ByteArrayData::uncompress`].
    pub fn decompress(&mut self) -> Result<(), String> {
        self.uncompress()
    }

    /// Replace the buffer contents with their raw DEFLATE (RFC 1951)
    /// compressed form and reset the cursor to 0 (`deflate`).
    pub fn deflate(&mut self) -> Result<(), String> {
        let compressed = miniz_oxide::deflate::compress_to_vec(&self.bytes, 6);
        self.bytes = compressed;
        self.position = 0;
        Ok(())
    }

    /// Replace the buffer contents with their raw DEFLATE decompressed
    /// form and reset the cursor to 0 (`inflate`).
    pub fn inflate(&mut self) -> Result<(), String> {
        let decompressed = miniz_oxide::inflate::decompress_to_vec(&self.bytes)
            .map_err(|e| format!("ByteArray inflate failed: {e:?}"))?;
        self.bytes = decompressed;
        self.position = 0;
        Ok(())
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Charset {
    Utf8,
    Utf16Le,
    Utf16Be,
    Latin1,
}

fn normalize_charset(charset: &str) -> Result<Charset, String> {
    match charset.trim().to_ascii_lowercase().as_str() {
        "utf-8" | "utf8" => Ok(Charset::Utf8),
        "utf-16le" => Ok(Charset::Utf16Le),
        "utf-16be" => Ok(Charset::Utf16Be),
        // Plain "utf-16" is handled by the caller, which needs the raw
        // bytes to inspect a BOM; encode as little-endian.
        "utf-16" => Ok(Charset::Utf16Le),
        "iso-8859-1" | "iso8859-1" | "latin1" | "windows-1252" | "cp1252" => Ok(Charset::Latin1),
        other => Err(format!("ByteArray: unsupported charset {other:?}")),
    }
}

fn decode_utf16(raw: &[u8], little: bool) -> Result<String, String> {
    if raw.len() % 2 != 0 {
        return Err("ByteArray readMultiByte: odd byte count for UTF-16".to_string());
    }
    let units: Vec<u16> = raw
        .chunks_exact(2)
        .map(|c| {
            if little {
                u16::from_le_bytes([c[0], c[1]])
            } else {
                u16::from_be_bytes([c[0], c[1]])
            }
        })
        .collect();
    Ok(char::decode_utf16(units.into_iter())
        .map(|r| r.unwrap_or(char::REPLACEMENT_CHARACTER))
        .collect())
}

fn encode_utf16(value: &str, little: bool) -> Vec<u8> {
    let mut out = Vec::with_capacity(value.len() * 2);
    for unit in value.encode_utf16() {
        let bytes = if little {
            unit.to_le_bytes()
        } else {
            unit.to_be_bytes()
        };
        out.extend_from_slice(&bytes);
    }
    out
}

fn decode_charset(raw: &[u8], charset: &str) -> Result<String, String> {
    if charset.trim().eq_ignore_ascii_case("utf-16") {
        if raw.len() >= 2 && raw[0] == 0xFE && raw[1] == 0xFF {
            return decode_utf16(&raw[2..], false);
        }
        if raw.len() >= 2 && raw[0] == 0xFF && raw[1] == 0xFE {
            return decode_utf16(&raw[2..], true);
        }
        return decode_utf16(raw, true);
    }
    match normalize_charset(charset)? {
        Charset::Utf8 => Ok(String::from_utf8_lossy(raw).into_owned()),
        Charset::Utf16Le => decode_utf16(raw, true),
        Charset::Utf16Be => decode_utf16(raw, false),
        Charset::Latin1 => Ok(raw.iter().map(|&b| b as char).collect()),
    }
}

fn encode_charset(value: &str, charset: &str) -> Result<Vec<u8>, String> {
    match normalize_charset(charset)? {
        Charset::Utf8 => Ok(value.as_bytes().to_vec()),
        Charset::Utf16Le => Ok(encode_utf16(value, true)),
        Charset::Utf16Be => Ok(encode_utf16(value, false)),
        Charset::Latin1 => Ok(value
            .chars()
            .map(|c| u8::try_from(c as u32).unwrap_or(b'?'))
            .collect()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_are_big_endian_empty() {
        let ba = ByteArrayData::new();
        assert_eq!(ba.length(), 0);
        assert_eq!(ba.position(), 0);
        assert_eq!(ba.endian(), Endian::BigEndian);
        assert_eq!(ba.object_encoding, 0);
    }

    #[test]
    fn byte_and_unsigned_byte_roundtrip() {
        let mut ba = ByteArrayData::new();
        ba.write_byte(-5).unwrap();
        ba.write_byte(127).unwrap();
        ba.write_unsigned_byte(200).unwrap();
        ba.write_byte(-128).unwrap();
        assert_eq!(ba.as_slice(), &[251, 127, 200, 128]);
        ba.set_position(0);
        assert_eq!(ba.read_byte().unwrap(), -5);
        assert_eq!(ba.read_byte().unwrap(), 127);
        assert_eq!(ba.read_unsigned_byte().unwrap(), 200);
        assert_eq!(ba.read_byte().unwrap(), -128);
    }

    #[test]
    fn boolean_roundtrip() {
        let mut ba = ByteArrayData::new();
        ba.write_boolean(true).unwrap();
        ba.write_boolean(false).unwrap();
        ba.set_position(0);
        assert!(ba.read_boolean().unwrap());
        assert!(!ba.read_boolean().unwrap());
    }

    #[test]
    fn short_big_and_little_endian() {
        let mut ba = ByteArrayData::new();
        ba.write_short(0x0102).unwrap();
        ba.write_unsigned_short(0xFFFF).unwrap();
        assert_eq!(ba.as_slice(), &[0x01, 0x02, 0xFF, 0xFF]);
        ba.set_position(0);
        assert_eq!(ba.read_short().unwrap(), 0x0102);
        assert_eq!(ba.read_unsigned_short().unwrap(), 0xFFFF);

        let mut le = ByteArrayData::new();
        le.set_endian(Endian::LittleEndian);
        le.write_short(-2).unwrap();
        le.write_unsigned_short(0x0102).unwrap();
        assert_eq!(le.as_slice(), &[0xFE, 0xFF, 0x02, 0x01]);
        le.set_position(0);
        assert_eq!(le.read_short().unwrap(), -2);
        assert_eq!(le.read_unsigned_short().unwrap(), 0x0102);
    }

    #[test]
    fn int_big_and_little_endian() {
        let mut ba = ByteArrayData::new();
        ba.write_int(0x01020304).unwrap();
        ba.write_unsigned_int(0xDEAD_BEEF).unwrap();
        ba.write_int(-1).unwrap();
        assert_eq!(
            ba.as_slice(),
            &[0x01, 0x02, 0x03, 0x04, 0xDE, 0xAD, 0xBE, 0xEF, 0xFF, 0xFF, 0xFF, 0xFF]
        );
        ba.set_position(0);
        assert_eq!(ba.read_int().unwrap(), 0x01020304);
        assert_eq!(ba.read_unsigned_int().unwrap(), 0xDEAD_BEEF);
        assert_eq!(ba.read_int().unwrap(), -1);

        let mut le = ByteArrayData::new();
        le.set_endian(Endian::LittleEndian);
        le.write_int(0x01020304).unwrap();
        assert_eq!(le.as_slice(), &[0x04, 0x03, 0x02, 0x01]);
        le.set_position(0);
        assert_eq!(le.read_int().unwrap(), 0x01020304);
    }

    #[test]
    fn float_and_double_roundtrip() {
        let mut ba = ByteArrayData::new();
        ba.write_float(1.5).unwrap();
        ba.write_double(-2.25).unwrap();
        assert_eq!(
            ba.as_slice(),
            &[0x3F, 0xC0, 0x00, 0x00, 0xC0, 0x02, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00]
        );
        ba.set_position(0);
        assert_eq!(ba.read_float().unwrap(), 1.5);
        assert_eq!(ba.read_double().unwrap(), -2.25);

        let mut le = ByteArrayData::new();
        le.set_endian(Endian::LittleEndian);
        le.write_double(1.0).unwrap();
        assert_eq!(
            le.as_slice(),
            &[0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0xF0, 0x3F]
        );
        le.set_position(0);
        assert_eq!(le.read_double().unwrap(), 1.0);
    }

    #[test]
    fn read_past_end_errors_without_advancing() {
        let mut ba = ByteArrayData::from_bytes(vec![1, 2, 3]);
        assert_eq!(ba.read_short().unwrap(), 0x0102);
        assert!(ba.read_short().is_err());
        assert_eq!(ba.position(), 2);
        assert!(ba.read_bytes(2).is_err());
        assert_eq!(ba.position(), 2);
        assert_eq!(ba.read_bytes(1).unwrap(), vec![3]);
        assert!(ba.read_byte().is_err());
    }

    #[test]
    fn write_past_end_pads_with_zeros() {
        let mut ba = ByteArrayData::new();
        ba.set_position(3);
        ba.write_byte(7).unwrap();
        assert_eq!(ba.as_slice(), &[0, 0, 0, 7]);
        assert_eq!(ba.position(), 4);
    }

    #[test]
    fn write_bytes_and_read_bytes_at() {
        let mut ba = ByteArrayData::new();
        ba.write_bytes(&[9, 8, 7]).unwrap();
        ba.write_bytes_from(&[1, 2, 3, 4], 1, 2).unwrap();
        assert_eq!(ba.as_slice(), &[9, 8, 7, 2, 3]);
        ba.set_position(0);
        assert_eq!(ba.read_bytes_at(1, 2).unwrap(), vec![8, 7]);
        assert_eq!(ba.position(), 0);
        assert!(ba.read_bytes_at(4, 2).is_err());
    }

    #[test]
    fn set_length_truncates_and_pads() {
        let mut ba = ByteArrayData::from_bytes(vec![1, 2, 3, 4]);
        ba.set_length(2);
        assert_eq!(ba.as_slice(), &[1, 2]);
        ba.set_length(5);
        assert_eq!(ba.as_slice(), &[1, 2, 0, 0, 0]);
        assert_eq!(ba.length(), 5);
    }

    #[test]
    fn clear_resets_contents_keeps_endian() {
        let mut ba = ByteArrayData::new();
        ba.set_endian(Endian::LittleEndian);
        ba.write_int(1).unwrap();
        ba.clear();
        assert_eq!(ba.length(), 0);
        assert_eq!(ba.position(), 0);
        assert_eq!(ba.endian(), Endian::LittleEndian);
    }

    #[test]
    fn utf_bytes_and_utf_roundtrip() {
        let mut ba = ByteArrayData::new();
        ba.write_utf_bytes("hello").unwrap();
        ba.write_utf("caf\u{e9}").unwrap();
        ba.set_position(0);
        assert_eq!(ba.read_utf_bytes(5).unwrap(), "hello");
        assert_eq!(ba.read_utf().unwrap(), "caf\u{e9}");
    }

    #[test]
    fn utf_preserves_nul_and_unicode() {
        let mut ba = ByteArrayData::new();
        ba.write_utf("a\u{0}b\u{4e2d}").unwrap();
        ba.set_position(0);
        assert_eq!(ba.read_utf().unwrap(), "a\u{0}b\u{4e2d}");
    }

    #[test]
    fn utf_length_prefix_uses_current_endian() {
        let mut le = ByteArrayData::new();
        le.set_endian(Endian::LittleEndian);
        le.write_utf("hi").unwrap();
        assert_eq!(le.as_slice(), &[0x02, 0x00, b'h', b'i']);
        le.set_position(0);
        assert_eq!(le.read_utf().unwrap(), "hi");
    }

    #[test]
    fn utf_too_long_is_error() {
        let mut ba = ByteArrayData::new();
        let long = "x".repeat(70_000);
        assert!(ba.write_utf(&long).is_err());
        assert_eq!(ba.length(), 0);
    }

    #[test]
    fn multi_byte_utf8_and_latin1() {
        let mut ba = ByteArrayData::new();
        ba.write_multi_byte("caf\u{e9}", "utf-8").unwrap();
        ba.write_multi_byte("caf\u{e9}", "iso-8859-1").unwrap();
        ba.set_position(0);
        assert_eq!(ba.read_multi_byte(5, "utf-8").unwrap(), "caf\u{e9}");
        assert_eq!(ba.read_multi_byte(4, "latin1").unwrap(), "caf\u{e9}");
    }

    #[test]
    fn multi_byte_utf16_le_and_be() {
        let mut le = ByteArrayData::new();
        le.write_multi_byte("a\u{4e2d}", "utf-16le").unwrap();
        assert_eq!(le.as_slice(), &[0x61, 0x00, 0x2D, 0x4E]);
        le.set_position(0);
        assert_eq!(le.read_multi_byte(4, "utf-16le").unwrap(), "a\u{4e2d}");

        let mut be = ByteArrayData::new();
        be.write_multi_byte("a\u{4e2d}", "utf-16be").unwrap();
        assert_eq!(be.as_slice(), &[0x00, 0x61, 0x4E, 0x2D]);
        be.set_position(0);
        assert_eq!(be.read_multi_byte(4, "UTF-16BE").unwrap(), "a\u{4e2d}");
    }

    #[test]
    fn multi_byte_preserves_nul() {
        let mut ba = ByteArrayData::new();
        ba.write_multi_byte("x\u{0}y", "utf-16le").unwrap();
        ba.set_position(0);
        assert_eq!(ba.read_multi_byte(6, "utf-16le").unwrap(), "x\u{0}y");
    }

    #[test]
    fn multi_byte_unknown_charset_is_error() {
        let mut ba = ByteArrayData::new();
        assert!(ba.write_multi_byte("x", "koi8-r").is_err());
        ba.write_bytes(&[0x61]).unwrap();
        ba.set_position(0);
        assert!(ba.read_multi_byte(1, "koi8-r").is_err());
    }

    #[test]
    fn to_string_decodes_utf8_lossy() {
        let ba = ByteArrayData::from_bytes(b"hi \xff\xfe".to_vec());
        assert_eq!(ba.to_string(), "hi \u{FFFD}\u{FFFD}");
        assert_eq!(ByteArrayData::new().to_string(), "");
    }

    #[test]
    fn object_hooks_are_todo() {
        let mut ba = ByteArrayData::new();
        assert!(ba.write_object("x").is_err());
        assert!(ba.read_object().is_err());
        assert_eq!(ba.length(), 0);
    }

    #[test]
    fn compress_uncompress_zlib_roundtrip() {
        let mut ba = ByteArrayData::from_bytes(b"hello hello hello hello".to_vec());
        ba.compress().unwrap();
        assert!(ba.length() > 0 && ba.position() == 0);
        assert!(ba.as_slice() != b"hello hello hello hello");
        ba.uncompress().unwrap();
        assert_eq!(ba.as_slice(), b"hello hello hello hello");
    }

    #[test]
    fn deflate_inflate_raw_roundtrip() {
        let mut ba = ByteArrayData::from_bytes(vec![42; 100]);
        ba.deflate().unwrap();
        ba.inflate().unwrap();
        assert_eq!(ba.as_slice(), vec![42; 100]);
    }

    #[test]
    fn uncompress_invalid_data_is_error() {
        let mut ba = ByteArrayData::from_bytes(vec![1, 2, 3]);
        assert!(ba.uncompress().is_err());
    }
}
