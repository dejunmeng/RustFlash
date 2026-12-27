#[cfg(test)]
mod tests {
    use super::*;

    fn tag(code: u16, data: &[u8]) -> Vec<u8> {
        let mut out = Vec::new();
        if data.len() < 0x3F {
            out.extend_from_slice(&((code << 6) | data.len() as u16).to_le_bytes());
        } else {
            out.extend_from_slice(&((code << 6) | 0x3F).to_le_bytes());
            out.extend_from_slice(&(data.len() as u32).to_le_bytes());
        }
        out.extend_from_slice(data);
        out
    }

    fn fx16_bytes(v: f32) -> [u8; 4] {
        ((v * 65536.0) as i32).to_le_bytes()
    }
    fn fx8_bytes(v: f32) -> [u8; 2] {
        ((v * 256.0) as i16).to_le_bytes()
    }

    #[test]
    fn parses_avm2_file_tags() {
        let mut stream = Vec::new();
        stream.extend(tag(69, &0x19u32.to_le_bytes()));
        stream.extend(tag(65, &[0x00, 0x01, 0x00, 0x02]));
        stream.extend(tag(77, b"<rdf:RDF/>\0"));
        let mut abc2 = 1u32.to_le_bytes().to_vec();
        abc2.extend_from_slice(b"e1\0");
        abc2.extend_from_slice(&[0x10, 0x00, 0x2E, 0x00, 0x00, 0x00]);
        stream.extend(tag(82, &abc2));
        let mut sym = 1u16.to_le_bytes().to_vec();
        sym.extend_from_slice(&0u16.to_le_bytes());
        sym.extend_from_slice(b"_Root\0");
        stream.extend(tag(76, &sym));
        let mut raw = 0xAAu8;
        stream.extend(tag(72, &[raw]));
        raw = 0xBB;
        stream.extend(tag(0, &[]));

        let mut r = Reader::new(&stream);
        let mut dict = HashMap::new();
        let mut tags = Vec::new();
        parse_tags(&mut r, &mut dict, &mut tags, 0);

        assert!(matches!(tags[0], Tag::FileAttributes { flags: 0x19 }));
        assert!(matches!(tags[1], Tag::ScriptLimits { max_recursion: 256, timeout_seconds: 512 }));
        assert!(matches!(&tags[2], Tag::Metadata(m) if m == "<rdf:RDF/>"));
        match &tags[3] {
            Tag::DoAbc { flags: 1, name, data } => {
                assert_eq!(name, "e1");
                assert_eq!(&**data, &[0x10, 0x00, 0x2E, 0x00, 0x00, 0x00]);
            }
            other => panic!("expected DoAbc2, got {other:?}"),
        }
        match &tags[4] {
            Tag::SymbolClass(classes) => assert_eq!(classes, &vec![(0u16, "_Root".to_string())]),
            other => panic!("expected SymbolClass, got {other:?}"),
        }
        match &tags[5] {
            Tag::DoAbc { flags, name, data } => {
                assert_eq!(*flags, 0);
                assert!(name.is_empty());
                assert_eq!(&**data, &[0xAA]);
            }
            other => panic!("expected DoAbc, got {other:?}"),
        }
        assert!(matches!(tags[6], Tag::End));
    }

    #[test]
    fn parses_place_object3_fields() {
        let mut data = Vec::new();
        // Flags u16 LE: low = HasCharacter(0x02) | HasName(0x20);
        // high = HasFilterList(0x01) | HasBlendMode(0x02) |
        //        HasCacheAsBitmap(0x04) | HasClassName(0x08) | HasVisible(0x20).
        data.extend_from_slice(&0x2F22u16.to_le_bytes());
        data.extend_from_slice(&3u16.to_le_bytes()); // depth
        data.extend_from_slice(b"MyClass\0"); // class name precedes character id
        data.extend_from_slice(&7u16.to_le_bytes()); // character id
        data.extend_from_slice(b"inst\0"); // name
        data.push(1); // one filter: BlurFilter (id 1, 9 bytes body)
        data.push(1);
        data.extend_from_slice(&[0u8; 9]);
        data.push(5); // blend mode
        data.push(1); // cacheAsBitmap
        data.push(0); // visible = false

        let mut stream = tag(70, &data);
        stream.extend(tag(0, &[]));
        let mut r = Reader::new(&stream);
        let mut dict = HashMap::new();
        let mut tags = Vec::new();
        parse_tags(&mut r, &mut dict, &mut tags, 0);
        let Tag::Place(p) = &tags[0] else { panic!("expected Place tag, got {:?}", tags[0]) };
        assert_eq!(p.flags, PLACE_CHARACTER | PLACE_NAME);
        assert_eq!(p.flags_hi, 0x2F);
        assert_eq!(p.depth, 3);
        assert_eq!(p.class_name.as_deref(), Some("MyClass"));
        assert_eq!(p.character_id, Some(7));
        assert_eq!(p.name.as_deref(), Some("inst"));
        assert_eq!(p.blend_mode, Some(5));
        assert_eq!(p.cache_as_bitmap, Some(true));
        assert_eq!(p.visible, Some(false));

        // The filter list is now parsed instead of skipped.
        let Some(filters) = &p.filters else { panic!("expected filter list") };
        assert_eq!(filters.len(), 1);
        match &filters[0] {
            Filter::Blur(b) => {
                assert_eq!(b.blur_x.to_f32(), 0.0);
                assert_eq!(b.blur_y.to_f32(), 0.0);
                assert_eq!(b.flags, 0);
            }
            other => panic!("expected BlurFilter, got {other:?}"),
        }

        // PlaceObject4 (tag 94) parses the same placement prefix and ignores
        // trailing AMF data.
        let mut stream4 = tag(94, &data);
        stream4.extend(tag(0, &[]));
        let mut r4 = Reader::new(&stream4);
        let mut tags4 = Vec::new();
        parse_tags(&mut r4, &mut dict, &mut tags4, 0);
        let Tag::Place(p4) = &tags4[0] else { panic!("expected Place tag for 94") };
        assert_eq!(p4.class_name.as_deref(), Some("MyClass"));
        assert_eq!(p4.character_id, Some(7));
        assert_eq!(p4.visible, Some(false));
    }

    #[test]
    fn parses_place3_filter_list_typed() {
        // One PlaceObject3 carrying all eight filter records with
        // distinctive field values (layouts mirror SWF19 / Ruffle read.rs).
        let mut data = Vec::new();
        data.extend_from_slice(&0x0102u16.to_le_bytes()); // HasCharacter | HasFilterList
        data.extend_from_slice(&1u16.to_le_bytes()); // depth
        data.extend_from_slice(&5u16.to_le_bytes()); // character id
        data.push(8); // num filters

        // 0: DropShadowFilter
        data.push(0);
        data.extend_from_slice(&[10, 20, 30, 40]); // RGBA
        data.extend_from_slice(&fx16_bytes(2.5)); // blur x
        data.extend_from_slice(&fx16_bytes(0.5)); // blur y
        data.extend_from_slice(&fx16_bytes(2.0)); // angle
        data.extend_from_slice(&fx16_bytes(3.5)); // distance
        data.extend_from_slice(&fx8_bytes(2.0)); // strength
        data.push(0xC3); // inner|knockout|passes=3 (composite clear)

        // 1: BlurFilter
        data.push(1);
        data.extend_from_slice(&fx16_bytes(4.0));
        data.extend_from_slice(&fx16_bytes(6.0));
        data.push(5 << 3); // 5 passes

        // 2: GlowFilter
        data.push(2);
        data.extend_from_slice(&[1, 2, 3, 4]);
        data.extend_from_slice(&fx16_bytes(1.5));
        data.extend_from_slice(&fx16_bytes(2.5));
        data.extend_from_slice(&fx8_bytes(1.5));
        data.push(0xA1); // inner|composite|passes=1

        // 3: BevelFilter (spec order: highlight then shadow)
        data.push(3);
        data.extend_from_slice(&[255, 0, 0, 255]); // highlight
        data.extend_from_slice(&[0, 0, 255, 128]); // shadow
        data.extend_from_slice(&fx16_bytes(1.25));
        data.extend_from_slice(&fx16_bytes(0.75));
        data.extend_from_slice(&fx16_bytes(3.0));
        data.extend_from_slice(&fx16_bytes(4.0));
        data.extend_from_slice(&fx8_bytes(3.0));
        data.push(0x32); // composite|onTop|passes=2

        // 4: GradientGlowFilter (all colors first, then all ratios)
        data.push(4);
        data.push(2); // num colors
        data.extend_from_slice(&[255, 0, 0, 255]);
        data.extend_from_slice(&[0, 0, 255, 255]);
        data.push(10); // ratio 0
        data.push(200); // ratio 1
        data.extend_from_slice(&fx16_bytes(2.0));
        data.extend_from_slice(&fx16_bytes(3.0));
        data.extend_from_slice(&fx16_bytes(4.0));
        data.extend_from_slice(&fx16_bytes(5.0));
        data.extend_from_slice(&fx8_bytes(0.5));
        data.push(0x21); // composite|passes=1

        // 5: ConvolutionFilter (2x2)
        data.push(5);
        data.push(2); // cols
        data.push(2); // rows
        data.extend_from_slice(&2.5f32.to_le_bytes()); // divisor
        data.extend_from_slice(&(-1.5f32).to_le_bytes()); // bias
        for v in [1.0f32, 2.0, 3.0, 4.0] {
            data.extend_from_slice(&v.to_le_bytes());
        }
        data.extend_from_slice(&[9, 8, 7, 6]); // default color
        data.push(0x03); // clamp | preserve alpha

        // 6: ColorMatrixFilter
        data.push(6);
        for i in 0..20 {
            data.extend_from_slice(&(i as f32).to_le_bytes());
        }

        // 7: GradientBevelFilter (1 color)
        data.push(7);
        data.push(1);
        data.extend_from_slice(&[5, 6, 7, 8]);
        data.push(99); // ratio
        data.extend_from_slice(&fx16_bytes(1.0));
        data.extend_from_slice(&fx16_bytes(2.0));
        data.extend_from_slice(&fx16_bytes(3.0));
        data.extend_from_slice(&fx16_bytes(4.0));
        data.extend_from_slice(&fx8_bytes(1.0));
        data.push(0x82); // inner|passes=2

        for code in [70u16, 94] {
            // Tag 70 (PlaceObject3) and 94 (PlaceObject4 + trailing AMF)
            // carry the same placement prefix.
            let mut d = data.clone();
            if code == 94 {
                d.extend_from_slice(&[0x01, 0x02, 0x03]); // ignored AMF
            }
            let mut stream = tag(code, &d);
            stream.extend(tag(0, &[]));
            let mut r = Reader::new(&stream);
            let mut dict = HashMap::new();
            let mut tags = Vec::new();
            parse_tags(&mut r, &mut dict, &mut tags, 0);
            let Tag::Place(p) = &tags[0] else { panic!("expected Place tag") };
            let Some(filters) = &p.filters else { panic!("expected filter list") };
            assert_eq!(filters.len(), 8, "code {code}");

            match &filters[0] {
                Filter::DropShadow(f) => {
                    assert_eq!(f.color, 0x280A_141E);
                    assert_eq!(f.blur_x.to_f32(), 2.5);
                    assert_eq!(f.blur_y.to_f32(), 0.5);
                    assert_eq!(f.angle.to_f32(), 2.0);
                    assert_eq!(f.distance.to_f32(), 3.5);
                    assert_eq!(f.strength.to_f32(), 2.0);
                    assert!(f.is_inner() && f.is_knockout());
                    assert!(!f.composite_source() && f.hide_object());
                    assert_eq!(f.num_passes(), 3);
                }
                other => panic!("[0] expected DropShadow, got {other:?}"),
            }
            match &filters[1] {
                Filter::Blur(f) => {
                    assert_eq!(f.blur_x.to_f32(), 4.0);
                    assert_eq!(f.blur_y.to_f32(), 6.0);
                    assert_eq!(f.num_passes(), 5);
                }
                other => panic!("[1] expected Blur, got {other:?}"),
            }
            match &filters[2] {
                Filter::Glow(f) => {
                    assert_eq!(f.color, 0x0401_0203);
                    assert_eq!(f.blur_x.to_f32(), 1.5);
                    assert_eq!(f.blur_y.to_f32(), 2.5);
                    assert_eq!(f.strength.to_f32(), 1.5);
                    assert!(f.is_inner() && f.composite_source() && !f.is_knockout());
                    assert_eq!(f.num_passes(), 1);
                }
                other => panic!("[2] expected Glow, got {other:?}"),
            }
            match &filters[3] {
                Filter::Bevel(f) => {
                    // Spec color order is wrong; highlight is stored first.
                    assert_eq!(f.highlight_color, 0xFFFF_0000);
                    assert_eq!(f.shadow_color, 0x8000_00FF);
                    assert_eq!(f.blur_x.to_f32(), 1.25);
                    assert_eq!(f.blur_y.to_f32(), 0.75);
                    assert_eq!(f.angle.to_f32(), 3.0);
                    assert_eq!(f.distance.to_f32(), 4.0);
                    assert_eq!(f.strength.to_f32(), 3.0);
                    assert!(f.is_on_top() && !f.is_inner() && !f.is_outer());
                    assert!(f.composite_source());
                    assert_eq!(f.num_passes(), 2);
                }
                other => panic!("[3] expected Bevel, got {other:?}"),
            }
            match &filters[4] {
                Filter::GradientGlow(f) => {
                    assert_eq!(
                        f.colors,
                        vec![
                            GradientRecord { ratio: 10, color: 0xFFFF_0000 },
                            GradientRecord { ratio: 200, color: 0xFF00_00FF },
                        ]
                    );
                    assert_eq!(f.blur_x.to_f32(), 2.0);
                    assert_eq!(f.blur_y.to_f32(), 3.0);
                    assert_eq!(f.angle.to_f32(), 4.0);
                    assert_eq!(f.distance.to_f32(), 5.0);
                    assert_eq!(f.strength.to_f32(), 0.5);
                    assert_eq!(f.num_passes(), 1);
                }
                other => panic!("[4] expected GradientGlow, got {other:?}"),
            }
            match &filters[5] {
                Filter::Convolution(f) => {
                    assert_eq!(f.num_matrix_cols, 2);
                    assert_eq!(f.num_matrix_rows, 2);
                    assert_eq!(f.divisor, 2.5);
                    assert_eq!(f.bias, -1.5);
                    assert_eq!(f.matrix, vec![1.0, 2.0, 3.0, 4.0]);
                    assert_eq!(f.default_color, 0x0609_0807);
                    assert!(f.is_clamped() && f.is_preserve_alpha());
                }
                other => panic!("[5] expected Convolution, got {other:?}"),
            }
            match &filters[6] {
                Filter::ColorMatrix(f) => {
                    for (i, m) in f.matrix.iter().enumerate() {
                        assert_eq!(*m, i as f32);
                    }
                }
                other => panic!("[6] expected ColorMatrix, got {other:?}"),
            }
            match &filters[7] {
                Filter::GradientBevel(f) => {
                    assert_eq!(f.colors, vec![GradientRecord { ratio: 99, color: 0x0805_0607 }]);
                    assert!(f.is_inner() && !f.is_on_top());
                    assert_eq!(f.num_passes(), 2);
                }
                other => panic!("[7] expected GradientBevel, got {other:?}"),
            }
        }
    }

    #[test]
    fn parses_line_style2_fields() {
        // DefineShape4 with one gradient-filled LineStyle2 carrying the
        // miter + cap/join/scale/pixel-hint/no-close flags.
        let mut shape4 = Vec::new();
        shape4.extend_from_slice(&21u16.to_le_bytes());
        shape4.extend_from_slice(&[0x08, 0x00]); // shape bounds
        shape4.extend_from_slice(&[0x08, 0x00]); // edge bounds
        shape4.push(0x03); // flags
        // One linear-gradient fill (matrix identity, 2 stops).
        shape4.push(1); // fill count
        shape4.push(0x10); // linear gradient
        shape4.push(0x00); // identity matrix
        shape4.push(2); // ramp count
        shape4.extend_from_slice(&[0, 255, 0, 0, 255]);
        shape4.extend_from_slice(&[255, 0, 0, 255, 255]);
        // One LineStyle2.
        shape4.push(1); // line count
        shape4.extend_from_slice(&100u16.to_le_bytes()); // width
        // UB[16] flags: startCap=2, join=2, hasFill=1, noHScale=1,
        // noVScale=0, pixelHint=1 | reserved=0, noClose=1, endCap=1.
        shape4.push(0b1010_1101);
        shape4.push(0b0000_0101);
        shape4.extend_from_slice(&fx8_bytes(4.0)); // miter limit
        // Non-solid line fill: linear gradient, 2 stops.
        shape4.push(0x10);
        shape4.push(0x00);
        shape4.push(2);
        shape4.extend_from_slice(&[0, 255, 255, 0, 255]);
        shape4.extend_from_slice(&[255, 0, 255, 0, 255]);
        shape4.push(0); // fill/line bits
        shape4.push(0); // end shape record

        // Second shape: solid LineStyle2 with explicit color and square caps.
        let mut shape4b = Vec::new();
        shape4b.extend_from_slice(&22u16.to_le_bytes());
        shape4b.extend_from_slice(&[0x08, 0x00]);
        shape4b.extend_from_slice(&[0x08, 0x00]);
        shape4b.push(0x03);
        shape4b.push(0); // no fills
        shape4b.push(1); // one line
        shape4b.extend_from_slice(&7u16.to_le_bytes());
        // startCap=2 (square), join=0, hasFill=0 | reserved=0, endCap=2.
        shape4b.push(0b1000_0000);
        shape4b.push(0b0000_0010);
        shape4b.extend_from_slice(&[10, 20, 30, 40]); // RGBA color
        shape4b.push(0);
        shape4b.push(0);

        let mut stream = Vec::new();
        stream.extend(tag(83, &shape4));
        stream.extend(tag(83, &shape4b));
        stream.extend(tag(0, &[]));
        let mut r = Reader::new(&stream);
        let mut dict = HashMap::new();
        let mut tags = Vec::new();
        parse_tags(&mut r, &mut dict, &mut tags, 0);

        let Some(Character::Shape(s)) = dict.get(&21).map(|c| &**c) else {
            panic!("shape 21 missing");
        };
        let l = &s.lines[0];
        assert_eq!(l.width, 100);
        // Non-solid fill keeps a black fallback in `color`.
        assert_eq!(l.color, 0xFF00_0000);
        let Some(l2) = &l.style2 else { panic!("expected LineStyle2") };
        assert_eq!(l2.start_cap, LineCap::Square);
        assert_eq!(l2.end_cap, LineCap::None);
        assert_eq!(l2.join, LineJoin::Miter);
        assert_eq!(l2.miter_limit.to_f32(), 4.0);
        assert!(l2.no_hscale && !l2.no_vscale && l2.pixel_hinting && l2.no_close);
        match &l2.fill {
            Some(FillStyle::LinearGradient { ramp, .. }) => {
                assert_eq!(ramp.len(), 2);
                assert_eq!(ramp[0], (0, 0xFFFF_FF00));
                assert_eq!(ramp[1], (255, 0xFF00_FF00));
            }
            other => panic!("expected gradient line fill, got {other:?}"),
        }

        let Some(Character::Shape(s)) = dict.get(&22).map(|c| &**c) else {
            panic!("shape 22 missing");
        };
        let l = &s.lines[0];
        assert_eq!(l.width, 7);
        assert_eq!(l.color, 0x280A_141E);
        let Some(l2) = &l.style2 else { panic!("expected LineStyle2") };
        assert_eq!(l2.start_cap, LineCap::Square);
        assert_eq!(l2.end_cap, LineCap::Square);
        assert_eq!(l2.join, LineJoin::Round);
        assert!(l2.fill.is_none());
    }

    #[test]
    fn parses_morph2_offsets_edges_and_line_styles() {
        // DefineMorphShape2: flags + offset kept verbatim, focal gradient
        // fixed8 focal points, and a full MorphLineStyle2 record.
        let mut morph2 = Vec::new();
        morph2.extend_from_slice(&22u16.to_le_bytes());
        for _ in 0..4 {
            morph2.extend_from_slice(&[0x08, 0x00]); // start/end bounds, edge bounds
        }
        morph2.push(0x01); // flags
        morph2.extend_from_slice(&12345u32.to_le_bytes()); // offset
        // One focal-gradient morph fill.
        morph2.push(1); // fill count
        morph2.push(0x13); // focal gradient
        morph2.push(0x00); // start matrix (identity)
        morph2.push(0x00); // end matrix
        morph2.push(1); // ramp count
        morph2.extend_from_slice(&[0, 255, 0, 0, 255]); // start ratio + color
        morph2.extend_from_slice(&[255, 0, 0, 255, 255]); // end ratio + color
        morph2.extend_from_slice(&fx8_bytes(1.5)); // start focal
        morph2.extend_from_slice(&fx8_bytes(-0.5)); // end focal
        // One MorphLineStyle2 (miter, noHScale, noClose, square end cap).
        morph2.push(1); // line count
        morph2.extend_from_slice(&10u16.to_le_bytes());
        morph2.extend_from_slice(&20u16.to_le_bytes());
        // startCap=0, join=2, hasFill=0, noHScale=1 | noClose=1, endCap=2.
        morph2.push(0b0010_0100);
        morph2.push(0b0000_0110);
        morph2.extend_from_slice(&fx8_bytes(2.0)); // miter limit
        morph2.extend_from_slice(&[1, 2, 3, 4]); // start color
        morph2.extend_from_slice(&[5, 6, 7, 8]); // end color
        morph2.push(0); // start fill/line bits
        morph2.push(0); // start end record
        morph2.push(0); // end fill/line bits
        morph2.push(0); // end end record

        let mut stream = Vec::new();
        stream.extend(tag(84, &morph2));
        stream.extend(tag(0, &[]));
        let mut r = Reader::new(&stream);
        let mut dict = HashMap::new();
        let mut tags = Vec::new();
        parse_tags(&mut r, &mut dict, &mut tags, 0);

        let Some(Character::Morph(m)) = dict.get(&22).map(|c| &**c) else {
            panic!("morph 22 missing");
        };
        assert_eq!(m.offset, 12345, "Offset kept verbatim");
        assert_eq!(m.flags, 0x01, "flags byte kept verbatim");
        assert_eq!(m.start_edge_bounds, SRect::new(0, 0, 0, 0));
        assert_eq!(m.end_edge_bounds, SRect::new(0, 0, 0, 0));
        match &m.fills[0] {
            MorphFill::Gradient { style, ramp, start_focal, end_focal, .. } => {
                assert_eq!(*style, 0x13);
                assert_eq!(ramp.len(), 1);
                assert_eq!(start_focal.to_f32(), 1.5);
                assert_eq!(end_focal.to_f32(), -0.5);
            }
            other => panic!("expected morph gradient fill, got {other:?}"),
        }
        let l = &m.lines[0];
        assert_eq!(l.start_width, 10);
        assert_eq!(l.end_width, 20);
        assert_eq!(l.start_color, 0x0401_0203);
        assert_eq!(l.end_color, 0x0805_0607);
        let Some(l2) = &l.style2 else { panic!("expected MorphLineStyle2") };
        assert_eq!(l2.join, LineJoin::Miter);
        assert_eq!(l2.end_cap, LineCap::Square);
        assert_eq!(l2.miter_limit.to_f32(), 2.0);
        assert!(l2.no_hscale && l2.no_close && !l2.pixel_hinting);
        assert!(l2.fill.is_none());
        // MorphLineStyle2 parsing must consume exactly its bytes: the two
        // end records above still parse as empty shapes.
        assert!(matches!(m.start_records.as_slice(), [ShapeRecord::End]));
        assert!(matches!(m.end_records.as_slice(), [ShapeRecord::End]));
    }

    #[test]
    fn parses_jpeg4_and_misc_tags() {
        // DefineBitsJPEG4 (90): id, jpeg_len, deblock u16, jpeg, alpha.
        let mut jpeg4 = Vec::new();
        jpeg4.extend_from_slice(&5u16.to_le_bytes());
        jpeg4.extend_from_slice(&4u32.to_le_bytes());
        jpeg4.extend_from_slice(&0x0102u16.to_le_bytes());
        jpeg4.extend_from_slice(&[1, 2, 3, 4]);
        jpeg4.extend_from_slice(&[9, 8]);

        // DefineSceneAndFrameLabelData (86).
        let mut scene = Vec::new();
        scene.push(1); // one scene
        scene.push(0); // frame 0
        scene.extend_from_slice(b"intro\0");
        scene.push(0); // no frame labels

        // DefineBinaryData (87): id, reserved u32, payload.
        let mut bin = Vec::new();
        bin.extend_from_slice(&11u16.to_le_bytes());
        bin.extend_from_slice(&0u32.to_le_bytes());
        bin.extend_from_slice(&[0xDE, 0xAD]);

        // DefineFontName (88).
        let mut fname = Vec::new();
        fname.extend_from_slice(&13u16.to_le_bytes());
        fname.extend_from_slice(b"MyFont\0");
        fname.extend_from_slice(b"Copyright\0");

        let mut stream = Vec::new();
        stream.extend(tag(90, &jpeg4));
        stream.extend(tag(86, &scene));
        stream.extend(tag(87, &bin));
        stream.extend(tag(88, &fname));
        stream.extend(tag(0, &[]));

        let mut r = Reader::new(&stream);
        let mut dict = HashMap::new();
        let mut tags = Vec::new();
        parse_tags(&mut r, &mut dict, &mut tags, 0);

        match dict.get(&5) {
            Some(ch) => match &**ch {
                Character::Bitmap(b) => match &**b {
                    BitmapDef::Jpeg { data, alpha, .. } => {
                        assert_eq!(&**data, &[1, 2, 3, 4]);
                        assert_eq!(alpha.as_deref(), Some(&[9u8, 8][..]));
                    }
                    other => panic!("expected JPEG bitmap, got {other:?}"),
                },
                other => panic!("expected bitmap char, got {other:?}"),
            },
            None => panic!("JPEG4 character missing"),
        }
        assert!(matches!(&tags[0], Tag::SceneAndFrameLabelData { scenes, frame_labels }
            if scenes == &vec![(0u32, "intro".to_string())] && frame_labels.is_empty()));
        assert!(matches!(&tags[1], Tag::BinaryData { id: 11, data } if &**data == &[0xDE, 0xAD]));
        assert!(matches!(&tags[2], Tag::FontName { id: 13, name, copyright }
            if name == "MyFont" && copyright == "Copyright"));
    }

    /// Manual regression sweep over Ruffle's SWF test corpus.
    /// Run with: `cargo test --lib parses_ruffle_corpus -- --ignored --nocapture`
    #[test]
    fn parses_shape4_and_morph2_headers() {
        // DefineShape4 (83): id, ShapeBounds rect, EdgeBounds rect, flags,
        // zero fills/lines, zero bit widths, end record.
        let mut shape4 = Vec::new();
        shape4.extend_from_slice(&21u16.to_le_bytes());
        shape4.extend_from_slice(&[0x08, 0x00]); // empty bounds rect
        shape4.extend_from_slice(&[0x08, 0x00]); // empty edge bounds rect
        shape4.push(0x03); // flags
        shape4.push(0); // fills
        shape4.push(0); // lines
        shape4.push(0); // fill/line bits
        shape4.push(0); // end shape record

        // DefineMorphShape2 (84): id, start/end bounds, start/end edge bounds,
        // flags, offset, zero fills/lines, zero bit widths, two end records.
        let mut morph2 = Vec::new();
        morph2.extend_from_slice(&22u16.to_le_bytes());
        for _ in 0..4 {
            morph2.extend_from_slice(&[0x08, 0x00]);
        }
        morph2.push(0x01); // flags
        morph2.extend_from_slice(&0u32.to_le_bytes()); // offset
        morph2.push(0); // fills
        morph2.push(0); // lines
        morph2.push(0); // start fill/line bits
        morph2.push(0); // start end record
        morph2.push(0); // end fill/line bits
        morph2.push(0); // end end record

        let mut stream = Vec::new();
        stream.extend(tag(83, &shape4));
        stream.extend(tag(84, &morph2));
        stream.extend(tag(0, &[]));
        let mut r = Reader::new(&stream);
        let mut dict = HashMap::new();
        let mut tags = Vec::new();
        parse_tags(&mut r, &mut dict, &mut tags, 0);

        match dict.get(&21).map(|c| &**c) {
            Some(Character::Shape(s)) => {
                assert_eq!(s.id, 21);
                assert_eq!(s.version, 4);
                assert!(s.fills.is_empty() && s.lines.is_empty());
                assert!(matches!(s.records.as_slice(), [ShapeRecord::End]));
            }
            other => panic!("expected Shape4 character, got {other:?}"),
        }
        match dict.get(&22).map(|c| &**c) {
            Some(Character::Morph(m)) => {
                assert_eq!(m.id, 22);
                assert!(m.fills.is_empty() && m.lines.is_empty());
                assert!(matches!(m.start_records.as_slice(), [ShapeRecord::End]));
                assert!(matches!(m.end_records.as_slice(), [ShapeRecord::End]));
            }
            other => panic!("expected MorphShape2 character, got {other:?}"),
        }
    }

    #[test]
    fn scene_and_frame_label_data_huge_counts_do_not_oom() {
        // Regression for Ruffle timeline/frame_label_count_oom/test.swf:
        // tag 86 counts patched to the 28-bit maximum (0x0FFF_FFFF) with
        // only one real scene and one real label behind them. The parser
        // must return just the entries actually present, not allocate a
        // String per phantom count at EOF.
        fn enc_u32(mut v: u32, out: &mut Vec<u8>) {
            loop {
                let mut b = (v & 0x7F) as u8;
                v >>= 7;
                if v != 0 {
                    b |= 0x80;
                }
                out.push(b);
                if v == 0 {
                    break;
                }
            }
        }
        // Case 1: bogus num_scenes, one real scene, then nothing else.
        // (A bogus non-final count cannot be section-bounded by any parser
        // -- the following bytes are indistinguishable from entries -- so
        // this case only requires termination with the real scene kept.)
        let mut scene = Vec::new();
        enc_u32(0x0FFF_FFFF, &mut scene); // num_scenes: bogus maximum
        enc_u32(0, &mut scene);
        scene.extend_from_slice(b"intro\0");
        let mut stream = tag(86, &scene);
        stream.extend(tag(0, &[]));
        let mut r = Reader::new(&stream);
        let mut dict = HashMap::new();
        let mut tags = Vec::new();
        parse_tags(&mut r, &mut dict, &mut tags, 0);
        assert!(matches!(&tags[0], Tag::SceneAndFrameLabelData { scenes, frame_labels }
            if scenes == &vec![(0u32, "intro".to_string())] && frame_labels.is_empty()));
        assert!(matches!(tags[1], Tag::End));

        // Case 2: one real scene, bogus num_labels (last field), one label.
        let mut scene = Vec::new();
        enc_u32(1, &mut scene); // num_scenes
        enc_u32(0, &mut scene);
        scene.extend_from_slice(b"intro\0");
        enc_u32(0x0FFF_FFFF, &mut scene); // num_labels: bogus maximum
        enc_u32(1, &mut scene);
        scene.extend_from_slice(b"frame1\0");
        let mut stream = tag(86, &scene);
        stream.extend(tag(0, &[]));
        let mut r = Reader::new(&stream);
        let mut dict = HashMap::new();
        let mut tags = Vec::new();
        parse_tags(&mut r, &mut dict, &mut tags, 0);
        assert!(matches!(&tags[0], Tag::SceneAndFrameLabelData { scenes, frame_labels }
            if scenes == &vec![(0u32, "intro".to_string())]
                && frame_labels == &vec![(1u32, "frame1".to_string())]));
        assert!(matches!(tags[1], Tag::End));
    }

    #[test]
    fn parses_zws_lzma_and_rejects_malformed_zws() {
        // Minimal uncompressed body: 8-bit rect (0,0,100,100), frame rate
        // 24.0, 1 frame, then End. Wrapped as ZWS exactly like Flash writes
        // it: 8-byte header, 4-byte compressed length, then LZMA payload
        // with the 8-byte unpacked-size field stripped.
        // Rect: 5-bit NBits followed by four 8-bit MSB-first fields
        // (0, 0, 100, 100), packed bit-wise, then byte-aligned.
        let mut body = Vec::new();
        let mut bitbuf: u32 = 0;
        let mut bitlen = 0u32;
        let mut push_bits = |v: u32, n: u32, body: &mut Vec<u8>| {
            bitbuf = (bitbuf << n) | (v & ((1u32 << n) - 1));
            bitlen += n;
            while bitlen >= 8 {
                bitlen -= 8;
                body.push((bitbuf >> bitlen) as u8);
                bitbuf &= (1u32 << bitlen) - 1;
            }
        };
        push_bits(8, 5, &mut body);
        for v in [0u32, 0, 100, 100] {
            push_bits(v, 8, &mut body);
        }
        if bitlen > 0 {
            body.push((bitbuf << (8 - bitlen)) as u8);
        }
        body.extend_from_slice(&0x1800u16.to_le_bytes()); // frame rate 24.0
        body.extend_from_slice(&1u16.to_le_bytes()); // frame count
        body.extend(tag(0, &[]));

        // Encode with the standard header (5-byte properties + 8-byte
        // unknown-size field + end-of-payload marker), then remove the
        // 8 size bytes to obtain Flash's mangled form.
        let mut std = Vec::new();
        lzma_rs::lzma_compress_with_options(
            &mut std::io::Cursor::new(&body),
            &mut std,
            &lzma_rs::compress::Options {
                unpacked_size: lzma_rs::compress::UnpackedSize::WriteToHeader(None),
            },
        )
        .expect("lzma-rs encode");
        let mut payload = std[..5].to_vec();
        payload.extend_from_slice(&std[13..]);

        let mut zws = Vec::new();
        zws.extend_from_slice(b"ZWS");
        zws.push(13);
        zws.extend_from_slice(&(8 + body.len() as u32).to_le_bytes());
        zws.extend_from_slice(&(payload.len() as u32).to_le_bytes());
        zws.extend_from_slice(&payload);

        let swf = parse_swf(&zws).expect("ZWS parses");
        assert_eq!(swf.version, 13);
        assert_eq!(swf.frame_count, 1);
        assert_eq!(swf.frame_size, SRect::new(0, 100, 0, 100)); // (xmin, ymin, xmax, ymax)
        assert!(matches!(swf.tags[..], [Tag::End]));

        // Lying headers must not matter: bogus file_length and compressed
        // length are ignored (only the LZMA payload is decoded).
        let mut lying = zws.clone();
        lying[4..8].copy_from_slice(&u32::MAX.to_le_bytes());
        lying[8..12].copy_from_slice(&999_999u32.to_le_bytes());
        assert!(parse_swf(&lying).is_ok(), "lying ZWS lengths still parse");

        // Malformed inputs produce errors, never panics.
        let err = parse_swf(&zws[..16]).err().expect("short ZWS errors");
        assert!(err.contains("too small"), "short ZWS: {err}");
        let mut garbage = zws.clone();
        garbage[12] = 0xFF; // LZMA properties must be < 225
        let err = parse_swf(&garbage).err().expect("bad properties errors");
        assert!(err.contains("LZMA"), "bad properties: {err}");
        let mut truncated = zws.clone();
        truncated.truncate(17); // header only, no LZMA payload
        assert!(parse_swf(&truncated).is_err(), "truncated ZWS errors");
    }

    #[test]
    #[ignore]
    fn parses_ruffle_corpus() {
        fn walk(dir: &std::path::Path, out: &mut Vec<std::path::PathBuf>) {
            let Ok(rd) = std::fs::read_dir(dir) else { return };
            for e in rd.flatten() {
                let p = e.path();
                if p.is_dir() {
                    walk(&p, out);
                } else if p.extension().map(|x| x == "swf").unwrap_or(false) {
                    out.push(p);
                }
            }
        }
        let root = std::path::Path::new("tools/ruffle_ref/tests/tests/swfs");
        let mut files = Vec::new();
        walk(root, &mut files);
        files.sort();
        let started = std::time::Instant::now();
        let mut ok = 0usize;
        let mut errors: Vec<(String, String)> = Vec::new();
        let mut panics: Vec<String> = Vec::new();
        // Slowest files first, so pathological slowness is visible even if
        // the sweep is later truncated. (path, elapsed)
        let mut slowest: Vec<(String, std::time::Duration)> = Vec::new();
        for (idx, p) in files.iter().enumerate() {
            let Ok(data) = std::fs::read(p) else { continue };
            // Printed *before* parsing: if parse_swf aborts the process
            // (e.g. an unbounded allocation, which catch_unwind cannot
            // intercept), the last line of this form names the culprit.
            eprintln!(
                "[{}/{}] {}B {} parse...",
                idx + 1,
                files.len(),
                data.len(),
                p.display()
            );
            let t0 = std::time::Instant::now();
            let res = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| parse_swf(&data)));
            let elapsed = t0.elapsed();
            slowest.push((p.display().to_string(), elapsed));
            match res {
                Err(_) => {
                    panics.push(p.display().to_string());
                    eprintln!("  PANIC {:?}", elapsed);
                }
                Ok(Ok(_)) => {
                    ok += 1;
                    eprintln!("  ok {:?}", elapsed);
                }
                Ok(Err(e)) => {
                    errors.push((p.display().to_string(), e));
                    eprintln!("  ERR {:?}", elapsed);
                }
            }
        }
        slowest.sort_by(|a, b| b.1.cmp(&a.1));
        eprintln!(
            "RUFFLE CORPUS: files={} ok={} errors={} panics={} elapsed={:?}",
            files.len(), ok, errors.len(), panics.len(), started.elapsed()
        );
        for (p, e) in errors.iter().take(15) {
            eprintln!("  ERR {p}: {e}");
        }
        for p in panics.iter().take(15) {
            eprintln!("  PANIC {p}");
        }
        for (p, d) in slowest.iter().take(10) {
            eprintln!("  SLOW {:?} {p}", d);
        }
        assert!(panics.is_empty(), "parser panicked on {} files", panics.len());
    }

    #[test]
    fn mdi_sample_exposes_both_abc_blocks() {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../assets/flexlib/examples/MDI/MDI_Sample.swf");
        let data = std::fs::read(&path)
            .unwrap_or_else(|e| panic!("{}: {e}", path.display()));
        let swf = parse_swf(&data).expect("MDI_Sample.swf parses");
        let abcs: Vec<_> = swf
            .tags
            .iter()
            .filter_map(|t| match t {
                Tag::DoAbc { flags, name, data } => Some((*flags, name.clone(), data.len())),
                _ => None,
            })
            .collect();
        assert_eq!(abcs.len(), 2);
        assert!(matches!(swf.tags.iter().find(|t| matches!(t, Tag::FileAttributes { .. })), Some(Tag::FileAttributes { flags }) if flags & 0x08 != 0));
        assert!(swf.tags.iter().any(|t| matches!(t, Tag::SymbolClass(c) if c.iter().any(|(id, n)| *id == 0 && n == "_MDI_Sample_mx_managers_SystemManager"))));
        assert!(abcs.iter().any(|(flags, name, len)| *flags == 1 && name == "frame1" && *len > 58_000), "{abcs:?}");
        assert!(abcs.iter().any(|(flags, name, len)| *flags == 1 && name == "frame2" && *len > 439_000), "{abcs:?}");
    }
}
