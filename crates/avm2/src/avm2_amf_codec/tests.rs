#[cfg(test)]
mod tests {
    use super::*;

    fn bytes(v: &[i32]) -> Vec<u8> {
        v.iter().map(|&b| b as u8).collect()
    }

    fn dec0(data: &[u8]) -> Result<AmfDecodeOutput, AmfError> {
        AmfDecoder::new(AmfVersion::Amf0).decode(data)
    }

    fn dec3(data: &[u8]) -> Result<AmfDecodeOutput, AmfError> {
        AmfDecoder::new(AmfVersion::Amf3).decode(data)
    }

    fn enc0(graph: &AmfGraph, root: NodeId) -> Result<Vec<u8>, AmfError> {
        AmfEncoder::new(AmfVersion::Amf0).encode(graph, root)
    }

    fn enc3(graph: &AmfGraph, root: NodeId) -> Result<Vec<u8>, AmfError> {
        AmfEncoder::new(AmfVersion::Amf3).encode(graph, root)
    }

    fn kind(out: &AmfDecodeOutput, id: NodeId) -> AmfKind {
        out.graph.node(id).unwrap().kind.clone()
    }

    // -- bytearray_readobject_amf0 corpus -----------------------------------

    #[test]
    fn amf0_corpus_undefined_null_bools() {
        let o = dec0(&bytes(&[6])).unwrap();
        assert_eq!(kind(&o, o.root), AmfKind::Undefined);
        let o = dec0(&bytes(&[5])).unwrap();
        assert_eq!(kind(&o, o.root), AmfKind::Null);
        let o = dec0(&bytes(&[1, 0])).unwrap();
        assert_eq!(kind(&o, o.root), AmfKind::Bool(false));
        let o = dec0(&bytes(&[1, 1])).unwrap();
        assert_eq!(kind(&o, o.root), AmfKind::Bool(true));
    }

    #[test]
    fn amf0_corpus_numbers() {
        let o = dec0(&bytes(&[0, 63, 240, 0, 0, 0, 0, 0, 0])).unwrap();
        assert_eq!(kind(&o, o.root), AmfKind::Number(1.0));
        let o = dec0(&bytes(&[0, 63, 241, 153, 153, 153, 153, 153, 154])).unwrap();
        assert_eq!(kind(&o, o.root), AmfKind::Number(1.1));
        let o = dec0(&bytes(&[0, 127, 240, 0, 0, 0, 0, 0, 0])).unwrap();
        assert_eq!(kind(&o, o.root), AmfKind::Number(f64::INFINITY));
        let o = dec0(&bytes(&[0, 255, 240, 0, 0, 0, 0, 0, 0])).unwrap();
        assert_eq!(kind(&o, o.root), AmfKind::Number(f64::NEG_INFINITY));
        let o = dec0(&bytes(&[0, 255, 248, 0, 0, 0, 0, 0, 0])).unwrap();
        assert!(matches!(kind(&o, o.root), AmfKind::Number(f) if f.is_nan()));
    }

    #[test]
    fn amf0_corpus_string() {
        let o = dec0(&bytes(&[2, 0, 4, 116, 101, 115, 116])).unwrap();
        assert_eq!(kind(&o, o.root), AmfKind::Str("test".into()));
        assert_eq!(o.consumed, 7);
    }

    #[test]
    fn amf0_corpus_ecma_dense() {
        let o = dec0(&bytes(&[
            8, 0, 0, 0, 2, // ECMAArray, length 2
            0, 1, 48, 0, 63, 240, 0, 0, 0, 0, 0, 0, // "0" = 1.0
            0, 1, 49, 0, 64, 0, 0, 0, 0, 0, 0, 0, // "1" = 2.0
            0, 0, 9,
        ]))
        .unwrap();
        assert!(matches!(kind(&o, o.root), AmfKind::Array { length: Some(2) }));
        let node = o.graph.node(o.root).unwrap();
        assert!(node.items.is_empty()); // dense stays empty, like the reference
        assert_eq!(node.props.len(), 2);
        assert_eq!(node.props[0].0, "0");
        assert_eq!(kind(&o, node.props[0].1), AmfKind::Number(1.0));
        assert_eq!(node.props[1].0, "1");
        assert_eq!(kind(&o, node.props[1].1), AmfKind::Number(2.0));
    }

    #[test]
    fn amf0_corpus_ecma_holes() {
        let o = dec0(&bytes(&[
            8, 0, 0, 0, 9,
            0, 1, 48, 0, 63, 240, 0, 0, 0, 0, 0, 0, // "0" = 1.0
            0, 1, 49, 0, 64, 0, 0, 0, 0, 0, 0, 0, // "1" = 2.0
            0, 1, 56, 0, 64, 8, 0, 0, 0, 0, 0, 0, // "8" = 3.0
            0, 0, 9,
        ]))
        .unwrap();
        let node = o.graph.node(o.root).unwrap();
        assert_eq!(node.props.len(), 3);
        assert_eq!(node.props[2].0, "8");
        assert_eq!(kind(&o, node.props[2].1), AmfKind::Number(3.0));
    }

    #[test]
    fn amf0_corpus_ecma_elements() {
        // "ARRAY WITH ELEMENTS": ECMAArray length 2 with entries
        // "0"=1.0, "1"=2.0, "hello"=3.0.
        let o = dec0(&bytes(&[
            8, 0, 0, 0, 2, //
            0, 1, 48, 0, 63, 240, 0, 0, 0, 0, 0, 0, // "0" = 1.0
            0, 1, 49, 0, 64, 0, 0, 0, 0, 0, 0, 0, // "1" = 2.0
            0, 5, 104, 101, 108, 108, 111, // "hello"
            0, 64, 8, 0, 0, 0, 0, 0, 0, // = 3.0
            0, 0, 9,
        ]))
        .unwrap();
        let node = o.graph.node(o.root).unwrap();
        assert_eq!(node.props.len(), 3);
        assert_eq!(node.props[2].0, "hello");
        assert_eq!(kind(&o, node.props[2].1), AmfKind::Number(3.0));
    }

    #[test]
    fn amf0_corpus_object() {
        let o = dec0(&bytes(&[
            3, 0, 4, 116, 101, 115, 116, // "test"
            2, 0, 5, 104, 101, 108, 108, 111, // String "hello"
            0, 0, 9,
        ]))
        .unwrap();
        assert!(matches!(kind(&o, o.root), AmfKind::Object { class: None }));
        let node = o.graph.node(o.root).unwrap();
        assert_eq!(node.props.len(), 1);
        assert_eq!(node.props[0].0, "test");
        assert_eq!(kind(&o, node.props[0].1), AmfKind::Str("hello".into()));
    }

    #[test]
    fn amf0_multidimensional_corpus_shape() {
        // Three ECMAArrays keyed "0"/"1"/"2", each holding two entries.
        let inner = |a: u8, b: u8| -> Vec<u8> {
            vec![
                8, 0, 0, 0, 2, //
                0, 1, 48, 0, a, 0, 0, 0, 0, 0, 0, 0, //
                0, 1, 49, 0, b, 0, 0, 0, 0, 0, 0, 0, //
                0, 0, 9,
            ]
        };
        let mut data = vec![8, 0, 0, 0, 3, 0, 1, 48];
        data.extend(inner(63, 64));
        data.push(0);
        data.push(1);
        data.push(49);
        data.extend(inner(64, 65));
        data.push(0);
        data.push(1);
        data.push(50);
        data.extend(inner(65, 66));
        data.extend(bytes(&[0, 0, 9]));
        let o = dec0(&data).unwrap();
        let node = o.graph.node(o.root).unwrap();
        assert_eq!(node.props.len(), 3);
        for (_, child) in &node.props {
            let inner_node = o.graph.node(*child).unwrap();
            assert_eq!(inner_node.props.len(), 2);
        }
    }

    #[test]
    fn amf0_strict_array() {
        let o = dec0(&bytes(&[10, 0, 0, 0, 2, 6, 5])).unwrap();
        assert!(matches!(kind(&o, o.root), AmfKind::Array { length: None }));
        let node = o.graph.node(o.root).unwrap();
        assert_eq!(node.items.len(), 2);
        assert_eq!(kind(&o, node.items[0]), AmfKind::Undefined);
        assert_eq!(kind(&o, node.items[1]), AmfKind::Null);
    }

    #[test]
    fn amf0_date() {
        // amf_invalid_date layout: marker + f64 at offset 1 + tz.
        let mut data = vec![11];
        data.extend(0.0f64.to_bits().to_be_bytes());
        data.extend(0u16.to_be_bytes());
        let o = dec0(&data).unwrap();
        assert_eq!(
            kind(&o, o.root),
            AmfKind::Date {
                time: 0.0,
                timezone: Some(0)
            }
        );
    }

    #[test]
    fn amf0_invalid_date_nan() {
        let mut data = vec![11];
        data.extend(f64::NAN.to_bits().to_be_bytes());
        data.extend(0u16.to_be_bytes());
        let o = dec0(&data).unwrap();
        assert!(matches!(kind(&o, o.root), AmfKind::Date { time, .. } if time.is_nan()));
    }

    #[test]
    fn amf0_xml() {
        let o = dec0(&bytes(&[15, 0, 0, 0, 4, 60, 97, 47, 62])).unwrap();
        assert_eq!(
            kind(&o, o.root),
            AmfKind::Xml {
                text: "<a/>".into(),
                is_string: true
            }
        );
    }

    #[test]
    fn amf0_long_string() {
        let o = dec0(&bytes(&[12, 0, 0, 0, 5, 104, 101, 108, 108, 111])).unwrap();
        assert_eq!(kind(&o, o.root), AmfKind::Str("hello".into()));
    }

    #[test]
    fn amf0_typed_object() {
        let o = dec0(&bytes(&[
            16, 0, 3, 99, 108, 115, // class "cls"
            0, 1, 120, 0, 63, 240, 0, 0, 0, 0, 0, 0, // "x" = 1.0
            0, 0, 9,
        ]))
        .unwrap();
        match kind(&o, o.root) {
            AmfKind::Object {
                class: Some(cd),
            } => {
                assert_eq!(cd.name, "cls");
                assert!(!cd.dynamic && !cd.external);
            }
            other => panic!("unexpected: {:?}", other),
        }
    }

    #[test]
    fn amf0_unsupported_and_unknown_markers() {
        let o = dec0(&bytes(&[13])).unwrap();
        assert_eq!(kind(&o, o.root), AmfKind::Unsupported);
        let o = dec0(&bytes(&[0x12])).unwrap();
        assert_eq!(kind(&o, o.root), AmfKind::Unsupported);
    }

    #[test]
    fn amf0_bad_markers() {
        assert_eq!(dec0(&bytes(&[4])).unwrap_err(), AmfError::UnsupportedType(4));
        assert_eq!(dec0(&bytes(&[9])).unwrap_err(), AmfError::UnsupportedType(9));
        assert_eq!(dec0(&bytes(&[14])).unwrap_err(), AmfError::UnsupportedType(14));
    }

    // -- amf0_date_xml_reference corpus --------------------------------------

    #[test]
    fn amf0_reference_write_date_obj_obj() {
        // [new Date(0), obj{x:1}, obj] -> ECMAArray with a reference.
        let mut g = AmfGraph::new();
        let date = g.add_date(0.0, Some(0));
        let obj = g.add_object(None);
        let x = g.add_number(1.0);
        g.set_prop(obj, "x", x);
        let arr = g.add_array(Some(3));
        g.add_item(arr, date);
        g.add_item(arr, obj);
        g.add_item(arr, obj); // same node => reference
        let out = enc0(&g, arr).unwrap();
        assert_eq!(
            out,
            bytes(&[
                8, 0, 0, 0, 3, // ECMAArray length 3
                0, 1, 48, // "0"
                11, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, // Date 0.0 + tz 0
                0, 1, 49, // "1"
                3, 0, 1, 120, // "x"
                0, 63, 240, 0, 0, 0, 0, 0, 0, // Number 1.0
                0, 0, 9, // end
                0, 1, 50, // "2"
                7, 0, 2, // reference 2 (the object)
                0, 0, 9,
            ])
        );
    }

    #[test]
    fn amf0_reference_write_obj_date_obj() {
        let mut g = AmfGraph::new();
        let obj = g.add_object(None);
        let x = g.add_number(1.0);
        g.set_prop(obj, "x", x);
        let date = g.add_date(0.0, Some(0));
        let arr = g.add_array(Some(3));
        g.add_item(arr, obj);
        g.add_item(arr, date);
        g.add_item(arr, obj);
        let out = enc0(&g, arr).unwrap();
        assert_eq!(
            out,
            bytes(&[
                8, 0, 0, 0, 3,
                0, 1, 48,
                3, 0, 1, 120, 0, 63, 240, 0, 0, 0, 0, 0, 0, 0, 0, 9,
                0, 1, 49,
                11, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
                0, 1, 50,
                7, 0, 1, // reference 1 (the first element)
                0, 0, 9,
            ])
        );
    }

    fn amf0_read_case(first: &[u8], index: u16) -> Vec<u8> {
        let mut data = vec![10, 0, 0, 0, 3]; // strict array of 3
        data.extend_from_slice(first);
        data.extend(bytes(&[
            3, 0, 1, 120, // object {"x": ...}
            0, 63, 240, 0, 0, 0, 0, 0, 0, // Number 1.0
            0, 0, 9,
            7,
        ]));
        data.push((index >> 8) as u8);
        data.push(index as u8);
        data
    }

    #[test]
    fn amf0_reference_read_date_variant() {
        let date = bytes(&[11, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0]);
        // reference 0: the array itself
        let o = dec0(&amf0_read_case(&date, 0)).unwrap();
        let r = o.graph.node(o.root).unwrap().items[2];
        assert_eq!(r, o.root); // the strict array
        // reference 1: the first element (date)
        let o = dec0(&amf0_read_case(&date, 1)).unwrap();
        let r = o.graph.node(o.root).unwrap().items[2];
        assert!(matches!(o.graph.node(r).unwrap().kind, AmfKind::Date { .. }));
        assert_eq!(r, o.graph.node(o.root).unwrap().items[0]);
        // reference 2: the object
        let o = dec0(&amf0_read_case(&date, 2)).unwrap();
        let r = o.graph.node(o.root).unwrap().items[2];
        assert!(matches!(o.graph.node(r).unwrap().kind, AmfKind::Object { .. }));
        // reference 3: out of range -> RangeError #2006 at the host
        let e = dec0(&amf0_read_case(&date, 3)).unwrap_err();
        assert_eq!(e, AmfError::ReferenceOutOfRange { index: 3 });
    }

    #[test]
    fn amf0_reference_read_xml_variant() {
        let xml = bytes(&[15, 0, 0, 0, 4, 60, 97, 47, 62]);
        let o = dec0(&amf0_read_case(&xml, 1)).unwrap();
        let r = o.graph.node(o.root).unwrap().items[2];
        assert!(matches!(o.graph.node(r).unwrap().kind, AmfKind::Xml { .. }));
        let e = dec0(&amf0_read_case(&xml, 3)).unwrap_err();
        assert_eq!(e, AmfError::ReferenceOutOfRange { index: 3 });
    }

    // -- bytearray_readobject_amf3 corpus ------------------------------------

    #[test]
    fn amf3_corpus_primitives() {
        let o = dec3(&bytes(&[0])).unwrap();
        assert_eq!(kind(&o, o.root), AmfKind::Undefined);
        let o = dec3(&bytes(&[1])).unwrap();
        assert_eq!(kind(&o, o.root), AmfKind::Null);
        let o = dec3(&bytes(&[2])).unwrap();
        assert_eq!(kind(&o, o.root), AmfKind::Bool(false));
        let o = dec3(&bytes(&[3])).unwrap();
        assert_eq!(kind(&o, o.root), AmfKind::Bool(true));
        let o = dec3(&bytes(&[4, 1])).unwrap();
        assert_eq!(kind(&o, o.root), AmfKind::Integer(1));
        let o = dec3(&bytes(&[5, 63, 241, 153, 153, 153, 153, 153, 154])).unwrap();
        assert_eq!(kind(&o, o.root), AmfKind::Number(1.1));
        let o = dec3(&bytes(&[6, 23, 84, 101, 115, 116, 32, 115, 116, 114, 105, 110, 103])).unwrap();
        assert_eq!(kind(&o, o.root), AmfKind::Str("Test string".into()));
        let o = dec3(&bytes(&[5, 63, 241, 153, 153, 153, 153, 153, 154])).unwrap();
        assert_eq!(kind(&o, o.root), AmfKind::Number(1.1));
    }

    #[test]
    fn amf3_corpus_numbers() {
        let o = dec3(&bytes(&[5, 127, 240, 0, 0, 0, 0, 0, 0])).unwrap();
        assert_eq!(kind(&o, o.root), AmfKind::Number(f64::INFINITY));
        let o = dec3(&bytes(&[5, 255, 240, 0, 0, 0, 0, 0, 0])).unwrap();
        assert_eq!(kind(&o, o.root), AmfKind::Number(f64::NEG_INFINITY));
        let o = dec3(&bytes(&[5, 255, 248, 0, 0, 0, 0, 0, 0])).unwrap();
        assert!(matches!(kind(&o, o.root), AmfKind::Number(f) if f.is_nan()));
    }

    #[test]
    fn amf3_corpus_dense_array() {
        let o = dec3(&bytes(&[9, 7, 1, 4, 1, 4, 2, 4, 3])).unwrap();
        let node = o.graph.node(o.root).unwrap();
        assert_eq!(node.items.len(), 3);
        assert_eq!(kind(&o, node.items[0]), AmfKind::Integer(1));
        assert_eq!(kind(&o, node.items[1]), AmfKind::Integer(2));
        assert_eq!(kind(&o, node.items[2]), AmfKind::Integer(3));
        assert!(node.props.is_empty());
    }

    #[test]
    fn amf3_corpus_array_with_holes() {
        // assoc "20" = Integer(2), dense [1, 2, 3]
        let o = dec3(&bytes(&[9, 7, 5, 50, 48, 4, 2, 1, 4, 1, 4, 2, 4, 3])).unwrap();
        let node = o.graph.node(o.root).unwrap();
        assert_eq!(node.props.len(), 1);
        assert_eq!(node.props[0].0, "20");
        assert_eq!(kind(&o, node.props[0].1), AmfKind::Integer(2));
        assert_eq!(node.items.len(), 3);
        assert_eq!(kind(&o, node.items[0]), AmfKind::Integer(1));
    }

    #[test]
    fn amf3_corpus_array_with_elements() {
        let o = dec3(&bytes(&[
            9, 7, 11, 104, 101, 108, 108, 111, 4, 5, 1, 4, 1, 4, 2, 4, 3,
        ]))
        .unwrap();
        let node = o.graph.node(o.root).unwrap();
        assert_eq!(node.props[0].0, "hello");
        assert_eq!(kind(&o, node.props[0].1), AmfKind::Integer(5));
        assert_eq!(node.items.len(), 3);
    }

    #[test]
    fn amf3_corpus_object_dynamic() {
        let o = dec3(&bytes(&[10, 11, 1, 9, 116, 101, 115, 116, 6, 0, 1])).unwrap();
        let node = o.graph.node(o.root).unwrap();
        match &node.kind {
            AmfKind::Object {
                class: Some(cd),
            } => {
                assert_eq!(cd.name, "");
                assert!(cd.dynamic);
                assert!(!cd.external);
            }
            other => panic!("unexpected: {:?}", other),
        }
        assert_eq!(node.props.len(), 1);
        assert_eq!(node.props[0].0, "test");
        // The value is string-table reference 0 (the name "test" itself):
        // the corpus object is {test: "test"}.
        assert_eq!(kind(&o, node.props[0].1), AmfKind::Str("test".into()));
    }

    #[test]
    fn amf3_corpus_byte_array() {
        let o = dec3(&bytes(&[12, 21, 84, 101, 115, 116, 32, 98, 121, 116, 101, 115])).unwrap();
        assert_eq!(
            kind(&o, o.root),
            AmfKind::ByteArray(b"Test bytes".to_vec())
        );
    }

    #[test]
    fn amf3_corpus_vector_bytes() {
        // Vector.<uint>([100,200,300])
        let o = dec3(&bytes(&[14, 7, 0, 0, 0, 0, 100, 0, 0, 0, 200, 0, 0, 1, 44])).unwrap();
        assert_eq!(
            kind(&o, o.root),
            AmfKind::VectorUInt {
                values: vec![100, 200, 300],
                fixed: false
            }
        );
        // fixed Vector.<uint>([500,600])
        let o = dec3(&bytes(&[14, 5, 1, 0, 0, 1, 244, 0, 0, 2, 88])).unwrap();
        assert_eq!(
            kind(&o, o.root),
            AmfKind::VectorUInt {
                values: vec![500, 600],
                fixed: true
            }
        );
        // empty uint vector
        let o = dec3(&bytes(&[14, 1, 0])).unwrap();
        assert_eq!(
            kind(&o, o.root),
            AmfKind::VectorUInt {
                values: vec![],
                fixed: false
            }
        );
        // Vector.<int>([-1,-200,4])
        let o = dec3(&bytes(&[
            13, 7, 0, 255, 255, 255, 255, 255, 255, 255, 56, 0, 0, 0, 4,
        ]))
        .unwrap();
        assert_eq!(
            kind(&o, o.root),
            AmfKind::VectorInt {
                values: vec![-1, -200, 4],
                fixed: false
            }
        );
        // Vector.<Number>([0,0,-1,Inf,5]) (the corpus normalizes -0.0 to 0.0)
        let o = dec3(&bytes(&[
            15, 11, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 191, 240, 0, 0, 0, 0, 0, 0, 127,
            240, 0, 0, 0, 0, 0, 0, 64, 20, 0, 0, 0, 0, 0, 0,
        ]))
        .unwrap();
        match kind(&o, o.root) {
            AmfKind::VectorDouble { values, fixed } => {
                assert!(!fixed);
                assert_eq!(values.len(), 5);
                assert_eq!(values[0], 0.0);
                assert_eq!(values[2], -1.0);
                assert_eq!(values[3], f64::INFINITY);
                assert_eq!(values[4], 5.0);
            }
            other => panic!("unexpected: {:?}", other),
        }
        // Vector.<Object>([{}, 30, null, null, true, "Hello"])
        let o = dec3(&bytes(&[
            16, 13, 0, 1, 10, 11, 1, 1, 4, 30, 1, 1, 3, 6, 11, 72, 101, 108, 108, 111,
        ]))
        .unwrap();
        match kind(&o, o.root) {
            AmfKind::VectorObject {
                type_name,
                fixed,
            } => {
                assert_eq!(type_name, "");
                assert!(!fixed);
            }
            other => panic!("unexpected: {:?}", other),
        }
        let node = o.graph.node(o.root).unwrap();
        assert_eq!(node.items.len(), 6);
        assert_eq!(kind(&o, node.items[1]), AmfKind::Integer(30));
        assert_eq!(kind(&o, node.items[2]), AmfKind::Null); // null
        assert_eq!(kind(&o, node.items[3]), AmfKind::Null); // undefined -> null
        assert_eq!(kind(&o, node.items[4]), AmfKind::Bool(true));
        assert_eq!(kind(&o, node.items[5]), AmfKind::Str("Hello".into()));
    }

    #[test]
    fn amf3_corpus_nested_vector_with_class_names() {
        // Vector.<Vector.<String>>([["One","Two"],["Three","Four"]])
        let o = dec3(&bytes(&[
            16, 5, 0, 1, 16, 5, 0, 1, 6, 7, 79, 110, 101, 6, 7, 84, 119, 111, 16, 5, 0, 1, 6, 11,
            84, 104, 114, 101, 101, 6, 9, 70, 111, 117, 114,
        ]))
        .unwrap();
        let node = o.graph.node(o.root).unwrap();
        assert_eq!(node.items.len(), 2);
        for &child in &node.items {
            let inner = o.graph.node(child).unwrap();
            assert_eq!(inner.items.len(), 2);
        }
        // Aliased vector: type name "MyAlias", class-def name reuses the
        // string table (u29 0 => reference 0).
        let o = dec3(&bytes(&[
            16, 5, 0, 15, 77, 121, 65, 108, 105, 97, 115, 10, 19, 0, 21, 111, 116, 104, 101, 114,
            70, 105, 101, 108, 100, 6, 11, 84, 104, 105, 114, 100, 10, 1, 6, 13, 70, 111, 117,
            114, 116, 104,
        ]))
        .unwrap();
        match kind(&o, o.root) {
            AmfKind::VectorObject { type_name, .. } => assert_eq!(type_name, "MyAlias"),
            other => panic!("unexpected: {:?}", other),
        }
        let node = o.graph.node(o.root).unwrap();
        let e1 = o.graph.node(node.items[0]).unwrap();
        match &e1.kind {
            AmfKind::Object {
                class: Some(cd),
            } => {
                assert_eq!(cd.name, "MyAlias"); // string-table reference
                assert_eq!(cd.static_properties, vec!["otherField".to_string()]);
            }
            other => panic!("unexpected: {:?}", other),
        }
        assert_eq!(e1.props.len(), 1);
        assert_eq!(kind(&o, e1.props[0].1), AmfKind::Str("Third".into()));
        // Second element references trait 0 and the string "MyAlias" again.
        let e2 = o.graph.node(node.items[1]).unwrap();
        match &e2.kind {
            AmfKind::Object {
                class: Some(cd),
            } => assert_eq!(cd.name, "MyAlias"),
            other => panic!("unexpected: {:?}", other),
        }
        assert_eq!(kind(&o, e2.props[0].1), AmfKind::Str("Fourth".into()));
    }

    #[test]
    fn amf3_function_corpus_bytes() {
        // Function vector: [null, function] -> [Null, Undefined]
        let o = dec3(&bytes(&[16, 5, 0, 1, 1, 0])).unwrap();
        let node = o.graph.node(o.root).unwrap();
        assert_eq!(node.items.len(), 2);
        assert_eq!(kind(&o, node.items[0]), AmfKind::Null);
        assert_eq!(kind(&o, node.items[1]), AmfKind::Undefined);
        // Empty function vector
        let o = dec3(&bytes(&[16, 1, 0, 1])).unwrap();
        let node = o.graph.node(o.root).unwrap();
        assert_eq!(node.items.len(), 0);
        // Functions written directly become Undefined in AMF3.
        let o = dec3(&bytes(&[0])).unwrap();
        assert_eq!(kind(&o, o.root), AmfKind::Undefined);
    }

    #[test]
    fn amf3_invalid_date_nan_at_offset_2() {
        // amf_invalid_date: AMF3 Date = marker + U29 + f64, so the f64 sits
        // at byte offset 2 (readDouble at position 2 yields NaN).
        let mut data = vec![8, 1];
        data.extend(f64::NAN.to_bits().to_be_bytes());
        let o = dec3(&data).unwrap();
        assert!(matches!(kind(&o, o.root), AmfKind::Date { time, .. } if time.is_nan()));
        assert_eq!(data[2..10], f64::NAN.to_bits().to_be_bytes());
    }

    // -- amf_xml corpus -------------------------------------------------------

    #[test]
    fn amf3_xml_corpus_roundtrip() {
        let xml = "<outer attr1=\"Foo\" attr2=\"Bar\"><inner attr=\"First inner\">First content</inner><inner attr=\"Second inner\">Second content</inner></outer>";
        assert_eq!(xml.len(), 135);
        let mut g = AmfGraph::new();
        let x = g.add_xml(xml, true); // corpus marker 0x0B = XmlString
        let out = enc3(&g, x).unwrap();
        // Expected: 0x0B + u29((135<<1)|1) = [130, 15] + the 135 UTF-8 bytes.
        assert_eq!(out[0], 11);
        assert_eq!(out[1], 130);
        assert_eq!(out[2], 15);
        assert_eq!(&out[3..], xml.as_bytes());
        let o = dec3(&out).unwrap();
        assert_eq!(
            kind(&o, o.root),
            AmfKind::Xml {
                text: xml.into(),
                is_string: true
            }
        );
    }

    #[test]
    fn amf0_xml_corpus_referenceable() {
        // The amf0_date_xml_reference read test: xml at index 1.
        let o = dec0(&bytes(&[15, 0, 0, 0, 4, 60, 97, 47, 62])).unwrap();
        assert!(matches!(kind(&o, o.root), AmfKind::Xml { .. }));
    }

    // -- amf_xmllist corpus ---------------------------------------------------

    #[test]
    fn amf3_xmllist_corpus_bytes() {
        // Empty XMLList -> plain object with empty class def: 0a 03 01
        let mut g = AmfGraph::new();
        let o = g.add_object(Some(ClassDef::named("")));
        let out = enc3(&g, o).unwrap();
        assert_eq!(out, bytes(&[10, 3, 1]));
        // Nested in object: {list: <empty>}
        let mut g = AmfGraph::new();
        let inner = g.add_object(Some(ClassDef::named("")));
        let outer = g.add_object(Some(ClassDef::anonymous_dynamic()));
        g.set_prop(outer, "list", inner);
        let out = enc3(&g, outer).unwrap();
        assert_eq!(out, bytes(&[10, 11, 1, 9, 108, 105, 115, 116, 10, 3, 1, 1]));
        // Aliased XMLList: class def name "XL"
        let mut g = AmfGraph::new();
        let xl = g.add_object(Some(ClassDef::named("XL")));
        let out = enc3(&g, xl).unwrap();
        assert_eq!(out, bytes(&[10, 3, 5, 0x58, 0x4c]));
    }

    #[test]
    fn amf0_xmllist_corpus_bytes() {
        let mut g = AmfGraph::new();
        let o = g.add_object(None);
        let out = enc0(&g, o).unwrap();
        assert_eq!(out, bytes(&[3, 0, 0, 9]));
        let mut g = AmfGraph::new();
        let inner = g.add_object(None);
        let outer = g.add_object(None);
        g.set_prop(outer, "list", inner);
        let out = enc0(&g, outer).unwrap();
        assert_eq!(out, bytes(&[3, 0, 4, 108, 105, 115, 116, 3, 0, 0, 9, 0, 0, 9]));
    }

    // -- amf_vector encode ----------------------------------------------------

    #[test]
    fn amf3_encode_vectors_corpus() {
        let mut g = AmfGraph::new();
        let v = g.add_vector_uint(vec![100, 200, 300], false);
        assert_eq!(
            enc3(&g, v).unwrap(),
            bytes(&[14, 7, 0, 0, 0, 0, 100, 0, 0, 0, 200, 0, 0, 1, 44])
        );
        let mut g = AmfGraph::new();
        let v = g.add_vector_uint(vec![500, 600], true);
        assert_eq!(
            enc3(&g, v).unwrap(),
            bytes(&[14, 5, 1, 0, 0, 1, 244, 0, 0, 2, 88])
        );
        let mut g = AmfGraph::new();
        let v = g.add_vector_uint(vec![], false);
        assert_eq!(enc3(&g, v).unwrap(), bytes(&[14, 1, 0]));
        let mut g = AmfGraph::new();
        let v = g.add_vector_int(vec![-1, -200, 4], false);
        assert_eq!(
            enc3(&g, v).unwrap(),
            bytes(&[13, 7, 0, 255, 255, 255, 255, 255, 255, 255, 56, 0, 0, 0, 4])
        );
        let mut g = AmfGraph::new();
        let v = g.add_vector_int(vec![-100], true);
        assert_eq!(enc3(&g, v).unwrap(), bytes(&[13, 3, 1, 255, 255, 255, 156]));
    }

    #[test]
    fn amf3_encode_object_vector_corpus() {
        // Vector.<Object>([{}, 30, null, null, true, "Hello"]) with "" type.
        let mut g = AmfGraph::new();
        let v = g.add_vector_object("", false);
        let e1 = g.add_object(Some(ClassDef::anonymous_dynamic()));
        let e2 = g.add_integer(30);
        let e3 = g.add_null();
        let e4 = g.add_null(); // undefined -> null (host maps)
        let e5 = g.add_bool(true);
        let e6 = g.add_string("Hello");
        for e in [e1, e2, e3, e4, e5, e6] {
            g.add_item(v, e);
        }
        assert_eq!(
            enc3(&g, v).unwrap(),
            bytes(&[16, 13, 0, 1, 10, 11, 1, 1, 4, 30, 1, 1, 3, 6, 11, 72, 101, 108, 108, 111])
        );
    }

    #[test]
    fn amf3_integer_marker_encoding() {
        // number_autoconv corpus: 3 -> [4, 3]; -5 -> [4, -1, -1, -1, -5].
        let mut g = AmfGraph::new();
        let n = g.add_integer(3);
        assert_eq!(enc3(&g, n).unwrap(), bytes(&[4, 3]));
        let mut g = AmfGraph::new();
        let n = g.add_integer(-5);
        assert_eq!(enc3(&g, n).unwrap(), bytes(&[4, 255, 255, 255, 251]));
        let mut g = AmfGraph::new();
        let n = g.add_integer(30);
        assert_eq!(enc3(&g, n).unwrap(), bytes(&[4, 30]));
        // AMF0 has no Integer: it becomes a Number.
        let mut g = AmfGraph::new();
        let n = g.add_integer(3);
        let out = enc0(&g, n).unwrap();
        assert_eq!(out[0], 0);
        assert_eq!(&out[1..9], 3.0f64.to_be_bytes());
    }

    #[test]
    fn amf3_signed_varint_roundtrip() {
        // The reference encoding round-trips the biased 28-bit range; values
        // outside it are corrupted by the reference implementation too and
        // are deliberately not asserted here.
        let values = [0, 1, 127, 128, 16383, 16384, 2097151, 2097152, -1, -5, -127, -128, -16383,
            -16384, -268435455, -268435456, 268435455];
        for &v in &values {
            let mut buf = Vec::new();
            write_int(&mut buf, v);
            let (back, used) = read_int_signed(&buf, 0).unwrap();
            assert_eq!(used, buf.len(), "varint {} used {} of {}", v, used, buf.len());
            assert_eq!(back, v, "varint roundtrip failed for {}", v);
        }
    }

    // -- shared references (bytearray_amf3_shared_references) -----------------

    #[test]
    fn amf3_shared_references_identity() {
        let mut g = AmfGraph::new();
        let shared = g.add_object(Some(ClassDef::anonymous_dynamic()));
        let sv = g.add_string("shared");
        g.set_prop(shared, "value", sv);

        let arr = g.add_array(None);
        g.add_item(arr, shared);

        let vec = g.add_vector_object("", false);
        g.add_item(vec, shared);

        let dict = g.add_dictionary(false);
        let dk = g.add_string("shared");
        g.add_item(dict, dk);
        g.add_item(dict, shared);

        let root = g.add_object(Some(ClassDef::anonymous_dynamic()));
        g.set_prop(root, "array1", arr);
        g.set_prop(root, "array2", arr);
        g.set_prop(root, "vector1", vec);
        g.set_prop(root, "vector2", vec);
        g.set_prop(root, "dictionary1", dict);
        g.set_prop(root, "dictionary2", dict);

        let out = enc3(&g, root).unwrap();
        // The shared object appears once; every later position is a marker +
        // even U29 reference.  Sanity: the stream is much smaller than six
        // full copies would be.
        assert!(out.len() < 200, "stream too large: {}", out.len());

        let o = dec3(&out).unwrap();
        let r = o.graph.node(o.root).unwrap();
        let a1 = r.props[0].1;
        let a2 = r.props[1].1;
        let v1 = r.props[2].1;
        let v2 = r.props[3].1;
        let d1 = r.props[4].1;
        let d2 = r.props[5].1;
        assert_eq!(a1, a2); // repeated array is the same node
        assert_eq!(v1, v2);
        assert_eq!(d1, d2);
        // The shared child resolves to one node everywhere.
        let s1 = o.graph.node(a1).unwrap().items[0];
        let s2 = o.graph.node(v1).unwrap().items[0];
        let s3 = o.graph.node(d1).unwrap().items[1];
        assert_eq!(s1, s2);
        assert_eq!(s1, s3);
        assert!(matches!(o.graph.node(s1).unwrap().kind, AmfKind::Object { .. }));
    }

    #[test]
    fn amf3_dictionary_object_keys() {
        // amf_dictionary: a Dictionary with an object key round-trips and the
        // key object keeps its properties.
        let mut g = AmfGraph::new();
        let key = g.add_object(Some(ClassDef::anonymous_dynamic()));
        let kv = g.add_string("value");
        g.set_prop(key, "key", kv);
        let val = g.add_string("value1");
        let dict = g.add_dictionary(false);
        g.add_item(dict, key);
        g.add_item(dict, val);
        let out = enc3(&g, dict).unwrap();
        let o = dec3(&out).unwrap();
        let node = o.graph.node(o.root).unwrap();
        assert!(matches!(node.kind, AmfKind::Dictionary { weak_keys: false }));
        assert_eq!(node.items.len(), 2);
        let k = o.graph.node(node.items[0]).unwrap();
        assert_eq!(k.props.len(), 1);
        assert_eq!(k.props[0].0, "key");
        assert_eq!(kind(&o, k.props[0].1), AmfKind::Str("value".into()));
        assert_eq!(kind(&o, node.items[1]), AmfKind::Str("value1".into()));
    }

    #[test]
    fn amf3_dictionary_weak_keys() {
        let mut g = AmfGraph::new();
        let dict = g.add_dictionary(true);
        let k = g.add_string("k");
        let v = g.add_number(1.0);
        g.add_item(dict, k);
        g.add_item(dict, v);
        let out = enc3(&g, dict).unwrap();
        assert_eq!(out[0], 17); // Dictionary marker
        assert_eq!(out[1], 3); // Size(1) = (1<<1)|1
        assert_eq!(out[2], 1); // weak_keys
        let o = dec3(&out).unwrap();
        assert!(matches!(o.graph.node(o.root).unwrap().kind, AmfKind::Dictionary { weak_keys: true }));
    }

    // -- string / trait tables -------------------------------------------------

    #[test]
    fn amf3_string_table_references() {
        let mut g = AmfGraph::new();
        let obj = g.add_object(Some(ClassDef::anonymous_dynamic()));
        let a = g.add_string("repeat");
        let b = g.add_string("repeat");
        g.set_prop(obj, "a", a);
        g.set_prop(obj, "b", b);
        let out = enc3(&g, obj).unwrap();
        // Decode: both props resolve to "repeat"; the second string on the
        // wire is a table reference (u29 even), so the encoded name+value for
        // "b" is shorter than a fresh string.
        let o = dec3(&out).unwrap();
        let node = o.graph.node(o.root).unwrap();
        assert_eq!(kind(&o, node.props[0].1), AmfKind::Str("repeat".into()));
        assert_eq!(kind(&o, node.props[1].1), AmfKind::Str("repeat".into()));
        // The reference form: scan for the second occurrence being just the
        // marker + a single even U29 byte.
        let mut found_ref = false;
        for w in out.windows(3) {
            if w[0] == 6 && w[1] == 2 {
                found_ref = true;
            }
        }
        assert!(found_ref, "expected a string-table reference in {:?}", out);
    }

    #[test]
    fn amf3_trait_table_references() {
        // Two objects sharing a class definition: the second uses a trait
        // reference (header index<<2|1) instead of an inline definition.
        let cd = ClassDef {
            name: "Shared".into(),
            dynamic: true,
            external: false,
            static_properties: vec![],
        };
        let mut g = AmfGraph::new();
        let a = g.add_object(Some(cd.clone()));
        let av = g.add_string("x");
        g.set_prop(a, "p", av);
        let b = g.add_object(Some(cd));
        let bv = g.add_string("y");
        g.set_prop(b, "p", bv);
        // Nest both in an array so one stream carries the trait reference.
        let arr = g.add_array(None);
        g.add_item(arr, a);
        g.add_item(arr, b);
        let out = enc3(&g, arr).unwrap();
        let o = dec3(&out).unwrap();
        let node = o.graph.node(o.root).unwrap();
        let n1 = o.graph.node(node.items[0]).unwrap();
        let n2 = o.graph.node(node.items[1]).unwrap();
        match (&n1.kind, &n2.kind) {
            (
                AmfKind::Object {
                    class: Some(c1),
                },
                AmfKind::Object {
                    class: Some(c2),
                },
            ) => {
                assert_eq!(c1, c2);
                assert_eq!(c1.name, "Shared");
                assert!(c1.dynamic);
            }
            other => panic!("unexpected: {:?}", other),
        }
        assert_eq!(kind(&o, n1.props[0].1), AmfKind::Str("x".into()));
        assert_eq!(kind(&o, n2.props[0].1), AmfKind::Str("y".into()));
    }

    #[test]
    fn amf3_object_reference_decode() {
        // Object marker + even U29 => reference to objects[0].
        let mut g = AmfGraph::new();
        let inner = g.add_object(Some(ClassDef::anonymous_dynamic()));
        let outer = g.add_object(Some(ClassDef::anonymous_dynamic()));
        g.set_prop(outer, "self", inner);
        g.set_prop(outer, "again", inner);
        let out = enc3(&g, outer).unwrap();
        let o = dec3(&out).unwrap();
        let node = o.graph.node(o.root).unwrap();
        assert_eq!(node.props[0].1, node.props[1].1);
    }

    // -- externalizable ---------------------------------------------------------

    struct PassthroughDecoder;
    impl AmfExternalDecoder for PassthroughDecoder {
        fn decode_external(
            &mut self,
            _class_name: &str,
            data: &[u8],
        ) -> Result<(usize, Vec<u8>), AmfError> {
            // Consume everything after the class definition.
            Ok((data.len(), data.to_vec()))
        }
    }

    #[test]
    fn amf3_external_roundtrip() {
        let mut g = AmfGraph::new();
        let ext = g.add_external("MyExt");
        let payload = g.add_byte_array(vec![1, 2, 3, 4]);
        g.add_item(ext, payload);
        let out = enc3(&g, ext).unwrap();
        // Header: X = 0<<2 | 1 (external) = 1 -> H = 1<<2|3 = 7... wait:
        // external encoding bit is 0b01, attr_count 0 => X = 1, H = X<<2|3 = 7.
        assert_eq!(out[0], 10);
        // class def name "MyExt" (Size(5) => u29 11)
        assert!(out.windows(6).any(|w| w == [11, b'M', b'y', b'E', b'x', b't']));
        // payload bytes are present verbatim
        assert!(out.ends_with(&[1, 2, 3, 4]));

        let mut d = AmfDecoder::new(AmfVersion::Amf3);
        let e = d.decode(&out).unwrap_err();
        assert!(matches!(e, AmfError::NoExternalDecoder { .. }));

        d.register_external_decoder("MyExt", Box::new(PassthroughDecoder));
        let o = d.decode(&out).unwrap();
        let node = o.graph.node(o.root).unwrap();
        assert!(matches!(node.kind, AmfKind::External { .. }));
        let payload_id = node.items[0];
        assert_eq!(
            o.graph.node(payload_id).unwrap().kind,
            AmfKind::ByteArray(vec![1, 2, 3, 4])
        );
    }

    // -- AMF0-embedded AMF3 ------------------------------------------------------

    #[test]
    fn amf0_amf3_embed() {
        // 0x11 + AMF3 dense array [1,2,3] (no length prefix on the wire).
        let o = dec0(&bytes(&[17, 9, 7, 1, 4, 1, 4, 2, 4, 3])).unwrap();
        let node = o.graph.node(o.root).unwrap();
        assert!(matches!(node.kind, AmfKind::Array { .. }));
        assert_eq!(node.items.len(), 3);
        assert_eq!(kind(&o, node.items[0]), AmfKind::Integer(1));
    }

    #[test]
    fn amf0_amf3_embed_tables_reset_per_call() {
        // Each decode() call models one readObject and starts with fresh
        // AMF3 tables, so a bare string reference on its own is out of range.
        let e = dec0(&bytes(&[17, 6, 0])).unwrap_err();
        assert_eq!(e, AmfError::StringReferenceOutOfRange { index: 0 });
        // Within one call, an embedded AMF3 string decodes normally.
        let o = dec0(&bytes(&[17, 6, 23, 84, 101, 115, 116, 32, 115, 116, 114, 105, 110, 103])).unwrap();
        assert_eq!(kind(&o, o.root), AmfKind::Str("Test string".into()));
    }

    // -- error handling ------------------------------------------------------------

    #[test]
    fn eof_errors() {
        assert!(dec0(&[]).is_err());
        assert!(dec0(&bytes(&[0, 63])).unwrap_err() == AmfError::Eof { needed: 8, available: 1 });
        assert!(dec3(&bytes(&[5, 1, 2])).is_err());
        assert!(dec0(&bytes(&[2, 0, 9, 104])).is_err()); // string truncated
    }

    #[test]
    fn too_large_guards() {
        // AMF0 strict array claiming 0xFFFFFFFF elements.
        let e = dec0(&bytes(&[10, 255, 255, 255, 255])).unwrap_err();
        assert!(matches!(e, AmfError::TooLarge { .. }));
        // AMF3 VectorInt with a huge declared count.
        let e = dec3(&bytes(&[13, 255, 255, 255, 255])).unwrap_err();
        assert!(matches!(e, AmfError::TooLarge { .. }));
    }

    #[test]
    fn invalid_utf8_errors() {
        // AMF0 string with invalid UTF-8.
        let e = dec0(&bytes(&[2, 0, 2, 0xff, 0xfe])).unwrap_err();
        assert_eq!(e, AmfError::InvalidUtf8);
        // AMF3 string with invalid UTF-8.
        let e = dec3(&bytes(&[6, 5, 0xff, 0xfe, 0x00, 0x00])).unwrap_err();
        assert_eq!(e, AmfError::InvalidUtf8);
    }

    #[test]
    fn depth_limit() {
        // 300 nested AMF0 strict arrays of 1 element each.
        let mut data = Vec::new();
        for _ in 0..300 {
            data.push(10);
            data.extend(1u32.to_be_bytes());
        }
        data.push(5); // innermost null
        let e = dec0(&data).unwrap_err();
        assert!(matches!(e, AmfError::TooDeep { .. }));
    }

    #[test]
    fn string_and_trait_reference_out_of_range() {
        // AMF3 string reference to a missing entry.
        let e = dec3(&bytes(&[6, 8])).unwrap_err(); // u29 8 => Reference(4)
        assert_eq!(e, AmfError::StringReferenceOutOfRange { index: 4 });
        // AMF3 object header referencing a missing object.
        let e = dec3(&bytes(&[10, 4])).unwrap_err(); // even header 4 => ref 2
        assert_eq!(e, AmfError::ReferenceOutOfRange { index: 2 });
    }

    #[test]
    fn consumed_leaves_trailing_bytes() {
        let data = bytes(&[2, 0, 4, 116, 101, 115, 116, 9, 9, 9]);
        let o = dec0(&data).unwrap();
        assert_eq!(o.consumed, 7);
        assert_eq!(kind(&o, o.root), AmfKind::Str("test".into()));
    }

    #[test]
    fn negative_zero_keeps_sign_in_numbers() {
        // Raw f64 bits: -0.0 keeps its sign in Number payloads.
        let mut g = AmfGraph::new();
        let n = g.add_number(-0.0);
        let out = enc3(&g, n).unwrap();
        assert_eq!(out[0], 5);
        assert_eq!(&out[1..9], (-0.0f64).to_bits().to_be_bytes());
        let o = dec3(&out).unwrap();
        assert!(matches!(kind(&o, o.root), AmfKind::Number(f) if f.is_sign_negative() && f == 0.0));

        let mut g = AmfGraph::new();
        let v = g.add_vector_double(vec![-0.0], false);
        let out = enc3(&g, v).unwrap();
        assert_eq!(&out[3..11], (-0.0f64).to_bits().to_be_bytes());
    }

    #[test]
    fn long_string_promotion() {
        let mut g = AmfGraph::new();
        let s = "x".repeat(65536);
        let n = g.add_string(s.clone());
        let out = enc0(&g, n).unwrap();
        assert_eq!(out[0], 12); // LongString marker
        assert_eq!(&out[1..5], 65536u32.to_be_bytes());
        let o = dec0(&out).unwrap();
        assert_eq!(kind(&o, o.root), AmfKind::Str(s));
    }

    #[test]
    fn amf0_array_always_ecma() {
        // ByteArray.writeObject semantics: dense arrays use ECMAArray (0x08),
        // never StrictArray (the 0x0A shapes in amf_array_serialization come
        // from the remoting serializer).
        let mut g = AmfGraph::new();
        let a = g.add_array(None);
        let v = g.add_string("dense_0");
        g.add_item(a, v);
        let out = enc0(&g, a).unwrap();
        assert_eq!(out[0], 8);
        assert_eq!(&out[1..5], 1u32.to_be_bytes());
        // Round-trips back through the decoder.
        let o = dec0(&out).unwrap();
        let node = o.graph.node(o.root).unwrap();
        assert_eq!(node.props[0].0, "0");
        assert_eq!(kind(&o, node.props[0].1), AmfKind::Str("dense_0".into()));
    }

    #[test]
    fn amf3_array_encode_corpus_shapes() {
        // Dense: Size(3) + empty key + values.
        let mut g = AmfGraph::new();
        let a = g.add_array(None);
        for v in [1, 2, 3] {
            let n = g.add_integer(v);
            g.add_item(a, n);
        }
        assert_eq!(enc3(&g, a).unwrap(), bytes(&[9, 7, 1, 4, 1, 4, 2, 4, 3]));
        // Assoc "20" + dense: Size(3) + "20"=Integer(2) + empty key + values.
        let mut g = AmfGraph::new();
        let a = g.add_array(None);
        let k = g.add_string("20");
        let kv = g.add_integer(2);
        g.set_prop(a, "20", kv);
        let _ = k;
        for v in [1, 2, 3] {
            let n = g.add_integer(v);
            g.add_item(a, n);
        }
        assert_eq!(
            enc3(&g, a).unwrap(),
            bytes(&[9, 7, 5, 50, 48, 4, 2, 1, 4, 1, 4, 2, 4, 3])
        );
    }

    #[test]
    fn amf0_object_encode_corpus_shape() {
        let mut g = AmfGraph::new();
        let o = g.add_object(None);
        let h = g.add_string("hello");
        g.set_prop(o, "test", h);
        assert_eq!(
            enc0(&g, o).unwrap(),
            bytes(&[3, 0, 4, 116, 101, 115, 116, 2, 0, 5, 104, 101, 108, 108, 111, 0, 0, 9])
        );
    }

    #[test]
    fn amf0_typed_object_encode_decode() {
        let mut g = AmfGraph::new();
        let o = g.add_object(Some(ClassDef::named("MyClass")));
        let x = g.add_number(1.0);
        g.set_prop(o, "x", x);
        let out = enc0(&g, o).unwrap();
        let o2 = dec0(&out).unwrap();
        match kind(&o2, o2.root) {
            AmfKind::Object {
                class: Some(cd),
            } => assert_eq!(cd.name, "MyClass"),
            other => panic!("unexpected: {:?}", other),
        }
        let node = o2.graph.node(o2.root).unwrap();
        assert_eq!(kind(&o2, node.props[0].1), AmfKind::Number(1.0));
    }

    #[test]
    fn amf3_dynamic_object_roundtrip() {
        // amf_array_serialization's as3Mixed shape: {mixed_0-ish} dynamic.
        let mut g = AmfGraph::new();
        let o = g.add_object(Some(ClassDef::anonymous_dynamic()));
        let v = g.add_string("custom_value");
        g.set_prop(o, "custom_prop", v);
        let out = enc3(&g, o).unwrap();
        let o2 = dec3(&out).unwrap();
        let node = o2.graph.node(o2.root).unwrap();
        assert_eq!(node.props[0].0, "custom_prop");
        assert_eq!(kind(&o2, node.props[0].1), AmfKind::Str("custom_value".into()));
        // Encode the corpus object: {test: "test"} dynamic (the value is a
        // string-table reference to the property name).
        let mut g = AmfGraph::new();
        let o = g.add_object(Some(ClassDef::anonymous_dynamic()));
        let v = g.add_string("test");
        g.set_prop(o, "test", v);
        assert_eq!(enc3(&g, o).unwrap(), bytes(&[10, 11, 1, 9, 116, 101, 115, 116, 6, 0, 1]));
    }

    #[test]
    fn is_referenceable_matches_dialects() {
        assert!(AmfKind::Xml { text: String::new(), is_string: false }.is_referenceable(AmfVersion::Amf0));
        assert!(!AmfKind::Xml { text: String::new(), is_string: false }.is_referenceable(AmfVersion::Amf3));
        assert!(AmfKind::ByteArray(vec![]).is_referenceable(AmfVersion::Amf3));
        assert!(!AmfKind::ByteArray(vec![]).is_referenceable(AmfVersion::Amf0));
        assert!(AmfKind::Date { time: 0.0, timezone: None }.is_referenceable(AmfVersion::Amf0));
        assert!(!AmfKind::Number(0.0).is_referenceable(AmfVersion::Amf3));
    }

    #[test]
    fn graph_builder_ignores_bad_ids() {
        let mut g = AmfGraph::new();
        let a = g.add_number(1.0);
        g.set_prop(9999, "x", a); // invalid owner: ignored, no panic
        g.add_item(9999, a);
        assert_eq!(g.nodes.len(), 1);
    }
}