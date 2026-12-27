#[cfg(test)]
mod tests {
    use super::*;

    fn num(f: f64) -> GArg {
        GArg::Number(f)
    }
    fn str_(s: &str) -> GArg {
        GArg::Str(s.to_string())
    }
    fn seq(vs: &[f64]) -> GArg {
        GArg::Seq(vs.iter().map(|&v| GArg::Number(v)).collect())
    }
    fn iseq(vs: &[i32]) -> GArg {
        GArg::Seq(vs.iter().map(|&v| GArg::Number(v as f64)).collect())
    }
    fn data(d: GData) -> GArg {
        GArg::Data(d)
    }

    // -- constants -----------------------------------------------------------

    #[test]
    fn command_constants() {
        assert_eq!(graphics_path_command::NO_OP, 0);
        assert_eq!(graphics_path_command::MOVE_TO, 1);
        assert_eq!(graphics_path_command::LINE_TO, 2);
        assert_eq!(graphics_path_command::CURVE_TO, 3);
        assert_eq!(graphics_path_command::WIDE_MOVE_TO, 4);
        assert_eq!(graphics_path_command::WIDE_LINE_TO, 5);
        assert_eq!(graphics_path_command::CUBIC_CURVE_TO, 6);
    }

    #[test]
    fn winding_and_enum_strings() {
        assert_eq!(PathWinding::parse("evenOdd"), Some(PathWinding::EvenOdd));
        assert_eq!(PathWinding::parse("nonZero"), Some(PathWinding::NonZero));
        // Case sensitivity (graphics_draw_path corpus).
        assert_eq!(PathWinding::parse("EvenOdd"), None);
        assert_eq!(PathWinding::parse("evenodd"), None);
        assert_eq!(PathWinding::parse("NONZERO"), None);
        assert_eq!(PathWinding::EvenOdd.as_str(), "evenOdd");
        assert_eq!(PathWinding::NonZero.as_str(), "nonZero");

        assert_eq!(CapsStyle::parse_strict("none"), Some(CapsStyle::None));
        assert_eq!(CapsStyle::parse_strict("round"), Some(CapsStyle::Round));
        assert_eq!(CapsStyle::parse_strict("square"), Some(CapsStyle::Square));
        assert_eq!(CapsStyle::parse_strict("bogus"), None);
        // Lenient (lineStyle): unknown/missing => Round.
        assert_eq!(CapsStyle::parse_lenient(None), CapsStyle::Round);
        assert_eq!(CapsStyle::parse_lenient(Some("bogus")), CapsStyle::Round);
        assert_eq!(CapsStyle::parse_lenient(Some("none")), CapsStyle::None);

        assert_eq!(JointStyle::parse_strict("miter"), Some(JointStyle::Miter));
        assert_eq!(JointStyle::parse_strict("bevel"), Some(JointStyle::Bevel));
        assert_eq!(JointStyle::parse_strict("round"), Some(JointStyle::Round));
        assert_eq!(JointStyle::parse_lenient(None), JointStyle::Round);

        assert_eq!(
            LineScaleMode::parse_lenient("bogus"),
            LineScaleMode::Normal
        );
        assert_eq!(LineScaleMode::None.scale_bits(), (false, false));
        assert_eq!(LineScaleMode::Horizontal.scale_bits(), (true, false));
        assert_eq!(LineScaleMode::Vertical.scale_bits(), (false, true));
        assert_eq!(LineScaleMode::Normal.scale_bits(), (true, true));

        assert_eq!(TriangleCulling::parse("none"), Some(TriangleCulling::None));
        assert_eq!(
            TriangleCulling::parse("positive"),
            Some(TriangleCulling::Positive)
        );
        assert_eq!(
            TriangleCulling::parse("negative"),
            Some(TriangleCulling::Negative)
        );
        assert_eq!(TriangleCulling::parse("null"), None);

        assert_eq!(GradientType::parse("linear"), Some(GradientType::Linear));
        assert_eq!(GradientType::parse("radial"), Some(GradientType::Radial));
        assert_eq!(GradientType::parse("Linear"), None);
    }

    #[test]
    fn gradient_kind_selection() {
        assert_eq!(
            GradientFillKind::select(GradientType::Linear, 0.0),
            GradientFillKind::Linear
        );
        // LINEAR stays linear regardless of the focal point.
        assert_eq!(
            GradientFillKind::select(GradientType::Linear, 0.5),
            GradientFillKind::Linear
        );
        assert_eq!(
            GradientFillKind::select(GradientType::Radial, 0.0),
            GradientFillKind::Radial
        );
        // RADIAL with a non-zero focal point becomes focal.
        assert_eq!(
            GradientFillKind::select(GradientType::Radial, 0.25),
            GradientFillKind::Focal
        );
    }

    // -- number coercion --------------------------------------------------------

    #[test]
    fn as3_string_to_number_grammar() {
        assert_eq!(as3_string_to_number(""), 0.0);
        assert_eq!(as3_string_to_number("  "), 0.0);
        assert_eq!(as3_string_to_number("12"), 12.0);
        assert_eq!(as3_string_to_number(" 3.5 "), 3.5);
        assert_eq!(as3_string_to_number("-7"), -7.0);
        assert_eq!(as3_string_to_number("+2"), 2.0);
        assert_eq!(as3_string_to_number(".5"), 0.5);
        assert_eq!(as3_string_to_number("5."), 5.0);
        assert_eq!(as3_string_to_number("1e3"), 1000.0);
        assert_eq!(as3_string_to_number("1.5E-2"), 0.015);
        assert_eq!(as3_string_to_number("0x10"), 16.0);
        assert_eq!(as3_string_to_number("-0x10"), -16.0);
        assert_eq!(as3_string_to_number("0XFF"), 255.0);
        assert_eq!(as3_string_to_number("Infinity"), f64::INFINITY);
        assert_eq!(as3_string_to_number("-Infinity"), f64::NEG_INFINITY);
        assert!(as3_string_to_number("NaN").is_nan());
        assert!(as3_string_to_number("abc").is_nan());
        assert!(as3_string_to_number("12abc").is_nan());
        assert!(as3_string_to_number(".").is_nan());
        assert!(as3_string_to_number("0x").is_nan());
        assert!(as3_string_to_number("1e").is_nan());
        assert!(as3_string_to_number("--1").is_nan());
    }

    #[test]
    fn arg_coercions() {
        assert_eq!(GArg::Null.to_number(), 0.0);
        assert!(GArg::Undefined.to_number().is_nan());
        assert_eq!(GArg::Bool(true).to_number(), 1.0);
        assert_eq!(GArg::Bool(false).to_number(), 0.0);
        assert_eq!(str_("8").to_number(), 8.0);
        assert!(str_("x").to_number().is_nan());
        assert!(GArg::Other.to_number().is_nan());

        // u32: saturating float cast, then bit reinterpret.
        assert_eq!(num(-1.0).to_u32(), 0xFFFFFFFF);
        assert_eq!(num(3.7).to_u32(), 3);
        assert_eq!(num(f64::NAN).to_u32(), 0);
        assert_eq!(str_("4294967296").to_u32(), 0); // 2^32 saturates to i32::MAX... see below
        assert_eq!(GArg::Null.to_u32(), 0);

        // bool
        assert!(GArg::Number(1.0).to_bool());
        assert!(!GArg::Number(0.0).to_bool());
        assert!(!str_("false").to_bool());
        assert!(!str_("0").to_bool());
        assert!(str_("x").to_bool());
        assert!(!GArg::Null.to_bool());
        assert!(!GArg::Undefined.to_bool());
        assert!(GArg::Other.to_bool());

        // string
        assert_eq!(GArg::Null.to_string(), "null");
        assert_eq!(GArg::Undefined.to_string(), "undefined");
        assert_eq!(GArg::Bool(true).to_string(), "true");
        assert_eq!(num(1.0).to_string(), "1");
        assert_eq!(num(1.5).to_string(), "1.5");
        assert_eq!(GArg::Other.to_string(), "[object Object]");
    }

    #[test]
    fn arg_helpers_defaults() {
        assert_eq!(arg_number(&[], 0, 5.0), 5.0);
        assert_eq!(arg_number(&[num(2.0)], 0, 5.0), 2.0);
        assert_eq!(arg_u32(&[], 0), 0);
        assert!(arg_bool(&[], 0, true));
        assert_eq!(arg_string(&[], 0), "");
        assert_eq!(arg_string(&[GArg::Null], 0), "null");
        assert!(arg_optional(&[], 0).is_none());
        assert!(arg_optional(&[GArg::Null], 0).is_none());
        assert!(arg_optional(&[num(1.0)], 0).is_some());
    }

    // -- error messages -----------------------------------------------------------

    #[test]
    fn error_messages_match_corpus() {
        let e = GraphicsError::ArgumentError2004;
        assert_eq!(
            e.to_string(),
            "Error #2004: One of the parameters is invalid."
        );
        let e = GraphicsError::ParameterInvalid2008 { name: "winding" };
        assert_eq!(
            e.to_string(),
            "Error #2008: Parameter winding must be one of the accepted values."
        );
        let e = GraphicsError::NullParameter2007 { name: "bitmap" };
        assert_eq!(e.to_string(), "Error #2007: Parameter bitmap must be non-null.");
        assert_eq!(e.error_id(), 2007);
    }

    // -- GraphicsPath --------------------------------------------------------------

    #[test]
    fn graphics_path_constructor_validation() {
        // graphics_path corpus: invalid winding raises #2008 "winding".
        let e = GraphicsPath::new(None, None, "evenodd").unwrap_err();
        assert_eq!(
            e,
            GraphicsError::ParameterInvalid2008 { name: "winding" }
        );
        let p = GraphicsPath::new(None, None, "nonZero").unwrap();
        assert_eq!(p.winding, "nonZero");
        let p = GraphicsPath::new(None, None, "evenOdd").unwrap();
        assert_eq!(p.winding, "evenOdd");
    }

    #[test]
    fn graphics_path_builders_push_commands_and_data() {
        let mut p = GraphicsPath::new(None, None, "evenOdd").unwrap();
        assert!(p.commands.is_none() && p.data.is_none());
        p.move_to(1.0, 2.0);
        p.line_to(3.0, 4.0);
        p.curve_to(5.0, 6.0, 7.0, 8.0);
        p.cubic_curve_to(9.0, 10.0, 11.0, 12.0, 13.0, 14.0);
        p.wide_move_to(15.0, 16.0);
        p.wide_line_to(17.0, 18.0);
        assert_eq!(
            p.commands.unwrap(),
            vec![1, 2, 3, 6, 4, 5]
        );
        assert_eq!(
            p.data.unwrap(),
            vec![
                1.0, 2.0, 3.0, 4.0, 5.0, 6.0, 7.0, 8.0, //
                9.0, 10.0, 11.0, 12.0, 13.0, 14.0, //
                0.0, 0.0, 15.0, 16.0, // wide move: padding + point
                0.0, 0.0, 17.0, 18.0, // wide line
            ]
        );
    }

    #[test]
    fn graphics_triangle_path_validation() {
        let e = GraphicsTrianglePath::new(None, None, None, "bogus").unwrap_err();
        assert_eq!(
            e,
            GraphicsError::ParameterInvalid2008 { name: "culling" }
        );
        let t = GraphicsTrianglePath::new(None, None, None, "none").unwrap();
        assert_eq!(t.culling, "none");
        let t = GraphicsTrianglePath::new(Some(vec![0.0, 0.0, 1.0, 0.0, 0.0, 1.0]), None, None, "positive").unwrap();
        assert_eq!(t.vertices.unwrap().len(), 6);
    }

    #[test]
    fn graphics_stroke_validation_and_defaults() {
        // Invalid caps/joints/scaleMode raise #2008 with parameter names.
        let e = GraphicsStroke::new(1.0, false, "normal", "bogus", "round", 3.0, None).unwrap_err();
        assert_eq!(e, GraphicsError::ParameterInvalid2008 { name: "caps" });
        let e = GraphicsStroke::new(1.0, false, "normal", "none", "bogus", 3.0, None).unwrap_err();
        assert_eq!(e, GraphicsError::ParameterInvalid2008 { name: "joints" });
        let e = GraphicsStroke::new(1.0, false, "bogus", "none", "round", 3.0, None).unwrap_err();
        assert_eq!(e, GraphicsError::ParameterInvalid2008 { name: "scaleMode" });
        // Default constructor shape (thickness NaN, caps "none", joints
        // "round", miter 3, scale "normal").
        let s = GraphicsStroke::new(f64::NAN, false, "normal", "none", "round", 3.0, None).unwrap();
        assert!(s.thickness.is_nan());
        assert_eq!(s.caps, "none");
        // NaN thickness resolves to "no stroke".
        assert!(s.resolve().unwrap().is_none());
        let s2 = GraphicsStroke::new(-5.0, true, "vertical", "square", "miter", 7.0, None).unwrap();
        let st = s2.resolve().unwrap().unwrap();
        assert_eq!(st.thickness, 0.0); // clamped
        assert!(st.pixel_hinting);
        assert_eq!(st.scale_mode, LineScaleMode::Vertical);
        assert_eq!(st.caps, CapsStyle::Square);
        assert_eq!(st.joints, JointStyle::Miter);
        assert_eq!(st.miter_limit, 7.0);
    }

    #[test]
    fn gradient_records_defaults_and_clamps() {
        // graphics_gradients_nulls: null alphas/ratios => 1.0 + even spacing.
        let g = GraphicsGradientFill::new("linear", vec![0x000000, 0xFFFFFF], None, None, None, "pad", "rgb", 0.0);
        let records = g.build_records().unwrap();
        assert_eq!(records.len(), 2);
        assert_eq!(records[0].ratio, 0);
        assert_eq!(records[1].ratio, 255);
        assert_eq!(records[0].alpha, 1.0);
        // Even spacing for 3 stops: 0, 127, 255.
        let g = GraphicsGradientFill::new("radial", vec![1, 2, 3], None, None, None, "pad", "rgb", 0.0);
        let records = g.build_records().unwrap();
        assert_eq!(records[0].ratio, 0);
        assert_eq!(records[1].ratio, 127);
        assert_eq!(records[2].ratio, 255);
        // Single color: guarded (the reference would divide by zero).
        let g = GraphicsGradientFill::new("linear", vec![7], None, None, None, "pad", "rgb", 0.0);
        assert_eq!(g.build_records().unwrap()[0].ratio, 0);
        // Explicit ratios clamp to 0..=255; length = min of the arrays.
        let g = GraphicsGradientFill::new(
            "linear",
            vec![1, 2, 3, 4],
            Some(vec![0.5]),
            Some(vec![-5.0, 300.0]),
            None,
            "pad",
            "rgb",
            0.0,
        );
        let records = g.build_records().unwrap();
        assert_eq!(records.len(), 1);
        assert_eq!(records[0].ratio, 0); // -5 clamps to 0
        let g = GraphicsGradientFill::new(
            "linear",
            vec![1, 2],
            None,
            Some(vec![300.0, -1.0]),
            None,
            "pad",
            "rgb",
            0.0,
        );
        let records = g.build_records().unwrap();
        assert_eq!(records[0].ratio, 255);
        assert_eq!(records[1].ratio, 0);
        // Invalid type raises #2008 "type".
        let g = GraphicsGradientFill::new("bogus", vec![1], None, None, None, "pad", "rgb", 0.0);
        assert_eq!(
            g.build_records().unwrap_err(),
            GraphicsError::ParameterInvalid2008 { name: "type" }
        );
        // Alpha folding: (alpha * 255) as u8 saturating.
        assert_eq!(fold_alpha(1.0), 255);
        assert_eq!(fold_alpha(0.5), 127); // 127.5 truncates
        assert_eq!(fold_alpha(2.0), 255);
        assert_eq!(fold_alpha(-1.0), 0);
    }

    // -- beginFill / lineStyle -------------------------------------------------------

    #[test]
    fn begin_fill_basics_and_u32_max() {
        let mut g = Graphics::new();
        g.begin_fill(&[num(0xFF0000 as f64), num(0.5)]);
        match &g.fill {
            Some(GData::SolidFill(f)) => {
                assert_eq!(f.color, 0xFF0000);
                assert_eq!(f.alpha, 0.5);
            }
            other => panic!("unexpected fill: {:?}", other),
        }
        // Default alpha 1.0; missing color => 0.
        let mut g = Graphics::new();
        g.begin_fill(&[]);
        match &g.fill {
            Some(GData::SolidFill(f)) => {
                assert_eq!(f.color, 0);
                assert_eq!(f.alpha, 1.0);
            }
            other => panic!("unexpected fill: {:?}", other),
        }
        // u32::MAX means no fill (and only u32::MAX).
        let mut g = Graphics::new();
        g.begin_fill(&[num(-1.0)]); // -1 coerces to 0xFFFFFFFF
        assert!(g.fill.is_none());
        g.begin_fill(&[num(0xFFFFFFFEu64 as f64)]);
        assert!(g.fill.is_some());
        // String colors coerce.
        let mut g = Graphics::new();
        g.begin_fill(&[str_("255"), num(1.0)]);
        match &g.fill {
            Some(GData::SolidFill(f)) => assert_eq!(f.color, 255),
            other => panic!("unexpected fill: {:?}", other),
        }
        // endFill clears.
        g.end_fill();
        assert!(g.fill.is_none());
    }

    #[test]
    fn line_style_basics() {
        let mut g = Graphics::new();
        // Default thickness NaN => no stroke.
        g.line_style(&[]);
        assert!(g.stroke.is_none());
        // Explicit NaN clears an existing stroke.
        g.line_style(&[num(2.0), num(0x00FF00 as f64)]);
        assert!(g.stroke.is_some());
        g.line_style(&[num(f64::NAN)]);
        assert!(g.stroke.is_none());
        // Clamp + lenient enums.
        g.line_style(&[
            num(1000.0),
            num(0x990000 as f64),
            num(0.25),
            GArg::Bool(false),
            str_("bogus"),
            str_("square"),
            str_("miter"),
            num(10.0),
        ]);
        let s = g.stroke.as_ref().unwrap();
        assert_eq!(s.thickness, 255.0);
        assert_eq!(s.color, 0x990000);
        assert_eq!(s.alpha, 0.25);
        assert_eq!(s.scale_mode, LineScaleMode::Normal); // bogus => normal
        assert_eq!(s.caps, CapsStyle::Square);
        assert_eq!(s.joints, JointStyle::Miter);
        assert_eq!(s.miter_limit, 10.0);
        // Missing caps/joints => Round (lenient).
        let mut g = Graphics::new();
        g.line_style(&[num(1.0)]);
        let s = g.stroke.as_ref().unwrap();
        assert_eq!(s.caps, CapsStyle::Round);
        assert_eq!(s.joints, JointStyle::Round);
        assert_eq!(s.miter_limit, 3.0);
        // Negative thickness clamps to 0.
        g.line_style(&[num(-3.0)]);
        assert_eq!(g.stroke.as_ref().unwrap().thickness, 0.0);
    }

    #[test]
    fn begin_gradient_fill_validation() {
        let mut g = Graphics::new();
        // Invalid type => #2008 "type".
        let e = g
            .begin_gradient_fill(&[str_("bogus"), seq(&[0.0, 0xFFFFFF as f64])])
            .unwrap_err();
        assert_eq!(e, GraphicsError::ParameterInvalid2008 { name: "type" });
        // Missing colors => #2007 "colors".
        let e = g.begin_gradient_fill(&[str_("linear")]).unwrap_err();
        assert_eq!(e, GraphicsError::NullParameter2007 { name: "colors" });
        // Valid linear gradient.
        g.begin_gradient_fill(&[str_("linear"), seq(&[0x000000 as f64, 0xFFFFFF as f64])])
            .unwrap();
        match &g.fill {
            Some(GData::GradientFill(f)) => {
                assert_eq!(f.colors, vec![0x000000, 0xFFFFFF]);
                assert!(f.alphas.is_none() && f.ratios.is_none());
            }
            other => panic!("unexpected fill: {:?}", other),
        }
        // Radial with focal 0 => Radial kind selection is stored via the
        // struct fields; the kind helper is unit-tested above.
        g.begin_gradient_fill(&[
            str_("radial"),
            seq(&[1.0, 2.0, 3.0]),
            seq(&[1.0, 1.0, 1.0]),
            seq(&[0.0, 64.0, 192.0]),
            GArg::Matrix(Some(Matrix2D::identity())),
            str_("repeat"),
            str_("linearRGB"),
            num(0.0),
        ])
        .unwrap();
        match &g.fill {
            Some(GData::GradientFill(f)) => {
                assert_eq!(f.spread_method, "repeat");
                assert_eq!(f.interpolation_method, "linearRGB");
                let records = f.build_records().unwrap();
                assert_eq!(records[1].ratio, 64);
                assert_eq!(records[2].ratio, 192);
            }
            other => panic!("unexpected fill: {:?}", other),
        }
    }

    #[test]
    fn begin_bitmap_fill_requires_bitmap() {
        let mut g = Graphics::new();
        let e = g.begin_bitmap_fill(&[]).unwrap_err();
        assert_eq!(e, GraphicsError::NullParameter2007 { name: "bitmap" });
        let e = g.begin_bitmap_fill(&[GArg::Bitmap(None)]).unwrap_err();
        assert_eq!(e, GraphicsError::NullParameter2007 { name: "bitmap" });
        let bmp = BitmapDataRef {
            width: 10,
            height: 20,
        };
        g.begin_bitmap_fill(&[GArg::Bitmap(Some(bmp)), GArg::Null, GArg::Bool(false)])
            .unwrap();
        match &g.fill {
            Some(GData::BitmapFill(f)) => {
                assert_eq!(f.bitmap_data, Some(bmp));
                assert_eq!(f.matrix, None);
                assert!(!f.repeat); // explicit false
                assert!(!f.smooth);
            }
            other => panic!("unexpected fill: {:?}", other),
        }
        // Defaults: repeat true, smooth false, matrix identity-or-none.
        let mut g = Graphics::new();
        g.begin_bitmap_fill(&[GArg::Bitmap(Some(bmp))]).unwrap();
        match &g.fill {
            Some(GData::BitmapFill(f)) => {
                assert!(f.repeat);
                assert!(!f.smooth);
            }
            other => panic!("unexpected fill: {:?}", other),
        }
    }

    #[test]
    fn line_gradient_and_bitmap_style_need_a_stroke() {
        let mut g = Graphics::new();
        // No stroke => no-op (Drawing::set_line_fill_style semantics).
        g.line_gradient_style(&[str_("linear"), seq(&[1.0, 2.0])])
            .unwrap();
        assert!(g.stroke.is_none());
        // With a stroke => sets the stroke fill.
        g.line_style(&[num(2.0)]);
        g.line_gradient_style(&[str_("linear"), seq(&[1.0, 2.0])])
            .unwrap();
        assert!(matches!(g.stroke.as_ref().unwrap().fill, Some(GData::GradientFill(_))));
        let bmp = BitmapDataRef {
            width: 1,
            height: 1,
        };
        g.line_bitmap_style(&[GArg::Bitmap(Some(bmp))]).unwrap();
        assert!(matches!(g.stroke.as_ref().unwrap().fill, Some(GData::BitmapFill(_))));
        let e = g.line_bitmap_style(&[]).unwrap_err();
        assert_eq!(e, GraphicsError::NullParameter2007 { name: "bitmap" });
    }

    // -- direct commands ------------------------------------------------------------

    #[test]
    fn direct_command_recording() {
        let mut g = Graphics::new();
        g.move_to(&[num(10.0), num(100.0)]);
        g.line_to(&[num(120.0), num(50.0)]);
        g.curve_to(&[num(5.0), num(6.0), num(7.0), num(8.0)]);
        g.cubic_curve_to(&[num(1.0), num(2.0), num(3.0), num(4.0), num(5.0), num(6.0)]);
        assert_eq!(
            g.commands,
            vec![
                DrawCommand::MoveTo { x: 10.0, y: 100.0 },
                DrawCommand::LineTo { x: 120.0, y: 50.0 },
                DrawCommand::QuadraticCurveTo {
                    control_x: 5.0,
                    control_y: 6.0,
                    anchor_x: 7.0,
                    anchor_y: 8.0,
                },
                DrawCommand::CubicCurveTo {
                    control_a_x: 1.0,
                    control_a_y: 2.0,
                    control_b_x: 3.0,
                    control_b_y: 4.0,
                    anchor_x: 5.0,
                    anchor_y: 6.0,
                },
            ]
        );
        // Coercion: strings/bools/null.
        let mut g = Graphics::new();
        g.move_to(&[str_("3"), GArg::Bool(true)]);
        assert_eq!(g.commands[0], DrawCommand::MoveTo { x: 3.0, y: 1.0 });
    }

    #[test]
    fn draw_rect_command_sequence() {
        let mut g = Graphics::new();
        g.draw_rect(&[num(10.0), num(20.0), num(100.0), num(50.0)]);
        assert_eq!(
            g.commands,
            vec![
                DrawCommand::MoveTo { x: 10.0, y: 20.0 },
                DrawCommand::LineTo { x: 110.0, y: 20.0 },
                DrawCommand::LineTo { x: 110.0, y: 70.0 },
                DrawCommand::LineTo { x: 10.0, y: 70.0 },
                DrawCommand::LineTo { x: 10.0, y: 20.0 },
            ]
        );
        // Bounds are exact for rects.
        let b = g.bounds().unwrap();
        assert_eq!((b.min_x, b.min_y, b.max_x, b.max_y), (10.0, 20.0, 110.0, 70.0));
    }

    #[test]
    fn draw_circle_and_ellipse_geometry() {
        // drawCircle(x, y, r) == round rect (x-r, y-r, 2r, 2r) with r corners.
        let mut g1 = Graphics::new();
        g1.draw_circle(&[num(50.0), num(50.0), num(20.0)]);
        let mut g2 = Graphics::new();
        g2.draw_round_rect(&[num(30.0), num(30.0), num(40.0), num(40.0), num(40.0), num(40.0)]);
        assert_eq!(g1.commands, g2.commands);
        // 13 commands: 1 MoveTo + 8 curves + 4 lines.
        assert_eq!(g1.commands.len(), 13);
        // Control-hull bounds contain the true circle bounds (x-r..x+r).
        let b = g1.bounds().unwrap();
        assert!(b.min_x <= 30.0 + 1e-9 && b.max_x >= 70.0 - 1e-9);
        assert!(b.min_y <= 30.0 + 1e-9 && b.max_y >= 70.0 - 1e-9);
        // Flattened bounds approach the true circle bounds.
        let fb = g1.flatten_bounds(64).unwrap();
        assert!((fb.min_x - 30.0).abs() < 0.05);
        assert!((fb.max_x - 70.0).abs() < 0.05);
        assert!((fb.min_y - 30.0).abs() < 0.05);
        assert!((fb.max_y - 70.0).abs() < 0.05);

        // drawEllipse == round rect with matching radii (drawRoundRect halves
        // the ellipse args, so radii 20/10 need ellipse args 40/20).
        let mut g3 = Graphics::new();
        g3.draw_ellipse(&[num(0.0), num(0.0), num(40.0), num(20.0)]);
        let mut g4 = Graphics::new();
        g4.draw_round_rect(&[num(0.0), num(0.0), num(40.0), num(20.0), num(40.0), num(20.0)]);
        assert_eq!(g3.commands, g4.commands);
    }

    #[test]
    fn draw_round_rect_defaults_and_clamping() {
        // ellipseHeight NaN => ellipseWidth.
        let mut g1 = Graphics::new();
        g1.draw_round_rect(&[num(0.0), num(0.0), num(100.0), num(100.0), num(20.0)]);
        let mut g2 = Graphics::new();
        g2.draw_round_rect(&[num(0.0), num(0.0), num(100.0), num(100.0), num(20.0), num(20.0)]);
        assert_eq!(g1.commands, g2.commands);
        // Radii clamp to half the rect size: 200 on a 100-wide rect behaves
        // like 100 (w/2 per corner... internal clamp is min(r, w/2) = 50).
        let mut g3 = Graphics::new();
        g3.draw_round_rect(&[num(0.0), num(0.0), num(100.0), num(100.0), num(200.0)]);
        let mut g4 = Graphics::new();
        g4.draw_round_rect(&[num(0.0), num(0.0), num(100.0), num(100.0), num(100.0)]);
        assert_eq!(g3.commands, g4.commands);
        // Degenerate (zero-size) rect still produces the 13-command shape.
        let mut g = Graphics::new();
        g.draw_round_rect(&[num(5.0), num(5.0), num(0.0), num(0.0), num(0.0)]);
        assert_eq!(g.commands.len(), 13);
    }

    #[test]
    fn draw_round_rect_complex_per_corner() {
        // Different corner radii => different geometry from uniform.
        let mut g = Graphics::new();
        g.draw_round_rect_complex(&[
            num(0.0), num(0.0), num(100.0), num(100.0), //
            num(10.0), num(20.0), num(30.0), num(40.0),
        ]);
        assert_eq!(g.commands.len(), 13);
        let b = g.bounds().unwrap();
        assert!(b.min_x >= -1e-9 && b.max_x <= 100.0 + 1e-9);
        // All-zero corners == plain rect corners (lines only, no curves
        // deviation: the curve control points collapse onto the anchors).
        let mut g2 = Graphics::new();
        g2.draw_round_rect_complex(&[num(0.0), num(0.0), num(100.0), num(100.0), num(0.0), num(0.0), num(0.0), num(0.0)]);
        let b2 = g2.bounds().unwrap();
        assert_eq!((b2.min_x, b2.min_y, b2.max_x, b2.max_y), (0.0, 0.0, 100.0, 100.0));
    }

    // -- drawPath (graphics_draw_path corpus) -------------------------------------------

    #[test]
    fn draw_path_corpus_errors() {
        let mut g = Graphics::new();
        // Odd data => #2004.
        let e = g
            .draw_path(&[iseq(&[1]), seq(&[0.0, 0.0, 1.0])])
            .unwrap_err();
        assert_eq!(e, GraphicsError::ArgumentError2004);
        // Superfluous odd data still fails (parity checked up front).
        let e = g
            .draw_path(&[iseq(&[1]), seq(&[0.0, 0.0, 1.0, 2.0, 3.0])])
            .unwrap_err();
        assert_eq!(e, GraphicsError::ArgumentError2004);
        // Empty commands + odd data => OK (Flash ignores commands when data
        // can't be consumed; empty commands short-circuit).
        let mut g = Graphics::new();
        g.draw_path(&[iseq(&[]), seq(&[1.0, 2.0, 3.0])]).unwrap();
        assert!(g.commands.is_empty());
        // Non-empty commands + empty data => OK (first read fails, stop).
        let mut g = Graphics::new();
        g.draw_path(&[iseq(&[2, 2, 100]), seq(&[])]).unwrap();
        assert!(g.commands.is_empty());
        // Unknown command stops processing silently.
        let mut g = Graphics::new();
        g.draw_path(&[iseq(&[1, 99, 2]), seq(&[0.0, 0.0, 5.0, 5.0])])
            .unwrap();
        assert_eq!(g.commands.len(), 1); // only the MOVE_TO landed
        // Invalid winding => #2008 "winding" (case sensitive).
        let e = g
            .draw_path(&[iseq(&[1]), seq(&[0.0, 0.0]), str_("EvenOdd")])
            .unwrap_err();
        assert_eq!(e, GraphicsError::ParameterInvalid2008 { name: "winding" });
        let e = g
            .draw_path(&[iseq(&[1]), seq(&[0.0, 0.0]), str_("evenodd")])
            .unwrap_err();
        assert_eq!(e, GraphicsError::ParameterInvalid2008 { name: "winding" });
        // Valid winding works; missing winding defaults to evenOdd.
        let mut g = Graphics::new();
        g.draw_path(&[iseq(&[1]), seq(&[1.0, 2.0]), str_("nonZero")])
            .unwrap();
        assert_eq!(g.commands.len(), 1);
        let mut g = Graphics::new();
        g.draw_path(&[iseq(&[1]), seq(&[1.0, 2.0])]).unwrap();
        assert_eq!(g.commands.len(), 1);
    }

    #[test]
    fn draw_path_command_semantics() {
        // Full command coverage: no-op, move, line, curve, wide move/line,
        // cubic; wide commands skip their two padding values.
        let mut g = Graphics::new();
        let commands = iseq(&[
            graphics_path_command::NO_OP,          // 0
            graphics_path_command::MOVE_TO,        // 1 -> (0,0)
            graphics_path_command::LINE_TO,        // 2 -> (10,0)
            graphics_path_command::CURVE_TO,       // 3 -> ctrl (10,10), anchor (20,0)
            graphics_path_command::WIDE_MOVE_TO,   // 4 -> skip 2, (30,0)
            graphics_path_command::WIDE_LINE_TO,   // 5 -> skip 2, (40,0)
            graphics_path_command::CUBIC_CURVE_TO, // 6 -> ctrls, anchor (60,0)
        ]);
        let data = seq(&[
            0.0, 0.0, // move
            10.0, 0.0, // line
            10.0, 10.0, 20.0, 0.0, // curve: control + anchor
            99.0, 99.0, 30.0, 0.0, // wide move: padding + point
            99.0, 99.0, 40.0, 0.0, // wide line: padding + point
            50.0, -10.0, 55.0, -10.0, 60.0, 0.0, // cubic
        ]);
        g.draw_path(&[commands, data]).unwrap();
        assert_eq!(
            g.commands,
            vec![
                DrawCommand::MoveTo { x: 0.0, y: 0.0 },
                DrawCommand::LineTo { x: 10.0, y: 0.0 },
                DrawCommand::QuadraticCurveTo {
                    control_x: 10.0,
                    control_y: 10.0,
                    anchor_x: 20.0,
                    anchor_y: 0.0,
                },
                DrawCommand::MoveTo { x: 30.0, y: 0.0 },
                DrawCommand::LineTo { x: 40.0, y: 0.0 },
                DrawCommand::CubicCurveTo {
                    control_a_x: 50.0,
                    control_a_y: -10.0,
                    control_b_x: 55.0,
                    control_b_y: -10.0,
                    anchor_x: 60.0,
                    anchor_y: 0.0,
                },
            ]
        );
        // Fill rule is reset after processing.
        assert!(g.fill_rule.is_none());
    }

    #[test]
    fn draw_path_data_exhaustion_stops() {
        // Curve needing 4 values but only 2 available => stops, no error
        // (the data length is even, so the parity check passes).
        let mut g = Graphics::new();
        g.draw_path(&[iseq(&[3]), seq(&[1.0, 2.0])]).unwrap();
        assert!(g.commands.is_empty());
        // Move then a curve missing its anchor: move lands, curve stops.
        let mut g = Graphics::new();
        g.draw_path(&[iseq(&[1, 3]), seq(&[0.0, 0.0, 1.0, 2.0])]).unwrap();
        assert_eq!(g.commands.len(), 1);
    }

    // -- drawTriangles (graphics_draw_triangles corpus) -----------------------------------

    #[test]
    fn draw_triangles_validation_matrix() {
        let ok = |v: &[f64], idx: Option<&[i32]>| -> bool {
            let mut g = Graphics::new();
            let mut args = vec![seq(v)];
            if let Some(idx) = idx {
                args.push(iseq(idx));
            }
            g.draw_triangles(&args).is_ok()
        };
        // No indices: 0 OK; 1,3,5 fail (odd); 2,4 fail (not triples).
        assert!(ok(&[], None));
        assert!(!ok(&[1.0], None));
        assert!(!ok(&[1.0, 2.0], None));
        assert!(!ok(&[1.0, 2.0, 3.0], None));
        assert!(!ok(&[1.0, 2.0, 3.0, 4.0], None));
        assert!(!ok(&[1.0, 2.0, 3.0, 4.0, 5.0], None));
        assert!(ok(&[1.0, 2.0, 3.0, 4.0, 5.0, 6.0], None));
        // With indices: 0 coords OK; odd fails; 2/4/6 OK.
        assert!(ok(&[], Some(&[0, 1, 2])));
        assert!(!ok(&[1.0], Some(&[0, 1, 2])));
        assert!(ok(&[0.0, 0.0], Some(&[0, 0, 0]))); // indices all OOB -> dropped
        assert!(!ok(&[1.0, 2.0, 3.0], Some(&[0, 1, 2])));
        assert!(ok(&[0.0, 0.0, 1.0, 0.0], Some(&[0, 1, 0])));
        assert!(!ok(&[1.0, 2.0, 3.0, 4.0, 5.0], Some(&[0, 1, 2])));
        assert!(ok(&[0.0, 0.0, 1.0, 0.0, 0.0, 1.0], Some(&[0, 1, 2])));
        // Indices must be triples.
        assert!(!ok(&[0.0, 0.0, 1.0, 0.0, 0.0, 1.0], Some(&[0])));
        assert!(!ok(&[0.0, 0.0, 1.0, 0.0, 0.0, 1.0], Some(&[0, 1, 2, 0])));
        assert!(!ok(&[0.0, 0.0, 1.0, 0.0, 0.0, 1.0], Some(&[0, 1, 2, 0, 1, 2, 0])));
        // Empty indices => no triangles, no error.
        assert!(ok(&[0.0, 0.0, 1.0, 0.0, 0.0, 1.0], Some(&[])));
    }

    #[test]
    fn draw_triangles_culling_and_commands() {
        // Two triangles: (0,0),(10,0),(10,10) and (0,0),(0,10),(10,10).
        let verts = [0.0, 0.0, 10.0, 0.0, 10.0, 10.0, 0.0, 0.0, 0.0, 10.0, 10.0, 10.0];
        // Orientations: first = +100 (positive), second = -100 (negative).
        let mut g = Graphics::new();
        g.draw_triangles(&[seq(&verts)]).unwrap();
        assert_eq!(g.commands.len(), 8); // 2 triangles x 4 commands
        // "positive" culls orientation >= 0 => keeps the second triangle.
        let mut g = Graphics::new();
        g.draw_triangles(&[seq(&verts), GArg::Null, GArg::Null, str_("positive")])
            .unwrap();
        assert_eq!(g.commands.len(), 4);
        // "negative" culls orientation <= 0 => keeps the first triangle.
        let mut g = Graphics::new();
        g.draw_triangles(&[seq(&verts), GArg::Null, GArg::Null, str_("negative")])
            .unwrap();
        assert_eq!(g.commands.len(), 4);
        // Unknown / null culling => #2004.
        let mut g = Graphics::new();
        assert_eq!(
            g.draw_triangles(&[seq(&verts), GArg::Null, GArg::Null, str_("bogus")])
                .unwrap_err(),
            GraphicsError::ArgumentError2004
        );
        let mut g = Graphics::new();
        assert_eq!(
            g.draw_triangles(&[seq(&verts), GArg::Null, GArg::Null, GArg::Null])
                .unwrap_err(),
            GraphicsError::ArgumentError2004
        );
        // Missing culling defaults to "none".
        let mut g = Graphics::new();
        g.draw_triangles(&[seq(&verts)]).unwrap();
        assert_eq!(g.commands.len(), 8);
    }

    #[test]
    fn draw_triangles_index_semantics() {
        // Indexed: 4 vertices, 2 triangles.
        let mut g = Graphics::new();
        g.draw_triangles(&[
            seq(&[0.0, 0.0, 0.0, 10.0, 10.0, 0.0, 10.0, 10.0]),
            iseq(&[0, 2, 3, 0, 1, 3]),
        ])
        .unwrap();
        assert_eq!(g.commands.len(), 8);
        assert_eq!(
            g.commands[0],
            DrawCommand::MoveTo { x: 0.0, y: 0.0 }
        );
        assert_eq!(
            g.commands[1],
            DrawCommand::LineTo { x: 10.0, y: 0.0 }
        );
        assert_eq!(
            g.commands[2],
            DrawCommand::LineTo { x: 10.0, y: 10.0 }
        );
        assert_eq!(
            g.commands[3],
            DrawCommand::LineTo { x: 0.0, y: 0.0 }
        );
        // Out-of-bounds index: Flash stops at the first bad triple.
        let mut g = Graphics::new();
        g.draw_triangles(&[
            seq(&[0.0, 0.0, 1.0, 0.0, 0.0, 1.0]),
            iseq(&[0, 1, 2, 0, 1, 9]),
        ])
        .unwrap();
        assert_eq!(g.commands.len(), 4); // only the first triangle
        // Negative indices count as out of bounds.
        let mut g = Graphics::new();
        g.draw_triangles(&[
            seq(&[0.0, 0.0, 1.0, 0.0, 0.0, 1.0]),
            iseq(&[-1, 1, 2]),
        ])
        .unwrap();
        assert!(g.commands.is_empty());
    }

    // -- drawGraphicsData ---------------------------------------------------------------

    #[test]
    fn draw_graphics_data_dispatch() {
        let bmp = BitmapDataRef {
            width: 4,
            height: 4,
        };
        let mut g = Graphics::new();
        g.draw_graphics_data(&[GArg::Seq(vec![
            data(GData::SolidFill(GraphicsSolidFill::new(0x123456, 0.75))),
        ])])
        .unwrap();
        match &g.fill {
            Some(GData::SolidFill(f)) => {
                assert_eq!(f.color, 0x123456);
                assert_eq!(f.alpha, 0.75);
            }
            other => panic!("unexpected: {:?}", other),
        }
        // Top-level solid fill with u32::MAX => no fill.
        let mut g = Graphics::new();
        g.begin_fill(&[num(0x00FF00 as f64)]);
        g.draw_graphics_data(&[GArg::Seq(vec![
            data(GData::SolidFill(GraphicsSolidFill::new(u32::MAX, 1.0))),
        ])])
        .unwrap();
        assert!(g.fill.is_none());
        // EndFill clears.
        let mut g = Graphics::new();
        g.begin_fill(&[num(1.0)]);
        g.draw_graphics_data(&[GArg::Seq(vec![data(GData::EndFill(GraphicsEndFill))])])
            .unwrap();
        assert!(g.fill.is_none());
        // Gradient fill validates type at draw time.
        let mut g = Graphics::new();
        let bad = GraphicsGradientFill::new("bogus", vec![1], None, None, None, "pad", "rgb", 0.0);
        assert_eq!(
            g.draw_graphics_data(&[GArg::Seq(vec![data(GData::GradientFill(bad))])])
                .unwrap_err(),
            GraphicsError::ParameterInvalid2008 { name: "type" }
        );
        // Bitmap fill with null bitmap => #2007 "bitmap".
        let mut g = Graphics::new();
        let nullbmp = GraphicsBitmapFill::new(None, None, true, false);
        assert_eq!(
            g.draw_graphics_data(&[GArg::Seq(vec![data(GData::BitmapFill(nullbmp))])])
                .unwrap_err(),
            GraphicsError::NullParameter2007 { name: "bitmap" }
        );
        // A valid bitmap fill sets the fill.
        let mut g = Graphics::new();
        let okbmp = GraphicsBitmapFill::new(Some(bmp), None, true, false);
        g.draw_graphics_data(&[GArg::Seq(vec![data(GData::BitmapFill(okbmp))])])
            .unwrap();
        assert!(matches!(g.fill, Some(GData::BitmapFill(_))));
        // Non-Data elements are skipped; non-Seq argument is a no-op.
        let mut g = Graphics::new();
        g.draw_graphics_data(&[GArg::Seq(vec![GArg::Other, GArg::Number(1.0)])])
            .unwrap();
        assert!(g.fill.is_none());
        g.draw_graphics_data(&[GArg::Other]).unwrap();
    }

    #[test]
    fn draw_graphics_data_path_and_triangle() {
        // A GraphicsPath with odd data inside drawGraphicsData => #2004
        // (graphics_bad_direct_commands corpus).
        let path = GraphicsPath::new(
            Some(vec![graphics_path_command::MOVE_TO]),
            Some(vec![1.0, 2.0, 3.0]),
            "evenOdd",
        )
        .unwrap();
        let mut g = Graphics::new();
        assert_eq!(
            g.draw_graphics_data(&[GArg::Seq(vec![data(GData::Path(path))])])
                .unwrap_err(),
            GraphicsError::ArgumentError2004
        );
        // Empty data + non-empty commands => OK (Flash ignores).
        let path = GraphicsPath::new(
            Some(vec![graphics_path_command::MOVE_TO]),
            Some(vec![]),
            "evenOdd",
        )
        .unwrap();
        let mut g = Graphics::new();
        g.draw_graphics_data(&[GArg::Seq(vec![data(GData::Path(path))])])
            .unwrap();
        assert!(g.commands.is_empty());
        // A normal path draws.
        let mut path = GraphicsPath::new(None, None, "nonZero").unwrap();
        path.move_to(1.0, 2.0);
        path.line_to(3.0, 4.0);
        let mut g = Graphics::new();
        g.draw_graphics_data(&[GArg::Seq(vec![data(GData::Path(path))])])
            .unwrap();
        assert_eq!(g.commands.len(), 2);
        // TrianglePath draws with its culling.
        let tri = GraphicsTrianglePath::new(
            Some(vec![0.0, 0.0, 10.0, 0.0, 0.0, 10.0]),
            None,
            None,
            "none",
        )
        .unwrap();
        let mut g = Graphics::new();
        g.draw_graphics_data(&[GArg::Seq(vec![data(GData::TrianglePath(tri))])])
            .unwrap();
        assert_eq!(g.commands.len(), 4);
    }

    #[test]
    fn draw_graphics_data_stroke() {
        // Stroke with NaN thickness clears the stroke.
        let mut g = Graphics::new();
        g.line_style(&[num(3.0)]);
        let stroke = GraphicsStroke::new(f64::NAN, false, "normal", "none", "round", 3.0, None)
            .unwrap();
        g.draw_graphics_data(&[GArg::Seq(vec![data(GData::Stroke(stroke))])])
            .unwrap();
        assert!(g.stroke.is_none());
        // Stroke with a solid fill inside: u32::MAX is NOT special-cased.
        let mut g = Graphics::new();
        let fill = GData::SolidFill(GraphicsSolidFill::new(u32::MAX, 1.0));
        let stroke =
            GraphicsStroke::new(2.0, false, "normal", "square", "bevel", 3.0, Some(Box::new(fill))).unwrap();
        g.draw_graphics_data(&[GArg::Seq(vec![data(GData::Stroke(stroke))])])
            .unwrap();
        let s = g.stroke.as_ref().unwrap();
        assert_eq!(s.thickness, 2.0);
        assert_eq!(s.caps, CapsStyle::Square);
        assert_eq!(s.joints, JointStyle::Bevel);
        assert!(matches!(s.fill, Some(GData::SolidFill(_))));
        // Stroke with EndFill inside => no stroke fill.
        let mut g = Graphics::new();
        let stroke = GraphicsStroke::new(
            2.0,
            false,
            "normal",
            "none",
            "round",
            3.0,
            Some(Box::new(GData::EndFill(GraphicsEndFill))),
        )
        .unwrap();
        g.draw_graphics_data(&[GArg::Seq(vec![data(GData::Stroke(stroke))])])
            .unwrap();
        assert!(g.stroke.as_ref().unwrap().fill.is_none());
        // Stroke with gradient fill validates type at draw time.
        let mut g = Graphics::new();
        let bad = GraphicsGradientFill::new("bogus", vec![1], None, None, None, "pad", "rgb", 0.0);
        let stroke = GraphicsStroke::new(
            2.0,
            false,
            "normal",
            "none",
            "round",
            3.0,
            Some(Box::new(GData::GradientFill(bad))),
        )
        .unwrap();
        assert_eq!(
            g.draw_graphics_data(&[GArg::Seq(vec![data(GData::Stroke(stroke))])])
                .unwrap_err(),
            GraphicsError::ParameterInvalid2008 { name: "type" }
        );
    }

    // -- clear / copyFrom / readGraphicsData ---------------------------------------------

    #[test]
    fn clear_and_copy_from() {
        let mut g = Graphics::new();
        g.begin_fill(&[num(0xFF0000 as f64)]);
        g.line_style(&[num(2.0)]);
        g.draw_rect(&[num(0.0), num(0.0), num(10.0), num(10.0)]);
        let mut h = Graphics::new();
        h.copy_from(&g);
        assert_eq!(h.commands, g.commands);
        assert!(h.fill.is_some() && h.stroke.is_some());
        h.clear();
        assert!(h.commands.is_empty() && h.fill.is_none() && h.stroke.is_none());
        // clear() on the original leaves it intact.
        assert!(!g.commands.is_empty());
        // readGraphicsData is an empty stub.
        assert!(g.read_graphics_data().is_empty());
    }

    // -- geometry --------------------------------------------------------------------------

    #[test]
    fn flatten_quadratic_midpoint() {
        // Quadratic (0,0) ctrl (0,10) anchor (10,0), 2 segments: the t=0.5
        // point is 0.25*p0 + 0.5*c + 0.25*p1 = (2.5, 5).
        let mut g = Graphics::new();
        g.move_to(&[num(0.0), num(0.0)]);
        g.curve_to(&[num(0.0), num(10.0), num(10.0), num(0.0)]);
        let lines = g.flatten(2);
        assert_eq!(lines.len(), 1);
        assert_eq!(lines[0].len(), 3); // start + 2 subdivisions
        assert_eq!(lines[0][1], (2.5, 5.0));
        assert_eq!(lines[0][2], (10.0, 0.0));
    }

    #[test]
    fn flatten_cubic_and_subpaths() {
        let mut g = Graphics::new();
        g.move_to(&[num(0.0), num(0.0)]);
        g.cubic_curve_to(&[num(0.0), num(10.0), num(10.0), num(10.0), num(10.0), num(0.0)]);
        g.move_to(&[num(50.0), num(50.0)]);
        g.line_to(&[num(60.0), num(60.0)]);
        let lines = g.flatten(2);
        assert_eq!(lines.len(), 2);
        assert_eq!(lines[0].len(), 3); // start + 2 subdivisions
        // Cubic point at t=0.5: (0.125*0 + 0.375*0 + 0.375*10 + 0.125*10,
        //                        0.125*0 + 0.375*10 + 0.375*10 + 0.125*0) = (5, 7.5)
        assert_eq!(lines[0][1], (5.0, 7.5));
        assert_eq!(lines[0][2], (10.0, 0.0));
        assert_eq!(lines[1], vec![(50.0, 50.0), (60.0, 60.0)]);
    }

    #[test]
    fn bounds_ignore_nan_and_empty() {
        let g = Graphics::new();
        assert!(g.bounds().is_none());
        assert!(g.flatten_bounds(4).is_none());
        let mut g = Graphics::new();
        g.move_to(&[num(f64::NAN), num(0.0)]);
        assert!(g.bounds().is_none());
        g.move_to(&[num(1.0), num(2.0)]);
        g.line_to(&[num(f64::NAN), num(f64::NAN)]);
        let b = g.bounds().unwrap();
        assert_eq!((b.min_x, b.min_y, b.max_x, b.max_y), (1.0, 2.0, 1.0, 2.0));
    }

    #[test]
    fn bounds_of_drawn_rect_via_path() {
        // drawPath-driven geometry feeds bounds too.
        let mut g = Graphics::new();
        g.draw_path(&[
            iseq(&[1, 2, 2]),
            seq(&[0.0, 0.0, 100.0, 50.0, 0.0, 70.0]),
        ])
        .unwrap();
        let b = g.bounds().unwrap();
        assert_eq!((b.min_x, b.min_y, b.max_x, b.max_y), (0.0, 0.0, 100.0, 70.0));
    }
}