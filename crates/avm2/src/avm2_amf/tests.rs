#[cfg(test)]
mod tests {
    use super::*;

    fn roundtrip3(value: AmfValue) {
        let encoded = encode_amf3(&value);
        let (decoded, consumed) = decode_amf3(&encoded).unwrap();
        assert_eq!(consumed, encoded.len());
        assert_eq!(decoded, value);
    }

    fn roundtrip0(value: AmfValue) {
        let encoded = encode_amf0(&value);
        let (decoded, consumed) = decode_amf0(&encoded).unwrap();
        assert_eq!(consumed, encoded.len());
        assert_eq!(decoded, value);
    }

    #[test]
    fn primitive_roundtrips() {
        for value in [
            AmfValue::Undefined,
            AmfValue::Null,
            AmfValue::Bool(false),
            AmfValue::Bool(true),
            AmfValue::Number(0.0),
            AmfValue::Number(1.0),
            AmfValue::Number(-1.0),
            AmfValue::Number(4.5),
            AmfValue::String("test".into()),
            AmfValue::String(String::new()),
            AmfValue::Date(123456789.0),
        ] {
            roundtrip3(value);
        }
    }

    #[test]
    fn negative_integers_encode_like_flash() {
        let encoded = encode_amf3(&AmfValue::Number(-268435455.0));
        assert_eq!(encoded, vec![4, 192, 128, 128, 1]);
        let (decoded, _) = decode_amf3(&encoded).unwrap();
        assert_eq!(decoded, AmfValue::Number(-268435455.0));

        let encoded = encode_amf3(&AmfValue::Number(-1.0));
        assert_eq!(encoded, vec![4, 255, 255, 255, 255]);
        let (decoded, _) = decode_amf3(&encoded).unwrap();
        assert_eq!(decoded, AmfValue::Number(-1.0));
    }

    #[test]
    fn decode_corpus_amf3_primitives() {
        let cases: &[(&[u8], AmfValue)] = &[
            (&[0], AmfValue::Undefined),
            (&[1], AmfValue::Null),
            (&[2], AmfValue::Bool(false)),
            (&[3], AmfValue::Bool(true)),
            (&[4, 1], AmfValue::Number(1.0)),
            (&[4, 127], AmfValue::Number(127.0)),
            (&[4, 0x81, 0x00], AmfValue::Number(128.0)),
            (&[5, 63, 240, 0, 0, 0, 0, 0, 0], AmfValue::Number(1.0)),
            (&[6, 0], AmfValue::String(String::new())),
            (
                &[6, 9, b't', b'e', b's', b't'],
                AmfValue::String("test".into()),
            ),
        ];
        // Note: empty AMF3 string is inline code 0x01, not length 0.
        let mut fixed_cases: Vec<(Vec<u8>, AmfValue)> = Vec::new();
        for (bytes, expected) in cases {
            if *bytes == [6u8, 0] {
                fixed_cases.push((vec![6, 1], expected.clone()));
            } else {
                fixed_cases.push((bytes.to_vec(), expected.clone()));
            }
        }
        for (bytes, expected) in fixed_cases {
            let (value, consumed) = decode_amf3(&bytes).unwrap();
            assert_eq!(value, expected);
            assert_eq!(consumed, bytes.len());
        }
    }

    #[test]
    fn decode_corpus_amf3_arrays_and_objects() {
        // Dense array [1, 2, 3]
        let (value, consumed) = decode_amf3(&[9, 7, 1, 4, 1, 4, 2, 4, 3]).unwrap();
        assert_eq!(consumed, 9);
        assert_eq!(
            value,
            AmfValue::Array(vec![
                AmfValue::Number(1.0),
                AmfValue::Number(2.0),
                AmfValue::Number(3.0)
            ])
        );

        // Array with associative key "20"
        let (value, consumed) =
            decode_amf3(&[9, 7, 5, 50, 48, 4, 2, 1, 4, 1, 4, 2, 4, 3]).unwrap();
        assert_eq!(consumed, 14);
        let mut expected = vec![
            AmfValue::Number(1.0),
            AmfValue::Number(2.0),
            AmfValue::Number(3.0),
        ];
        expected.resize(21, AmfValue::Undefined);
        expected[20] = AmfValue::Number(2.0);
        assert_eq!(value, AmfValue::Array(expected));

        // Dynamic anonymous object with "test": "test"
        let bytes = [10, 11, 1, 9, b't', b'e', b's', b't', 6, 0, 1];
        let (value, consumed) = decode_amf3(&bytes).unwrap();
        assert_eq!(consumed, bytes.len());
        assert_eq!(
            value,
            AmfValue::Object {
                class_name: None,
                sealed: Vec::new(),
                dynamic: vec![("test".into(), AmfValue::String("test".into()))],
            }
        );
    }

    #[test]
    fn object_string_reference_compression() {
        let value = AmfValue::Object {
            class_name: None,
            sealed: Vec::new(),
            dynamic: vec![("test".into(), AmfValue::String("test".into()))],
        };
        assert_eq!(
            encode_amf3(&value),
            vec![10, 11, 1, 9, b't', b'e', b's', b't', 6, 0, 1]
        );
    }

    #[test]
    fn point_object_layout() {
        let value = AmfValue::Object {
            class_name: None,
            sealed: vec![
                ("x".into(), AmfValue::Number(4.5)),
                ("y".into(), AmfValue::Number(5.5)),
            ],
            dynamic: Vec::new(),
        };
        let bytes = encode_amf3(&value);
        assert_eq!(bytes.len(), 25);
        assert_eq!(bytes[0], 10);
        assert_eq!(bytes[1], 0x23);
        let (decoded, consumed) = decode_amf3(&bytes).unwrap();
        assert_eq!(consumed, 25);
        assert_eq!(decoded, value);
    }

    #[test]
    fn bytearray_roundtrip() {
        let data = vec![0, 11, 104, 101, 108, 108, 111, 32, 119, 111, 114, 108, 100];
        let encoded = encode_amf3(&AmfValue::ByteArray(data.clone()));
        assert_eq!(&encoded[..2], &[12, 27]);
        assert_eq!(&encoded[2..], &data[..]);
        let (decoded, consumed) = decode_amf3(&encoded).unwrap();
        assert_eq!(consumed, encoded.len());
        assert_eq!(decoded, AmfValue::ByteArray(data));
    }

    #[test]
    fn vector_dictionary_roundtrips() {
        roundtrip3(AmfValue::VectorInt(vec![-1, 0, 7]));
        roundtrip3(AmfValue::VectorUint(vec![0, 1, 0xffff_ffff]));
        roundtrip3(AmfValue::VectorDouble(vec![1.5, -2.25]));
        roundtrip3(AmfValue::VectorObject {
            class_name: None,
            fixed: false,
            items: vec![AmfValue::Number(1.0), AmfValue::Null],
        });
        roundtrip3(AmfValue::Dictionary {
            weak_keys: false,
            entries: vec![
                (AmfValue::String("a".into()), AmfValue::Number(1.0)),
                (AmfValue::Number(2.0), AmfValue::Bool(true)),
            ],
        });
    }

    #[test]
    fn amf0_wire_format() {
        assert_eq!(
            encode_amf0(&AmfValue::Number(4.0)),
            vec![0, 64, 16, 0, 0, 0, 0, 0, 0]
        );
        assert_eq!(encode_amf0(&AmfValue::Bool(true)), vec![1, 1]);
        assert_eq!(
            encode_amf0(&AmfValue::String("test".into())),
            vec![2, 0, 4, b't', b'e', b's', b't']
        );
        assert_eq!(encode_amf0(&AmfValue::Null), vec![5]);
        assert_eq!(encode_amf0(&AmfValue::Undefined), vec![6]);
        assert_eq!(
            encode_amf0(&AmfValue::Object {
                class_name: None,
                sealed: Vec::new(),
                dynamic: vec![("test".into(), AmfValue::String("hello".into()))],
            }),
            vec![
                3, 0, 4, b't', b'e', b's', b't', 2, 0, 5, b'h', b'e', b'l', b'l', b'o', 0, 0, 9
            ]
        );
    }

    #[test]
    fn decode_corpus_amf0() {
        let bytes = [0, 63, 240, 0, 0, 0, 0, 0, 0];
        assert_eq!(decode_amf0(&bytes).unwrap().0, AmfValue::Number(1.0));

        let bytes = [
            3, 0, 4, b't', b'e', b's', b't', 2, 0, 5, b'h', b'e', b'l', b'l', b'o', 0, 0, 9,
        ];
        assert_eq!(
            decode_amf0(&bytes).unwrap().0,
            AmfValue::Object {
                class_name: None,
                sealed: Vec::new(),
                dynamic: vec![("test".into(), AmfValue::String("hello".into()))],
            }
        );

        // ECMA array with keys 0 and 1
        let one = [0u8, 63, 240, 0, 0, 0, 0, 0, 0];
        let two = [0u8, 64, 0, 0, 0, 0, 0, 0, 0];
        let mut bytes = vec![8, 0, 0, 0, 2, 0, 1, b'0'];
        bytes.extend_from_slice(&one);
        bytes.extend_from_slice(&[0, 1, b'1']);
        bytes.extend_from_slice(&two);
        bytes.extend_from_slice(&[0, 0, 9]);
        assert_eq!(
            decode_amf0(&bytes).unwrap().0,
            AmfValue::Array(vec![AmfValue::Number(1.0), AmfValue::Number(2.0)])
        );
    }

    #[test]
    fn amf0_roundtrips() {
        roundtrip0(AmfValue::Number(4.5));
        roundtrip0(AmfValue::Bool(false));
        roundtrip0(AmfValue::String("hello".into()));
        roundtrip0(AmfValue::Null);
        roundtrip0(AmfValue::Undefined);
        roundtrip0(AmfValue::Array(vec![
            AmfValue::Number(1.0),
            AmfValue::String("two".into()),
        ]));
        roundtrip0(AmfValue::AssocArray {
            dense: vec![AmfValue::Number(1.0), AmfValue::Number(2.0)],
            assoc: vec![("hello".into(), AmfValue::Bool(true))],
        });
        roundtrip0(AmfValue::Object {
            class_name: None,
            sealed: Vec::new(),
            dynamic: vec![
                ("a".into(), AmfValue::Number(1.0)),
                ("b".into(), AmfValue::Null),
            ],
        });
        roundtrip0(AmfValue::Date(0.0));
    }

    #[test]
    fn amf0_ecma_array_with_holes_and_props() {
        let entries = vec![
            ("0".to_string(), AmfValue::Number(1.0)),
            ("1".to_string(), AmfValue::Number(2.0)),
            ("8".to_string(), AmfValue::Number(3.0)),
            ("hello".to_string(), AmfValue::String("world".into())),
        ];
        let mut bytes = vec![8, 0, 0, 0, 4];
        for (key, value) in &entries {
            write_amf0_key(&mut bytes, key);
            bytes.extend_from_slice(&encode_amf0(value));
        }
        write_amf0_object_end(&mut bytes);
        let (value, consumed) = decode_amf0(&bytes).unwrap();
        assert_eq!(consumed, bytes.len());
        let mut dense = vec![AmfValue::Undefined; 9];
        dense[0] = AmfValue::Number(1.0);
        dense[1] = AmfValue::Number(2.0);
        dense[8] = AmfValue::Number(3.0);
        assert_eq!(
            value,
            AmfValue::AssocArray {
                dense,
                assoc: vec![("hello".into(), AmfValue::String("world".into()))],
            }
        );
    }

    #[test]
    fn corpus_vector_uint_and_fixed_uint_bytes() {
        let value = AmfValue::VectorUint(vec![100, 200, 300]);
        assert_eq!(
            encode_amf3(&value),
            vec![14, 7, 0, 0, 0, 0, 100, 0, 0, 0, 200, 0, 0, 1, 44]
        );
        assert_eq!(decode_amf3(&encode_amf3(&value)).unwrap().0, value);

        let fixed = AmfVector::UInt {
            items: vec![500, 600],
            fixed: true,
        };
        let bytes = encode_amf3_vector(&fixed);
        assert_eq!(bytes, vec![14, 5, 1, 0, 0, 1, 244, 0, 0, 2, 88]);
        assert_eq!(decode_amf3_vector(&bytes).unwrap().0, fixed);
    }

    #[test]
    fn corpus_vector_int_and_double_bytes() {
        let ints = AmfValue::VectorInt(vec![-1, -200, 4]);
        assert_eq!(
            encode_amf3(&ints),
            vec![13, 7, 0, 255, 255, 255, 255, 255, 255, 255, 56, 0, 0, 0, 4]
        );
        let fixed = AmfVector::Int {
            items: vec![-100],
            fixed: true,
        };
        let bytes = encode_amf3_vector(&fixed);
        assert_eq!(bytes, vec![13, 3, 1, 255, 255, 255, 156]);
        assert_eq!(decode_amf3_vector(&bytes).unwrap().0, fixed);

        let doubles = AmfValue::VectorDouble(vec![1.5, -2.25]);
        assert_eq!(
            encode_amf3(&doubles),
            vec![15, 5, 0, 63, 248, 0, 0, 0, 0, 0, 0, 192, 2, 0, 0, 0, 0, 0, 0]
        );
        let fixed_double = AmfVector::Double {
            items: vec![1.5],
            fixed: true,
        };
        let bytes = encode_amf3_vector(&fixed_double);
        assert_eq!(
            bytes,
            vec![15, 3, 1, 63, 248, 0, 0, 0, 0, 0, 0]
        );
        assert_eq!(decode_amf3_vector(&bytes).unwrap().0, fixed_double);
    }

    #[test]
    fn corpus_vector_object_bytes_and_undefined_normalization() {
        let empty_object = AmfValue::Object {
            class_name: None,
            sealed: Vec::new(),
            dynamic: Vec::new(),
        };
        let value = AmfValue::VectorObject {
            class_name: None,
            fixed: false,
            items: vec![
                empty_object,
                AmfValue::Number(30.0),
                AmfValue::Null,
                AmfValue::Null,
                AmfValue::Bool(true),
                AmfValue::String("Hello".into()),
            ],
        };
        let bytes = encode_amf3(&value);
        assert_eq!(
            bytes,
            vec![16, 13, 0, 1, 10, 11, 1, 1, 4, 30, 1, 1, 3, 6, 11, 72, 101, 108, 108, 111]
        );
        assert_eq!(decode_amf3(&bytes).unwrap().0, value);

        let with_undefined = AmfValue::VectorObject {
            class_name: None,
            fixed: false,
            items: vec![AmfValue::Undefined],
        };
        let bytes = encode_amf3(&with_undefined);
        assert_eq!(bytes, vec![16, 3, 0, 1, 0]);
        assert_eq!(
            decode_amf3(&bytes).unwrap().0,
            AmfValue::VectorObject {
                class_name: None,
                fixed: false,
                items: vec![AmfValue::Null],
            }
        );
    }

    #[test]
    fn corpus_function_values_and_property_filtering() {
        assert_eq!(encode_amf0(&AmfValue::function()), vec![6]);
        assert_eq!(encode_amf3(&AmfValue::function()), vec![0]);

        let vector = AmfValue::VectorObject {
            class_name: None,
            fixed: false,
            items: vec![AmfValue::function(), AmfValue::function(), AmfValue::function()],
        };
        let bytes = encode_amf3(&vector);
        assert_eq!(bytes, vec![16, 7, 0, 1, 0, 0, 0]);
        assert_eq!(
            decode_amf3(&bytes).unwrap().0,
            AmfValue::VectorObject {
                class_name: None,
                fixed: false,
                items: vec![AmfValue::Null, AmfValue::Null, AmfValue::Null],
            }
        );

        let array = AmfValue::Array(vec![AmfValue::function(), AmfValue::function()]);
        assert_eq!(encode_amf3(&array), vec![9, 1, 1]);
        assert_eq!(decode_amf3(&encode_amf3(&array)).unwrap().0, AmfValue::Array(vec![]));

        let dynamic = AmfValue::Object {
            class_name: None,
            sealed: Vec::new(),
            dynamic: vec![
                ("f".into(), AmfValue::function()),
                ("x".into(), AmfValue::Number(1.0)),
            ],
        };
        assert_eq!(
            encode_amf3(&dynamic),
            vec![10, 11, 1, 3, b'x', 4, 1, 1]
        );
        let amf0_array = AmfValue::Array(vec![AmfValue::function(), AmfValue::function()]);
        assert_eq!(encode_amf0(&amf0_array), vec![8, 0, 0, 0, 0, 0, 0, 9]);
        let (amf0_dynamic, _) = decode_amf0(&encode_amf0(&dynamic)).unwrap();
        match amf0_dynamic {
            AmfValue::Object { dynamic, .. } => {
                assert_eq!(dynamic, vec![("x".into(), AmfValue::Number(1.0))]);
            }
            _ => panic!("expected object"),
        }

        let sealed = AmfValue::Object {
            class_name: Some("MyClass".into()),
            sealed: vec![("_theProp".into(), AmfValue::function())],
            dynamic: Vec::new(),
        };
        assert_eq!(
            encode_amf3(&sealed),
            vec![
                10, 19, 15, b'M', b'y', b'C', b'l', b'a', b's', b's', 17, b'_', b't', b'h',
                b'e', b'P', b'r', b'o', b'p', 0,
            ]
        );
    }

    #[test]
    fn corpus_xml_is_inline_utf8_not_string_table() {
        let xml = "<outer attr1=\"Foo\" attr2=\"Bar\"><inner attr=\"First inner\">First content</inner><inner attr=\"Second inner\">Second content</inner></outer>";
        let mut expected = vec![11, 130, 15];
        expected.extend_from_slice(xml.as_bytes());
        let encoded = encode_amf3(&AmfValue::Xml(xml.into()));
        assert_eq!(encoded, expected);
        let (decoded, consumed) = decode_amf3(&encoded).unwrap();
        assert_eq!(consumed, encoded.len());
        assert_eq!(decoded, AmfValue::Xml(xml.into()));

        let document = encode_amf3(&AmfValue::XmlDocument("<a/>".into()));
        assert_eq!(document, vec![7, 9, b'<', b'a', b'/', b'>']);
    }

    #[test]
    fn corpus_sealed_and_dynamic_object_traits() {
        let sealed = AmfValue::Object {
            class_name: Some(String::new()),
            sealed: Vec::new(),
            dynamic: Vec::new(),
        };
        assert_eq!(encode_amf3(&sealed), vec![10, 3, 1]);
        assert_eq!(decode_amf3(&encode_amf3(&sealed)).unwrap().0, sealed);

        let dynamic = AmfValue::Object {
            class_name: None,
            sealed: Vec::new(),
            dynamic: vec![("k".into(), AmfValue::Number(1.0))],
        };
        assert_eq!(
            encode_amf3(&dynamic),
            vec![10, 11, 1, 3, b'k', 4, 1, 1]
        );

        let aliased = AmfValue::Object {
            class_name: Some("SP".into()),
            sealed: Vec::new(),
            dynamic: Vec::new(),
        };
        assert_eq!(encode_amf3(&aliased), vec![10, 3, 5, b'S', b'P']);

        let with_property = AmfValue::Object {
            class_name: None,
            sealed: vec![("value".into(), AmfValue::Number(42.0))],
            dynamic: Vec::new(),
        };
        assert_eq!(
            encode_amf3(&with_property),
            vec![10, 19, 1, 11, b'v', b'a', b'l', b'u', b'e', 4, 42]
        );
        let mut expected0 = vec![3, 0, 5];
        expected0.extend_from_slice(b"value");
        expected0.extend_from_slice(&[0, 64, 69, 0, 0, 0, 0, 0, 0, 0, 0, 9]);
        assert_eq!(encode_amf0(&with_property), expected0);
    }

    #[test]
    fn corpus_custom_class_and_function_property_bytes() {
        let aliased = AmfValue::Object {
            class_name: Some("MyClassAlias".into()),
            sealed: vec![("firstProp".into(), AmfValue::String("Hello".into()))],
            dynamic: Vec::new(),
        };
        assert_eq!(
            encode_amf3(&aliased),
            vec![
                10, 19, 25, 77, 121, 67, 108, 97, 115, 115, 65, 108, 105, 97, 115, 19, 102,
                105, 114, 115, 116, 80, 114, 111, 112, 6, 11, 72, 101, 108, 108, 111,
            ]
        );

        let getter_setter = AmfValue::Object {
            class_name: Some(String::new()),
            sealed: vec![(
                "getAndSet".into(),
                AmfValue::String("getAndSet getter value".into()),
            )],
            dynamic: Vec::new(),
        };
        let mut expected = vec![10, 19, 1, 19];
        expected.extend_from_slice(b"getAndSet");
        expected.extend_from_slice(&[6, 45]);
        expected.extend_from_slice(b"getAndSet getter value");
        assert_eq!(encode_amf3(&getter_setter), expected);
    }

    #[test]
    fn corpus_nested_vector_and_string_vector_bytes() {
        let string_vector = |items: &[&str]| AmfValue::VectorObject {
            class_name: None,
            fixed: false,
            items: items
                .iter()
                .map(|item| AmfValue::String((*item).into()))
                .collect(),
        };
        let nested = AmfValue::VectorObject {
            class_name: None,
            fixed: false,
            items: vec![string_vector(&["One", "Two"]), string_vector(&["Three", "Four"])],
        };
        assert_eq!(
            encode_amf3(&nested),
            vec![
                16, 5, 0, 1, 16, 5, 0, 1, 6, 7, 79, 110, 101, 6, 7, 84, 119, 111, 16, 5,
                0, 1, 6, 11, 84, 104, 114, 101, 101, 6, 9, 70, 111, 117, 114,
            ]
        );
        let strings = string_vector(&["First string", "Second string"]);
        assert_eq!(
            encode_amf3(&strings),
            vec![
                16, 5, 0, 1, 6, 25, 70, 105, 114, 115, 116, 32, 115, 116, 114, 105, 110,
                103, 6, 27, 83, 101, 99, 111, 110, 100, 32, 115, 116, 114, 105, 110, 103,
            ]
        );
    }

    #[test]
    fn corpus_vector_object_traits_and_string_references() {
        let make_object = |field: &str| AmfValue::Object {
            class_name: None,
            sealed: vec![("myField".into(), AmfValue::String(field.into()))],
            dynamic: vec![(
                "dynamicField".into(),
                AmfValue::String(format!("Dynamic field: {field}")),
            )],
        };
        let objects = AmfValue::VectorObject {
            class_name: None,
            fixed: false,
            items: vec![make_object("First"), make_object("Second")],
        };
        assert_eq!(
            encode_amf3(&objects),
            vec![
                16, 5, 0, 1, 10, 27, 1, 15, 109, 121, 70, 105, 101, 108, 100, 6, 11, 70,
                105, 114, 115, 116, 25, 100, 121, 110, 97, 109, 105, 99, 70, 105, 101,
                108, 100, 6, 41, 68, 121, 110, 97, 109, 105, 99, 32, 102, 105, 101, 108,
                100, 58, 32, 70, 105, 114, 115, 116, 1, 10, 1, 6, 13, 83, 101, 99, 111,
                110, 100, 4, 6, 43, 68, 121, 110, 97, 109, 105, 99, 32, 102, 105, 101,
                108, 100, 58, 32, 83, 101, 99, 111, 110, 100, 1,
            ]
        );

        let make_alias_object = |field: &str| AmfValue::Object {
            class_name: Some("MyAlias".into()),
            sealed: vec![("otherField".into(), AmfValue::String(field.into()))],
            dynamic: Vec::new(),
        };
        let alias_objects = AmfValue::VectorObject {
            class_name: Some("MyAlias".into()),
            fixed: false,
            items: vec![make_alias_object("Third"), make_alias_object("Fourth")],
        };
        let mut expected = vec![16, 5, 0, 15];
        expected.extend_from_slice(b"MyAlias");
        expected.extend_from_slice(&[10, 19, 0, 21]);
        expected.extend_from_slice(b"otherField");
        expected.extend_from_slice(&[6, 11]);
        expected.extend_from_slice(b"Third");
        expected.extend_from_slice(&[10, 1, 6, 13]);
        expected.extend_from_slice(b"Fourth");
        assert_eq!(encode_amf3(&alias_objects), expected);
    }

    #[test]
    fn amf3_traits_are_reused_without_rewriting_class_definition() {
        let object = AmfValue::Object {
            class_name: Some("SP".into()),
            sealed: Vec::new(),
            dynamic: Vec::new(),
        };
        let bytes = encode_amf3(&AmfValue::Array(vec![object.clone(), object]));
        assert_eq!(bytes, vec![9, 5, 1, 10, 3, 5, b'S', b'P', 10, 1]);
    }

    #[test]
    fn corpus_amf0_date_and_object_references() {
        let object = AmfValue::Object {
            class_name: None,
            sealed: Vec::new(),
            dynamic: vec![("x".into(), AmfValue::Number(1.0))],
        };
        let value = AmfValue::Array(vec![
            AmfValue::Date(0.0),
            object.clone(),
            object.clone(),
        ]);
        let mut expected = vec![8, 0, 0, 0, 3, 0, 1, b'0', 0x0b];
        expected.extend_from_slice(&[0; 8]);
        expected.extend_from_slice(&[0, 0]);
        expected.extend_from_slice(&[
            0, 1, b'1', 3, 0, 1, b'x', 0, 63, 240, 0, 0, 0, 0, 0, 0, 0, 0, 9,
        ]);
        expected.extend_from_slice(&[0, 1, b'2', 7, 0, 2, 0, 0, 9]);
        assert_eq!(encode_amf0(&value), expected);

        let reversed = AmfValue::Array(vec![object.clone(), AmfValue::Date(0.0), object]);
        let bytes = encode_amf0(&reversed);
        assert!(bytes.windows(3).any(|window| window == [7, 0, 1]));
    }

    #[test]
    fn corpus_amf0_xml_references() {
        let xml = AmfValue::Xml("<a/>".into());
        let bytes = encode_amf0(&AmfValue::Array(vec![xml.clone(), xml]));
        let mut expected = vec![8, 0, 0, 0, 2, 0, 1, b'0', 0x0f, 0, 0, 0, 4];
        expected.extend_from_slice(b"<a/>");
        expected.extend_from_slice(&[0, 1, b'1', 7, 0, 1, 0, 0, 9]);
        assert_eq!(bytes, expected);
    }

    #[test]
    fn amf0_date_reference_table_indexes() {
        let first = {
            let mut bytes = vec![0x0b];
            bytes.extend_from_slice(&[0; 10]);
            bytes
        };
        let object = [
            3, 0, 1, b'x', 0, 63, 240, 0, 0, 0, 0, 0, 0, 0, 0, 9,
        ];
        for (index, expected) in [
            (0u16, "array"),
            (1, "date"),
            (2, "object"),
        ] {
            let mut bytes = vec![0x0a, 0, 0, 0, 3];
            bytes.extend_from_slice(&first);
            bytes.extend_from_slice(&object);
            bytes.extend_from_slice(&[7, (index >> 8) as u8, index as u8]);
            let (value, consumed) = decode_amf0(&bytes).unwrap();
            assert_eq!(consumed, bytes.len());
            let AmfValue::Array(items) = value else {
                panic!("expected array")
            };
            match expected {
                "array" => assert!(matches!(items[2], AmfValue::Array(_))),
                "date" => assert_eq!(items[2], AmfValue::Date(0.0)),
                _ => assert!(matches!(items[2], AmfValue::Object { .. })),
            }
        }
        let mut bytes = vec![0x0a, 0, 0, 0, 3];
        bytes.extend_from_slice(&first);
        bytes.extend_from_slice(&object);
        bytes.extend_from_slice(&[7, 0, 3]);
        assert!(decode_amf0(&bytes).is_err());
    }

    #[test]
    fn amf0_xml_reference_table_indexes() {
        let first = [0x0f, 0, 0, 0, 4, b'<', b'a', b'/', b'>'];
        let object = [
            3, 0, 1, b'x', 0, 63, 240, 0, 0, 0, 0, 0, 0, 0, 0, 9,
        ];
        let mut bytes = vec![0x0a, 0, 0, 0, 3];
        bytes.extend_from_slice(&first);
        bytes.extend_from_slice(&object);
        bytes.extend_from_slice(&[7, 0, 1]);
        let (value, _) = decode_amf0(&bytes).unwrap();
        let AmfValue::Array(items) = value else {
            panic!("expected array")
        };
        assert_eq!(items[2], AmfValue::Xml("<a/>".into()));
    }

    #[test]
    fn amf3_object_reference_decode() {
        let bytes = [9, 5, 1, 10, 11, 1, 1, 10, 2];
        let (value, consumed) = decode_amf3(&bytes).unwrap();
        assert_eq!(consumed, bytes.len());
        let AmfValue::Array(items) = value else {
            panic!("expected array")
        };
        assert_eq!(items.len(), 2);
        assert_eq!(items[0], items[1]);
    }
}
