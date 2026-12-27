#[cfg(test)]
mod tests {
    use super::*;

    fn bd(w: u32, h: u32) -> BitmapData {
        BitmapData::new(w, h, true, 0).unwrap()
    }

    #[test]
    fn constructor_defaults_and_validation() {
        let data = BitmapData::new(5, 6, true, 0).unwrap();
        assert_eq!(data.width().unwrap(), 5);
        assert_eq!(data.height().unwrap(), 6);
        assert!(data.transparent().unwrap());
        assert_eq!(data.rect().unwrap(), Rect::new(0.0, 0.0, 5.0, 6.0));
        let zero = BitmapData::new(0, 0, true, 0).unwrap();
        assert_eq!((zero.width().unwrap(), zero.height().unwrap()), (0, 0));
        assert!(zero.pixels.is_empty());
        let zero_width = BitmapData::new(0, 6, true, 0).unwrap();
        assert_eq!((zero_width.width().unwrap(), zero_width.height().unwrap()), (0, 6));
        assert!(zero_width.pixels.is_empty());
        assert!(BitmapData::new(8193, 6, true, 0).is_err());
        assert!(BitmapData::new(8192, 8192, true, 0).is_ok());
        let opaque = BitmapData::new(2, 2, false, 0x00FF_00FF).unwrap();
        assert_eq!(opaque.get_pixel32(0, 0).unwrap(), 0xFF_FF00_FF);
    }

    #[test]
    fn coercion_truncates_toward_zero_before_wrapping() {
        assert_eq!(to_u32(-1.5), 0xFFFF_FFFF);
        assert_eq!(to_i32(-1.5), -1);
        assert_eq!(to_u32(-1.9), 0xFFFF_FFFF);
        assert_eq!(to_u32(1.9), 1);
        assert_eq!(to_i32(4294967296.0 + 1_193_046.0), 0x123456);
        assert_eq!(to_u32(f64::NAN), 0);
        assert_eq!(to_u32(f64::INFINITY), 0);
    }

    #[test]
    fn pixel_get_set_and_bounds() {
        let mut data = bd(4, 4);
        data.set_pixel32(1, 2, 0x80FF_0080).unwrap();
        // Flash's exact inverse table has a one-unit rounding distinction
        // for this premultiplied color.
        assert_eq!(data.get_pixel32(1, 2).unwrap(), 0x80FF_007F);
        assert_eq!(data.get_pixel(1, 2).unwrap(), 0x00FF_007F);
        // setPixel preserves alpha.
        data.set_pixel(1, 2, 0x0011_2233).unwrap();
        assert_eq!(data.get_pixel32(1, 2).unwrap(), 0x8012_2234);
        // Out of bounds reads return 0, writes are ignored.
        assert_eq!(data.get_pixel32(99, 99).unwrap(), 0);
        assert!(data.set_pixel32(99, 99, 0xFFFFFFFF).is_ok());
        // Opaque bitmaps force alpha 0xFF.
        let mut opaque = BitmapData::new(2, 2, false, 0).unwrap();
        opaque.set_pixel32(0, 0, 0x0011_2233).unwrap();
        assert_eq!(opaque.get_pixel32(0, 0).unwrap(), 0xFF11_2233);
    }

    #[test]
    fn fill_rect_and_scroll() {
        let mut data = bd(4, 2);
        data.fill_rect(&Rect::new(1.0, 0.0, 2.0, 2.0), 0xFF00_FF00).unwrap();
        assert_eq!(data.get_pixel32(0, 0).unwrap(), 0);
        assert_eq!(data.get_pixel32(1, 0).unwrap(), 0xFF00_FF00);
        assert_eq!(data.get_pixel32(3, 1).unwrap(), 0);
        data.scroll(1, 0).unwrap();
        assert_eq!(data.get_pixel32(2, 0).unwrap(), 0xFF00_FF00);
        // Wrap-around: new(0) takes old(3), which was empty.
        assert_eq!(data.get_pixel32(0, 0).unwrap(), 0);
    }

    #[test]
    fn pixels_argb_roundtrip_and_vector() {
        let mut data = bd(2, 1);
        data.set_pixel32(0, 0, 0xFF11_2233).unwrap();
        data.set_pixel32(1, 0, 0xFFAA_BBCC).unwrap();
        let mut bytes = Vec::new();
        data.get_pixels(&Rect::new(0.0, 0.0, 2.0, 1.0), &mut bytes).unwrap();
        assert_eq!(bytes, vec![0xFF, 0x11, 0x22, 0x33, 0xFF, 0xAA, 0xBB, 0xCC]);
        let mut other = bd(2, 1);
        other.set_pixels(&Rect::new(0.0, 0.0, 2.0, 1.0), &bytes).unwrap();
        assert_eq!(other.get_pixel32(0, 0).unwrap(), 0xFF11_2233);
        assert_eq!(other.get_pixel32(1, 0).unwrap(), 0xFFAA_BBCC);
        assert_eq!(
            data.get_vector(&Rect::new(0.0, 0.0, 2.0, 1.0)).unwrap(),
            vec![0xFF11_2233, 0xFFAA_BBCC]
        );
        let mut third = bd(2, 1);
        third.set_vector(&Rect::new(0.0, 0.0, 2.0, 1.0), &[0xFF00_0000, 0xFF00_00FF]).unwrap();
        assert_eq!(third.get_pixel32(1, 0).unwrap(), 0xFF00_00FF);
        let before = third.pixels.clone();
        assert!(matches!(
            third.set_vector(&Rect::new(0.0, 0.0, 2.0, 1.0), &[0xFF00_0000]),
            Err(BitmapDataError::IndexOutOfBounds)
        ));
        assert_eq!(third.pixels, before);
        assert_eq!(
            BitmapDataError::IndexOutOfBounds.to_string(),
            "Error #2006: The supplied index is out of bounds."
        );
    }

    #[test]
    fn copy_pixels_plain_and_alpha_blend() {
        let mut source = bd(2, 2);
        source.fill_rect(&Rect::new(0.0, 0.0, 2.0, 2.0), 0xFF11_2233).unwrap();
        let mut dest = bd(4, 4);
        dest.fill_rect(&Rect::new(0.0, 0.0, 4.0, 4.0), 0xFF00_0000).unwrap();
        dest.copy_pixels(
            &source,
            &Rect::new(0.0, 0.0, 2.0, 2.0),
            &Point::new(1.0, 1.0),
            None,
            None,
            false,
        )
        .unwrap();
        assert_eq!(dest.get_pixel32(1, 1).unwrap(), 0xFF11_2233);
        assert_eq!(dest.get_pixel32(0, 0).unwrap(), 0xFF00_0000);

        // A transparent source over an opaque destination uses premultiplied
        // source-over and leaves the destination alpha opaque.
        let mut translucent = bd(1, 1);
        translucent.set_pixel32(0, 0, 0x80FF_0000).unwrap();
        let mut opaque = BitmapData::new(1, 1, false, 0xFF00_0000).unwrap();
        opaque
            .copy_pixels(
                &translucent,
                &Rect::new(0.0, 0.0, 1.0, 1.0),
                &Point::new(0.0, 0.0),
                None,
                None,
                false,
            )
            .unwrap();
        assert_eq!(opaque.get_pixel32(0, 0).unwrap() >> 24, 0xFF);
    }

    #[test]
    fn copy_channel_single() {
        let mut source = bd(2, 1);
        source.set_pixel32(0, 0, 0xFF11_2233).unwrap();
        source.set_pixel32(1, 0, 0xFF44_5566).unwrap();
        let mut dest = BitmapData::new(2, 1, false, 0xFF00_0000).unwrap();
        dest.copy_channel(
            &source,
            &Rect::new(0.0, 0.0, 2.0, 1.0),
            &Point::new(0.0, 0.0),
            BitmapDataChannel::RED,
            BitmapDataChannel::BLUE,
        )
        .unwrap();
        assert_eq!(dest.get_pixel32(0, 0).unwrap(), 0xFF00_0011);
        assert_eq!(dest.get_pixel32(1, 0).unwrap(), 0xFF00_0044);
        assert!(dest.copy_channel(&source, &Rect::new(0.0, 0.0, 1.0, 1.0), &Point::new(0.0, 0.0), 3, BitmapDataChannel::RED).is_err());
    }

    #[test]
    fn color_transform_applies() {
        let mut data = bd(2, 1);
        data.set_pixel32(0, 0, 0xFF64_3264).unwrap();
        let transform = ColorTransformParams::new(2.0, 1.0, 1.0, 1.0, 0.0, 10.0, 0.0, 0.0);
        data.color_transform(&Rect::new(0.0, 0.0, 2.0, 1.0), &transform).unwrap();
        assert_eq!(data.get_pixel32(0, 0).unwrap(), 0xFFC8_3C64);
    }

    #[test]
    fn color_transform_fixed8_rounding_matches_flash() {
        let mut data = BitmapData::new(1, 1, true, 0xFFFF_FFFF).unwrap();
        let rect = data.rect().unwrap();
        let transform = ColorTransformParams::new(0.5, 0.5, 0.5, 0.5, 0.0, 0.0, 0.0, 0.0);
        data.color_transform(&rect, &transform).unwrap();
        assert_eq!(data.pixels[0], 0x7F3F_3F3F);
        assert_eq!(data.get_pixel32(0, 0).unwrap(), 0x7F7E_7E7E);

        let mut transparent = BitmapData::new(1, 1, true, 0).unwrap();
        let before = transparent.pixels.clone();
        let offset = ColorTransformParams::new(1.0, 1.0, 1.0, 1.0, 0.0, 0.0, 0.0, 50.0);
        transparent.color_transform(&rect, &offset).unwrap();
        assert_eq!(transparent.pixels, before);
    }

    #[test]
    fn compare_orders_pixels() {
        let mut a = bd(2, 1);
        let b = bd(2, 1);
        assert_eq!(a.compare(&b).unwrap(), 0);
        a.set_pixel32(1, 0, 0xFF00_0001).unwrap();
        assert_eq!(a.compare(&b).unwrap(), 1);
        assert_eq!(b.compare(&a).unwrap(), -1);
        let bigger = bd(3, 1);
        assert_eq!(a.compare(&bigger).unwrap(), -1);
    }

    #[test]
    fn threshold_matches_operations_and_mask() {
        let mut source = bd(1, 1);
        source.set_pixel32(0, 0, 0x80FF_0000).unwrap();
        let raw = source.pixels[0];
        assert_eq!(raw, 0x8080_0000);
        for (operation, expected_count) in [(0, 1), (1, 0), (2, 0), (3, 1), (4, 0), (5, 1)] {
            let mut dest = bd(1, 1);
            let count = dest
                .threshold(
                    &source,
                    &Rect::new(0.0, 0.0, 1.0, 1.0),
                    &Point::new(0.0, 0.0),
                    operation,
                    raw,
                    0xFF44_5566,
                    0xFFFF_FFFF,
                    false,
                )
                .unwrap();
            assert_eq!(count, expected_count);
            if expected_count == 1 {
                assert_eq!(dest.pixels[0], 0xFF44_5566);
            } else {
                assert_eq!(dest.pixels[0], 0);
            }
        }

        let mut copied = bd(1, 1);
        let count = copied
            .threshold(
                &source,
                &Rect::new(0.0, 0.0, 1.0, 1.0),
                &Point::new(0.0, 0.0),
                ThresholdOperation::EQUALS,
                raw ^ 1,
                0,
                0xFFFF_FFFF,
                true,
            )
            .unwrap();
        assert_eq!(count, 0);
        assert_eq!(copied.pixels[0], raw);

        let mut opaque = BitmapData::new(1, 1, false, 0).unwrap();
        opaque
            .threshold(
                &source,
                &Rect::new(0.0, 0.0, 1.0, 1.0),
                &Point::new(0.0, 0.0),
                ThresholdOperation::EQUALS,
                raw,
                0x8011_2233,
                0xFFFF_FFFF,
                false,
            )
            .unwrap();
        assert_eq!(opaque.pixels[0], premultiply_argb(0x8011_2233, true));
        assert_ne!(opaque.pixels[0] >> 24, 0xFF);

        let error = opaque
            .threshold(
                &source,
                &Rect::new(0.0, 0.0, 1.0, 1.0),
                &Point::new(0.0, 0.0),
                6,
                raw,
                0,
                0xFFFF_FFFF,
                false,
            )
            .unwrap_err();
        assert!(matches!(error, BitmapDataError::InvalidThresholdOperation(6)));
        assert!(error.to_string().contains("#2005"));
    }

    #[test]
    fn hit_test_bitmap_vs_text() {
        let mut data = bd(2, 2);
        data.set_pixel32(1, 1, 0x8000_0000).unwrap();
        assert!(!data.hit_test(0, 0, HitTestType::Bitmap).unwrap());
        assert!(data.hit_test(1, 1, HitTestType::Bitmap).unwrap());
        assert!(data.hit_test(1, 1, HitTestType::Text).unwrap());
        assert!(!data.hit_test(9, 9, HitTestType::Text).unwrap());
        assert!(data.hit_test_rect(&Rect::new(0.0, 0.0, 2.0, 2.0), HitTestType::Text).unwrap());
        assert!(!data.hit_test_rect(&Rect::new(0.0, 0.0, 1.0, 1.0), HitTestType::Text).unwrap());
    }

    #[test]
    fn flood_fill_region() {
        let mut data = bd(3, 3);
        data.fill_rect(&Rect::new(0.0, 0.0, 3.0, 3.0), 0x0000_0000).unwrap();
        data.set_pixel32(1, 1, 0xFF_FFFF_FF).unwrap();
        data.flood_fill(0, 0, 0x0000_FF00).unwrap();
        assert_eq!(data.get_pixel32(0, 0).unwrap(), 0xFF00_FF00);
        assert_eq!(data.get_pixel32(2, 2).unwrap(), 0xFF00_FF00);
        assert_eq!(data.get_pixel32(1, 1).unwrap(), 0xFF_FFFF_FF);
    }

    #[test]
    fn merge_and_palette_map() {
        let mut source = bd(1, 1);
        source.set_pixel32(0, 0, 0xFFC8_C8C8).unwrap();
        let mut dest = bd(1, 1);
        dest.set_pixel32(0, 0, 0xFF00_0000).unwrap();
        dest.merge(
            &source,
            &Rect::new(0.0, 0.0, 1.0, 1.0),
            &Point::new(0.0, 0.0),
            128,
            128,
            128,
            256,
        )
        .unwrap();
        assert_eq!(dest.get_pixel32(0, 0).unwrap(), 0xFF64_6464);
        let mut mapped = bd(1, 1);
        mapped.set_pixel32(0, 0, 0xFF00_0000).unwrap();
        let identity: Vec<u32> = (0..256)
            .map(|value| (value << 16) | (value << 8) | value)
            .collect();
        mapped.palette_map(&source, &identity).unwrap();
        assert_eq!(mapped.get_pixel32(0, 0).unwrap(), source.get_pixel32(0, 0).unwrap());
    }

    #[test]
    fn noise_deterministic_and_gray() {
        let mut a = bd(4, 4);
        let mut b = bd(4, 4);
        a.noise(0, 255, BitmapDataChannel::RED | BitmapDataChannel::GREEN | BitmapDataChannel::BLUE, false, false).unwrap();
        b.noise(0, 255, BitmapDataChannel::RED | BitmapDataChannel::GREEN | BitmapDataChannel::BLUE, false, false).unwrap();
        assert_eq!(a.pixels, b.pixels);
        let mut gray = bd(2, 1);
        gray.noise(10, 20, 0xF, true, false).unwrap();
        let pixel = gray.get_pixel32(0, 0).unwrap();
        assert_eq!(((pixel >> 16) & 0xFF), ((pixel >> 8) & 0xFF));
        assert_eq!(((pixel >> 8) & 0xFF), (pixel & 0xFF));
    }

    #[test]
    fn perlin_deterministic_and_directional() {
        let mut a = bd(8, 8);
        let mut b = bd(8, 8);
        a.perlin_noise(0.1, 0.1, 3, 42, 0x7, 0.0, 0.0, PerlinNoiseDirection::X_AXIS, false).unwrap();
        b.perlin_noise(0.1, 0.1, 3, 42, 0x7, 0.0, 0.0, PerlinNoiseDirection::X_AXIS, false).unwrap();
        assert_eq!(a.pixels, b.pixels);
        let mut c = bd(8, 8);
        c.perlin_noise(0.1, 0.1, 3, 43, 0x7, 0.0, 0.0, PerlinNoiseDirection::X_AXIS, false).unwrap();
        assert_ne!(a.pixels, c.pixels);
        let mut d = bd(8, 8);
        d.perlin_noise(0.1, 0.1, 1, 42, 0xF, 0.5, 0.5, PerlinNoiseDirection::DIAGONAL, false).unwrap();
        assert_eq!(d.get_pixel32(0, 0).unwrap(), 0);
    }

    #[test]
    fn draw_identity_and_translate() {
        let mut source = bd(2, 2);
        source.fill_rect(&Rect::new(0.0, 0.0, 2.0, 2.0), 0xFFFF_FFFF).unwrap();
        let mut dest = bd(4, 4);
        dest.draw(&source, &AffineMatrix::identity(), None, BlendMode::Normal, None).unwrap();
        assert_eq!(dest.get_pixel32(0, 0).unwrap(), 0xFF_FFFF_FF);
        assert_eq!(dest.get_pixel32(3, 3).unwrap(), 0);
        let mut dest2 = bd(4, 4);
        dest2.draw(
            &source,
            &AffineMatrix::new(1.0, 0.0, 0.0, 1.0, 2.0, 2.0),
            None,
            BlendMode::Normal,
            None,
        )
        .unwrap();
        assert_eq!(dest2.get_pixel32(2, 2).unwrap(), 0xFF_FFFF_FF);
        assert_eq!(dest2.get_pixel32(0, 0).unwrap(), 0);
    }

    #[test]
    fn draw_with_quality_and_clip() {
        let mut source = bd(2, 2);
        source.fill_rect(&Rect::new(0.0, 0.0, 2.0, 2.0), 0xFFFF_0000).unwrap();
        let mut dest = bd(4, 4);
        dest.draw_with_quality(
            &source,
            &AffineMatrix::identity(),
            None,
            BlendMode::Normal,
            Some(&Rect::new(1.0, 0.0, 1.0, 1.0)),
            Smoothness::High,
        )
        .unwrap();
        assert_eq!(dest.get_pixel32(0, 0).unwrap(), 0);
        assert_eq!(dest.get_pixel32(1, 0).unwrap(), 0xFF_FF00_00);
        assert_eq!(Smoothness::parse("medium"), Some(Smoothness::Medium));
        assert_eq!(Smoothness::parse("bogus"), None);
    }

    #[test]
    fn apply_filter_color_matrix_and_blur() {
        let mut data = bd(3, 1);
        data.set_pixel32(0, 0, 0xFFC8_6464).unwrap();
        data.set_pixel32(1, 0, 0xFF64_6464).unwrap();
        data.set_pixel32(2, 0, 0xFF32_3232).unwrap();
        let mut matrix = [0f32; 20];
        matrix[0] = 0.5;
        matrix[6] = 1.0;
        matrix[12] = 2.0;
        matrix[16] = 1.0;
        data.apply_filter(&Point::new(0.0, 0.0), &Rect::new(0.0, 0.0, 3.0, 1.0), Some(&Filter::ColorMatrix(matrix))).unwrap();
        // The matrix also changes alpha to 100, so the exact premultiply /
        // un-premultiply round trip rounds red from 100 to 99.
        assert_eq!(data.get_pixel32(0, 0).unwrap() >> 16 & 0xFF, 99);
        // Blur averages neighbours (radius 1): middle pixel
        // becomes the mean of the three originals.
        let mut blurred = bd(3, 1);
        blurred.set_pixel32(0, 0, 0xFF00_0000).unwrap();
        blurred.set_pixel32(1, 0, 0xFFFF_FFFF).unwrap();
        blurred.set_pixel32(2, 0, 0xFF00_0000).unwrap();
        blurred.apply_filter(
            &Point::new(0.0, 0.0),
            &Rect::new(0.0, 0.0, 3.0, 1.0),
            Some(&Filter::Blur { blur_x: 2.0, blur_y: 2.0, quality: 1 }),
        )
        .unwrap();
        assert_eq!(blurred.get_pixel32(1, 0).unwrap() >> 16 & 0xFF, 85);
        // None is an identity no-op.
        let before = blurred.get_pixel32(1, 0).unwrap();
        blurred.apply_filter(&Point::new(0.0, 0.0), &Rect::new(0.0, 0.0, 3.0, 1.0), None).unwrap();
        assert_eq!(blurred.get_pixel32(1, 0).unwrap(), before);
    }

    #[test]
    fn draw_bitmap_display_alpha_erase_matches_corpus() {
        let source = BitmapData::new(50, 50, true, 0x44AA_AAFF).unwrap();
        let matrix = AffineMatrix::identity();
        let mut alpha = BitmapData::new(50, 50, true, 0xFF22_4466).unwrap();
        alpha
            .draw_bitmap_display(&source, &matrix, None, BlendMode::Alpha, None)
            .unwrap();
        assert_eq!(alpha.get_pixel32(0, 0).unwrap(), 0x4422_4365);

        let mut erase = BitmapData::new(50, 50, true, 0xFF20_2060).unwrap();
        erase
            .draw_bitmap_display(&source, &matrix, None, BlendMode::Erase, None)
            .unwrap();
        assert_eq!(erase.get_pixel32(0, 0).unwrap(), 0xBB1F_1F5F);

        // A raw BitmapData source takes Ruffle's no-op path for these modes.
        let mut raw_alpha = BitmapData::new(50, 50, true, 0xFF22_4466).unwrap();
        let before = raw_alpha.pixels.clone();
        raw_alpha
            .draw(&source, &matrix, None, BlendMode::Alpha, None)
            .unwrap();
        assert_eq!(raw_alpha.pixels, before);
        let mut raw_erase = BitmapData::new(50, 50, true, 0xFF20_2060).unwrap();
        let before = raw_erase.pixels.clone();
        raw_erase
            .draw(&source, &matrix, None, BlendMode::Erase, None)
            .unwrap();
        assert_eq!(raw_erase.pixels, before);
        assert_eq!(BlendMode::parse("alpha").unwrap(), BlendMode::Alpha);
    }

    #[test]
    fn apply_filter_from_identity_and_general_convolution() {
        let mut source = bd(4, 1);
        source.set_pixel32(0, 0, 0xFFFF_0000).unwrap();
        source.set_pixel32(1, 0, 0x8000_FF00).unwrap();
        source.set_pixel32(2, 0, 0x4000_00FF).unwrap();
        source.set_pixel32(3, 0, 0).unwrap();
        let source_rect = source.rect().unwrap();
        let filter = ConvolutionFilterParams::identity();
        let source_values: Vec<u32> = (0..4)
            .map(|x| source.get_pixel32(x, 0).unwrap())
            .collect();
        assert_eq!(source_values, vec![0xFFFF_0000, 0x8000_FF00, 0x4000_00FF, 0]);

        let mut opaque = BitmapData::new(4, 1, false, 0xFF00_00FF).unwrap();
        opaque
            .apply_filter_from(&source, &source_rect, &Point::new(0.0, 0.0), &filter)
            .unwrap();
        let opaque_values: Vec<u32> = (0..4)
            .map(|x| opaque.get_pixel32(x, 0).unwrap())
            .collect();
        assert_eq!(
            opaque_values,
            vec![0xFFFF_0000, 0xFF00_FF00, 0xFF00_00FF, 0xFF00_0000]
        );

        let mut transparent = BitmapData::new(4, 1, true, 0x3311_3355).unwrap();
        transparent
            .apply_filter_from(&source, &source_rect, &Point::new(0.0, 0.0), &filter)
            .unwrap();
        let transparent_values: Vec<u32> = (0..4)
            .map(|x| transparent.get_pixel32(x, 0).unwrap())
            .collect();
        assert_eq!(transparent_values, source_values);

        let mut one = bd(1, 1);
        one.set_pixel32(0, 0, 0xFF10_2030).unwrap();
        let mut doubled = ConvolutionFilterParams::new(1, 1, vec![2.0], 1.0, 0.0);
        doubled.preserve_alpha = false;
        let mut destination = bd(1, 1);
        destination
            .apply_filter_from(
                &one,
                &Rect::new(0.0, 0.0, 1.0, 1.0),
                &Point::new(0.0, 0.0),
                &doubled,
            )
            .unwrap();
        assert_eq!(destination.get_pixel32(0, 0).unwrap(), 0xFF20_4060);
    }

    #[test]
    fn clone_lock_dispose_errors() {
        let mut data = bd(2, 2);
        data.set_pixel32(0, 0, 0xFF00_0000).unwrap();
        let mut clone = data.clone_data().unwrap();
        clone.set_pixel32(0, 0, 0xFF00_00FF).unwrap();
        assert_eq!(data.get_pixel32(0, 0).unwrap(), 0xFF00_0000);
        data.lock().unwrap();
        assert!(data.is_locked());
        data.unlock().unwrap();
        assert!(!data.is_locked());
        data.dispose();
        assert!(data.is_disposed());
        assert!(matches!(data.width(), Err(BitmapDataError::InvalidBitmapData)));
        let mut zero = BitmapData::new(0, 0, true, 0).unwrap();
        zero.dispose();
        assert!(matches!(zero.width(), Err(BitmapDataError::InvalidBitmapData)));
        assert!(matches!(data.get_pixel32(0, 0), Err(BitmapDataError::InvalidBitmapData)));
        assert!(matches!(data.set_pixel32(0, 0, 0), Err(BitmapDataError::InvalidBitmapData)));
    }

    #[test]
    fn from_rect_and_numbers() {
        let data = BitmapData::from_rect(&Rect::new(0.5, 0.5, 2.5, 2.5), true, 0).unwrap();
        // round_to_even(0.5) = 0, round_to_even(3.0) = 3 -> 3x3.
        assert_eq!((data.width().unwrap(), data.height().unwrap()), (3, 3));
        let data = BitmapData::new_from_numbers(3.9, 2.1, true, 0).unwrap();
        assert_eq!((data.width().unwrap(), data.height().unwrap()), (3, 2));
    }

    #[test]
    fn bitmap_wrapper_properties() {
        let mut bitmap = Bitmap::new(Some(bd(5, 6)));
        assert_eq!((bitmap.width(), bitmap.height()), (5.0, 6.0));
        bitmap.set_pixel_snapping("always").unwrap();
        assert_eq!(bitmap.pixel_snapping, PixelSnapping::Always);
        assert!(bitmap.set_pixel_snapping("bogus").is_err());
        let mut data = bd(5, 6);
        data.dispose();
        let bitmap = Bitmap::new(Some(data));
        assert_eq!((bitmap.width(), bitmap.height()), (0.0, 0.0));
        let bitmap = Bitmap::new(None);
        assert_eq!((bitmap.width(), bitmap.height()), (0.0, 0.0));
        assert_eq!(BlendMode::parse("source-over").unwrap().as_str(), "source-over");
        assert!(BlendMode::parse("nope").is_err());
        assert_eq!(HitTestType::parse("text").unwrap().as_str(), "text");
    }

    #[test]
    fn rect_int_conversion_rounds_to_even() {
        // round_to_even(2.5) = 2 (ties to even), so width = 2 - 0.
        assert_eq!(Rect::new(0.5, 0.5, 2.0, 2.0).to_int_rect(), (0, 0, 2, 2));
        assert_eq!(Rect::new(1.5, 1.5, 2.0, 2.0).to_int_rect(), (2, 2, 2, 2));
    }

    #[test]
    fn corpus_rectangle_rounding_and_argb_bytes() {
        let mut data = BitmapData::new(5, 5, true, 0).unwrap();
        data.fill_rect(&Rect::new(1.6, 1.6, 1.8, 2.0), 0xFFFF_FFFF).unwrap();
        assert_eq!(data.get_pixel32(2, 2).unwrap(), 0xFFFF_FFFF);
        assert_eq!(data.get_pixel32(1, 1).unwrap(), 0);
        data.fill_rect(&Rect::new(0.1, 0.0, 1.8, 2.5), 0xFFAA_BBCC).unwrap();
        let mut bytes = Vec::new();
        data.get_pixels(&Rect::new(0.5, 0.5, 2.5, 2.5), &mut bytes).unwrap();
        assert_eq!(bytes.len(), 36);
        assert_eq!(&bytes[..4], &[0xFF, 0xAA, 0xBB, 0xCC]);
        let words: Vec<u32> = bytes
            .chunks_exact(4)
            .map(|c| u32::from_be_bytes([c[0], c[1], c[2], c[3]]))
            .collect();
        assert_eq!(
            words,
            vec![
                0xFFAA_BBCC, 0xFFAA_BBCC, 0, 0xFFAA_BBCC, 0xFFAA_BBCC, 0, 0, 0,
                0xFFFF_FFFF,
            ]
        );
    }

    #[test]
    fn corpus_set_pixels_argb_and_clipping() {
        let colors: [u32; 4] = [0xFF01_0203, 0xFF04_0506, 0xFF07_0809, 0xFF0A_0B0C];
        let input: Vec<u8> = colors.iter().flat_map(|color| color.to_be_bytes()).collect();
        let mut data = bd(3, 3);
        data.set_pixels(&Rect::new(-1.0, -1.0, 3.0, 3.0), &input).unwrap();
        assert_eq!(data.get_pixel32(0, 0).unwrap(), colors[0]);
        assert_eq!(data.get_pixel32(1, 0).unwrap(), colors[1]);
        assert_eq!(data.get_pixel32(0, 1).unwrap(), colors[2]);
        assert_eq!(data.get_pixel32(1, 1).unwrap(), colors[3]);
        assert_eq!(data.get_pixel32(2, 2).unwrap(), 0);

        let mut clipped = bd(3, 3);
        clipped.set_pixels(&Rect::new(1.0, 1.0, 10.0, 10.0), &input).unwrap();
        assert_eq!(clipped.get_pixel32(1, 1).unwrap(), colors[0]);
        assert_eq!(clipped.get_pixel32(2, 1).unwrap(), colors[1]);
        assert_eq!(clipped.get_pixel32(1, 2).unwrap(), colors[2]);
        assert_eq!(clipped.get_pixel32(2, 2).unwrap(), colors[3]);

        let mut empty = bd(3, 3);
        empty.set_pixels(&Rect::new(-5.0, -4.0, 3.0, 2.0), &input).unwrap();
        assert!(empty.pixels.iter().all(|pixel| *pixel == 0));
    }

    #[test]
    fn corpus_palette_map_channels_index_and_combining() {
        let map = |color: u32,
                   red: Option<&[u32]>,
                   green: Option<&[u32]>,
                   blue: Option<&[u32]>,
                   alpha: Option<&[u32]>| {
            let mut bitmap = BitmapData::new(1, 1, false, color).unwrap();
            let source = bitmap.clone_data().unwrap();
            bitmap
                .palette_map_channels(
                    &source,
                    &Rect::new(0.0, 0.0, 1.0, 1.0),
                    &Point::new(0.0, 0.0),
                    red,
                    green,
                    blue,
                    alpha,
                )
                .unwrap();
            bitmap.get_pixel(0, 0).unwrap()
        };
        let red = [10 << 16, 20 << 16, 30 << 16];
        for (value, expected) in [(0, 10), (1, 20), (2, 30), (3, 0), (5, 0), (100, 0), (255, 0)] {
            assert_eq!(map(value << 16, Some(&red), Some(&[]), Some(&[]), None), expected << 16);
        }
        let holey = [10 << 16, 0, 30 << 16];
        assert_eq!(map(1 << 16, Some(&holey), Some(&[]), Some(&[]), None), 0);

        assert_eq!(map(0, Some(&[0x00FF_00FF]), Some(&[]), Some(&[]), None), 0x00FF_00FF);
        assert_eq!(map(0, Some(&[]), Some(&[0x0000_FF00]), Some(&[0x0000_0100]), None), 0x0001_0000);
        assert_eq!(map(0, Some(&[0xFFFF_FFFF]), Some(&[2]), Some(&[]), None), 1);
        assert_eq!(map(0x0010_2030, Some(&[]), None, None, None), 0x0000_2030);
        assert_eq!(map(0x0010_2030, None, None, None, None), 0x0010_2030);
    }

    #[test]
    fn corpus_palette_map_opaque_and_alpha() {
        let red = vec![0x8011_2233; 256];
        let zeros = vec![0; 256];
        let mut source = BitmapData::new(2, 1, true, 0xFF10_2030).unwrap();
        let source_ref = source.clone_data().unwrap();
        let mut destination = bd(2, 1);
        destination
            .palette_map_channels(
                &source_ref,
                &Rect::new(0.0, 0.0, 2.0, 1.0),
                &Point::new(0.0, 0.0),
                Some(&red),
                Some(&zeros),
                Some(&zeros),
                Some(&zeros),
            )
            .unwrap();
        assert_eq!(destination.get_pixel32(0, 0).unwrap(), 0x8012_2234);
        let mut opaque_source = BitmapData::new(2, 1, false, 0xFF10_2030).unwrap();
        let opaque_ref = opaque_source.clone_data().unwrap();
        let mut opaque_destination = BitmapData::new(2, 1, false, 0).unwrap();
        opaque_destination
            .palette_map_channels(
                &opaque_ref,
                &Rect::new(0.0, 0.0, 2.0, 1.0),
                &Point::new(0.0, 0.0),
                Some(&red),
                Some(&zeros),
                Some(&zeros),
                Some(&zeros),
            )
            .unwrap();
        assert_eq!(opaque_destination.get_pixel32(0, 0).unwrap(), 0xFF11_2233);
        let mut transparent = bd(1, 1);
        let transparent_ref = transparent.clone_data().unwrap();
        let alpha = [0xFF12_3456];
        let mut alpha_destination = bd(1, 1);
        alpha_destination
            .palette_map_channels(
                &transparent_ref,
                &Rect::new(0.0, 0.0, 1.0, 1.0),
                &Point::new(0.0, 0.0),
                Some(&[]),
                Some(&[]),
                Some(&[]),
                Some(&alpha),
            )
            .unwrap();
        assert_eq!(alpha_destination.get_pixel32(0, 0).unwrap(), 0xFF12_3456);
    }

    #[test]
    fn premultiplied_public_pixel_roundtrip() {
        let mut data = BitmapData::new(1, 1, true, 0x8011_2233).unwrap();
        assert_eq!(data.get_pixel32(0, 0).unwrap(), 0x8012_2234);
        let mut bytes = Vec::new();
        data.get_pixels(&Rect::new(0.0, 0.0, 1.0, 1.0), &mut bytes).unwrap();
        assert_eq!(bytes, vec![0x80, 0x12, 0x22, 0x34]);
        data.set_pixel32(0, 0, 0x80FF_0080).unwrap();
        assert_eq!(data.get_pixel32(0, 0).unwrap(), 0x80FF_007F);
        data.set_pixel(0, 0, 0x0011_2233).unwrap();
        assert_eq!(data.get_pixel32(0, 0).unwrap(), 0x8012_2234);
        let mut filled = bd(1, 1);
        filled.fill_rect(&Rect::new(0.0, 0.0, 1.0, 1.0), 0x8011_2233).unwrap();
        assert_eq!(filled.get_pixel32(0, 0).unwrap(), 0x8012_2234);
    }

    #[test]
    fn copy_pixels_alpha_source_and_degenerate() {
        let mut source = bd(1, 1);
        source.set_pixel32(0, 0, 0x80FF_0000).unwrap();
        let mut alpha = bd(1, 1);
        alpha.set_pixel32(0, 0, 0x8000_0000).unwrap();
        let mut destination = bd(1, 1);
        destination
            .copy_pixels(
                &source,
                &Rect::new(0.0, 0.0, 1.0, 1.0),
                &Point::new(0.0, 0.0),
                Some(&alpha),
                Some(&Point::new(0.0, 0.0)),
                false,
            )
            .unwrap();
        assert_eq!(destination.pixels[0], 0x4040_0000);

        let mut degenerate = bd(1, 1);
        degenerate
            .copy_pixels(
                &source,
                &Rect::new(0.0, 0.0, 1.0, 1.0),
                &Point::new(0.0, 0.0),
                Some(&source),
                Some(&Point::new(0.0, 0.0)),
                false,
            )
            .unwrap();
        assert_eq!(degenerate.pixels[0], source.pixels[0]);

        let mut opaque = BitmapData::new(1, 1, false, 0xFF00_0000).unwrap();
        opaque
            .copy_pixels(
                &source,
                &Rect::new(0.0, 0.0, 1.0, 1.0),
                &Point::new(0.0, 0.0),
                None,
                None,
                false,
            )
            .unwrap();
        assert_eq!(opaque.pixels[0], 0xFF80_0000);
    }

    #[test]
    fn lehmer_noise_matches_corpus() {
        let mut data = BitmapData::new(10, 10, true, 0).unwrap();
        data.noise(0, 255, BitmapDataChannel::RED | BitmapDataChannel::GREEN | BitmapDataChannel::BLUE, false, false)
            .unwrap();
        let mut bytes = Vec::new();
        data.get_pixels(&Rect::new(0.0, 0.0, 5.0, 5.0), &mut bytes).unwrap();
        let expected = vec![
            255, 167, 241, 217, 255, 42, 130, 200, 255, 216, 254, 67, 255, 77, 152, 85,
            255, 140, 226, 179, 255, 153, 146, 72, 255, 51, 98, 65, 255, 243, 13, 35,
            255, 229, 95, 48, 255, 209, 200, 237, 255, 42, 202, 229, 255, 72, 233, 197,
            255, 241, 176, 196, 255, 21, 138, 229, 255, 155, 77, 57, 255, 108, 195, 81,
            255, 226, 32, 174, 255, 12, 225, 6, 255, 152, 109, 97, 255, 255, 52, 161,
            255, 68, 85, 122, 255, 200, 171, 80, 255, 201, 178, 222, 255, 178, 246, 181,
            255, 226, 76, 79,
        ];
        assert_eq!(bytes, expected);
        let mut seeded = BitmapData::new(10, 10, true, 0).unwrap();
        seeded
            .noise_seeded(0, 0, 255, BitmapDataChannel::RED | BitmapDataChannel::GREEN | BitmapDataChannel::BLUE, false, false)
            .unwrap();
        assert_eq!(seeded.pixels, data.pixels);
        let mut negative = BitmapData::new(10, 10, true, 0).unwrap();
        negative
            .noise_seeded(-1, 0, 255, BitmapDataChannel::RED | BitmapDataChannel::GREEN | BitmapDataChannel::BLUE, false, false)
            .unwrap();
        assert_ne!(negative.pixels, data.pixels);
    }

    #[test]
    fn scroll_matches_ruffle_direction_and_noop() {
        let mut right = BitmapData::new(3, 1, false, 0).unwrap();
        for x in 0..3 {
            right.set_pixel32(x, 0, 0xFF00_0000 | (x + 1)).unwrap();
        }
        right.scroll(1, 0).unwrap();
        assert_eq!(right.pixels, vec![0xFF00_0001, 0xFF00_0001, 0xFF00_0002]);
        let before = right.pixels.clone();
        right.scroll(3, 0).unwrap();
        right.scroll(0, 1).unwrap();
        right.scroll(i32::MIN, 0).unwrap();
        assert_eq!(right.pixels, before);

        let mut left = BitmapData::new(3, 1, false, 0).unwrap();
        for x in 0..3 {
            left.set_pixel32(x, 0, 0xFF00_0000 | (x + 1)).unwrap();
        }
        left.scroll(-1, 0).unwrap();
        assert_eq!(left.pixels, vec![0xFF00_0002, 0xFF00_0003, 0xFF00_0003]);
    }

    #[test]
    fn copy_pixels_alpha_merge_matches_corpus() {
        let expected: [[u32; 20]; 8] = [
            [
                0xff00ff00, 0xfd00ff00, 0x9f0ad203, 0x40342410, 0x40342410,
                0xfe00ff00, 0xfd00fe00, 0x9f0ad203, 0x40342410, 0x40342410,
                0xa00ad203, 0x9f0ad203, 0x70149f07, 0x40342410, 0x40342410,
                0x422e2a0c, 0x412f270c, 0x4030240c, 0x40342410, 0x40342410,
            ],
            [
                0xff00ff00, 0xfd00ff00, 0x7f00ff00, 0, 0,
                0xfe00ff00, 0xfc00ff00, 0x7f00ff00, 0, 0,
                0x8000ff00, 0x7f00ff00, 0x4000ff00, 0, 0,
                0x300ff00, 0x200ff00, 0x100ff00, 0, 0,
            ],
            [
                0xff00ff00, 0xff00ff00, 0xff00ff00, 0xff00ff00, 0xff00ff00,
                0xfe00ff00, 0xfe00ff00, 0xfe00ff00, 0xfe00ff00, 0xfe00ff00,
                0xa00ad203, 0xa00ad203, 0xa00ad203, 0xa00ad203, 0xa00ad203,
                0x422e2a0c, 0x422e2a0c, 0x422e2a0c, 0x422e2a0c, 0x422e2a0c,
            ],
            [
                0xff00ff00, 0xff00ff00, 0xff00ff00, 0xff00ff00, 0xff00ff00,
                0xfe00ff00, 0xfe00ff00, 0xfe00ff00, 0xfe00ff00, 0xfe00ff00,
                0x8000ff00, 0x8000ff00, 0x8000ff00, 0x8000ff00, 0x8000ff00,
                0x300ff00, 0x300ff00, 0x300ff00, 0x300ff00, 0x300ff00,
            ],
            [
                0xff00ff00, 0xfd00ff00, 0x9f0ad203, 0x40342410, 0x40342410,
                0xff00ff00, 0xfd00ff00, 0x9f0ad203, 0x40342410, 0x40342410,
                0xff00ff00, 0xfd00ff00, 0x9f0ad203, 0x40342410, 0x40342410,
                0xff00ff00, 0xfd00ff00, 0x9f0ad203, 0x40342410, 0x40342410,
            ],
            [
                0xff00ff00, 0xfd00ff00, 0x7f00ff00, 0, 0,
                0xff00ff00, 0xfd00ff00, 0x7f00ff00, 0, 0,
                0xff00ff00, 0xfd00ff00, 0x7f00ff00, 0, 0,
                0xff00ff00, 0xfd00ff00, 0x7f00ff00, 0, 0,
            ],
            [0xff00ff00; 20],
            [0xff00ff00; 20],
        ];
        let rect = Rect::new(0.0, 0.0, 1.0, 1.0);
        let origin = Point::new(0.0, 0.0);
        let mut case = 0usize;
        for st in [true, false] {
            for at in [true, false] {
                for merge in [true, false] {
                    let mut actual = [0u32; 20];
                    let mut index = 0usize;
                    for s2 in [255u32, 254, 128, 3] {
                        for a2 in [255u32, 254, 128, 1, 0] {
                            let source = BitmapData::new(1, 1, st, (s2 << 24) | 0x0000FF00).unwrap();
                            let alpha = BitmapData::new(1, 1, at, a2 << 24).unwrap();
                            let mut dest = BitmapData::new(1, 1, true, 0x4033_2211).unwrap();
                            dest.copy_pixels(
                                &source,
                                &rect,
                                &origin,
                                Some(&alpha),
                                Some(&origin),
                                merge,
                            )
                            .unwrap();
                            actual[index] = dest.get_pixel32(0, 0).unwrap();
                            index += 1;
                        }
                    }
                    assert_eq!(actual, expected[case], "case {case}");
                    case += 1;
                }
            }
        }
    }

    #[test]
    fn copy_pixels_self_direction_matches_corpus() {
        let mut bitmap = BitmapData::new(8, 8, false, 0x7F00_0000).unwrap();
        for j in 0..8 {
            for i in 0..8 {
                bitmap.set_pixel(i, j, ((j + 1) * 16 + (i + 1)) as u32).unwrap();
            }
        }
        // Derived Clone retains identity, as VM value clones do. The copy must
        // read and write the live bitmap in Ruffle's direction order.
        let source = bitmap.clone();
        bitmap
            .copy_pixels(
                &source,
                &Rect::new(2.0, 2.0, 4.0, 4.0),
                &Point::new(1.0, 3.0),
                None,
                None,
                false,
            )
            .unwrap();
        let row: Vec<u32> = (0..8).map(|x| bitmap.get_pixel(x, 4).unwrap()).collect();
        assert_eq!(row, vec![0x51, 0x34, 0x35, 0x36, 0x46, 0x56, 0x57, 0x58]);
    }

    #[test]
    fn merge_and_threshold_respect_region_offsets() {
        let mut source = bd(2, 1);
        source.set_pixel32(0, 0, 0xFF64_6464).unwrap();
        source.set_pixel32(1, 0, 0xFFC8_C8C8).unwrap();
        let mut merged = BitmapData::new(3, 1, false, 0).unwrap();
        merged
            .merge(
                &source,
                &Rect::new(0.0, 0.0, 2.0, 1.0),
                &Point::new(1.0, 0.0),
                128,
                128,
                128,
                256,
            )
            .unwrap();
        assert_eq!(merged.get_pixel32(0, 0).unwrap(), 0xFF00_0000);
        assert_eq!(merged.get_pixel32(1, 0).unwrap(), 0xFF32_3232);
        assert_eq!(merged.get_pixel32(2, 0).unwrap(), 0xFF64_6464);

        let mut white_source = bd(2, 1);
        white_source.fill_rect(&Rect::new(0.0, 0.0, 2.0, 1.0), 0xFFFF_FFFF).unwrap();
        let mut thresholded = BitmapData::new(3, 1, false, 0).unwrap();
        let count = thresholded
            .threshold(
                &white_source,
                &Rect::new(0.0, 0.0, 2.0, 1.0),
                &Point::new(1.0, 0.0),
                ThresholdOperation::EQUALS,
                0xFFFF_FFFF,
                0xFFFF_FFFF,
                0xFFFF_FFFF,
                false,
            )
            .unwrap();
        assert_eq!(count, 2);
        assert_eq!(thresholded.get_pixel32(0, 0).unwrap(), 0xFF00_0000);
        assert_eq!(thresholded.get_pixel32(1, 0).unwrap(), 0xFFFF_FFFF);
        assert_eq!(thresholded.get_pixel32(2, 0).unwrap(), 0xFFFF_FFFF);
    }

    #[test]
    fn blend_mode_parse_matches_flash_strings() {
        let modes = [
            ("normal", BlendMode::Normal),
            ("layer", BlendMode::Layer),
            ("multiply", BlendMode::Multiply),
            ("screen", BlendMode::Screen),
            ("lighten", BlendMode::Lighten),
            ("darken", BlendMode::Darken),
            ("difference", BlendMode::Difference),
            ("add", BlendMode::Add),
            ("subtract", BlendMode::Subtract),
            ("invert", BlendMode::Invert),
            ("alpha", BlendMode::Alpha),
            ("erase", BlendMode::Erase),
            ("overlay", BlendMode::Overlay),
            ("hardlight", BlendMode::HardLight),
        ];
        for (name, mode) in modes {
            assert_eq!(BlendMode::parse(name).unwrap(), mode);
            assert_eq!(mode.as_str(), name);
        }
        assert!(BlendMode::parse("source-in").is_err());
    }

    #[test]
    fn porter_duff_and_trivial_draw_blends() {
        let dest = 0x2010_0000;
        let source = 0x8020_0000;
        assert_eq!(blend_pixel(dest, source, BlendMode::Source), source);
        assert_eq!(blend_pixel(dest, source, BlendMode::Destination), dest);
        assert_eq!(blend_pixel(dest, source, BlendMode::SourceOver), 0x9028_0000);
        assert_eq!(blend_pixel(dest, source, BlendMode::DestinationOver), 0x902C_0000);
        assert_eq!(blend_pixel(dest, source, BlendMode::DestinationOut), 0x1008_0000);
        assert_eq!(blend_pixel(dest, source, BlendMode::SourceAtop), 0x200C_0000);
        assert_eq!(blend_pixel(dest, source, BlendMode::DestinationAtop), 0x8024_0000);
        assert_eq!(blend_pixel(dest, source, BlendMode::Xor), 0x8024_0000);
        assert_eq!(blend_pixel(dest, source, BlendMode::Add), 0x9030_0000);
        assert_eq!(blend_pixel(dest, source, BlendMode::Subtract), 0x9000_0000);
        assert_eq!(blend_pixel(dest, source, BlendMode::Screen), 0x9028_0000);
        assert_eq!(blend_pixel(dest, source, BlendMode::Layer), 0x9028_0000);
        assert_eq!(draw_blend_pixel(dest, source, BlendMode::Source, false, true), 0xFF20_0000);
    }

    #[test]
    fn complex_draw_blends_match_shader_formula() {
        let dest = 0xFF80_6040;
        let source = 0xFF20_4080;
        assert_eq!(complex_blend_pixel(dest, source, BlendMode::Multiply), 0xFF10_1820);
        assert_eq!(complex_blend_pixel(dest, source, BlendMode::Darken), 0xFF20_4040);
        assert_eq!(complex_blend_pixel(dest, source, BlendMode::Lighten), 0xFF80_6080);
        assert_eq!(complex_blend_pixel(dest, source, BlendMode::Difference), 0xFF60_2040);
        assert_eq!(complex_blend_pixel(dest, source, BlendMode::Invert), 0xFF7F_9FBF);

        // Overlay selects using destination; HardLight selects using source.
        assert_eq!(complex_blend_pixel(0xFF00_0000, 0xFFFF_FFFF, BlendMode::Overlay), 0xFF00_0000);
        assert_eq!(complex_blend_pixel(0xFFFF_FFFF, 0xFF00_0000, BlendMode::Overlay), 0xFFFF_FFFF);
        assert_eq!(complex_blend_pixel(0xFF80_8080, 0xFFFF_FFFF, BlendMode::HardLight), 0xFFFF_FFFF);
        assert_eq!(complex_blend_pixel(0xFFFF_FFFF, 0xFF00_0000, BlendMode::HardLight), 0xFF00_0000);

        // Ruffle's complex shaders discard a transparent source and return the
        // source unchanged when the destination has no coverage.
        assert_eq!(complex_blend_pixel(0, source, BlendMode::Multiply), source);
        assert_eq!(complex_blend_pixel(dest, 0, BlendMode::Multiply), dest);
    }

    #[test]
    fn draw_bitmap_display_applies_blend_and_opaque_alpha() {
        let source = BitmapData::new(1, 1, true, 0xFF20_4080).unwrap();
        let mut dest = BitmapData::new(1, 1, true, 0xFF80_6040).unwrap();
        dest.draw_bitmap_display(&source, &AffineMatrix::identity(), None, BlendMode::Multiply, None)
            .unwrap();
        assert_eq!(dest.get_pixel32(0, 0).unwrap(), 0xFF10_1820);

        let translucent = BitmapData::new(1, 1, true, 0x8040_0000).unwrap();
        let mut opaque = BitmapData::new(1, 1, false, 0xFF80_6040).unwrap();
        opaque
            .draw_bitmap_display(&translucent, &AffineMatrix::identity(), None, BlendMode::Source, None)
            .unwrap();
        assert_eq!(opaque.pixels[0], 0xFF20_0000);
    }
}
