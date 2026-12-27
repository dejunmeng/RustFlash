//! Exact model of `BitmapData.generateFilterRect`, ported
//! from Ruffle's `core/src/bitmap/operations.rs`
//! (`generate_filter_rect`, `generate_shader_filter_rect`,
//! `calculate_dest_rect` helpers) and the AVM2 wrapper in
//! `core/src/avm2/globals/flash/display/bitmap_data.rs`
//! (`rectangle_to_pixel_edges`). Pure std, standalone
//! testable with `rustc --edition 2021 --test`.
//!
//! The VM supplies the filter's already-coerced parameter
//! values (blur sizes clamped to `>= 0`, quality already an
//! `i32`, angles in degrees). Displacement-map growth needs
//! the map's stored (premultiplied) pixels, supplied via
//! `map_pixels`; pass `None` / `has_map: false` /
//! `map_disposed: true` when the map is unavailable, which
//! yields zero growth exactly as Ruffle does when the map
//! cannot be read.
//!
//! The un-premultiply step inside displacement growth uses
//! Ruffle's brute-force `FLASH_PREMUL_FACTOR` table
//! (`core/src/bitmap/bitmap_data.rs`), not the mathematical
//! inverse, because Flash's premultiplication rounds and
//! the table recovers the straight values Flash would have
//! written for impossible premultiplied inputs.

/// Flash Player's reported position when a source rectangle
/// does not overlap the bitmap at all.
pub const NO_OVERLAP_POSITION: i32 = (1 << 27) - 1;

/// Total growth of a blur of size 1, per quality (passes).
/// Found by Dinnerbone and MrCheeze; stored as `f32` to
/// match Flash Player.
pub const BLUR_GROWTH_PER_QUALITY: [f32; 16] = [
    0.0, 1.0, 2.1, 2.7, 3.1, 3.5, 3.8, 4.0, 4.2, 4.4, 4.6, 5.0, 6.0, 6.0, 7.0, 7.0,
];

/// Flash's premultiply-inverse factor table, indexed by
/// alpha. Un-premultiplying a channel `c` at alpha `a` is
/// `((c * FACTOR[a] + 0x8000) >> 16) as u8`.
const FLASH_PREMUL_FACTOR: [u32; 256] = [
    0,16678912,8339456,5559638,4169728,3335783,2779819,2386603,
    2086230,1855488,1667892,1518251,1391151,1285234,1193302,1111928,
    1043895,981113,927744,879275,834621,795535,759126,726358,
    695839,668183,642538,618737,596651,576171,555964,538706,
    522104,506319,490557,477321,464038,451353,439544,428244,
    417582,407500,397768,388535,379630,371117,363179,355235,
    348050,340965,334052,327038,321269,315077,309159,303586,
    298189,293092,287981,283080,278251,273892,269268,265179,
    261087,256971,253160,249322,245508,242164,238575,235245,
    231859,228848,225785,222712,219616,216827,213985,211432,
    208835,206075,203750,201196,198895,196223,194301,191987,
    189686,187636,185559,183426,181453,179444,177638,175855,
    174054,171948,170489,168695,166889,165365,163519,162045,
    160508,158970,157429,156150,154610,153081,151803,150511,
    148986,147709,146420,145116,143868,142586,141545,140277,
    139194,137957,136954,135676,134652,133621,132604,131577,
    130552,129527,128508,127476,126451,125432,124670,123645,
    122818,121847,121082,120060,119288,118263,117502,116720,
    115967,115195,114424,113655,112893,112125,111356,110563,
    109811,109048,108287,107766,107004,106236,105724,104953,
    104434,103676,102904,102375,101879,101119,100604,99834,
    99321,98813,98112,97533,97019,96509,95994,95486,
    94713,94185,93689,93179,92667,92149,91643,91129,
    90621,90068,89597,89342,88829,88318,87804,87294,
    87034,86523,85994,85499,85245,84732,84222,83956,
    83450,82937,82685,82173,81840,81405,80889,80638,
    80127,79862,79354,79103,78590,78332,78077,77565,
    77308,76795,76541,76284,75766,75518,75262,74748,
    74493,74238,73691,73470,73214,72959,72447,72189,
    71935,71671,71166,70911,70651,70399,70140,69886,
    69615,69116,68861,68603,68350,68093,67839,67576,
    67326,67070,66813,66556,66302,66046,65791,65408,
];

// ---------------------------------------------------------------------------
// Filter descriptions
// ---------------------------------------------------------------------------

#[derive(Clone, Debug, PartialEq)]
pub enum FilterRectFilter {
    Blur {
        blur_x: f64,
        blur_y: f64,
        quality: i32,
    },
    Glow {
        blur_x: f64,
        blur_y: f64,
        quality: i32,
        inner: bool,
        knockout: bool,
    },
    DropShadow {
        distance: f64,
        angle: f64,
        blur_x: f64,
        blur_y: f64,
        quality: i32,
        inner: bool,
        knockout: bool,
    },
    Bevel {
        distance: f64,
        angle: f64,
        blur_x: f64,
        blur_y: f64,
        quality: i32,
        kind: String,
        knockout: bool,
    },
    GradientGlow {
        distance: f64,
        angle: f64,
        blur_x: f64,
        blur_y: f64,
        quality: i32,
        kind: String,
        knockout: bool,
    },
    GradientBevel {
        distance: f64,
        angle: f64,
        blur_x: f64,
        blur_y: f64,
        quality: i32,
        kind: String,
        knockout: bool,
    },
    Convolution {
        matrix_x: i32,
        matrix_y: i32,
    },
    DisplacementMap {
        map_width: Option<u32>,
        map_height: Option<u32>,
        map_point_x: f64,
        map_point_y: f64,
        component_x: i32,
        component_y: i32,
        scale_x: f64,
        scale_y: f64,
        mode: String,
        has_map: bool,
        map_disposed: bool,
        /// The map's stored (premultiplied) `0xAARRGGBB`
        /// pixels, in row-major order. `None` when the map
        /// is missing/disposed; growth is then zero.
        map_pixels: Option<Vec<u32>>,
    },
    Shader {
        left_extension: f64,
        top_extension: f64,
        right_extension: f64,
        bottom_extension: f64,
    },
    ColorMatrix,
}

// ---------------------------------------------------------------------------
// Internals (ported verbatim from Ruffle operations.rs)
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, Debug, Default)]
struct Margins {
    left: i32,
    top: i32,
    right: i32,
    bottom: i32,
    clip: bool,
}

impl Margins {
    fn symmetric(x: i32, y: i32) -> Margins {
        Margins {
            left: x,
            top: y,
            right: x,
            bottom: y,
            clip: false,
        }
    }

    fn with_clip(mut self, clip: bool) -> Margins {
        self.clip = clip;
        self
    }

    fn offset(
        blur_x: f64,
        blur_y: f64,
        passes: u8,
        angle_degrees: f64,
        distance: f64,
        bevel: bool,
    ) -> Margins {
        let grow_x = glow_growth(blur_x, passes);
        let grow_y = glow_growth(blur_y, passes);
        let angle = angle_degrees.to_radians();
        let offset_x = pixel_offset(distance * angle.cos());
        let offset_y = pixel_offset(distance * angle.sin());
        if bevel {
            Margins::symmetric(grow_x + offset_x.abs(), grow_y + offset_y.abs())
        } else {
            Margins {
                left: (grow_x - offset_x).max(0),
                top: (grow_y - offset_y).max(0),
                right: (grow_x + offset_x).max(0),
                bottom: (grow_y + offset_y).max(0),
                clip: false,
            }
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Edges {
    x_min: i32,
    x_max: i32,
    y_min: i32,
    y_max: i32,
}

fn growth_per_size(passes: u8) -> f64 {
    f64::from(BLUR_GROWTH_PER_QUALITY[usize::from(passes.min(15))])
}

fn passes_of(quality: i32) -> u8 {
    quality.clamp(0, 15) as u8
}

fn blur_growth(size: f64, passes: u8) -> i32 {
    ((size.max(1.0) * growth_per_size(passes)).round() / 2.0).round() as i32
}

fn glow_growth(size: f64, passes: u8) -> i32 {
    (size.max(1.0) * growth_per_size(passes) / 2.0 + 0.5).round_ties_even() as i32
}

/// Whole-pixel offset after rounding to 1/256 of a pixel:
/// floors, except offsets of more than 256 pixels to the
/// left or up, which round towards zero.
fn pixel_offset(offset: f64) -> i32 {
    let offset = (offset * 256.0).round() / 256.0;
    if offset < -256.0 {
        offset.trunc() as i32
    } else {
        offset.floor() as i32
    }
}

fn clip_to_bitmap(rect: Edges, width: u32, height: u32) -> Edges {
    let rect = Edges {
        x_min: rect.x_min.max(0),
        x_max: rect.x_max.min(width as i32),
        y_min: rect.y_min.max(0),
        y_max: rect.y_max.min(height as i32),
    };
    if rect.x_min > rect.x_max || rect.y_min > rect.y_max {
        Edges {
            x_min: NO_OVERLAP_POSITION,
            x_max: NO_OVERLAP_POSITION,
            y_min: NO_OVERLAP_POSITION,
            y_max: NO_OVERLAP_POSITION,
        }
    } else {
        rect
    }
}

fn is_inner_kind(kind: &str) -> bool {
    kind == "inner"
}

fn unpremultiply_channel(channel: u8, alpha: u8) -> u8 {
    ((channel as u32 * FLASH_PREMUL_FACTOR[alpha as usize] + 0x8000) >> 16) as u8
}

fn unpremultiply(premultiplied: u32) -> (u8, u8, u8, u8) {
    let alpha = (premultiplied >> 24) as u8;
    (
        unpremultiply_channel(((premultiplied >> 16) & 0xFF) as u8, alpha),
        unpremultiply_channel(((premultiplied >> 8) & 0xFF) as u8, alpha),
        unpremultiply_channel((premultiplied & 0xFF) as u8, alpha),
        alpha,
    )
}

fn channel_of(component: i32) -> Option<u8> {
    // DisplacementMapFilterComponent::from_value: 1=R, 2=G,
    // 4=B, 8=A; anything else selects no channel.
    match component {
        1 => Some(0),
        2 => Some(1),
        4 => Some(2),
        8 => Some(3),
        _ => None,
    }
}

fn displacement_growth(
    map_pixels: &[u32],
    component_x: i32,
    component_y: i32,
    scale_x: f64,
    scale_y: f64,
) -> (i32, i32) {
    fn growth(deviation: Option<u8>, scale: f64) -> i32 {
        let Some(deviation) = deviation else {
            return 0;
        };
        let scale = scale as f32;
        if scale.is_nan() {
            return 0;
        }
        let scale = f64::from(scale.abs().min(65535.0));
        (f64::from(deviation) * scale / 256.0).floor() as i32
    }

    let channel_x = channel_of(component_x);
    let channel_y = channel_of(component_y);
    let mut deviation_x = channel_x.map(|_| 0u8);
    let mut deviation_y = channel_y.map(|_| 0u8);
    for &pixel in map_pixels {
        let straight = unpremultiply(pixel);
        let channels = [straight.0, straight.1, straight.2, straight.3];
        if let (Some(channel), Some(deviation)) = (channel_x, &mut deviation_x) {
            *deviation = (*deviation).max(channels[channel as usize].abs_diff(128));
        }
        if let (Some(channel), Some(deviation)) = (channel_y, &mut deviation_y) {
            *deviation = (*deviation).max(channels[channel as usize].abs_diff(128));
        }
    }
    (
        growth(deviation_x, scale_x),
        growth(deviation_y, scale_y),
    )
}

// ---------------------------------------------------------------------------
// Public API
// ---------------------------------------------------------------------------

/// Compute the rectangle Flash reports for
/// `BitmapData.generateFilterRect`. Returns
/// `(x, y, width, height)` — the Flash `Rectangle` values,
/// with `width = x_max.wrapping_sub(x_min)` (and likewise
/// for height), so non-overlapping source rects report the
/// `NO_OVERLAP_POSITION` sentinel and wrapping dimensions.
pub fn generate_filter_rect(
    bitmap_width: u32,
    bitmap_height: u32,
    source_rect: (f64, f64, f64, f64),
    filter: &FilterRectFilter,
) -> (i32, i32, i32, i32) {
    let (x, y, width, height) = source_rect;
    let source = Edges {
        x_min: x.round_ties_even() as i32,
        x_max: (x + width).round_ties_even() as i32,
        y_min: y.round_ties_even() as i32,
        y_max: (y + height).round_ties_even() as i32,
    };

    if let FilterRectFilter::Shader {
        left_extension,
        top_extension,
        right_extension,
        bottom_extension,
    } = filter
    {
        let left = *left_extension as i32;
        let top = *top_extension as i32;
        let right = *right_extension as i32;
        let bottom = *bottom_extension as i32;
        let rect = Edges {
            x_min: left.wrapping_neg(),
            x_max: (bitmap_width as i32).wrapping_add(right),
            y_min: top.wrapping_neg(),
            y_max: (bitmap_height as i32).wrapping_add(bottom),
        };
        return (
            rect.x_min,
            rect.y_min,
            rect.x_max.wrapping_sub(rect.x_min),
            rect.y_max.wrapping_sub(rect.y_min),
        );
    }

    let margins = match filter {
        FilterRectFilter::Blur {
            blur_x,
            blur_y,
            quality,
        } => Margins::symmetric(
            blur_growth(blur_x.max(0.0), passes_of(*quality)),
            blur_growth(blur_y.max(0.0), passes_of(*quality)),
        ),
        FilterRectFilter::Glow {
            blur_x,
            blur_y,
            quality,
            inner,
            ..
        } => Margins::symmetric(
            glow_growth(blur_x.max(0.0), passes_of(*quality)),
            glow_growth(blur_y.max(0.0), passes_of(*quality)),
        )
        .with_clip(*inner),
        FilterRectFilter::DropShadow {
            distance,
            angle,
            blur_x,
            blur_y,
            quality,
            inner,
            ..
        } => Margins::offset(
            blur_x.max(0.0),
            blur_y.max(0.0),
            passes_of(*quality),
            *angle,
            *distance,
            false,
        )
        .with_clip(*inner),
        FilterRectFilter::GradientGlow {
            distance,
            angle,
            blur_x,
            blur_y,
            quality,
            kind,
            ..
        } => Margins::offset(
            blur_x.max(0.0),
            blur_y.max(0.0),
            passes_of(*quality),
            *angle,
            *distance,
            false,
        )
        .with_clip(is_inner_kind(kind)),
        FilterRectFilter::Bevel {
            distance,
            angle,
            blur_x,
            blur_y,
            quality,
            kind,
            ..
        } => Margins::offset(
            blur_x.max(0.0),
            blur_y.max(0.0),
            passes_of(*quality),
            *angle,
            *distance,
            true,
        )
        .with_clip(is_inner_kind(kind)),
        FilterRectFilter::GradientBevel {
            distance,
            angle,
            blur_x,
            blur_y,
            quality,
            kind,
            ..
        } => Margins::offset(
            blur_x.max(0.0),
            blur_y.max(0.0),
            passes_of(*quality),
            *angle,
            *distance,
            true,
        )
        .with_clip(is_inner_kind(kind)),
        FilterRectFilter::Convolution {
            matrix_x,
            matrix_y,
        } => Margins::symmetric(*matrix_x / 2, *matrix_y / 2),
        FilterRectFilter::ColorMatrix => Margins::symmetric(0, 0),
        FilterRectFilter::DisplacementMap {
            map_width,
            map_height,
            component_x,
            component_y,
            scale_x,
            scale_y,
            mode,
            has_map,
            map_disposed,
            map_pixels,
            ..
        } => {
            let (x, y) = match (has_map, *map_disposed, map_pixels) {
                (true, false, Some(pixels)) => {
                    let count = map_width
                        .and_then(|w| map_height.map(|h| (w as usize).saturating_mul(h as usize)))
                        .unwrap_or(pixels.len());
                    displacement_growth(
                        &pixels[..count.min(pixels.len())],
                        *component_x,
                        *component_y,
                        *scale_x,
                        *scale_y,
                    )
                }
                _ => (0, 0),
            };
            Margins::symmetric(x, y).with_clip(mode != "color")
        }
        FilterRectFilter::Shader { .. } => unreachable!(),
    };

    let source = clip_to_bitmap(source, bitmap_width, bitmap_height);
    let mut rect = Edges {
        x_min: source.x_min.wrapping_sub(margins.left),
        x_max: source.x_max.wrapping_add(margins.right),
        y_min: source.y_min.wrapping_sub(margins.top),
        y_max: source.y_max.wrapping_add(margins.bottom),
    };
    // Flash bevel quirk (the main corpus test is a Ruffle
    // `known_failure` for this): when a bevel's far edge
    // still lies inside the bitmap, its near edge is
    // clamped to 0; when the far edge overruns the bitmap
    // (e.g. the offset_up corpus), the near edge is not.
    if matches!(
        filter,
        FilterRectFilter::Bevel { .. } | FilterRectFilter::GradientBevel { .. }
    ) {
        if rect.x_max <= bitmap_width as i32 {
            rect.x_min = rect.x_min.max(0);
        }
        if rect.y_max <= bitmap_height as i32 {
            rect.y_min = rect.y_min.max(0);
        }
    }
    let rect = if margins.clip {
        clip_to_bitmap(rect, bitmap_width, bitmap_height)
    } else {
        rect
    };
    (
        rect.x_min,
        rect.y_min,
        rect.x_max.wrapping_sub(rect.x_min),
        rect.y_max.wrapping_sub(rect.y_min),
    )
}

/// Convenience wrapper returning the rectangle as
/// `(x, y, width, height)` — identical to
/// [`generate_filter_rect`]; kept for callers that prefer a
/// named `Rectangle`-style tuple.
pub type FilterRect = (i32, i32, i32, i32);

#[cfg(test)]
mod tests {
    use super::*;

    const W: u32 = 100;
    const H: u32 = 80;
    const SOURCE: (f64, f64, f64, f64) = (10.0, 10.0, 25.0, 25.0);

    fn rect(filter: &FilterRectFilter) -> (i32, i32, i32, i32) {
        generate_filter_rect(W, H, SOURCE, filter)
    }

    fn blur(blur_x: f64, blur_y: f64, quality: i32) -> FilterRectFilter {
        FilterRectFilter::Blur {
            blur_x,
            blur_y,
            quality,
        }
    }

    #[test]
    fn blur_growth_tables_match_corpus() {
        // Rows from output.txt: quality -> growth for sizes
        // 0..=6 in steps of 0.25 (growth measured on x).
        let expected: &[(i32, [i32; 25])] = &[
            (1, [1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 2, 2, 2, 2, 2, 2, 2, 2, 3, 3, 3, 3, 3, 3, 3]),
            (2, [1, 1, 1, 1, 1, 2, 2, 2, 2, 3, 3, 3, 3, 4, 4, 4, 4, 5, 5, 5, 5, 6, 6, 6, 7]),
            (15, [4, 4, 4, 4, 4, 5, 6, 6, 7, 8, 9, 10, 11, 12, 13, 13, 14, 15, 16, 17, 18, 19, 20, 20, 21]),
        ];
        for &(quality, growths) in expected {
            for (i, &expected_growth) in growths.iter().enumerate() {
                let size = i as f64 * 0.25;
                let (x, _, _, _) = rect(&blur(size, 0.0, quality));
                assert_eq!(
                    SOURCE.0 as i32 - x,
                    expected_growth,
                    "blur quality {quality} size {size}"
                );
            }
        }
    }

    #[test]
    fn glow_growth_tables_match_corpus() {
        let expected: &[(i32, [i32; 25])] = &[
            (1, [1, 1, 1, 1, 1, 1, 1, 1, 2, 2, 2, 2, 2, 2, 2, 2, 2, 3, 3, 3, 3, 3, 3, 3, 4]),
            (2, [2, 2, 2, 2, 2, 2, 2, 2, 3, 3, 3, 3, 4, 4, 4, 4, 5, 5, 5, 5, 6, 6, 6, 7, 7]),
            (15, [4, 4, 4, 4, 4, 5, 6, 7, 8, 8, 9, 10, 11, 12, 13, 14, 14, 15, 16, 17, 18, 19, 20, 21, 22]),
        ];
        for &(quality, growths) in expected {
            for (i, &expected_growth) in growths.iter().enumerate() {
                let size = i as f64 * 0.25;
                let filter = FilterRectFilter::Glow {
                    blur_x: size,
                    blur_y: size,
                    quality,
                    inner: false,
                    knockout: false,
                };
                let (x, _, _, _) = rect(&filter);
                assert_eq!(
                    SOURCE.0 as i32 - x,
                    expected_growth,
                    "glow quality {quality} size {size}"
                );
            }
        }
    }

    #[test]
    fn blur_and_glow_examples() {
        assert_eq!(rect(&blur(10.0, 2.0, 2)), (-1, 8, 47, 29));
        assert_eq!(rect(&blur(255.0, 255.0, 15)), (-883, -883, 1811, 1811));
        let glow = FilterRectFilter::Glow {
            blur_x: 6.0,
            blur_y: 6.0,
            quality: 2,
            inner: false,
            knockout: false,
        };
        assert_eq!(rect(&glow), (3, 3, 39, 39));
    }

    #[test]
    fn offset_copy_examples() {
        let shadow = |distance: f64, angle: f64| FilterRectFilter::DropShadow {
            distance,
            angle,
            blur_x: 4.0,
            blur_y: 4.0,
            quality: 1,
            inner: false,
            knockout: false,
        };
        assert_eq!(rect(&shadow(3.0, 0.0)), (10, 8, 30, 29));
        assert_eq!(rect(&shadow(3.0, 90.0)), (8, 10, 29, 30));
        assert_eq!(rect(&shadow(10.0, 180.0)), (-2, 8, 37, 29));
        assert_eq!(rect(&shadow(10.0, 270.0)), (8, -2, 29, 37));
        assert_eq!(rect(&shadow(-5.0, 45.0)), (4, 4, 31, 31));
        let bevel = |distance: f64, angle: f64| FilterRectFilter::Bevel {
            distance,
            angle,
            blur_x: 4.0,
            blur_y: 4.0,
            quality: 1,
            kind: "outer".to_string(),
            knockout: false,
        };
        assert_eq!(rect(&bevel(3.0, 0.0)), (5, 8, 35, 29));
        assert_eq!(rect(&bevel(10.0, 90.0)), (8, 0, 29, 47));
        assert_eq!(rect(&bevel(-5.0, 0.0)), (3, 8, 39, 29));
    }

    #[test]
    fn offset_up_corpus_all() {
        // bitmapdata_generatefilterrect_offset_up: angle 90,
        // blur 0, quality 1, source (10,10,25,25) on 100x80.
        let cases: &[(f64, (i32, i32, i32, i32), (i32, i32, i32, i32))] = &[
            (-255.5, (9, -247, 27, 282), (9, -247, 27, 539)),
            (-256.0, (9, -247, 27, 282), (9, -247, 27, 539)),
            (-256.004, (9, -247, 27, 282), (9, -247, 27, 539)),
            (-261.796, (9, -252, 27, 287), (9, -252, 27, 549)),
            (-1000.5, (9, -991, 27, 1026), (9, -991, 27, 2027)),
        ];
        for &(distance, shadow_expected, bevel_expected) in cases {
            let shadow = FilterRectFilter::DropShadow {
                distance,
                angle: 90.0,
                blur_x: 0.0,
                blur_y: 1.0,
                quality: 1,
                inner: false,
                knockout: false,
            };
            assert_eq!(rect(&shadow), shadow_expected, "shadow {distance}");
            let bevel = FilterRectFilter::Bevel {
                distance,
                angle: 90.0,
                blur_x: 0.0,
                blur_y: 1.0,
                quality: 1,
                kind: "outer".to_string(),
                knockout: false,
            };
            assert_eq!(rect(&bevel), bevel_expected, "bevel {distance}");
        }
    }

    #[test]
    fn large_negative_distance_left() {
        // Same distances at angle 0 (generatefilterrect
        // "Offset copies at large negative distances").
        for &(distance, expected) in &[
            (-255.5, (-247, 9, 282, 27)),
            (-261.796, (-252, 9, 287, 27)),
            (-1000.5, (-991, 9, 1026, 27)),
        ] {
            let shadow = FilterRectFilter::DropShadow {
                distance,
                angle: 0.0,
                blur_x: 0.0,
                blur_y: 0.0,
                quality: 1,
                inner: false,
                knockout: false,
            };
            assert_eq!(rect(&shadow), expected, "shadow {distance}");
        }
    }

    #[test]
    fn convolution_and_color_matrix() {
        let conv = |x: i32, y: i32| FilterRectFilter::Convolution {
            matrix_x: x,
            matrix_y: y,
        };
        assert_eq!(rect(&conv(0, 0)), (10, 10, 25, 25));
        assert_eq!(rect(&conv(1, 1)), (10, 10, 25, 25));
        assert_eq!(rect(&conv(2, 2)), (9, 9, 27, 27));
        assert_eq!(rect(&conv(3, 3)), (9, 9, 27, 27));
        assert_eq!(rect(&conv(5, 1)), (8, 10, 29, 25));
        assert_eq!(rect(&conv(4, 6)), (8, 7, 29, 31));
        assert_eq!(rect(&FilterRectFilter::ColorMatrix), (10, 10, 25, 25));
    }

    #[test]
    fn inner_filters_clipped_to_bitmap() {
        let corner = (90.0, 70.0, 10.0, 10.0);
        let glow = FilterRectFilter::Glow {
            blur_x: 20.0,
            blur_y: 20.0,
            quality: 1,
            inner: true,
            knockout: false,
        };
        // Inner glow clips the grown rect to the bitmap:
        // (80, 60, 110, 90) -> (80, 60, 100, 80).
        assert_eq!(
            generate_filter_rect(W, H, corner, &glow),
            (80, 60, 20, 20)
        );
        let shadow = FilterRectFilter::DropShadow {
            distance: 30.0,
            angle: 45.0,
            blur_x: 20.0,
            blur_y: 20.0,
            quality: 1,
            inner: true,
            knockout: false,
        };
        assert_eq!(
            generate_filter_rect(W, H, corner, &shadow),
            (90, 70, 10, 10)
        );
        let bevel_inner = FilterRectFilter::Bevel {
            distance: 30.0,
            angle: 45.0,
            blur_x: 20.0,
            blur_y: 20.0,
            quality: 1,
            kind: "inner".to_string(),
            knockout: false,
        };
        assert_eq!(
            generate_filter_rect(W, H, corner, &bevel_inner),
            (59, 39, 41, 41)
        );
    }

    #[test]
    fn shader_extensions() {
        let plain = FilterRectFilter::Shader {
            left_extension: 0.0,
            top_extension: 0.0,
            right_extension: 0.0,
            bottom_extension: 0.0,
        };
        assert_eq!(
            generate_filter_rect(W, H, (200.0, 200.0, 10.0, 10.0), &plain),
            (0, 0, 100, 80)
        );
        let extended = FilterRectFilter::Shader {
            left_extension: 5.0,
            top_extension: 6.0,
            right_extension: 7.0,
            bottom_extension: 8.0,
        };
        assert_eq!(
            generate_filter_rect(W, H, (200.0, 200.0, 10.0, 10.0), &extended),
            (-5, -6, 112, 94)
        );
    }

    #[test]
    fn fractional_and_outside_source_rects() {
        let blur4 = blur(4.0, 4.0, 1);
        assert_eq!(
            generate_filter_rect(W, H, (10.4, 10.6, 25.3, 25.2), &blur4),
            (8, 9, 30, 29)
        );
        assert_eq!(
            generate_filter_rect(W, H, (10.49, 10.51, 20.02, 20.0), &blur4),
            (8, 9, 25, 24)
        );
        assert_eq!(
            generate_filter_rect(W, H, (0.5, 20.0, 0.5, 10.0), &blur4),
            (-2, 18, 5, 14)
        );
        assert_eq!(
            generate_filter_rect(W, H, (20.0, 20.0, 13.5, 10.0), &blur4),
            (18, 18, 18, 14)
        );
        assert_eq!(
            generate_filter_rect(W, H, (100.0, 10.0, 10.0, 10.0), &blur4),
            (98, 8, 4, 14)
        );
        assert_eq!(
            generate_filter_rect(W, H, (10.0, 10.0, 0.0, 0.0), &blur4),
            (8, 8, 4, 4)
        );
        // Negative size: no overlap sentinel, minus 2 margin.
        assert_eq!(
            generate_filter_rect(W, H, (10.0, 10.0, -5.0, -5.0), &blur4),
            (134217725, 134217725, 4, 4)
        );
        assert_eq!(
            generate_filter_rect(W, H, (200.0, 200.0, 10.0, 10.0), &FilterRectFilter::ColorMatrix),
            (134217727, 134217727, 0, 0)
        );
        // Non-finite / huge edges saturate like Ruffle.
        assert_eq!(
            generate_filter_rect(W, H, (f64::NAN, 0.0, 10.0, 10.0), &blur4),
            (-2, -2, 4, 14)
        );
        assert_eq!(
            generate_filter_rect(W, H, (0.0, 0.0, f64::INFINITY, 10.0), &blur4),
            (-2, -2, 104, 14)
        );
    }

    // -- Displacement maps -----------------------------------------------

    fn premultiplied(straight: u32) -> u32 {
        let a = straight >> 24;
        let channel = |c: u32| ((c * a + 127) / 255) as u32;
        (a << 24)
            | (channel((straight >> 16) & 0xFF) << 16)
            | (channel((straight >> 8) & 0xFF) << 8)
            | channel(straight & 0xFF)
    }

    fn displacement(
        pixels: Option<Vec<u32>>,
        component_x: i32,
        component_y: i32,
        scale_x: f64,
        scale_y: f64,
        mode: &str,
        has_map: bool,
        map_disposed: bool,
    ) -> FilterRectFilter {
        FilterRectFilter::DisplacementMap {
            map_width: pixels.as_ref().map(|_| 4),
            map_height: pixels.as_ref().map(|_| 4),
            map_point_x: 0.0,
            map_point_y: 0.0,
            component_x,
            component_y,
            scale_x,
            scale_y,
            mode: mode.to_string(),
            has_map,
            map_disposed,
            map_pixels: pixels,
        }
    }

    #[test]
    fn displacement_map_red_and_modes() {
        let middle = (40.0, 30.0, 20.0, 20.0);
        let red = vec![premultiplied(0xFFFF_0000); 16];
        for mode in ["wrap", "clamp", "ignore"] {
            assert_eq!(
                generate_filter_rect(
                    W,
                    H,
                    middle,
                    &displacement(Some(red.clone()), 1, 1, 100.0, 50.0, mode, true, false)
                ),
                (0, 6, 100, 68),
                "mode {mode}"
            );
        }
        assert_eq!(
            generate_filter_rect(
                W,
                H,
                middle,
                &displacement(Some(red), 1, 1, 100.0, 50.0, "color", true, false)
            ),
            (-9, 6, 118, 68)
        );
    }

    #[test]
    fn displacement_map_components_scales_and_semi_transparent() {
        let middle = (40.0, 30.0, 20.0, 20.0);
        let gray = vec![premultiplied(0xFF80_8080); 16];
        assert_eq!(
            generate_filter_rect(
                W,
                H,
                middle,
                &displacement(Some(gray), 1, 1, 50.0, 50.0, "color", true, false)
            ),
            (40, 30, 20, 20)
        );
        // 0x80C0C0C0: premultiplied channel 96 -> unpremultiplied
        // 191 via the Flash table, deviation 63 -> growth 24.
        let semi = vec![premultiplied(0x80C0_C0C0)];
        assert_eq!(
            generate_filter_rect(
                W,
                H,
                middle,
                &displacement(Some(semi), 1, 1, 100.0, 100.0, "color", true, false)
            ),
            (16, 6, 68, 68)
        );
        let red = vec![premultiplied(0xFFFF_0000); 16];
        assert_eq!(
            generate_filter_rect(
                W,
                H,
                middle,
                &displacement(Some(red.clone()), 1, 1, 2.01, 2.01, "color", true, false)
            ),
            (40, 30, 20, 20)
        );
        assert_eq!(
            generate_filter_rect(
                W,
                H,
                middle,
                &displacement(Some(red.clone()), 1, 1, 2.02, 2.02, "color", true, false)
            ),
            (39, 29, 22, 22)
        );
        assert_eq!(
            generate_filter_rect(
                W,
                H,
                middle,
                &displacement(Some(red.clone()), 1, 1, f64::NAN, f64::NAN, "color", true, false)
            ),
            (40, 30, 20, 20)
        );
        assert_eq!(
            generate_filter_rect(
                W,
                H,
                middle,
                &displacement(Some(red.clone()), 1, 1, 1e9, 1e9, "color", true, false)
            ),
            (-32471, -32481, 65042, 65042)
        );
        assert_eq!(
            generate_filter_rect(
                W,
                H,
                middle,
                &displacement(Some(red.clone()), 3, 3, 100.0, 100.0, "color", true, false)
            ),
            (40, 30, 20, 20)
        );
        // No map / disposed map: no growth.
        assert_eq!(
            generate_filter_rect(W, H, middle, &displacement(None, 1, 2, 10.0, 10.0, "wrap", false, false)),
            (40, 30, 20, 20)
        );
        assert_eq!(
            generate_filter_rect(
                W,
                H,
                middle,
                &displacement(Some(red), 1, 1, 100.0, 100.0, "color", true, true)
            ),
            (40, 30, 20, 20)
        );
    }
}
