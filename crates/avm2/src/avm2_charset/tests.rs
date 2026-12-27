#[cfg(test)]
mod tests {
    use super::*;

    fn dec(bytes: &[u8], cs: &str) -> String {
        decode_charset(bytes, cs).unwrap()
    }
    fn enc(text: &str, cs: &str) -> Vec<u8> {
        encode_charset(text, cs).unwrap()
    }

    // -----------------------------------------------------------------
    // Label normalization (encoding_rs for_label semantics)
    // -----------------------------------------------------------------

    #[test]
    fn label_basic() {
        assert_eq!(normalize_charset_name("utf-8"), Some("UTF-8"));
        assert_eq!(normalize_charset_name("UTF-8"), Some("UTF-8"));
        assert_eq!(normalize_charset_name("UTF8"), Some("UTF-8"));
        assert_eq!(normalize_charset_name(" utf-8 "), Some("UTF-8"));
        assert_eq!(normalize_charset_name("\tutf-8"), Some("UTF-8"));
        assert_eq!(normalize_charset_name("utf-8\n"), Some("UTF-8"));
        assert_eq!(normalize_charset_name("utf-8\x0c\r"), Some("UTF-8"));
    }

    #[test]
    fn label_interior_whitespace_ends_label() {
        // interior whitespace is NOT collapsed; trailing non-ws after ws → None
        assert_eq!(normalize_charset_name("utf 8"), None);
        assert_eq!(normalize_charset_name("utf-8 x"), None);
        assert_eq!(normalize_charset_name("utf-8\t"), Some("UTF-8")); // trailing ws stripped
    }

    #[test]
    fn label_empty_and_invalid() {
        assert_eq!(normalize_charset_name(""), None);
        assert_eq!(normalize_charset_name("   "), None);
        assert_eq!(normalize_charset_name("\t\r\n "), None);
        assert_eq!(normalize_charset_name("xyzzy"), None);
        assert_eq!(normalize_charset_name("utf-8!"), None);
        assert_eq!(normalize_charset_name("us_ascii"), None); // underscore only allowed mid-label? no: '_' IS allowed
    }

    #[test]
    fn label_length_limit() {
        assert_eq!(normalize_charset_name("cseucpkdfmtjapanese"), None); // 19 chars, unsupported
        assert_eq!(normalize_charset_name("cseucpkdfmtjapanesex"), None); // 20 chars
        assert_eq!(normalize_charset_name("x-unicode20utf8"), Some("UTF-8")); // 14 chars
        assert_eq!(normalize_charset_name("iso_8859-1:1987"), Some("windows-1252")); // 15
    }

    #[test]
    fn label_charsets() {
        assert_eq!(normalize_charset_name("us-ascii"), Some("windows-1252"));
        assert_eq!(normalize_charset_name("ascii"), Some("windows-1252"));
        assert_eq!(normalize_charset_name("iso-8859-1"), Some("windows-1252"));
        assert_eq!(normalize_charset_name("latin1"), Some("windows-1252"));
        assert_eq!(normalize_charset_name("l1"), Some("windows-1252"));
        assert_eq!(normalize_charset_name("ANSI_X3.4-1968"), Some("windows-1252"));
        assert_eq!(normalize_charset_name("windows-1252"), Some("windows-1252"));
        assert_eq!(normalize_charset_name("cp1251"), Some("windows-1251"));
        assert_eq!(normalize_charset_name("x-cp1251"), Some("windows-1251"));
        assert_eq!(normalize_charset_name("latin2"), Some("ISO-8859-2"));
        assert_eq!(normalize_charset_name("l9"), Some("ISO-8859-15"));
        assert_eq!(normalize_charset_name("koi"), Some("KOI8-R"));
        assert_eq!(normalize_charset_name("koi8-ru"), Some("KOI8-U"));
        assert_eq!(normalize_charset_name("mac"), Some("macintosh"));
        assert_eq!(normalize_charset_name("shift_jis"), Some("Shift_JIS"));
        assert_eq!(normalize_charset_name("shift-jis"), Some("Shift_JIS"));
        assert_eq!(normalize_charset_name("sjis"), Some("Shift_JIS"));
        assert_eq!(normalize_charset_name("ms932"), Some("Shift_JIS"));
        assert_eq!(normalize_charset_name("ms_kanji"), Some("Shift_JIS"));
        assert_eq!(normalize_charset_name("windows-31j"), Some("Shift_JIS"));
        assert_eq!(normalize_charset_name("x-sjis"), Some("Shift_JIS"));
        assert_eq!(normalize_charset_name("csshiftjis"), Some("Shift_JIS"));
        assert_eq!(normalize_charset_name("gbk"), Some("GBK"));
        assert_eq!(normalize_charset_name("gb2312"), Some("GBK"));
        assert_eq!(normalize_charset_name("gb_2312"), Some("GBK"));
        assert_eq!(normalize_charset_name("gb_2312-80"), Some("GBK"));
        assert_eq!(normalize_charset_name("csgb2312"), Some("GBK"));
        assert_eq!(normalize_charset_name("csiso58gb231280"), Some("GBK"));
        assert_eq!(normalize_charset_name("chinese"), Some("GBK"));
        assert_eq!(normalize_charset_name("x-gbk"), Some("GBK"));
        assert_eq!(normalize_charset_name("gb18030"), Some("GBK")); // routed to GBK (documented)
        assert_eq!(normalize_charset_name("big5"), Some("Big5"));
        assert_eq!(normalize_charset_name("csbig5"), Some("Big5"));
        assert_eq!(normalize_charset_name("cn-big5"), Some("Big5"));
        assert_eq!(normalize_charset_name("big5-hkscs"), Some("Big5"));
        assert_eq!(normalize_charset_name("x-x-big5"), Some("Big5"));
        assert_eq!(normalize_charset_name("euc-kr"), Some("EUC-KR"));
        assert_eq!(normalize_charset_name("cseuckr"), Some("EUC-KR"));
        assert_eq!(normalize_charset_name("korean"), Some("EUC-KR"));
        assert_eq!(normalize_charset_name("ks_c_5601-1987"), Some("EUC-KR"));
        assert_eq!(normalize_charset_name("ksc5601"), Some("EUC-KR"));
        assert_eq!(normalize_charset_name("ksc_5601"), Some("EUC-KR"));
        assert_eq!(normalize_charset_name("windows-949"), Some("EUC-KR"));
        assert_eq!(normalize_charset_name("utf-16"), Some("UTF-16LE"));
        assert_eq!(normalize_charset_name("utf-16le"), Some("UTF-16LE"));
        assert_eq!(normalize_charset_name("unicode"), Some("UTF-16LE"));
        assert_eq!(normalize_charset_name("ucs-2"), Some("UTF-16LE"));
        assert_eq!(normalize_charset_name("csunicode"), Some("UTF-16LE"));
        assert_eq!(normalize_charset_name("iso-10646-ucs-2"), Some("UTF-16LE"));
        assert_eq!(normalize_charset_name("unicodefeff"), Some("UTF-16LE"));
        assert_eq!(normalize_charset_name("utf-16be"), Some("UTF-16BE"));
        assert_eq!(normalize_charset_name("unicodefffe"), Some("UTF-16BE"));
    }

    #[test]
    fn label_unknown_encodings_fall_through() {
        // These resolve in encoding_rs but are not implemented here → None.
        assert_eq!(normalize_charset_name("euc-jp"), None);
        assert_eq!(normalize_charset_name("hz-gb-2312"), None);
        assert_eq!(normalize_charset_name("iso-2022-cn"), None);
        assert_eq!(normalize_charset_name("windows-1250"), None);
        assert_eq!(normalize_charset_name("iso-8859-3"), None);
        assert_eq!(normalize_charset_name("ibm866"), None);
        assert_eq!(normalize_charset_name("cp437"), None);
        assert_eq!(normalize_charset_name("big-5"), None);
        assert_eq!(normalize_charset_name("euc_kr"), None);
        assert_eq!(normalize_charset_name("unicode-1-1-utf-16"), None);
        assert_eq!(normalize_charset_name("UTF\t-8"), None); // interior tab ends label, then non-ws
    }

    // -----------------------------------------------------------------
    // Ruffle fallback behavior
    // -----------------------------------------------------------------

    #[test]
    fn unknown_charset_strict_errors() {
        assert!(decode_charset(b"x", "xyzzy").is_err());
        assert!(encode_charset("x", "xyzzy").is_err());
        match decode_charset(b"x", "bogus") {
            Err(CharsetError::UnknownCharset(name)) => assert_eq!(name, "bogus"),
            other => panic!("expected UnknownCharset, got {:?}", other.is_ok()),
        }
        let e = CharsetError::UnknownCharset("q".into());
        assert_eq!(format!("{}", e), "unknown charset 'q'");
    }

    #[test]
    fn unknown_charset_falls_back_to_utf8() {
        // Ruffle: for_label(...).unwrap_or(UTF_8)
        assert_eq!(read_multibyte(b"A\xFFB", "xyzzy"), "A\u{FFFD}B");
        assert_eq!(write_multibyte("\u{6B21}", "bogus"), "\u{6B21}".as_bytes());
        assert_eq!(read_multibyte(&[0xE6, 0xAC, 0xA1], "whatever"), "\u{6B21}");
    }

    #[test]
    fn charset_name_spelling() {
        assert_eq!(Charset::ShiftJis.name(), "Shift_JIS");
        assert_eq!(Charset::Gbk.name(), "GBK");
        assert_eq!(Charset::Cp1252.name(), "windows-1252");
        assert_eq!(Charset::Utf16Le.name(), "UTF-16LE");
    }

    // -----------------------------------------------------------------
    // Corpus: bytearray shift-jis test
    // -----------------------------------------------------------------

    #[test]
    fn corpus_bytearray_shiftjis() {
        // bytearray/Test.as: writeMultiByte then readMultiByte(6, "shift-jis");
        // output.txt pins the read direction: "次 滋 "
        let text = "\u{6B21} \u{6ECB} \u{6CBB} \u{723E} \u{74FD} \u{75D4} \u{78C1} \u{793A} \u{800C} \u{8033} \u{81EA} \u{8494} \u{8F9E} \u{6C50} \u{9E7F} ";
        let bytes = write_multibyte(text, "shift-jis");
        // first six bytes agree with the Flash player corpus
        assert_eq!(&bytes[..6], &[0x8E, 0x9F, 0x20, 0x8E, 0xA0, 0x20]);
        assert_eq!(read_multibyte(&bytes[..6], "shift-jis"), "\u{6B21} \u{6ECB} ");
        // full encoding mirrors encoding_rs exactly, including its inability
        // to encode U+74FD (璽) → the "&#29949;" fallback (oracle-verified)
        assert_eq!(
            bytes,
            vec![
                0x8E, 0x9F, 0x20, 0x8E, 0xA0, 0x20, 0x8E, 0xA1, 0x20, 0x8E, 0xA2, 0x20,
                0x26, 0x23, 0x32, 0x39, 0x39, 0x34, 0x39, 0x3B, 0x20, 0x8E, 0xA4, 0x20,
                0x8E, 0xA5, 0x20, 0x8E, 0xA6, 0x20, 0x8E, 0xA7, 0x20, 0x8E, 0xA8, 0x20,
                0x8E, 0xA9, 0x20, 0x8E, 0xAA, 0x20, 0x8E, 0xAB, 0x20, 0x8E, 0xAC, 0x20,
                0x8E, 0xAD, 0x20
            ]
        );
    }

    // -----------------------------------------------------------------
    // Corpus: bytearray_string_null (NUL truncation)
    // -----------------------------------------------------------------

    #[test]
    fn corpus_nul_truncation() {
        // readMultiByte(4, "utf-8") on "ABC\0" → "ABC", length 3
        assert_eq!(read_multibyte(b"ABC\0", "utf-8"), "ABC");
        assert_eq!(read_multibyte(b"ABC\0DEF", "utf-8"), "ABC");
        // utf-16le: 0x4100 0x0000 → "A", length 1
        assert_eq!(read_multibyte(&[0x41, 0x00, 0x00, 0x00], "utf-16le"), "A");
        // utf-16be: 0x0041 0x0000 → "A"
        assert_eq!(read_multibyte(&[0x00, 0x41, 0x00, 0x00], "utf-16be"), "A");
        // multiple nulls
        assert_eq!(read_multibyte(b"A\0\0B", "utf-8"), "A");
        // no NUL → untouched
        assert_eq!(read_multibyte(b"ABC", "utf-8"), "ABC");
        // strict decode does NOT truncate
        assert_eq!(decode_charset(b"ABC\0", "utf-8").unwrap(), "ABC\0");
    }

    // -----------------------------------------------------------------
    // UTF-8
    // -----------------------------------------------------------------

    #[test]
    fn utf8_valid() {
        assert_eq!(dec(b"ABC", "utf-8"), "ABC");
        assert_eq!(dec(&[0xE6, 0xAC, 0xA1], "utf-8"), "\u{6B21}");
        assert_eq!(dec(&[0xF0, 0x9F, 0x98, 0x80], "utf-8"), "\u{1F600}");
        assert_eq!(dec(&[0xEF, 0xBF, 0xBF], "utf-8"), "\u{FFFF}");
        assert_eq!(dec(&[], "utf-8"), "");
    }

    #[test]
    fn utf8_overlongs_accepted() {
        // encoding_rs accepts in-range 3-byte overlong forms ...
        assert_eq!(dec(&[0xE0, 0xA0, 0x80], "utf-8"), "\u{800}");
        assert_eq!(dec(&[0xED, 0x9F, 0xBF], "utf-8"), "\u{D7FF}");
        // ... but rejects the 2-byte overlong leads C0/C1 (oracle-verified)
        assert_eq!(dec(&[0xC0, 0xAF], "utf-8"), "\u{FFFD}\u{FFFD}");
        assert_eq!(dec(&[0xC1, 0xBF], "utf-8"), "\u{FFFD}\u{FFFD}");
    }

    #[test]
    fn utf8_invalid() {
        assert_eq!(dec(&[0xFF], "utf-8"), "\u{FFFD}");
        assert_eq!(dec(&[0xFE], "utf-8"), "\u{FFFD}");
        assert_eq!(dec(&[0xC3], "utf-8"), "\u{FFFD}"); // truncated
    }

    #[test]
    fn utf8_invalid_resume() {
        // resume at bad byte: C3 28 → FFFD + "("
        assert_eq!(dec(&[0xC3, 0x28], "utf-8"), "\u{FFFD}(");
        assert_eq!(dec(&[0xE2, 0x28, 0xA1], "utf-8"), "\u{FFFD}(\u{FFFD}");
        assert_eq!(dec(&[0x41, 0xFF, 0x42], "utf-8"), "A\u{FFFD}B");
        assert_eq!(dec(&[0xFF, 0xFF], "utf-8"), "\u{FFFD}\u{FFFD}");
        // maximal subpart: E0 80 80 → three FFFD
        assert_eq!(dec(&[0xE0, 0x80, 0x80], "utf-8"), "\u{FFFD}\u{FFFD}\u{FFFD}");
        // surrogate form rejected
        assert_eq!(dec(&[0xED, 0xA0, 0x80], "utf-8"), "\u{FFFD}\u{FFFD}\u{FFFD}");
        // out of range
        assert_eq!(dec(&[0xF4, 0x90, 0x80, 0x80], "utf-8"), "\u{FFFD}\u{FFFD}\u{FFFD}\u{FFFD}");
        assert_eq!(dec(&[0xF5, 0x80, 0x80, 0x80], "utf-8"), "\u{FFFD}\u{FFFD}\u{FFFD}\u{FFFD}");
        assert_eq!(dec(&[0xC1, 0xBF], "utf-8"), "\u{FFFD}\u{FFFD}");
        assert_eq!(dec(&[0xC2, 0x41], "utf-8"), "\u{FFFD}A");
        assert_eq!(dec(&[0xDF], "utf-8"), "\u{FFFD}");
    }

    #[test]
    fn utf8_roundtrip() {
        for s in ["", "A", "hello", "\u{6B21}\u{6ECB}", "\u{1F600}", "\u{FFFF}", "mixed \u{6B21} \u{1F600}"] {
            assert_eq!(decode_charset(&encode_charset(s, "utf-8").unwrap(), "utf-8").unwrap(), s);
        }
    }

    // -----------------------------------------------------------------
    // UTF-16
    // -----------------------------------------------------------------

    #[test]
    fn utf16_labels_and_bom() {
        // corpus bytearray_utf16: "unicode"/"utf-16" → LE, "utf-16be" → BE
        assert_eq!(dec(&[0x41, 0x00], "unicode"), "A");
        assert_eq!(dec(&[0x41, 0x00], "utf-16"), "A");
        assert_eq!(dec(&[0x00, 0x41], "utf-16be"), "A");
        // LE label without BOM does NOT auto-swap
        assert_eq!(dec(&[0x00, 0x41], "utf-16"), "\u{4100}");
        // BOM sniffing overrides the label
        assert_eq!(dec(&[0xFF, 0xFE, 0x41, 0x00], "utf-16be"), "A");
        assert_eq!(dec(&[0xFE, 0xFF, 0x00, 0x41], "utf-16"), "A");
        assert_eq!(dec(&[0xFF, 0xFE, 0x41, 0x00, 0x00, 0x00], "utf-16be"), "A\0");
        assert_eq!(dec(&[0xFF, 0xFE], "utf-16"), "");
    }

    #[test]
    fn utf16_surrogates() {
        // lone surrogate → one FFFD
        assert_eq!(dec(&[0x00, 0xD8], "utf-16le"), "\u{FFFD}");
        assert_eq!(dec(&[0x00, 0xD8, 0x41, 0x00], "utf-16le"), "\u{FFFD}A");
        assert_eq!(dec(&[0x00, 0xDC, 0x41, 0x00], "utf-16le"), "\u{FFFD}A");
        assert_eq!(dec(&[0x00, 0xD8, 0x00, 0xD8], "utf-16le"), "\u{FFFD}\u{FFFD}");
        // pending lead + odd trailing byte → exactly ONE FFFD (the odd byte
        // is swallowed; encoding_rs Malformed(3,0))
        assert_eq!(dec(&[0x00, 0xD8, 0x41], "utf-16le"), "\u{FFFD}");
        assert_eq!(dec(&[0x3C, 0xD9, 0xCE], "utf-16le"), "\u{FFFD}");
        // lead, then a full unit, then an odd byte → FFFD + unit + FFFD
        assert_eq!(dec(&[0x00, 0xD8, 0x41, 0x42, 0x00], "utf-16le"), "\u{FFFD}\u{4241}\u{FFFD}");
        // valid pair
        assert_eq!(dec(&[0x3D, 0xD8, 0x00, 0xDE], "utf-16le"), "\u{1F600}");
        assert_eq!(dec(&[0xD8, 0x3D, 0xDE, 0x00], "utf-16be"), "\u{1F600}");
        // odd trailing byte alone
        assert_eq!(dec(&[0x41], "utf-16le"), "\u{FFFD}");
        // mid-stream BOM is ordinary U+FEFF
        assert_eq!(dec(&[0x41, 0x00, 0xFF, 0xFE, 0x42, 0x00], "utf-16le"), "A\u{FEFF}B");
        // BOM sniffing consumes only the first BOM; the rest are units
        assert_eq!(dec(&[0xFF, 0xFE, 0xFF, 0xFE, 0x41, 0x00], "utf-16le"), "\u{FEFF}A");
    }

    #[test]
    fn utf8_leading_boms() {
        // encoding_rs: leading UTF-8 BOM consumed (once); leading UTF-16 BOM
        // switches the decode and is not re-sniffed
        assert_eq!(dec(&[0xEF, 0xBB, 0xBF, 0x41], "utf-8"), "A");
        assert_eq!(dec(&[0xEF, 0xBB, 0xBF], "utf-8"), "");
        assert_eq!(dec(&[0xEF, 0xBB, 0xBF, 0xEF, 0xBB, 0xBF, 0x41], "utf-8"), "\u{FEFF}A");
        assert_eq!(dec(&[0x41, 0xEF, 0xBB, 0xBF, 0x42], "utf-8"), "A\u{FEFF}B");
        assert_eq!(dec(&[0xFF, 0xFE, 0x41, 0x00], "utf-8"), "A");
        assert_eq!(dec(&[0xFE, 0xFF, 0x00, 0x41], "utf-8"), "A");
        assert_eq!(dec(&[0xFF, 0xFE, 0xFF, 0xFE, 0x41, 0x00], "utf-8"), "\u{FEFF}A");
        assert_eq!(dec(&[0x41, 0xFF, 0xFE], "utf-8"), "A\u{FFFD}\u{FFFD}");
        assert_eq!(dec(&[0xFF, 0xFE, 0x41], "utf-8"), "\u{FFFD}");
        assert_eq!(dec(&[0xEF, 0xBB], "utf-8"), "\u{FFFD}");
        assert_eq!(dec(&[0xEF], "utf-8"), "\u{FFFD}");
    }

    #[test]
    fn utf16_encode_no_bom() {
        // Ruffle's manual loop: raw code units, no BOM
        assert_eq!(enc("A", "utf-16le"), vec![0x41, 0x00]);
        assert_eq!(enc("A", "utf-16be"), vec![0x00, 0x41]);
        assert_eq!(enc("A\u{1F600}", "utf-16le"), vec![0x41, 0x00, 0x3D, 0xD8, 0x00, 0xDE]);
        assert_eq!(enc("A\u{1F600}", "utf-16be"), vec![0x00, 0x41, 0xD8, 0x3D, 0xDE, 0x00]);
        assert_eq!(dec(&enc("\u{1F600}", "utf-16"), "utf-16"), "\u{1F600}");
    }

    // -----------------------------------------------------------------
    // Single-byte charsets
    // -----------------------------------------------------------------

    #[test]
    fn cp1252_specials() {
        // latin1/iso-8859-1/us-ascii all resolve to cp1252 (WHATWG)
        assert_eq!(dec(&[0x80], "iso-8859-1"), "\u{20AC}"); // €
        assert_eq!(dec(&[0x81], "windows-1252"), "\u{81}"); // undefined slot → C1 control
        assert_eq!(dec(&[0x8D], "cp1252"), "\u{8D}");
        assert_eq!(dec(&[0x92], "windows-1252"), "\u{2019}"); // '
        assert_eq!(dec(&[0xA0], "us-ascii"), "\u{A0}");
        assert_eq!(dec(&[0xFF], "latin1"), "\u{FF}");
        // every byte decodes to exactly one char, never U+FFFD
        for b in 0x80u8..=0x9F {
            let s = dec(&[b], "windows-1252");
            assert_eq!(s.chars().count(), 1, "byte {:02X}", b);
        }
        assert_eq!(dec(&[0x9D], "windows-1252"), "\u{9D}");
    }

    #[test]
    fn cp1251_and_others() {
        assert_eq!(dec(&[0x80], "windows-1251"), "\u{402}"); // Ђ
        assert_eq!(dec(&[0xC0], "windows-1251"), "\u{410}"); // А
        assert_eq!(dec(&[0xFF], "windows-1251"), "\u{44F}"); // я
        // oracle-verified single-byte specials
        assert_eq!(dec(&[0x80], "KOI8-R"), "\u{2500}"); // ─
        assert_eq!(dec(&[0x80], "KOI8-U"), "\u{2500}");
        assert_eq!(dec(&[0x80], "macintosh"), "\u{C4}"); // Ä
    }

    #[test]
    fn single_byte_encode_fallback() {
        // unmappable → ASCII "&#<decimal>;"
        assert_eq!(enc("\u{100}", "windows-1252"), b"&#256;".to_vec());
        assert_eq!(enc("\u{FFFD}", "windows-1252"), b"&#65533;".to_vec());
        assert_eq!(enc("\u{1F600}", "windows-1252"), b"&#128512;".to_vec());
        assert_eq!(enc("\u{20AC}", "windows-1252"), vec![0x80]);
        assert_eq!(enc("\u{20AC}", "windows-1251"), vec![0x88]);
        assert_eq!(enc("A", "windows-1252"), b"A".to_vec());
        assert_eq!(enc("\0", "windows-1252"), vec![0x00]);
    }

    #[test]
    fn single_byte_exhaustive_roundtrip() {
        // every byte decodes to one char and re-encodes to itself
        let tables: [(&str, &[u16; 256]); 7] = [
            ("windows-1252", &T_CP1252),
            ("windows-1251", &T_CP1251),
            ("ISO-8859-2", &T_ISO8859_2),
            ("ISO-8859-15", &T_ISO8859_15),
            ("KOI8-R", &T_KOI8_R),
            ("KOI8-U", &T_KOI8_U),
            ("macintosh", &T_MACINTOSH),
        ];
        for (name, table) in tables.iter() {
            for b in 0u16..256 {
                let v = table[b as usize];
                assert_ne!(v, 0xFFFF, "{} byte {:02X} unmapped", name, b);
                let s = decode_charset(&[b as u8], name).unwrap();
                let mut it = s.chars();
                let c = it.next().expect("one char");
                assert_eq!(it.next(), None, "{} byte {:02X} → {:?} not one char", name, b, s);
                assert_eq!(encode_charset(c.encode_utf8(&mut [0u8; 4]), name).unwrap(), vec![b as u8], "{} roundtrip {:02X}", name, b);
            }
        }
    }

    // -----------------------------------------------------------------
    // Shift-JIS
    // -----------------------------------------------------------------

    #[test]
    fn sjis_decode() {
        assert_eq!(dec(&[0x82, 0xA0], "shift_jis"), "\u{3042}"); // あ
        assert_eq!(dec(&[0x81, 0x40], "sjis"), "\u{3000}"); // ideographic space
        assert_eq!(dec(&[0x81, 0x41], "sjis"), "\u{3001}"); // 、
        assert_eq!(dec(&[0x82, 0x60], "sjis"), "\u{FF21}"); // Ａ
        assert_eq!(dec(&[0x82, 0x4F], "sjis"), "\u{FF10}"); // encoding_rs oracle
        assert_eq!(dec(&[0x88, 0x9F], "ms932"), "\u{4E9C}"); // 亜
        assert_eq!(dec(&[0x87, 0x40], "sjis"), "\u{2460}"); // ①
        assert_eq!(dec(&[0xFC, 0x4B], "sjis"), "\u{9ED1}"); // 黑 (oracle-verified)
        assert_eq!(dec(&[0xA1], "sjis"), "\u{FF61}"); // ｡
        assert_eq!(dec(&[0xB6], "sjis"), "\u{FF76}"); // ｶ
        assert_eq!(dec(&[0xDF], "sjis"), "\u{FF9F}"); // ﾟ
        assert_eq!(dec(&[0x80], "sjis"), "\u{80}"); // single-byte special
        assert_eq!(dec(&[0xA0], "sjis"), "\u{FFFD}"); // undefined single
        assert_eq!(dec(&[0xFD], "sjis"), "\u{FFFD}");
    }

    #[test]
    fn sjis_invalid_pairs() {
        // 0x7F trail: FFFD + reprocess trail
        assert_eq!(dec(&[0x82, 0x7F], "sjis"), "\u{FFFD}\u{7F}");
        // trail < 0x80: FFFD + reprocess
        assert_eq!(dec(&[0x81, 0x3F], "sjis"), "\u{FFFD}?");
        // trail >= 0x80 unmapped: one FFFD, consume both
        assert_eq!(dec(&[0xEE, 0xFD], "sjis"), "\u{FFFD}");
        // truncated lead at EOF
        assert_eq!(dec(&[0xE0], "sjis"), "\u{FFFD}");
        // 0x8241 is unmapped in encoding_rs: FFFD + reprocess 'A', then
        // 0x82 truncated at EOF → FFFD
        assert_eq!(dec(&[0x82, 0x41, 0x82], "sjis"), "\u{FFFD}A\u{FFFD}");
    }

    #[test]
    fn sjis_eudc_and_extras() {
        // EUDC range decodes but never encodes
        assert_eq!(dec(&[0xF0, 0x40], "sjis"), "\u{E000}");
        assert_eq!(enc("\u{E000}", "sjis"), b"&#57344;".to_vec());
        assert_eq!(enc("\u{E757}", "sjis"), b"&#59223;".to_vec());
        // specials: ¥ → \, ‾ → ~, − → 0x81 0x7C
        assert_eq!(enc("\u{A5}", "sjis"), vec![0x5C]);
        assert_eq!(enc("\u{203E}", "sjis"), vec![0x7E]);
        assert_eq!(enc("\u{2212}", "sjis"), vec![0x81, 0x7C]);
        // correction list entry: U+2252 encodes to 0x81 0xE0
        assert_eq!(enc("\u{2252}", "sjis"), vec![0x81, 0xE0]);
    }

    #[test]
    fn sjis_encode() {
        assert_eq!(enc("\u{3042}", "shift_jis"), vec![0x82, 0xA0]); // あ
        assert_eq!(enc("\u{3041}", "sjis"), vec![0x82, 0x9F]); // ぁ
        assert_eq!(enc("\u{FF76}", "sjis"), vec![0xB6]); // ｶ half-width
        assert_eq!(enc("\u{4E00}", "sjis"), vec![0x88, 0xEA]); // 一
        assert_eq!(enc("\u{3000}", "sjis"), vec![0x81, 0x40]); // ideographic space
        assert_eq!(enc("\u{9ED2}", "sjis"), vec![0x8D, 0x95]); // 黒
        assert_eq!(enc("\u{2170}", "sjis"), vec![0xFA, 0x40]); // ⅰ
        assert_eq!(enc("\u{2D8}", "sjis"), b"&#728;".to_vec()); // JIS 0212 not encodable
        assert_eq!(enc("\u{1F600}", "sjis"), b"&#128512;".to_vec());
    }

    #[test]
    fn sjis_roundtrip_corpus() {
        // corpus characters minus 璽 (U+74FD), which encoding_rs's Shift-JIS
        // cannot encode (see module docs)
        let text = "\u{6B21}\u{6ECB}\u{6CBB}\u{75D4}\u{78C1}\u{793A}\u{800C}\u{8033}\u{81EA}\u{8494}\u{8F9E}\u{6C50}\u{9E7F}";
        let bytes = enc(text, "shift-jis");
        assert_eq!(dec(&bytes, "shift-jis"), text);
    }

    // -----------------------------------------------------------------
    // GBK
    // -----------------------------------------------------------------

    #[test]
    fn gbk_decode_encode() {
        assert_eq!(dec(&[0xB4, 0xCE], "gbk"), "\u{6B21}"); // 次
        assert_eq!(enc("\u{6B21}", "gbk"), vec![0xB4, 0xCE]);
        assert_eq!(dec(&[0x80], "gb2312"), "\u{20AC}"); // € single-byte special
        assert_eq!(dec(&[0x80, 0x30], "gbk"), "\u{20AC}0");
        assert_eq!(enc("\u{20AC}", "gbk"), vec![0x80]);
        assert_eq!(enc("\u{1F600}", "gbk"), b"&#128512;".to_vec());
        assert_eq!(enc("\u{100}", "gbk"), b"&#256;".to_vec());
    }

    #[test]
    fn gbk_specials() {
        // user-defined area encodes but does not decode
        assert_eq!(enc("\u{E000}", "gbk"), vec![0xAA, 0xA1]);
        assert_eq!(dec(&[0xAA, 0xA1], "gbk"), "\u{E000}");
        assert_eq!(enc("\u{E78D}", "gbk"), vec![0xA6, 0xD9]);
    }

    #[test]
    fn gbk_invalid() {
        assert_eq!(dec(&[0xFF], "gbk"), "\u{FFFD}");
        assert_eq!(dec(&[0xA8, 0x3F], "gbk"), "\u{FFFD}?"); // trail < 0x80 → reprocess
        assert_eq!(dec(&[0xA8, 0x7F], "gbk"), "\u{FFFD}\u{7F}"); // 0x7F not a trail slot
        assert_eq!(dec(&[0xFE], "gbk"), "\u{FFFD}"); // truncated lead
    }

    #[test]
    fn gbk_roundtrip() {
        let text = "\u{6B21}\u{6ECB}\u{6CBB}\u{793A}\u{4E2D}\u{6587}\u{6D4B}\u{8BD5}";
        assert_eq!(dec(&enc(text, "gbk"), "gbk"), text);
    }

    // -----------------------------------------------------------------
    // Big5
    // -----------------------------------------------------------------

    #[test]
    fn big5_decode_encode() {
        assert_eq!(dec(&[0xA6, 0xB8], "big5"), "\u{6B21}"); // 次
        assert_eq!(enc("\u{6B21}", "big5"), vec![0xA6, 0xB8]);
        assert_eq!(dec(&[0xC6, 0xA1], "big5"), "\u{2460}"); // ①
        assert_eq!(enc("\u{20AC}", "big5"), vec![0xA3, 0xE1]);
        assert_eq!(enc("\u{3000}", "big5"), vec![0xA1, 0x40]);
        assert_eq!(enc("\u{1F600}", "big5"), b"&#128512;".to_vec());
    }

    #[test]
    fn big5_composites_and_astral() {
        // composite: 0x8862 → U+00CA U+0304 (Ê + combining macron)
        assert_eq!(dec(&[0x88, 0x62], "big5"), "\u{CA}\u{304}");
        // astral: 0x8745 decodes to U+27267, which is one of the 1422
        // decode-only astral code points (the encoder refuses it)
        assert_eq!(dec(&[0x87, 0x45], "big5"), "\u{27267}");
        assert_eq!(enc("\u{27267}", "big5"), b"&#160359;".to_vec());
    }

    #[test]
    fn big5_invalid_and_corrections() {
        assert_eq!(dec(&[0xA4, 0x34], "big5"), "\u{FFFD}4");
        assert_eq!(dec(&[0xA4], "big5"), "\u{FFFD}");
        assert_eq!(dec(&[0x81, 0x40], "big5"), "\u{FFFD}@");
        // corrections: U+2550 → 0xF9F9, U+4FBB → 0xCDE7
        assert_eq!(enc("\u{2550}", "big5"), vec![0xF9, 0xF9]);
        assert_eq!(enc("\u{4FBB}", "big5"), vec![0xCD, 0xE7]);
    }

    #[test]
    fn big5_roundtrip() {
        let text = "\u{6B21}\u{6ECB}\u{6CBB}\u{4E2D}\u{6587}\u{5927}";
        assert_eq!(dec(&enc(text, "big5"), "big5"), text);
    }

    // -----------------------------------------------------------------
    // EUC-KR
    // -----------------------------------------------------------------

    #[test]
    fn euckr_decode_encode() {
        // 무 / 진 / 기 / 갂 — all oracle-verified round trips
        assert_eq!(enc("\u{BB34}", "euc-kr"), vec![0xB9, 0xAB]);
        assert_eq!(dec(&[0xB9, 0xAB], "euc-kr"), "\u{BB34}");
        assert_eq!(enc("\u{C9C4}", "euc-kr"), vec![0xC1, 0xF8]);
        assert_eq!(dec(&[0xC1, 0xF8], "euc-kr"), "\u{C9C4}");
        assert_eq!(enc("\u{AE30}", "euc-kr"), vec![0xB1, 0xE2]);
        assert_eq!(enc("\u{AC02}", "euc-kr"), vec![0x81, 0x41]);
        assert_eq!(dec(&[0x81, 0x41], "euc-kr"), "\u{AC02}");
        assert_eq!(enc("\u{D55C}", "euc-kr"), vec![0xC7, 0xD1]); // 한
        assert_eq!(enc("\u{AD6D}", "euc-kr"), vec![0xB1, 0xB9]); // 국
        assert_eq!(enc("\u{20AC}", "euc-kr"), vec![0xA2, 0xE6]);
        assert_eq!(enc("\u{3000}", "euc-kr"), vec![0xA1, 0xA1]);
    }

    #[test]
    fn euckr_invalid() {
        assert_eq!(dec(&[0x80], "euc-kr"), "\u{FFFD}");
        assert_eq!(dec(&[0xFF], "euc-kr"), "\u{FFFD}");
        assert_eq!(dec(&[0xA1, 0x40], "euc-kr"), "\u{FFFD}@");
        assert_eq!(dec(&[0xA1, 0x80], "euc-kr"), "\u{FFFD}");
        assert_eq!(dec(&[0xFE], "euc-kr"), "\u{FFFD}");
        assert_eq!(enc("\u{1F600}", "euc-kr"), b"&#128512;".to_vec());
    }

    #[test]
    fn euckr_roundtrip() {
        let text = "\u{BB34}\u{C9C4}\u{AE30}\u{AC02}";
        assert_eq!(dec(&enc(text, "euc-kr"), "euc-kr"), text);
    }

    // -----------------------------------------------------------------
    // Table sanity
    // -----------------------------------------------------------------

    #[test]
    fn gbk_four_byte() {
        // encoding_rs decodes GBK with the full GB18030 decoder
        assert_eq!(dec(&[0x81, 0x30, 0x81, 0x30], "gbk"), "\u{80}"); // pointer 0
        assert_eq!(dec(&[0x81, 0x30, 0x8B, 0x30], "gbk"), "\u{F4}"); // pointer 100
        assert_eq!(dec(&[0x81, 0x30, 0xFE, 0x39], "gbk"), "\u{609}"); // pointer 1259
        assert_eq!(dec(&[0x90, 0x30, 0x81, 0x30], "gbk"), "\u{10000}"); // first astral
        assert_eq!(dec(&[0xE3, 0x32, 0x9A, 0x35], "gbk"), "\u{10FFFF}"); // last astral
        assert_eq!(dec(&[0x84, 0x31, 0xA5, 0x30], "gbk"), "\u{FFFD}"); // pointer gap
        assert_eq!(dec(&[0x81, 0x30], "gbk"), "\u{FFFD}"); // EOF after second
        assert_eq!(dec(&[0x81, 0x30, 0x81], "gbk"), "\u{FFFD}"); // pending swallows
        assert_eq!(dec(&[0x81, 0x30, 0x41], "gbk"), "\u{FFFD}0A"); // invalid third → reprocess
        assert_eq!(dec(&[0x81, 0x30, 0x81, 0x40], "gbk"), "\u{FFFD}0\u{4E02}"); // invalid fourth
        assert_eq!(
            dec(&[0x81, 0x30, 0x81, 0x30, 0x90, 0x30, 0x81, 0x30], "gbk"),
            "\u{80}\u{10000}"
        );
        // the GBK encoder never emits four-byte sequences
        assert_eq!(enc("\u{1F600}", "gbk"), b"&#128512;".to_vec());
        assert_eq!(enc("\u{80}", "gbk"), b"&#128;".to_vec());
        assert_eq!(enc("\u{E7C7}", "gbk"), b"&#59335;".to_vec());
        // gb18030 label uses the same decoder
        assert_eq!(dec(&[0x81, 0x30, 0x81, 0x30], "gb18030"), "\u{80}");
    }

    #[test]
    fn bom_wrapper_all_charsets() {
        // encoding_rs's Encoding::decode() BOM handling applies to every
        // encoding, not just UTF-8/UTF-16
        assert_eq!(dec(&[0xFF, 0xFE, 0x41, 0x00], "windows-1252"), "A");
        assert_eq!(dec(&[0xFE, 0xFF, 0x00, 0x41], "windows-1252"), "A");
        assert_eq!(dec(&[0xEF, 0xBB, 0xBF, 0x41], "windows-1252"), "A");
        assert_eq!(dec(&[0xEF, 0xBB, 0xBF, 0x41], "KOI8-R"), "A");
        assert_eq!(dec(&[0xFF, 0xFE, 0x41, 0x00], "shift_jis"), "A");
        assert_eq!(dec(&[0xFE, 0xFF, 0x00, 0x41], "gbk"), "A");
        assert_eq!(dec(&[0xFF, 0xFE, 0x41, 0x00], "utf-8"), "A");
        // mid-stream BOM bytes are not re-sniffed (cp1252: ÿþ)
        assert_eq!(dec(&[0x41, 0xFF, 0xFE], "windows-1252"), "A\u{FF}\u{FE}");
        // a leading EF BB BF switches the whole decode to UTF-8, for every label
        assert_eq!(dec(&[0xEF, 0xBB, 0xBF, 0xEF, 0xBB, 0xBF, 0x41], "windows-1252"), "\u{FEFF}A");
        assert_eq!(dec(&[0xEF, 0xBB, 0xBF, 0x41], "utf-16le"), "A");
        assert_eq!(dec(&[0xEF, 0xBB, 0xBF, 0x41], "utf-16be"), "A");
        assert_eq!(
            dec(&[0xEF, 0xBB, 0xBF, 0xFF, 0xFE, 0x41, 0x00], "windows-1252"),
            "\u{FFFD}\u{FFFD}A\0"
        );
    }

    #[test]
    fn big5_astral_encode() {
        // Big5's encoder maps exactly 291 supplementary code points back to
        // two-byte pairs (a strict subset of its 1713 decode astral pairs);
        // these four are oracle-verified encodable:
        assert_eq!(enc("\u{2008A}", "big5"), vec![0xC8, 0x7C]);
        assert_eq!(enc("\u{200CC}", "big5"), vec![0xC8, 0x7A]);
        assert_eq!(enc("\u{20118}", "big5"), vec![0xFC, 0xAD]);
        assert_eq!(dec(&[0xC8, 0x7C], "big5"), "\u{2008A}");
        // decode-only astral code points fall back (oracle-verified)
        assert_eq!(enc("\u{27267}", "big5"), b"&#160359;".to_vec());
        assert_eq!(enc("\u{20021}", "big5"), b"&#131105;".to_vec());
        assert_eq!(enc("\u{22803}", "big5"), b"&#141315;".to_vec());
        // most astral code points still fall back
        assert_eq!(enc("\u{1F600}", "big5"), b"&#128512;".to_vec());
        // round trip for an encodable astral code point
        let t = "\u{2008A}".to_string();
        assert_eq!(dec(&enc(&t, "big5"), "big5"), t);
    }

    #[test]
    fn table_dimensions() {
        assert_eq!(T_SJIS_PAIRS.len(), 60 * 190);
        assert_eq!(T_GBK_PAIRS.len(), 126 * 190);
        assert_eq!(T_BIG5_PAIRS.len(), 126 * 190);
        assert_eq!(T_EUCKR_PAIRS.len(), 126 * 190);
        for t in [
            &T_SJIS_SINGLE[..],
            &T_GBK_SINGLE[..],
            &T_BIG5_SINGLE[..],
            &T_EUCKR_SINGLE[..],
        ] {
            assert_eq!(t.len(), 256);
        }
    }

    #[test]
    fn tables_have_no_surrogates() {
        let check = |v: u16| assert!(!(0xD800..=0xDFFF).contains(&v), "surrogate in table");
        for t in [
            &T_CP1252[..],
            &T_CP1251[..],
            &T_ISO8859_2[..],
            &T_ISO8859_15[..],
            &T_KOI8_R[..],
            &T_KOI8_U[..],
            &T_MACINTOSH[..],
            &T_SJIS_SINGLE[..],
            &T_GBK_SINGLE[..],
            &T_BIG5_SINGLE[..],
            &T_EUCKR_SINGLE[..],
        ] {
            for &v in t {
                if v != 0xFFFF {
                    check(v);
                }
            }
        }
        for t in [
            &T_SJIS_PAIRS[..],
            &T_GBK_PAIRS[..],
            &T_BIG5_PAIRS[..],
            &T_EUCKR_PAIRS[..],
        ] {
            for &v in t {
                if v != 0xFFFF && v != 0xFFFE && v != 0xFFFD {
                    check(v);
                }
            }
        }
    }
}