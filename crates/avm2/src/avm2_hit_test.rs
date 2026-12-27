//! Clean-room, std-only shape hit-testing geometry model for
//! later AVM2 integration, porting Ruffle's behaviour from
//! `core/src/display_object.rs` (`hit_test_shape` /
//! `hit_test_bounds`) and `render/src/shape_utils.rs`.
//!
//! Semantics notes (from Ruffle):
//! * The test point is transformed into the shape's local
//!   space with the inverse of the global matrix; a
//!   bounding-box check happens first in global space.
//! * Fills use a winding-number test: edges are traversed
//!   and the winding number decides containment according to
//!   the fill rule — `NonZero`: `winding != 0`; `EvenOdd`:
//!   `winding & 1 != 0`.
//! * Strokes compare the distance from the point to the
//!   segment/curve against `stroke_width / 2`, where the
//!   effective width is `max(stroke_width, min_width)` and
//!   `min_width` is the 1 px minimum (20 twips in SWF
//!   units) scaled by the local matrix.
//! * Cubic curves are flattened into quadratic segments
//!   with tolerance `0.01` (Ruffle `CUBIC_CURVE_TOLERANCE`)
//!   before winding/distance tests.
//! * `shapeFlag` (DisplayObject.hitTest): when `true`, only
//!   filled/stroked areas count; when `false`, the bounding
//!   box alone decides (stage check is left to the caller).
//!
//! Pure Rust, no external crates, standalone testable with
//! `rustc --edition 2021 --test src/avm2_hit_test.rs`.

use std::fmt;

// ---------------------------------------------------------------------------
// Basic types
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Point {
    pub x: f64,
    pub y: f64,
}

impl Point {
    pub fn new(x: f64, y: f64) -> Point {
        Point { x, y }
    }

    pub fn distance_to(&self, other: Point) -> f64 {
        ((self.x - other.x) * (self.x - other.x) + (self.y - other.y) * (self.y - other.y)).sqrt()
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Rect {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

impl Rect {
    pub fn new(x: f64, y: f64, width: f64, height: f64) -> Rect {
        Rect {
            x,
            y,
            width,
            height,
        }
    }

    pub fn contains(&self, point: Point) -> bool {
        point.x >= self.x
            && point.x < self.x + self.width
            && point.y >= self.y
            && point.y < self.y + self.height
    }

    pub fn union(&self, other: Rect) -> Rect {
        let min_x = self.x.min(other.x);
        let min_y = self.y.min(other.y);
        let max_x = (self.x + self.width).max(other.x + other.width);
        let max_y = (self.y + self.height).max(other.y + other.height);
        Rect::new(min_x, min_y, max_x - min_x, max_y - min_y)
    }

    pub fn is_empty(&self) -> bool {
        self.width <= 0.0 || self.height <= 0.0
    }
}

/// Affine matrix in SWF layout: `x' = a*x + c*y + tx`,
/// `y' = b*x + d*y + ty`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Matrix {
    pub a: f64,
    pub b: f64,
    pub c: f64,
    pub d: f64,
    pub tx: f64,
    pub ty: f64,
}

impl Default for Matrix {
    fn default() -> Matrix {
        Matrix::identity()
    }
}

impl Matrix {
    pub fn identity() -> Matrix {
        Matrix {
            a: 1.0,
            b: 0.0,
            c: 0.0,
            d: 1.0,
            tx: 0.0,
            ty: 0.0,
        }
    }

    pub fn translate(tx: f64, ty: f64) -> Matrix {
        Matrix {
            tx,
            ty,
            ..Matrix::identity()
        }
    }

    pub fn scale(sx: f64, sy: f64) -> Matrix {
        Matrix {
            a: sx,
            d: sy,
            ..Matrix::identity()
        }
    }

    pub fn rotate(radians: f64) -> Matrix {
        let (sin, cos) = radians.sin_cos();
        Matrix {
            a: cos,
            b: sin,
            c: -sin,
            d: cos,
            ..Matrix::identity()
        }
    }

    pub fn apply(&self, point: Point) -> Point {
        Point::new(
            self.a * point.x + self.c * point.y + self.tx,
            self.b * point.x + self.d * point.y + self.ty,
        )
    }

    pub fn inverse(&self) -> Option<Matrix> {
        let determinant = self.a * self.d - self.c * self.b;
        if determinant.abs() < f64::EPSILON {
            return None;
        }
        Some(Matrix {
            a: self.d / determinant,
            b: -self.b / determinant,
            c: -self.c / determinant,
            d: self.a / determinant,
            tx: (self.c * self.ty - self.d * self.tx) / determinant,
            ty: (self.b * self.tx - self.a * self.ty) / determinant,
        })
    }

    /// Scale factor for stroke widths: the average of the
    /// column norms (Ruffle's `stroke_minimum_width`).
    pub fn scale_factor(&self) -> f64 {
        ((self.a * self.a + self.b * self.b).sqrt() + (self.c * self.c + self.d * self.d).sqrt()) * 0.5
    }
}

// ---------------------------------------------------------------------------
// Paths
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum PathCommand {
    MoveTo(Point),
    LineTo(Point),
    QuadraticCurveTo { control: Point, anchor: Point },
    CubicCurveTo {
        control_a: Point,
        control_b: Point,
        anchor: Point,
    },
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct ShapePath {
    pub commands: Vec<PathCommand>,
    /// Whether this path contributes to the fill.
    pub fill: bool,
    /// Stroke width in local units (0 = no stroke).
    pub stroke_width: f64,
}

impl ShapePath {
    pub fn new() -> ShapePath {
        ShapePath::default()
    }

    pub fn move_to(&mut self, point: Point) -> &mut Self {
        self.commands.push(PathCommand::MoveTo(point));
        self
    }

    pub fn line_to(&mut self, point: Point) -> &mut Self {
        self.commands.push(PathCommand::LineTo(point));
        self
    }

    pub fn quadratic_curve_to(&mut self, control: Point, anchor: Point) -> &mut Self {
        self.commands.push(PathCommand::QuadraticCurveTo { control, anchor });
        self
    }

    pub fn cubic_curve_to(&mut self, control_a: Point, control_b: Point, anchor: Point) -> &mut Self {
        self.commands.push(PathCommand::CubicCurveTo {
            control_a,
            control_b,
            anchor,
        });
        self
    }

    pub fn close(&mut self) -> &mut Self {
        if let Some(last) = self
            .commands
            .iter()
            .rev()
            .find(|command| !matches!(command, PathCommand::MoveTo(_)))
        {
            match *last {
                PathCommand::LineTo(point)
                | PathCommand::QuadraticCurveTo { anchor: point, .. }
                | PathCommand::CubicCurveTo { anchor: point, .. } => {
                    self.line_to(point);
                }
                _ => {}
            }
        }
        self
    }

    pub fn current_point(&self) -> Option<Point> {
        self.commands.iter().rev().find_map(|command| match command {
            PathCommand::MoveTo(point)
            | PathCommand::LineTo(point)
            | PathCommand::QuadraticCurveTo { anchor: point, .. }
            | PathCommand::CubicCurveTo { anchor: point, .. } => Some(*point),
            _ => None,
        })
    }

    /// Flatten all curves into a polyline of points (starting
    /// with the first MoveTo). `tolerance` is the maximum
    /// deviation allowed when subdividing quadratics/cubics.
    pub fn flatten(&self, tolerance: f64) -> Vec<Point> {
        let tolerance = tolerance.max(f64::EPSILON);
        let mut points = Vec::new();
        let mut current = Point::new(0.0, 0.0);
        let mut start = Point::new(0.0, 0.0);
        for command in &self.commands {
            match *command {
                PathCommand::MoveTo(point) => {
                    current = point;
                    start = point;
                    points.push(point);
                }
                PathCommand::LineTo(point) => {
                    current = point;
                    points.push(point);
                }
                PathCommand::QuadraticCurveTo { control, anchor } => {
                    flatten_quadratic(current, control, anchor, tolerance, &mut points);
                    current = anchor;
                }
                PathCommand::CubicCurveTo {
                    control_a,
                    control_b,
                    anchor,
                } => {
                    flatten_cubic(current, control_a, control_b, anchor, tolerance, &mut points);
                    current = anchor;
                }
            }
        }
        let _ = start;
        points
    }

    pub fn bounds(&self) -> Option<Rect> {
        let points = self.flatten(0.01);
        if points.is_empty() {
            return None;
        }
        let mut min_x = f64::INFINITY;
        let mut min_y = f64::INFINITY;
        let mut max_x = f64::NEG_INFINITY;
        let mut max_y = f64::NEG_INFINITY;
        for point in points {
            min_x = min_x.min(point.x);
            min_y = min_y.min(point.y);
            max_x = max_x.max(point.x);
            max_y = max_y.max(point.y);
        }
        Some(Rect::new(min_x, min_y, max_x - min_x, max_y - min_y))
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct PathSet {
    pub paths: Vec<ShapePath>,
    pub fill_rule: FillRule,
}

impl PathSet {
    pub fn new(fill_rule: FillRule) -> PathSet {
        PathSet {
            paths: Vec::new(),
            fill_rule,
        }
    }

    pub fn add(&mut self, path: ShapePath) -> &mut Self {
        self.paths.push(path);
        self
    }

    pub fn bounds(&self) -> Option<Rect> {
        self.paths
            .iter()
            .filter_map(|path| path.bounds())
            .reduce(|acc, rect| acc.union(rect))
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum FillRule {
    #[default]
    EvenOdd,
    NonZero,
}

impl FillRule {
    pub fn hit_test(self, winding_number: i32) -> bool {
        match self {
            FillRule::EvenOdd => winding_number & 0b1 != 0,
            FillRule::NonZero => winding_number != 0,
        }
    }
}

// ---------------------------------------------------------------------------
// Flattening
// ---------------------------------------------------------------------------

const CUBIC_CURVE_TOLERANCE: f64 = 0.01;

fn quadratic_point(start: Point, control: Point, anchor: Point, t: f64) -> Point {
    let mt = 1.0 - t;
    Point::new(
        mt * mt * start.x + 2.0 * mt * t * control.x + t * t * anchor.x,
        mt * mt * start.y + 2.0 * mt * t * control.y + t * t * anchor.y,
    )
}

fn quadratic_distance(start: Point, control: Point, anchor: Point, t: f64) -> f64 {
    // Distance from the curve point at t to the chord at t.
    let chord = Point::new(
        start.x + (anchor.x - start.x) * t,
        start.y + (anchor.y - start.y) * t,
    );
    quadratic_point(start, control, anchor, t).distance_to(chord)
}

fn flatten_quadratic(start: Point, control: Point, anchor: Point, tolerance: f64, out: &mut Vec<Point>) {
    let mut stack: Vec<(Point, Point, Point)> = vec![(start, control, anchor)];
    while let Some((p0, p1, p2)) = stack.pop() {
        let deviation = quadratic_distance(p0, p1, p2, 0.5);
        if deviation <= tolerance || p0.distance_to(p2) <= tolerance {
            out.push(p2);
        } else {
            let mid01 = Point::new((p0.x + p1.x) * 0.5, (p0.y + p1.y) * 0.5);
            let mid12 = Point::new((p1.x + p2.x) * 0.5, (p1.y + p2.y) * 0.5);
            let mid = Point::new((mid01.x + mid12.x) * 0.5, (mid01.y + mid12.y) * 0.5);
            stack.push((mid01, mid, p2));
            stack.push((p0, mid01, mid));
        }
    }
}

fn cubic_point(start: Point, control_a: Point, control_b: Point, anchor: Point, t: f64) -> Point {
    let mt = 1.0 - t;
    Point::new(
        mt * mt * mt * start.x
            + 3.0 * mt * mt * t * control_a.x
            + 3.0 * mt * t * t * control_b.x
            + t * t * t * anchor.x,
        mt * mt * mt * start.y
            + 3.0 * mt * mt * t * control_a.y
            + 3.0 * mt * t * t * control_b.y
            + t * t * t * anchor.y,
    )
}

fn flatten_cubic(
    start: Point,
    control_a: Point,
    control_b: Point,
    anchor: Point,
    tolerance: f64,
    out: &mut Vec<Point>,
) {
    // Subdivide the cubic into quadratics, then flatten each
    // quadratic (mirroring Ruffle's for_each_quadratic_bezier).
    let mut stack: Vec<(Point, Point, Point, Point)> = vec![(start, control_a, control_b, anchor)];
    while let Some((p0, p1, p2, p3)) = stack.pop() {
        let mid = cubic_point(p0, p1, p2, p3, 0.5);
        let chord = Point::new((p0.x + p3.x) * 0.5, (p0.y + p3.y) * 0.5);
        if mid.distance_to(chord) <= tolerance || p0.distance_to(p3) <= tolerance {
            // Approximate this cubic segment with a quadratic
            // through its midpoint: the quadratic at t=0.5 is
            // (p0 + 2*control + p3)/4, so control must be
            // 2*mid - (p0 + p3)/2.
            let quad_control = Point::new(
                2.0 * mid.x - (p0.x + p3.x) * 0.5,
                2.0 * mid.y - (p0.y + p3.y) * 0.5,
            );
            flatten_quadratic(p0, quad_control, p3, tolerance, out);
        } else {
            let mid01 = Point::new((p0.x + p1.x) * 0.5, (p0.y + p1.y) * 0.5);
            let mid12 = Point::new((p1.x + p2.x) * 0.5, (p1.y + p2.y) * 0.5);
            let mid23 = Point::new((p2.x + p3.x) * 0.5, (p2.y + p3.y) * 0.5);
            let mid012 = Point::new((mid01.x + mid12.x) * 0.5, (mid01.y + mid12.y) * 0.5);
            let mid123 = Point::new((mid12.x + mid23.x) * 0.5, (mid12.y + mid23.y) * 0.5);
            let center = Point::new((mid012.x + mid123.x) * 0.5, (mid012.y + mid123.y) * 0.5);
            stack.push((center, mid123, mid23, p3));
            stack.push((p0, mid01, mid012, center));
        }
    }
}

// ---------------------------------------------------------------------------
// Winding numbers
// ---------------------------------------------------------------------------

/// Winding number contribution of a straight edge, following
/// the standard scan-line algorithm used by Ruffle.
fn winding_number_line(test: Point, start: Point, end: Point) -> i32 {
    if start.y <= test.y {
        if end.y > test.y && is_left(start, end, test) > 0.0 {
            return 1;
        }
    } else if end.y <= test.y && is_left(start, end, test) < 0.0 {
        return -1;
    }
    0
}

fn is_left(start: Point, end: Point, test: Point) -> f64 {
    (end.x - start.x) * (test.y - start.y) - (test.x - start.x) * (end.y - start.y)
}

fn winding_number_curve(test: Point, start: Point, control: Point, anchor: Point) -> i32 {
    let mut points = Vec::new();
    flatten_quadratic(start, control, anchor, CUBIC_CURVE_TOLERANCE, &mut points);
    let mut total = 0;
    let mut previous = start;
    for point in points {
        total += winding_number_line(test, previous, point);
        previous = point;
    }
    total
}

fn point_in_path(path: &ShapePath, test: Point) -> i32 {
    let mut winding = 0;
    let mut current = Point::new(0.0, 0.0);
    let mut start = Point::new(0.0, 0.0);
    for command in &path.commands {
        match *command {
            PathCommand::MoveTo(point) => {
                current = point;
                start = point;
            }
            PathCommand::LineTo(point) => {
                winding += winding_number_line(test, current, point);
                current = point;
            }
            PathCommand::QuadraticCurveTo { control, anchor } => {
                winding += winding_number_curve(test, current, control, anchor);
                current = anchor;
            }
            PathCommand::CubicCurveTo {
                control_a,
                control_b,
                anchor,
            } => {
                let mut points = Vec::new();
                flatten_cubic(current, control_a, control_b, anchor, CUBIC_CURVE_TOLERANCE, &mut points);
                for point in points {
                    winding += winding_number_line(test, current, point);
                    current = point;
                }
            }
        }
    }
    if current != start {
        winding += winding_number_line(test, current, start);
    }
    winding
}

// ---------------------------------------------------------------------------
// Stroke distance
// ---------------------------------------------------------------------------

pub fn distance_to_segment(point: Point, start: Point, end: Point) -> f64 {
    let dx = end.x - start.x;
    let dy = end.y - start.y;
    let length_sq = dx * dx + dy * dy;
    if length_sq == 0.0 {
        return point.distance_to(start);
    }
    let mut t = ((point.x - start.x) * dx + (point.y - start.y) * dy) / length_sq;
    t = t.clamp(0.0, 1.0);
    point.distance_to(Point::new(start.x + t * dx, start.y + t * dy))
}

fn distance_to_curve(test: Point, start: Point, control: Point, anchor: Point) -> f64 {
    let mut points = Vec::new();
    flatten_quadratic(start, control, anchor, CUBIC_CURVE_TOLERANCE, &mut points);
    let mut previous = start;
    let mut best = f64::INFINITY;
    for point in points {
        best = best.min(distance_to_segment(test, previous, point));
        previous = point;
    }
    best
}

fn distance_to_cubic(test: Point, start: Point, control_a: Point, control_b: Point, anchor: Point) -> f64 {
    let mut points = Vec::new();
    flatten_cubic(start, control_a, control_b, anchor, CUBIC_CURVE_TOLERANCE, &mut points);
    let mut previous = start;
    let mut best = f64::INFINITY;
    for point in points {
        best = best.min(distance_to_segment(test, previous, point));
        previous = point;
    }
    best
}

fn path_stroke_distance(path: &ShapePath, test: Point) -> f64 {
    let mut best = f64::INFINITY;
    let mut current = Point::new(0.0, 0.0);
    let mut start = Point::new(0.0, 0.0);
    for command in &path.commands {
        match *command {
            PathCommand::MoveTo(point) => {
                current = point;
                start = point;
            }
            PathCommand::LineTo(point) => {
                best = best.min(distance_to_segment(test, current, point));
                current = point;
            }
            PathCommand::QuadraticCurveTo { control, anchor } => {
                best = best.min(distance_to_curve(test, current, control, anchor));
                current = anchor;
            }
            PathCommand::CubicCurveTo {
                control_a,
                control_b,
                anchor,
            } => {
                best = best.min(distance_to_cubic(test, current, control_a, control_b, anchor));
                current = anchor;
            }
        }
    }
    let _ = start;
    best
}

// ---------------------------------------------------------------------------
// Hit testing
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct HitTestOptions {
    pub skip_invisible: bool,
}

impl Default for HitTestOptions {
    fn default() -> HitTestOptions {
        HitTestOptions {
            skip_invisible: false,
        }
    }
}

#[derive(Clone, Debug, Default)]
pub struct DisplayObjectLike {
    pub name: String,
    pub visible: bool,
    pub paths: PathSet,
    /// Global-to-local matrix (inverse of the world matrix).
    pub global_to_local: Matrix,
    /// World-space bounding box (used for the pre-check and
    /// for `shape_flag == false`).
    pub world_bounds: Option<Rect>,
}

impl DisplayObjectLike {
    pub fn new(name: &str, paths: PathSet) -> DisplayObjectLike {
        DisplayObjectLike {
            name: name.to_string(),
            visible: true,
            paths,
            global_to_local: Matrix::identity(),
            world_bounds: None,
        }
    }

    pub fn set_matrix(&mut self, world_matrix: Matrix) {
        self.global_to_local = world_matrix.inverse().unwrap_or(Matrix::identity());
    }

    pub fn hit_test_bounds(&self, point: Point) -> bool {
        match self.world_bounds {
            Some(rect) => rect.contains(point),
            None => self.paths.bounds().map_or(false, |rect| rect.contains(point)),
        }
    }

    /// DisplayObject.hitTest semantics: when `shape_flag` is
    /// false, only the bounding box decides; when true, the
    /// point (in global space) is transformed to local space
    /// and tested against fills and strokes. The stage check
    /// is left to the caller.
    pub fn hit_test(&self, point: Point, shape_flag: bool, options: HitTestOptions) -> bool {
        if options.skip_invisible && !self.visible {
            return false;
        }
        if !self.hit_test_bounds(point) {
            return false;
        }
        if !shape_flag {
            return true;
        }
        let local = self.global_to_local.apply(point);
        hit_test_point(local, &self.paths)
    }
}

/// Test a local-space point against a path set (fills via
/// winding number, strokes via half-width distance with the
/// 1 px minimum).
pub fn hit_test_point(local_point: Point, paths: &PathSet) -> bool {
    // Accumulate winding across all fill paths (Ruffle
    // accumulates per style layer), then apply the fill rule
    // once to the total.
    let mut winding = 0;
    for path in &paths.paths {
        if path.fill {
            winding += point_in_path(path, local_point);
        }
    }
    if paths.fill_rule.hit_test(winding) {
        return true;
    }
    // Stroke test with the minimum-width rule.
    for path in &paths.paths {
        if path.stroke_width > 0.0 {
            let half_width = (path.stroke_width * 0.5).max(0.5);
            if path_stroke_distance(path, local_point) <= half_width {
                return true;
            }
        }
    }
    false
}

/// Convenience: test a local-space point against a single
/// path (fill only when `fill`, stroke when width > 0).
pub fn hit_test_path(local_point: Point, path: &ShapePath, fill_rule: FillRule) -> bool {
    if path.fill && fill_rule.hit_test(point_in_path(path, local_point)) {
        return true;
    }
    if path.stroke_width > 0.0 {
        let half_width = (path.stroke_width * 0.5).max(0.5);
        if path_stroke_distance(path, local_point) <= half_width {
            return true;
        }
    }
    false
}

#[derive(Clone, Debug)]
pub struct ShapeHitTestResult {
    pub hit: bool,
    pub winding_number: i32,
    pub stroke_distance: f64,
}

impl fmt::Display for ShapeHitTestResult {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "ShapeHitTestResult(hit={}, winding={}, stroke_distance={:.3})",
            self.hit, self.winding_number, self.stroke_distance
        )
    }
}

pub fn debug_hit_test(local_point: Point, paths: &PathSet) -> ShapeHitTestResult {
    let mut winding = 0;
    let mut stroke_distance = f64::INFINITY;
    for path in &paths.paths {
        winding += point_in_path(path, local_point);
        stroke_distance = stroke_distance.min(path_stroke_distance(path, local_point));
    }
    ShapeHitTestResult {
        hit: hit_test_point(local_point, paths),
        winding_number: winding,
        stroke_distance,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn square(fill: bool) -> ShapePath {
        let mut path = ShapePath::new();
        path.fill = fill;
        path.move_to(Point::new(0.0, 0.0))
            .line_to(Point::new(10.0, 0.0))
            .line_to(Point::new(10.0, 10.0))
            .line_to(Point::new(0.0, 10.0))
            .close();
        path
    }

    fn ring(fill_rule: FillRule) -> PathSet {
        let mut outer = square(true);
        let mut inner = ShapePath::new();
        inner.fill = true;
        inner
            .move_to(Point::new(3.0, 3.0))
            .line_to(Point::new(3.0, 7.0))
            .line_to(Point::new(7.0, 7.0))
            .line_to(Point::new(7.0, 3.0))
            .close();
        let mut set = PathSet::new(fill_rule);
        set.add(outer);
        set.add(inner);
        set
    }

    #[test]
    fn square_fill_inside_outside() {
        let mut set = PathSet::new(FillRule::EvenOdd);
        set.add(square(true));
        assert!(hit_test_point(Point::new(5.0, 5.0), &set));
        assert!(!hit_test_point(Point::new(15.0, 5.0), &set));
        assert!(!hit_test_point(Point::new(-1.0, 5.0), &set));
    }

    #[test]
    fn even_odd_hole_vs_nonzero() {
        let even = ring(FillRule::EvenOdd);
        assert!(hit_test_point(Point::new(1.0, 1.0), &even));
        assert!(!hit_test_point(Point::new(5.0, 5.0), &even));
        let nonzero = ring(FillRule::NonZero);
        // Inner path wound opposite: winding cancels -> hole.
        assert!(!hit_test_point(Point::new(5.0, 5.0), &nonzero));
        // Same-winding inner path fills under NonZero.
        let mut same_winding = PathSet::new(FillRule::NonZero);
        same_winding.add(square(true));
        let mut inner = ShapePath::new();
        inner.fill = true;
        inner
            .move_to(Point::new(3.0, 3.0))
            .line_to(Point::new(7.0, 3.0))
            .line_to(Point::new(7.0, 7.0))
            .line_to(Point::new(3.0, 7.0))
            .close();
        same_winding.add(inner);
        assert!(hit_test_point(Point::new(5.0, 5.0), &same_winding));
    }

    #[test]
    fn fill_rule_hit_test_values() {
        assert!(FillRule::EvenOdd.hit_test(1));
        assert!(!FillRule::EvenOdd.hit_test(2));
        assert!(FillRule::EvenOdd.hit_test(-3));
        assert!(FillRule::NonZero.hit_test(2));
        assert!(!FillRule::NonZero.hit_test(0));
    }

    #[test]
    fn stroke_half_width() {
        let mut path = square(false);
        path.stroke_width = 2.0;
        assert!(hit_test_path(Point::new(5.0, 0.5), &path, FillRule::EvenOdd));
        assert!(hit_test_path(Point::new(5.0, -0.5), &path, FillRule::EvenOdd));
        assert!(!hit_test_path(Point::new(5.0, 2.0), &path, FillRule::EvenOdd));
        assert!(!hit_test_path(Point::new(5.0, 5.0), &path, FillRule::EvenOdd));
    }

    #[test]
    fn stroke_minimum_width() {
        let mut path = square(false);
        path.stroke_width = 0.2;
        // Minimum 1 px -> half width 0.5 still applies.
        assert!(hit_test_path(Point::new(5.0, -0.4), &path, FillRule::EvenOdd));
        assert!(!hit_test_path(Point::new(5.0, -0.6), &path, FillRule::EvenOdd));
    }

    #[test]
    fn quadratic_curve_fill() {
        let mut path = ShapePath::new();
        path.fill = true;
        path.move_to(Point::new(0.0, 0.0))
            .quadratic_curve_to(Point::new(5.0, 10.0), Point::new(10.0, 0.0))
            .close();
        let mut set = PathSet::new(FillRule::EvenOdd);
        set.add(path);
        assert!(hit_test_point(Point::new(5.0, 4.0), &set));
        assert!(!hit_test_point(Point::new(5.0, 6.0), &set));
    }

    #[test]
    fn cubic_curve_fill() {
        let mut path = ShapePath::new();
        path.fill = true;
        path.move_to(Point::new(0.0, 0.0))
            .cubic_curve_to(Point::new(0.0, 10.0), Point::new(10.0, 10.0), Point::new(10.0, 0.0))
            .close();
        let mut set = PathSet::new(FillRule::EvenOdd);
        set.add(path);
        assert!(hit_test_point(Point::new(5.0, 5.0), &set));
        assert!(!hit_test_point(Point::new(5.0, 8.0), &set));
    }

    #[test]
    fn cubic_curve_flattening() {
        let mut path = ShapePath::new();
        path.move_to(Point::new(0.0, 0.0))
            .cubic_curve_to(Point::new(0.0, 10.0), Point::new(10.0, 10.0), Point::new(10.0, 0.0));
        let points = path.flatten(0.01);
        assert!(points.len() > 4);
        assert_eq!(points.last().copied(), Some(Point::new(10.0, 0.0)));
        assert_eq!(points.first().copied(), Some(Point::new(0.0, 0.0)));
    }

    #[test]
    fn stroke_distance_to_curve() {
        let mut path = ShapePath::new();
        path.move_to(Point::new(0.0, 0.0))
            .quadratic_curve_to(Point::new(5.0, 10.0), Point::new(10.0, 0.0));
        path.stroke_width = 1.0;
        // The curve peak is at (5, 5).
        assert!(hit_test_path(Point::new(5.0, 5.4), &path, FillRule::EvenOdd));
        assert!(!hit_test_path(Point::new(5.0, 7.0), &path, FillRule::EvenOdd));
    }

    #[test]
    fn distance_to_segment_clamps() {
        assert_eq!(distance_to_segment(Point::new(3.0, 4.0), Point::new(0.0, 0.0), Point::new(3.0, 0.0)), 4.0);
        assert!((distance_to_segment(Point::new(6.0, 0.0), Point::new(0.0, 0.0), Point::new(3.0, 0.0)) - 3.0).abs() < 1e-9);
    }

    #[test]
    fn matrix_inverse_roundtrip() {
        let matrix = Matrix::translate(10.0, 20.0);
        let inverse = matrix.inverse().unwrap();
        let point = Point::new(15.0, 25.0);
        assert_eq!(inverse.apply(matrix.apply(point)), point);
        let scaled = Matrix::scale(2.0, 3.0);
        assert_eq!(scaled.apply(Point::new(1.0, 1.0)), Point::new(2.0, 3.0));
        let singular = Matrix {
            a: 0.0,
            b: 0.0,
            c: 0.0,
            d: 0.0,
            ..Matrix::identity()
        };
        assert!(singular.inverse().is_none());
    }

    #[test]
    fn matrix_rotation() {
        let rotated = Matrix::rotate(std::f64::consts::FRAC_PI_2).apply(Point::new(1.0, 0.0));
        assert!((rotated.x - 0.0).abs() < 1e-9);
        assert!((rotated.y - 1.0).abs() < 1e-9);
    }

    #[test]
    fn display_object_shape_flag() {
        let mut set = PathSet::new(FillRule::EvenOdd);
        set.add(square(true));
        let object = DisplayObjectLike::new("box", set);
        // shapeFlag=false: bounds only.
        assert!(object.hit_test(Point::new(5.0, 5.0), false, HitTestOptions::default()));
        assert!(!object.hit_test(Point::new(20.0, 20.0), false, HitTestOptions::default()));
        // shapeFlag=true: same for a solid square.
        assert!(object.hit_test(Point::new(5.0, 5.0), true, HitTestOptions::default()));
        assert!(!object.hit_test(Point::new(20.0, 20.0), true, HitTestOptions::default()));
    }

    #[test]
    fn display_object_transformed() {
        let mut set = PathSet::new(FillRule::EvenOdd);
        set.add(square(true));
        let mut object = DisplayObjectLike::new("box", set);
        object.set_matrix(Matrix::translate(100.0, 100.0));
        object.world_bounds = Some(Rect::new(100.0, 100.0, 10.0, 10.0));
        assert!(object.hit_test(Point::new(105.0, 105.0), true, HitTestOptions::default()));
        assert!(!object.hit_test(Point::new(5.0, 5.0), true, HitTestOptions::default()));
    }

    #[test]
    fn display_object_scaled() {
        let mut set = PathSet::new(FillRule::EvenOdd);
        set.add(square(true));
        let mut object = DisplayObjectLike::new("box", set);
        object.set_matrix(Matrix::scale(2.0, 2.0));
        object.world_bounds = Some(Rect::new(0.0, 0.0, 20.0, 20.0));
        assert!(object.hit_test(Point::new(19.0, 19.0), true, HitTestOptions::default()));
        assert!(!object.hit_test(Point::new(21.0, 21.0), true, HitTestOptions::default()));
    }

    #[test]
    fn skip_invisible_option() {
        let mut set = PathSet::new(FillRule::EvenOdd);
        set.add(square(true));
        let mut object = DisplayObjectLike::new("box", set);
        object.visible = false;
        assert!(object.hit_test(Point::new(5.0, 5.0), true, HitTestOptions::default()));
        assert!(!object.hit_test(
            Point::new(5.0, 5.0),
            true,
            HitTestOptions {
                skip_invisible: true,
            }
        ));
    }

    #[test]
    fn path_bounds_and_current_point() {
        let mut path = ShapePath::new();
        path.move_to(Point::new(1.0, 2.0)).line_to(Point::new(5.0, 6.0));
        assert_eq!(path.current_point(), Some(Point::new(5.0, 6.0)));
        assert_eq!(path.bounds(), Some(Rect::new(1.0, 2.0, 4.0, 4.0)));
        assert_eq!(ShapePath::new().bounds(), None);
    }

    #[test]
    fn path_set_bounds_union() {
        let mut set = PathSet::new(FillRule::EvenOdd);
        set.add(square(true));
        let mut other = ShapePath::new();
        other.move_to(Point::new(20.0, 0.0)).line_to(Point::new(30.0, 0.0));
        set.add(other);
        assert_eq!(set.bounds(), Some(Rect::new(0.0, 0.0, 30.0, 10.0)));
    }

    #[test]
    fn rect_contains_and_union() {
        let rect = Rect::new(0.0, 0.0, 10.0, 10.0);
        assert!(rect.contains(Point::new(5.0, 5.0)));
        assert!(!rect.contains(Point::new(10.0, 5.0)));
        assert_eq!(rect.union(Rect::new(5.0, 5.0, 10.0, 10.0)), Rect::new(0.0, 0.0, 15.0, 15.0));
        assert!(Rect::new(0.0, 0.0, 0.0, 5.0).is_empty());
    }

    #[test]
    fn debug_hit_test_reports_winding() {
        let mut set = PathSet::new(FillRule::EvenOdd);
        set.add(square(true));
        let inside = debug_hit_test(Point::new(5.0, 5.0), &set);
        assert!(inside.hit);
        assert_ne!(inside.winding_number, 0);
        let outside = debug_hit_test(Point::new(50.0, 50.0), &set);
        assert!(!outside.hit);
        assert_eq!(outside.winding_number, 0);
        assert!(inside.to_string().contains("hit=true"));
    }

    #[test]
    fn open_path_closes_for_fill() {
        let mut path = ShapePath::new();
        path.fill = true;
        path.move_to(Point::new(0.0, 0.0))
            .line_to(Point::new(10.0, 0.0))
            .line_to(Point::new(10.0, 10.0));
        let mut set = PathSet::new(FillRule::EvenOdd);
        set.add(path);
        // Triangle via implicit close.
        assert!(hit_test_point(Point::new(8.0, 2.0), &set));
        assert!(!hit_test_point(Point::new(2.0, 8.0), &set));
    }

    #[test]
    fn matrix_scale_factor() {
        assert_eq!(Matrix::identity().scale_factor(), 1.0);
        assert_eq!(Matrix::scale(2.0, 4.0).scale_factor(), 3.0);
    }

    #[test]
    fn point_distance() {
        assert_eq!(Point::new(0.0, 0.0).distance_to(Point::new(3.0, 4.0)), 5.0);
    }

    #[test]
    fn quadratic_flattening_subdivides() {
        let mut path = ShapePath::new();
        path.move_to(Point::new(0.0, 0.0))
            .quadratic_curve_to(Point::new(5.0, 10.0), Point::new(10.0, 0.0));
        let coarse = path.flatten(10.0);
        let fine = path.flatten(0.01);
        assert!(fine.len() > coarse.len());
        assert_eq!(fine.last().copied(), Some(Point::new(10.0, 0.0)));
    }

    #[test]
    fn stroke_on_cubic_curve() {
        let mut path = ShapePath::new();
        path.move_to(Point::new(0.0, 0.0))
            .cubic_curve_to(Point::new(0.0, 10.0), Point::new(10.0, 10.0), Point::new(10.0, 0.0));
        path.stroke_width = 1.0;
        // Peak of the curve is at (5, 7.5).
        assert!(hit_test_path(Point::new(5.0, 7.4), &path, FillRule::EvenOdd));
        assert!(!hit_test_path(Point::new(5.0, 5.0), &path, FillRule::EvenOdd));
    }

    #[test]
    fn pathset_stroke_hit() {
        let mut path = square(false);
        path.stroke_width = 2.0;
        let mut set = PathSet::new(FillRule::EvenOdd);
        set.add(path);
        assert!(hit_test_point(Point::new(5.0, -0.5), &set));
        assert!(!hit_test_point(Point::new(5.0, 5.0), &set));
    }

    #[test]
    fn nonzero_same_direction_fills_overlap() {
        let mut set = PathSet::new(FillRule::NonZero);
        set.add(square(true));
        let mut inner = ShapePath::new();
        inner.fill = true;
        inner
            .move_to(Point::new(3.0, 3.0))
            .line_to(Point::new(7.0, 3.0))
            .line_to(Point::new(7.0, 7.0))
            .line_to(Point::new(3.0, 7.0))
            .close();
        set.add(inner.clone());
        assert!(hit_test_point(Point::new(5.0, 5.0), &set));
        let mut even = PathSet::new(FillRule::EvenOdd);
        even.add(square(true));
        even.add(inner);
        assert!(!hit_test_point(Point::new(5.0, 5.0), &even));
    }

    #[test]
    fn display_object_rotated() {
        let mut set = PathSet::new(FillRule::EvenOdd);
        set.add(square(true));
        let mut object = DisplayObjectLike::new("box", set);
        object.set_matrix(Matrix::rotate(std::f64::consts::FRAC_PI_2));
        // Bounds pre-check uses local bounds when world_bounds is unset,
        // so set an explicit world box covering the rotated square.
        object.world_bounds = Some(Rect::new(-10.0, 0.0, 10.0, 10.0));
        assert!(object.hit_test(Point::new(-5.0, 5.0), true, HitTestOptions::default()));
        assert!(!object.hit_test(Point::new(5.0, 5.0), true, HitTestOptions::default()));
    }

    #[test]
    fn debug_hit_test_stroke_distance() {
        let mut path = square(false);
        path.stroke_width = 2.0;
        let mut set = PathSet::new(FillRule::EvenOdd);
        set.add(path);
        let result = debug_hit_test(Point::new(5.0, 3.0), &set);
        assert!(!result.hit);
        assert!((result.stroke_distance - 3.0).abs() < 1e-9);
    }

    #[test]
    fn path_close_appends_line() {
        let mut path = ShapePath::new();
        path.move_to(Point::new(0.0, 0.0))
            .line_to(Point::new(10.0, 0.0))
            .line_to(Point::new(10.0, 10.0))
            .close();
        assert!(matches!(path.commands.last(), Some(PathCommand::LineTo(p)) if *p == Point::new(10.0, 10.0)));
        assert_eq!(path.commands.len(), 4);
    }

    #[test]
    fn matrix_inverse_of_rotation() {
        let matrix = Matrix::rotate(0.7);
        let inverse = matrix.inverse().unwrap();
        let point = Point::new(3.0, -2.0);
        let round = inverse.apply(matrix.apply(point));
        assert!((round.x - point.x).abs() < 1e-9);
        assert!((round.y - point.y).abs() < 1e-9);
    }

    #[test]
    fn stroke_only_path_no_fill() {
        let mut path = square(false);
        path.stroke_width = 1.0;
        assert!(!hit_test_path(Point::new(5.0, 5.0), &path, FillRule::EvenOdd));
        assert!(hit_test_path(Point::new(5.0, 0.0), &path, FillRule::EvenOdd));
    }
}
