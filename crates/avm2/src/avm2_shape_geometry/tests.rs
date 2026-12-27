#[cfg(test)]
mod tests {
    use super::*;

    fn p(x: f64, y: f64) -> Point {
        Point::new(x, y)
    }

    fn close(actual: f64, expected: f64) {
        assert!((actual - expected).abs() < 1.0e-6, "{actual} != {expected}");
    }

    fn point_close(actual: Point, expected: Point) {
        close(actual.x, expected.x);
        close(actual.y, expected.y);
    }

    fn polygon(points: &[(f64, f64)], closed: bool) -> Shape {
        let edges = points
            .windows(2)
            .map(|pair| Edge::line(p(pair[0].0, pair[0].1), p(pair[1].0, pair[1].1)))
            .collect();
        Shape::from_contours(vec![Contour::new(edges, closed)])
    }

    fn rectangle(x: f64, y: f64, width: f64, height: f64) -> Shape {
        polygon(
            &[
                (x, y),
                (x + width, y),
                (x + width, y + height),
                (x, y + height),
            ],
            true,
        )
    }

    fn rect_edges(x: f64, y: f64, width: f64, height: f64) -> Vec<Edge> {
        rectangle(x, y, width, height).contours[0].edges.clone()
    }

    #[test]
    fn twips_scaling_and_rounding() {
        close(twips_to_pixels(20), 1.0);
        close(twips_to_pixels(-10), -0.5);
        assert_eq!(pixels_to_twips(1.25), 25);
        assert_eq!(pixels_to_twips(-1.25), -25);
        assert_eq!(pixels_to_twips(f64::NAN), 0);
    }

    #[test]
    fn twips_rect_rounds_outward() {
        let rect = TwipsRect::from_pixels(Rect::new(0.01, 0.01, 0.02, 0.02));
        assert_eq!(rect, TwipsRect::new(0, 0, 1, 1));
        let negative = TwipsRect::from_pixels(Rect::new(-0.01, -0.01, 0.02, 0.02));
        assert_eq!(negative, TwipsRect::new(-1, -1, 2, 2));
        assert!(negative.to_pixels().contains(p(0.0, 0.0)));
    }

    #[test]
    fn rect_negative_dimensions_are_normalized() {
        let rect = Rect::new(10.0, 10.0, -4.0, -6.0);
        assert_eq!(rect, Rect::new(6.0, 4.0, 4.0, 6.0));
        assert!(rect.contains(p(6.0, 4.0)));
        assert!(rect.contains(p(10.0, 10.0)));
    }

    #[test]
    fn matrix_apply_and_delta() {
        let matrix = Matrix::translation(10.0, 20.0);
        point_close(matrix.apply(p(1.0, 2.0)), p(11.0, 22.0));
        point_close(matrix.apply_delta(p(1.0, 2.0)), p(1.0, 2.0));
    }

    #[test]
    fn matrix_concat_order_is_explicit() {
        let translate = Matrix::translation(10.0, 20.0);
        let scale = Matrix::scaling(2.0, 2.0);
        point_close(scale.concat(&translate).apply(p(1.0, 2.0)), p(22.0, 44.0));
        point_close(translate.concat(&scale).apply(p(1.0, 2.0)), p(12.0, 24.0));
        point_close(translate.then(&scale).apply(p(1.0, 2.0)), p(22.0, 44.0));
    }

    #[test]
    fn matrix_inverse_roundtrip() {
        let matrix = Matrix {
            a: 2.0,
            b: 0.5,
            c: -1.0,
            d: 3.0,
            tx: 10.0,
            ty: -4.0,
        };
        let inverse = matrix.inverse().unwrap();
        let original = p(3.0, -2.0);
        point_close(inverse.apply(matrix.apply(original)), original);
    }

    #[test]
    fn singular_matrix_inverse_is_none() {
        assert!(Matrix::scaling(1.0, 0.0).inverse().is_none());
    }

    #[test]
    fn transformed_bounds_rotation() {
        let bounds = Matrix::rotation(std::f64::consts::FRAC_PI_2)
            .transformed_bounds(Rect::new(0.0, 0.0, 2.0, 1.0));
        close(bounds.x, -1.0);
        close(bounds.y, 0.0);
        close(bounds.width, 1.0);
        close(bounds.height, 2.0);
    }

    #[test]
    fn timeline_placement_concat_and_apply() {
        let placement = TimelinePlacement::new(Matrix::translation(1.0, 2.0));
        let parent = Matrix::translation(10.0, 20.0);
        point_close(placement.apply(p(3.0, 4.0)), p(4.0, 6.0));
        point_close(placement.concat(&parent).apply(p(3.0, 4.0)), p(14.0, 26.0));
    }

    #[test]
    fn shape_records_move_line_and_end() {
        let shape = Shape::from_records(&[
            ShapeRecord::move_to(0, 0),
            ShapeRecord::line_to(20, 0),
            ShapeRecord::line_to(20, 20),
            ShapeRecord::end(),
        ]);
        assert_eq!(shape.contours.len(), 1);
        assert!(shape.contours[0].closed);
        assert_eq!(shape.contours[0].edges.len(), 2);
        assert_eq!(shape.stroke_edges().len(), 3);
        point_close(shape.contours[0].edges[1].end(), p(1.0, 1.0));
    }

    #[test]
    fn shape_records_curve_is_quadratic_in_pixels() {
        let shape = Shape::from_records(&[
            ShapeRecord::move_to(0, 0),
            ShapeRecord::curve_to(20, 40, 40, 0),
            ShapeRecord::end(),
        ]);
        match shape.contours[0].edges[0] {
            Edge::Quadratic {
                from,
                control,
                to,
            } => {
                point_close(from, p(0.0, 0.0));
                point_close(control, p(1.0, 2.0));
                point_close(to, p(2.0, 0.0));
            }
            _ => panic!("expected quadratic"),
        }
    }

    #[test]
    fn move_to_splits_contours() {
        let shape = Shape::from_records(&[
            ShapeRecord::move_to(0, 0),
            ShapeRecord::line_to(20, 0),
            ShapeRecord::move_to(40, 0),
            ShapeRecord::line_to(60, 0),
            ShapeRecord::end(),
        ]);
        assert_eq!(shape.contours.len(), 2);
        assert!(!shape.contours[0].closed);
        assert!(shape.contours[1].closed);
    }

    #[test]
    fn quadratic_flatten_has_endpoints_and_midpoint() {
        let points = flatten_quadratic(p(0.0, 0.0), p(0.0, 10.0), p(10.0, 10.0), 0.01);
        point_close(points[0], p(0.0, 0.0));
        point_close(*points.last().unwrap(), p(10.0, 10.0));
        assert!(points.iter().any(|point| point.distance_to(p(2.5, 7.5)) < 1.0e-6));
    }

    #[test]
    fn smaller_tolerance_produces_more_segments() {
        let coarse = flatten_quadratic(p(0.0, 0.0), p(5.0, 10.0), p(10.0, 0.0), 10.0);
        let fine = flatten_quadratic(p(0.0, 0.0), p(5.0, 10.0), p(10.0, 0.0), 0.01);
        assert!(fine.len() > coarse.len());
    }

    #[test]
    fn degenerate_curve_is_finite() {
        let points = flatten_quadratic(p(1.0, 1.0), p(1.0, 1.0), p(1.0, 1.0), 0.1);
        assert!(!points.is_empty());
        assert!(points.iter().all(|point| point.x.is_finite() && point.y.is_finite()));
        point_close(points[0], p(1.0, 1.0));
        point_close(*points.last().unwrap(), p(1.0, 1.0));
    }

    #[test]
    fn concave_polygon_even_odd_notch() {
        let shape = polygon(
            &[(0.0, 0.0), (4.0, 0.0), (4.0, 4.0), (2.0, 2.0), (0.0, 4.0)],
            true,
        );
        let fill = FillStylePath::from_shape(&shape, FillRule::EvenOdd);
        assert!(fill.contains(p(2.0, 1.0)));
        assert!(!fill.contains(p(2.0, 3.0)));
        assert!(fill.contains(p(0.5, 3.0)));
        assert!(fill.contains(p(3.5, 3.0)));
    }

    #[test]
    fn nonzero_same_winding_fills_nested_contour() {
        let shape = Shape::from_contours(vec![
            Contour::closed(rect_edges(0.0, 0.0, 10.0, 10.0)),
            Contour::closed(rect_edges(2.0, 2.0, 6.0, 6.0)),
        ]);
        assert!(!FillStylePath::from_shape(&shape, FillRule::EvenOdd).contains(p(5.0, 5.0)));
        assert!(FillStylePath::from_shape(&shape, FillRule::NonZero).contains(p(5.0, 5.0)));
    }

    #[test]
    fn nonzero_opposite_winding_makes_hole() {
        let inner = polygon(
            &[(2.0, 2.0), (2.0, 8.0), (8.0, 8.0), (8.0, 2.0)],
            true,
        )
        .contours[0]
        .edges
        .clone();
        let shape = Shape::from_contours(vec![
            Contour::closed(rect_edges(0.0, 0.0, 10.0, 10.0)),
            Contour::closed(inner),
        ]);
        assert!(!FillStylePath::from_shape(&shape, FillRule::NonZero).contains(p(5.0, 5.0)));
    }

    #[test]
    fn fill_path_combines_multiple_shapes() {
        let mut path = FillStylePath::from_shape(&rectangle(0.0, 0.0, 2.0, 2.0), FillRule::EvenOdd);
        path.push_shape(&rectangle(4.0, 0.0, 2.0, 2.0));
        assert!(path.contains(p(1.0, 1.0)));
        assert!(path.contains(p(5.0, 1.0)));
        assert!(!path.contains(p(3.0, 1.0)));
    }

    #[test]
    fn fill_boundary_is_inclusive() {
        let fill = FillStylePath::from_shape(&rectangle(0.0, 0.0, 2.0, 2.0), FillRule::EvenOdd);
        assert!(fill.contains(p(0.0, 0.0)));
        assert!(fill.contains(p(2.0, 1.0)));
        assert!(!fill.contains(p(2.1, 1.0)));
    }

    #[test]
    fn curved_fill_hit_test() {
        let shape = Shape::from_contours(vec![Contour::closed(vec![
            Edge::quadratic(p(0.0, 0.0), p(5.0, 10.0), p(10.0, 0.0)),
            Edge::line(p(10.0, 0.0), p(10.0, 10.0)),
            Edge::line(p(10.0, 10.0), p(0.0, 10.0)),
        ])]);
        let fill = FillStylePath::from_shape(&shape, FillRule::EvenOdd);
        assert!(fill.contains(p(5.0, 8.0)));
        assert!(!fill.contains(p(5.0, 1.0)));
    }

    #[test]
    fn stroke_centerline_distance_measures_segments() {
        let shape = polygon(&[(0.0, 0.0), (10.0, 0.0)], false);
        close(stroke_centerline_distance(&shape, p(5.0, 3.0), 0.01), 3.0);
        close(stroke_centerline_distance(&shape, p(-2.0, 0.0), 0.01), 2.0);
        assert!(stroke_centerline_distance(&Shape::default(), p(0.0, 0.0), 0.01).is_infinite());
    }

    #[test]
    fn stroke_width_hit_and_miss() {
        let shape = polygon(&[(0.0, 0.0), (10.0, 0.0)], false);
        let style = StrokeStyle::new(2.0);
        assert!(stroke_hit(&shape, p(5.0, 0.9), &style));
        assert!(!stroke_hit(&shape, p(5.0, 1.1), &style));
    }

    #[test]
    fn butt_cap_does_not_extend() {
        let shape = polygon(&[(0.0, 0.0), (10.0, 0.0)], false);
        let style = StrokeStyle::new(2.0).with_cap(LineCap::Butt);
        assert!(!stroke_hit(&shape, p(-0.5, 0.0), &style));
        assert!(stroke_hit(&shape, p(0.0, 0.0), &style));
        assert!(!stroke_hit(&shape, p(10.5, 0.0), &style));
    }

    #[test]
    fn round_cap_extends_as_circle() {
        let shape = polygon(&[(0.0, 0.0), (10.0, 0.0)], false);
        let style = StrokeStyle::new(2.0).with_cap(LineCap::Round);
        assert!(stroke_hit(&shape, p(-0.5, 0.0), &style));
        assert!(!stroke_hit(&shape, p(-1.1, 0.0), &style));
    }

    #[test]
    fn square_cap_extends_as_rectangle() {
        let shape = polygon(&[(0.0, 0.0), (10.0, 0.0)], false);
        let style = StrokeStyle::new(2.0).with_cap(LineCap::Square);
        assert!(stroke_hit(&shape, p(-0.5, 0.0), &style));
        assert!(stroke_hit(&shape, p(-0.5, 0.9), &style));
        assert!(!stroke_hit(&shape, p(-1.1, 0.0), &style));
        assert!(!stroke_hit(&shape, p(-0.5, 1.1), &style));
    }

    #[test]
    fn closed_contour_does_not_get_square_cap_extension() {
        let shape = Shape::from_contours(vec![Contour::closed(vec![Edge::line(
            p(0.0, 0.0),
            p(10.0, 0.0),
        )])]);
        let style = StrokeStyle::new(2.0)
            .with_cap(LineCap::Square)
            .with_join(LineJoin::Miter);
        assert!(!stroke_hit(&shape, p(-0.5, 0.0), &style));
        assert!(stroke_hit(&shape, p(0.0, 0.0), &style));
    }

    #[test]
    fn round_join_fills_outer_corner() {
        let shape = polygon(&[(0.0, 0.0), (10.0, 0.0), (10.0, 10.0)], false);
        let style = StrokeStyle::new(2.0).with_join(LineJoin::Round);
        assert!(stroke_hit(&shape, p(10.7, -0.7), &style));
        assert!(!stroke_hit(&shape, p(11.2, -1.2), &style));
    }

    #[test]
    fn bevel_join_cuts_outer_corner() {
        let shape = polygon(&[(0.0, 0.0), (10.0, 0.0), (10.0, 10.0)], false);
        let style = StrokeStyle::new(2.0).with_join(LineJoin::Bevel);
        assert!(stroke_hit(&shape, p(10.2, -0.2), &style));
        assert!(!stroke_hit(&shape, p(10.8, -0.8), &style));
    }

    #[test]
    fn miter_join_and_miter_limit_fallback() {
        let shape = polygon(&[(0.0, 0.0), (10.0, 0.0), (10.0, 10.0)], false);
        let miter = StrokeStyle::new(2.0)
            .with_join(LineJoin::Miter)
            .with_miter_limit(10.0);
        assert!(stroke_hit(&shape, p(10.8, -0.8), &miter));
        let limited = StrokeStyle::new(2.0)
            .with_join(LineJoin::Miter)
            .with_miter_limit(1.0);
        assert!(!stroke_hit(&shape, p(10.8, -0.8), &limited));
    }

    #[test]
    fn curved_stroke_hit_test() {
        let shape = Shape::from_edges(vec![Edge::quadratic(
            p(0.0, 0.0),
            p(5.0, 10.0),
            p(10.0, 0.0),
        )]);
        let style = StrokeStyle::new(1.0);
        assert!(stroke_hit_with_tolerance(&shape, p(5.0, 5.4), &style, 0.01));
        assert!(!stroke_hit_with_tolerance(&shape, p(5.0, 6.0), &style, 0.01));
    }

    #[test]
    fn flash_stroke_has_one_pixel_minimum() {
        let shape = polygon(&[(0.0, 0.0), (10.0, 0.0)], false);
        let style = StrokeStyle::new(0.2);
        assert!(!stroke_hit(&shape, p(5.0, 0.5), &style));
        assert!(stroke_hit_flash(&shape, p(5.0, 0.5), &style));
        assert!(!stroke_hit_flash(&shape, p(5.0, 0.6), &style));
    }

    #[test]
    fn shape_bounds_concave_polygon() {
        let shape = polygon(
            &[(0.0, 0.0), (4.0, 0.0), (4.0, 4.0), (2.0, 2.0), (0.0, 4.0)],
            true,
        );
        assert_eq!(shape.bounds(), Rect::new(0.0, 0.0, 4.0, 4.0));
    }

    #[test]
    fn quadratic_bounds_use_curve_extrema_not_control_hull() {
        let edge = Edge::quadratic(p(0.0, 0.0), p(5.0, 10.0), p(10.0, 0.0));
        let bounds = edge.bounds();
        close(bounds.x, 0.0);
        close(bounds.y, 0.0);
        close(bounds.width, 10.0);
        close(bounds.height, 5.0);
    }

    #[test]
    fn quadratic_bounds_can_have_interior_x_extremum() {
        let edge = Edge::quadratic(p(0.0, 0.0), p(10.0, 0.0), p(0.0, 10.0));
        close(edge.bounds().width, 5.0);
    }

    #[test]
    fn transformed_bounds_negative_scale() {
        let bounds = Matrix::scaling(-2.0, 3.0)
            .transformed_bounds(Rect::new(1.0, 2.0, 3.0, 4.0));
        close(bounds.x, -8.0);
        close(bounds.y, 6.0);
        close(bounds.width, 6.0);
        close(bounds.height, 12.0);
    }

    #[test]
    fn stroke_bounds_expands_for_width_and_square_cap() {
        let shape = polygon(&[(0.0, 0.0), (10.0, 0.0)], false);
        let bounds = stroke_bounds(&shape, &StrokeStyle::new(2.0).with_cap(LineCap::Square));
        close(bounds.x, -2.0);
        close(bounds.y, -2.0);
        close(bounds.width, 14.0);
        close(bounds.height, 4.0);
    }
}

#[cfg(test)]
mod tests_display {
    use super::*;

    fn p(x: f64, y: f64) -> Point {
        Point::new(x, y)
    }

    fn close(actual: f64, expected: f64) {
        assert!((actual - expected).abs() < 1.0e-6, "{actual} != {expected}");
    }

    fn point_close(actual: Point, expected: Point) {
        close(actual.x, expected.x);
        close(actual.y, expected.y);
    }

    fn polygon(points: &[(f64, f64)], closed: bool) -> Shape {
        let edges = points
            .windows(2)
            .map(|pair| Edge::line(p(pair[0].0, pair[0].1), p(pair[1].0, pair[1].1)))
            .collect();
        Shape::from_contours(vec![Contour::new(edges, closed)])
    }

    fn rectangle(x: f64, y: f64, width: f64, height: f64) -> Shape {
        polygon(
            &[
                (x, y),
                (x + width, y),
                (x + width, y + height),
                (x, y + height),
            ],
            true,
        )
    }

    fn style(color: Color, width: f64) -> MorphStyle {
        MorphStyle {
            fill: FillStyle::Solid(color),
            line: LineStyle::new(width, color),
        }
    }

    fn morph_edge(start: Edge, end: Edge, start_style: MorphStyle, end_style: MorphStyle) -> MorphEdge {
        MorphEdge {
            start,
            end,
            start_style,
            end_style,
        }
    }

    #[test]
    fn morph_line_endpoints_and_midpoint() {
        let red = Color::new(255, 0, 0, 255);
        let blue = Color::new(0, 0, 255, 255);
        let morph = MorphShape::new(vec![morph_edge(
            Edge::line(p(0.0, 0.0), p(10.0, 0.0)),
            Edge::line(p(10.0, 10.0), p(20.0, 20.0)),
            style(red, 2.0),
            style(blue, 4.0),
        )]);
        let start = morph.at_ratio(0.0);
        let middle = morph.at_ratio(0.5);
        let end = morph.at_ratio(1.0);
        point_close(start[0].edge.start(), p(0.0, 0.0));
        point_close(start[0].edge.end(), p(10.0, 0.0));
        point_close(middle[0].edge.start(), p(5.0, 5.0));
        point_close(middle[0].edge.end(), p(15.0, 10.0));
        point_close(end[0].edge.start(), p(10.0, 10.0));
        point_close(end[0].edge.end(), p(20.0, 20.0));
        close(middle[0].style.line.width, 3.0);
    }

    #[test]
    fn morph_mixed_line_and_curve_promotes_to_quadratic() {
        let color = Color::new(0, 0, 0, 255);
        let morph = MorphShape::new(vec![morph_edge(
            Edge::line(p(0.0, 0.0), p(10.0, 0.0)),
            Edge::quadratic(p(10.0, 10.0), p(20.0, 20.0), p(30.0, 10.0)),
            style(color, 1.0),
            style(color, 1.0),
        )]);
        let interpolated = morph.at_ratio(0.5);
        match interpolated[0].edge {
            Edge::Quadratic {
                from,
                control,
                to,
            } => {
                point_close(from, p(5.0, 5.0));
                point_close(control, p(12.5, 10.0));
                point_close(to, p(20.0, 5.0));
            }
            _ => panic!("expected quadratic"),
        }
    }

    #[test]
    fn morph_styles_interpolate_colors_and_width() {
        let red = Color::new(255, 0, 0, 255);
        let blue = Color::new(0, 0, 255, 255);
        let black = Color::new(0, 0, 0, 255);
        let white = Color::new(255, 255, 255, 255);
        let morph = MorphShape::new(vec![MorphEdge {
            start: Edge::line(p(0.0, 0.0), p(1.0, 0.0)),
            end: Edge::line(p(0.0, 0.0), p(1.0, 0.0)),
            start_style: MorphStyle {
                fill: FillStyle::Solid(red),
                line: LineStyle::new(2.0, black),
            },
            end_style: MorphStyle {
                fill: FillStyle::Solid(blue),
                line: LineStyle::new(4.0, white),
            },
        }]);
        let middle = morph.at_ratio(0.5);
        assert_eq!(middle[0].style.fill, FillStyle::Solid(Color::new(128, 0, 128, 255)));
        close(middle[0].style.line.width, 3.0);
        assert_eq!(middle[0].style.line.color, Color::new(128, 128, 128, 255));
    }

    #[test]
    fn morph_ratio_is_clamped() {
        let color = Color::new(10, 20, 30, 255);
        let morph = MorphShape::new(vec![morph_edge(
            Edge::line(p(0.0, 0.0), p(1.0, 0.0)),
            Edge::line(p(2.0, 0.0), p(3.0, 0.0)),
            style(color, 1.0),
            style(color, 1.0),
        )]);
        let negative = morph.at_ratio(-1.0);
        let nan = morph.at_ratio(f64::NAN);
        let large = morph.at_ratio(2.0);
        point_close(negative[0].edge.start(), p(0.0, 0.0));
        point_close(nan[0].edge.start(), p(0.0, 0.0));
        point_close(large[0].edge.start(), p(2.0, 0.0));
    }

    #[test]
    fn morph_shape_and_bounds_use_interpolated_edges() {
        let color = Color::new(0, 0, 0, 255);
        let morph = MorphShape::new(vec![morph_edge(
            Edge::line(p(0.0, 0.0), p(10.0, 0.0)),
            Edge::line(p(10.0, 10.0), p(20.0, 10.0)),
            style(color, 1.0),
            style(color, 1.0),
        )]);
        let shape = morph.shape_at_ratio(0.5);
        point_close(shape.contours[0].edges[0].start(), p(5.0, 5.0));
        let bounds = morph.bounds_at_ratio(0.5);
        close(bounds.x, 5.0);
        close(bounds.y, 5.0);
        close(bounds.width, 10.0);
        close(bounds.height, 0.0);
    }

    #[test]
    fn local_global_transform_with_parent() {
        let object = DisplayObject::new(1)
            .with_shape(rectangle(0.0, 0.0, 2.0, 2.0))
            .with_matrix(Matrix::translation(10.0, 20.0));
        let parent = Matrix::scaling(2.0, 2.0);
        assert!(point_in_displayobject_with_parent(&object, p(22.0, 42.0), &parent));
        assert!(!point_in_displayobject_with_parent(&object, p(11.0, 21.0), &parent));
    }

    #[test]
    fn point_in_displayobject_uses_inverse_rotation() {
        let object = DisplayObject::new(1)
            .with_shape(rectangle(0.0, 0.0, 2.0, 1.0))
            .with_matrix(Matrix::rotation(std::f64::consts::FRAC_PI_2));
        assert!(point_in_displayobject(&object, p(-0.5, 1.0)));
        assert!(!point_in_displayobject(&object, p(0.5, 1.0)));
    }

    #[test]
    fn singular_display_transform_does_not_hit() {
        let object = DisplayObject::new(1)
            .with_shape(rectangle(0.0, 0.0, 2.0, 2.0))
            .with_matrix(Matrix::scaling(1.0, 0.0));
        assert!(!point_in_displayobject(&object, p(0.5, 0.5)));
    }

    #[test]
    fn topmost_picking_is_reverse_child_order() {
        let back = DisplayObject::new(1).with_bounds(Rect::new(0.0, 0.0, 10.0, 10.0));
        let front = DisplayObject::new(2).with_bounds(Rect::new(0.0, 0.0, 10.0, 10.0));
        let root = DisplayObject::new(0)
            .with_bounds(Rect::new(0.0, 0.0, 100.0, 100.0))
            .with_child(back)
            .with_child(front);
        assert_eq!(objects_under_point(&root, p(5.0, 5.0)), vec![2, 1, 0]);
        assert_eq!(topmost_object(&root, p(5.0, 5.0)), Some(2));
    }

    #[test]
    fn invisible_subtree_is_skipped() {
        let nested = DisplayObject::new(3).with_bounds(Rect::new(0.0, 0.0, 10.0, 10.0));
        let invisible = DisplayObject::new(2)
            .with_bounds(Rect::new(0.0, 0.0, 10.0, 10.0))
            .with_visible(false)
            .with_child(nested);
        let back = DisplayObject::new(1).with_bounds(Rect::new(0.0, 0.0, 10.0, 10.0));
        let root = DisplayObject::new(0)
            .with_bounds(Rect::new(0.0, 0.0, 100.0, 100.0))
            .with_child(back)
            .with_child(invisible);
        assert_eq!(objects_under_point(&root, p(5.0, 5.0)), vec![1, 0]);
    }

    #[test]
    fn scroll_rect_clips_object_and_children() {
        let child = DisplayObject::new(1).with_bounds(Rect::new(0.0, 0.0, 10.0, 10.0));
        let root = DisplayObject::new(0)
            .with_bounds(Rect::new(0.0, 0.0, 10.0, 10.0))
            .with_scroll_rect(Rect::new(0.0, 0.0, 5.0, 5.0))
            .with_child(child);
        assert!(objects_under_point(&root, p(7.0, 7.0)).is_empty());
        assert_eq!(objects_under_point(&root, p(2.0, 2.0)), vec![1, 0]);
    }

    #[test]
    fn mask_rect_clips_subtree() {
        let child = DisplayObject::new(1).with_bounds(Rect::new(0.0, 0.0, 10.0, 10.0));
        let root = DisplayObject::new(0)
            .with_bounds(Rect::new(0.0, 0.0, 10.0, 10.0))
            .with_mask_rect(Rect::new(0.0, 0.0, 5.0, 5.0))
            .with_child(child);
        assert!(objects_under_point(&root, p(7.0, 7.0)).is_empty());
        assert_eq!(objects_under_point(&root, p(2.0, 2.0)), vec![1, 0]);
    }

    #[test]
    fn pickable_false_suppresses_self_but_not_child() {
        let child = DisplayObject::new(1).with_bounds(Rect::new(0.0, 0.0, 2.0, 2.0));
        let root = DisplayObject::new(0)
            .with_bounds(Rect::new(0.0, 0.0, 10.0, 10.0))
            .with_pickable(false)
            .with_child(child);
        assert_eq!(objects_under_point(&root, p(1.0, 1.0)), vec![1]);
        assert!(objects_under_point(&root, p(5.0, 5.0)).is_empty());
    }

    #[test]
    fn bounds_fallback_and_empty_object() {
        let object = DisplayObject::new(1).with_bounds(Rect::new(1.0, 1.0, 2.0, 2.0));
        assert!(point_in_displayobject(&object, p(2.0, 2.0)));
        assert!(!point_in_displayobject(&object, p(4.0, 4.0)));
        assert!(!point_in_displayobject(&DisplayObject::new(2), p(0.0, 0.0)));
    }

    #[test]
    fn display_object_stroke_can_hit_without_fill() {
        let shape = polygon(&[(0.0, 0.0), (10.0, 0.0)], false);
        let object = DisplayObject::new(1)
            .with_shape(shape)
            .with_fill(false)
            .with_stroke(StrokeStyle::new(2.0));
        assert!(point_in_displayobject(&object, p(5.0, 0.5)));
        assert!(!point_in_displayobject(&object, p(5.0, 2.0)));
    }

    #[test]
    fn nested_transform_picking() {
        let child = DisplayObject::new(1)
            .with_bounds(Rect::new(0.0, 0.0, 2.0, 2.0))
            .with_matrix(Matrix::translation(5.0, 5.0));
        let root = DisplayObject::new(0)
            .with_matrix(Matrix::translation(10.0, 10.0))
            .with_child(child);
        assert_eq!(objects_under_point(&root, p(16.0, 16.0)), vec![1]);
        assert!(objects_under_point(&root, p(6.0, 6.0)).is_empty());
    }

    #[test]
    fn concave_display_shape_picking() {
        let shape = polygon(
            &[(0.0, 0.0), (4.0, 0.0), (4.0, 4.0), (2.0, 2.0), (0.0, 4.0)],
            true,
        );
        let object = DisplayObject::new(1).with_shape(shape);
        assert!(!point_in_displayobject(&object, p(2.0, 3.0)));
        assert!(point_in_displayobject(&object, p(0.5, 3.0)));
    }

    #[test]
    fn scroll_rect_is_evaluated_in_local_transform_space() {
        let child = DisplayObject::new(1).with_bounds(Rect::new(0.0, 0.0, 10.0, 10.0));
        let root = DisplayObject::new(0)
            .with_matrix(Matrix::translation(10.0, 0.0))
            .with_scroll_rect(Rect::new(0.0, 0.0, 5.0, 5.0))
            .with_child(child);
        assert!(objects_under_point(&root, p(17.0, 2.0)).is_empty());
        assert_eq!(objects_under_point(&root, p(12.0, 2.0)), vec![1]);
    }

    #[test]
    fn topmost_order_with_nested_children() {
        let grandchild = DisplayObject::new(3).with_bounds(Rect::new(0.0, 0.0, 5.0, 5.0));
        let child = DisplayObject::new(2)
            .with_bounds(Rect::new(0.0, 0.0, 10.0, 10.0))
            .with_child(grandchild);
        let sibling = DisplayObject::new(4).with_bounds(Rect::new(0.0, 0.0, 10.0, 10.0));
        let root = DisplayObject::new(0)
            .with_bounds(Rect::new(0.0, 0.0, 100.0, 100.0))
            .with_child(child)
            .with_child(sibling);
        // Descendants are above their parent in the display list.
        assert_eq!(objects_under_point(&root, p(2.0, 2.0)), vec![4, 3, 2, 0]);
    }
}
