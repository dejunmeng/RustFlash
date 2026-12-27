pub const TWIPS_PER_PIXEL: f64 = 20.0;
pub const DEFAULT_FLATTEN_TOLERANCE: f64 = 0.25;
pub const MAX_CURVE_SEGMENTS: usize = 16_384;
pub const MAX_CURVE_DEPTH: usize = 20;

pub type Twip = i32;

/// A point in pixel coordinates.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Point {
    pub x: f64,
    pub y: f64,
}

impl Point {
    pub fn new(x: f64, y: f64) -> Self {
        Point { x, y }
    }

    pub fn lerp(self, other: Point, t: f64) -> Point {
        Point::new(
            self.x + (other.x - self.x) * t,
            self.y + (other.y - self.y) * t,
        )
    }

    pub fn distance_to(self, other: Point) -> f64 {
        (self.x - other.x).hypot(self.y - other.y)
    }

    pub fn dot(self, other: Point) -> f64 {
        self.x * other.x + self.y * other.y
    }

    pub fn cross(self, other: Point) -> f64 {
        self.x * other.y - self.y * other.x
    }
}

/// An axis-aligned rectangle in pixel coordinates. Negative dimensions are
/// normalized by `new`, so containment and union are well-defined.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Rect {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

impl Rect {
    pub fn new(x: f64, y: f64, width: f64, height: f64) -> Self {
        let (x, width) = if width < 0.0 {
            (x + width, -width)
        } else {
            (x, width)
        };
        let (y, height) = if height < 0.0 {
            (y + height, -height)
        } else {
            (y, height)
        };
        Rect { x, y, width, height }
    }

    pub fn from_points(a: Point, b: Point) -> Self {
        Rect::new(
            a.x.min(b.x),
            a.y.min(b.y),
            (a.x - b.x).abs(),
            (a.y - b.y).abs(),
        )
    }

    pub fn from_twips(x: Twip, y: Twip, width: Twip, height: Twip) -> Self {
        Rect::new(
            twips_to_pixels(x),
            twips_to_pixels(y),
            twips_to_pixels(width),
            twips_to_pixels(height),
        )
    }

    pub fn contains(&self, point: Point) -> bool {
        point.x >= self.x
            && point.x <= self.x + self.width
            && point.y >= self.y
            && point.y <= self.y + self.height
    }

    pub fn intersects(&self, other: &Rect) -> bool {
        self.x <= other.x + other.width
            && self.x + self.width >= other.x
            && self.y <= other.y + other.height
            && self.y + self.height >= other.y
    }

    /// Whether this rectangle has no finite extent. Zero-width/height
    /// rectangles are retained because they are useful for points and lines.
    pub fn is_empty(&self) -> bool {
        !self.x.is_finite()
            || !self.y.is_finite()
            || !self.width.is_finite()
            || !self.height.is_finite()
    }

    pub fn union(&self, other: &Rect) -> Rect {
        if self.is_empty() {
            return *other;
        }
        if other.is_empty() {
            return *self;
        }
        let x1 = self.x.min(other.x);
        let y1 = self.y.min(other.y);
        let x2 = (self.x + self.width).max(other.x + other.width);
        let y2 = (self.y + self.height).max(other.y + other.height);
        Rect::new(x1, y1, x2 - x1, y2 - y1)
    }

    pub fn expanded(&self, amount: f64) -> Rect {
        let amount = if amount.is_finite() { amount.max(0.0) } else { 0.0 };
        Rect::new(
            self.x - amount,
            self.y - amount,
            self.width + amount * 2.0,
            self.height + amount * 2.0,
        )
    }
}

/// Integer twip rectangle. Conversion from pixels rounds outward so no part
/// of the source bounds is lost.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct TwipsRect {
    pub x: Twip,
    pub y: Twip,
    pub width: Twip,
    pub height: Twip,
}

impl TwipsRect {
    pub fn new(x: Twip, y: Twip, width: Twip, height: Twip) -> Self {
        TwipsRect { x, y, width, height }
    }

    pub fn from_pixels(rect: Rect) -> Self {
        if rect.is_empty() {
            return TwipsRect::default();
        }
        let left = pixels_to_twips_floor(rect.x);
        let top = pixels_to_twips_floor(rect.y);
        let right = pixels_to_twips_ceil(rect.x + rect.width);
        let bottom = pixels_to_twips_ceil(rect.y + rect.height);
        TwipsRect {
            x: left,
            y: top,
            width: right.saturating_sub(left).max(0),
            height: bottom.saturating_sub(top).max(0),
        }
    }

    pub fn to_pixels(&self) -> Rect {
        Rect::from_twips(self.x, self.y, self.width, self.height)
    }
}

pub fn twips_to_pixels(twips: Twip) -> f64 {
    twips as f64 / TWIPS_PER_PIXEL
}

pub fn pixels_to_twips(pixels: f64) -> Twip {
    if !pixels.is_finite() {
        return 0;
    }
    (pixels * TWIPS_PER_PIXEL)
        .round()
        .clamp(Twip::MIN as f64, Twip::MAX as f64) as Twip
}

fn pixels_to_twips_floor(pixels: f64) -> Twip {
    if !pixels.is_finite() {
        return 0;
    }
    (pixels * TWIPS_PER_PIXEL)
        .floor()
        .clamp(Twip::MIN as f64, Twip::MAX as f64) as Twip
}

fn pixels_to_twips_ceil(pixels: f64) -> Twip {
    if !pixels.is_finite() {
        return 0;
    }
    (pixels * TWIPS_PER_PIXEL)
        .ceil()
        .clamp(Twip::MIN as f64, Twip::MAX as f64) as Twip
}

/// A 2x3 affine matrix in pixel coordinates:
/// `x' = a*x + c*y + tx`, `y' = b*x + d*y + ty`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Matrix {
    pub a: f64,
    pub b: f64,
    pub c: f64,
    pub d: f64,
    pub tx: f64,
    pub ty: f64,
}

impl Matrix {
    pub const IDENTITY: Matrix = Matrix {
        a: 1.0,
        b: 0.0,
        c: 0.0,
        d: 1.0,
        tx: 0.0,
        ty: 0.0,
    };

    pub fn identity() -> Self {
        Self::IDENTITY
    }

    pub fn translation(x: f64, y: f64) -> Self {
        Matrix {
            tx: x,
            ty: y,
            ..Self::IDENTITY
        }
    }

    pub fn translation_twips(x: Twip, y: Twip) -> Self {
        Self::translation(twips_to_pixels(x), twips_to_pixels(y))
    }

    pub fn scaling(x: f64, y: f64) -> Self {
        Matrix {
            a: x,
            d: y,
            ..Self::IDENTITY
        }
    }

    pub fn rotation(radians: f64) -> Self {
        let (sin, cos) = radians.sin_cos();
        Matrix {
            a: cos,
            b: sin,
            c: -sin,
            d: cos,
            ..Self::IDENTITY
        }
    }

    pub fn apply(&self, point: Point) -> Point {
        Point::new(
            self.a * point.x + self.c * point.y + self.tx,
            self.b * point.x + self.d * point.y + self.ty,
        )
    }

    pub fn apply_delta(&self, point: Point) -> Point {
        Point::new(
            self.a * point.x + self.c * point.y,
            self.b * point.x + self.d * point.y,
        )
    }

    /// Matrix product `self * other`: apply `other` first, then `self`.
    /// This is the conventional affine concat operation.
    pub fn concat(&self, other: &Matrix) -> Matrix {
        Matrix {
            a: self.a * other.a + self.c * other.b,
            b: self.b * other.a + self.d * other.b,
            c: self.a * other.c + self.c * other.d,
            d: self.b * other.c + self.d * other.d,
            tx: self.a * other.tx + self.c * other.ty + self.tx,
            ty: self.b * other.tx + self.d * other.ty + self.ty,
        }
    }

    /// Apply `self` first and `next` second (`next * self`).
    pub fn then(&self, next: &Matrix) -> Matrix {
        next.concat(self)
    }

    pub fn determinant(&self) -> f64 {
        self.a * self.d - self.b * self.c
    }

    pub fn inverse(&self) -> Option<Matrix> {
        let determinant = self.determinant();
        if !determinant.is_finite() || determinant.abs() <= 1.0e-12 {
            return None;
        }
        let inv = 1.0 / determinant;
        Some(Matrix {
            a: self.d * inv,
            b: -self.b * inv,
            c: -self.c * inv,
            d: self.a * inv,
            tx: (self.c * self.ty - self.d * self.tx) * inv,
            ty: (self.b * self.tx - self.a * self.ty) * inv,
        })
    }

    pub fn transformed_bounds(&self, rect: Rect) -> Rect {
        if rect.is_empty() {
            return Rect::default();
        }
        let points = [
            self.apply(Point::new(rect.x, rect.y)),
            self.apply(Point::new(rect.x + rect.width, rect.y)),
            self.apply(Point::new(rect.x, rect.y + rect.height)),
            self.apply(Point::new(rect.x + rect.width, rect.y + rect.height)),
        ];
        let mut bounds = Rect::from_points(points[0], points[0]);
        for point in points.iter().skip(1) {
            bounds = bounds.union(&Rect::from_points(*point, *point));
        }
        bounds
    }
}

impl Default for Matrix {
    fn default() -> Self {
        Self::IDENTITY
    }
}

/// A timeline placement matrix. `concat` composes a parent transform with
/// this local placement (`parent * local`), and `apply` maps a local point.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TimelinePlacement {
    pub matrix: Matrix,
}

impl TimelinePlacement {
    pub fn new(matrix: Matrix) -> Self {
        TimelinePlacement { matrix }
    }

    pub fn concat(&self, parent: &Matrix) -> Matrix {
        parent.concat(&self.matrix)
    }

    pub fn apply(&self, point: Point) -> Point {
        self.matrix.apply(point)
    }
}

/// SWF shape record. Coordinates are integer twips, not pixels.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ShapeRecord {
    MoveTo { x: Twip, y: Twip },
    LineTo { x: Twip, y: Twip },
    CurveTo {
        control_x: Twip,
        control_y: Twip,
        anchor_x: Twip,
        anchor_y: Twip,
    },
    End,
}

impl ShapeRecord {
    pub fn move_to(x: Twip, y: Twip) -> Self {
        ShapeRecord::MoveTo { x, y }
    }

    pub fn line_to(x: Twip, y: Twip) -> Self {
        ShapeRecord::LineTo { x, y }
    }

    pub fn curve_to(
        control_x: Twip,
        control_y: Twip,
        anchor_x: Twip,
        anchor_y: Twip,
    ) -> Self {
        ShapeRecord::CurveTo {
            control_x,
            control_y,
            anchor_x,
            anchor_y,
        }
    }

    pub fn end() -> Self {
        ShapeRecord::End
    }
}

/// A line or quadratic Bezier edge in pixel coordinates.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Edge {
    Line { from: Point, to: Point },
    Quadratic {
        from: Point,
        control: Point,
        to: Point,
    },
}

impl Edge {
    pub fn line(from: Point, to: Point) -> Self {
        Edge::Line { from, to }
    }

    pub fn quadratic(from: Point, control: Point, to: Point) -> Self {
        Edge::Quadratic {
            from,
            control,
            to,
        }
    }

    pub fn start(&self) -> Point {
        match *self {
            Edge::Line { from, .. } | Edge::Quadratic { from, .. } => from,
        }
    }

    pub fn end(&self) -> Point {
        match *self {
            Edge::Line { to, .. } | Edge::Quadratic { to, .. } => to,
        }
    }

    pub fn flatten(&self, tolerance: f64) -> Vec<Point> {
        match *self {
            Edge::Line { from, to } => vec![from, to],
            Edge::Quadratic {
                from,
                control,
                to,
            } => flatten_quadratic(from, control, to, tolerance),
        }
    }

    /// Exact bounds for lines and quadratic curves (including interior
    /// extrema), rather than a control-point hull.
    pub fn bounds(&self) -> Rect {
        match *self {
            Edge::Line { from, to } => Rect::from_points(from, to),
            Edge::Quadratic {
                from,
                control,
                to,
            } => quadratic_bounds(from, control, to),
        }
    }

    /// Interpolate to another edge. A line is promoted to a quadratic with a
    /// midpoint control when the other edge is curved.
    pub fn lerp(&self, other: &Edge, t: f64) -> Edge {
        let t = normalize_ratio(t);
        match (*self, *other) {
            (Edge::Line { from, to }, Edge::Line { from: of, to: ot }) => {
                Edge::line(from.lerp(of, t), to.lerp(ot, t))
            }
            (
                Edge::Quadratic {
                    from,
                    control,
                    to,
                },
                Edge::Quadratic {
                    from: of,
                    control: oc,
                    to: ot,
                },
            ) => Edge::quadratic(
                from.lerp(of, t),
                control.lerp(oc, t),
                to.lerp(ot, t),
            ),
            (Edge::Line { from, to }, Edge::Quadratic { from: of, control: oc, to: ot }) => {
                let control = from.lerp(to, 0.5);
                Edge::quadratic(
                    from.lerp(of, t),
                    control.lerp(oc, t),
                    to.lerp(ot, t),
                )
            }
            (Edge::Quadratic { from, control, to }, Edge::Line { from: of, to: ot }) => {
                let other_control = of.lerp(ot, 0.5);
                Edge::quadratic(
                    from.lerp(of, t),
                    control.lerp(other_control, t),
                    to.lerp(ot, t),
                )
            }
        }
    }
}

/// One contour. Fill implicitly closes every contour; stroke closes only a
/// contour marked `closed` (for example, one terminated by `ShapeRecord::End`).
#[derive(Clone, Debug, PartialEq)]
pub struct Contour {
    pub edges: Vec<Edge>,
    pub closed: bool,
}

impl Contour {
    pub fn new(edges: Vec<Edge>, closed: bool) -> Self {
        Contour { edges, closed }
    }

    pub fn open(edges: Vec<Edge>) -> Self {
        Contour::new(edges, false)
    }

    pub fn closed(edges: Vec<Edge>) -> Self {
        Contour::new(edges, true)
    }
}

/// A shape made of one or more contours.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Shape {
    pub contours: Vec<Contour>,
}

impl Shape {
    /// Convert SWF records to pixel-space contours. `End` closes the current
    /// contour; a new `MoveTo` finalizes an open contour.
    pub fn from_records(records: &[ShapeRecord]) -> Self {
        let mut contours = Vec::new();
        let mut edges = Vec::new();
        let mut current = Point::default();
        let mut active = false;

        fn finish(contours: &mut Vec<Contour>, edges: &mut Vec<Edge>, closed: bool) {
            if !edges.is_empty() {
                contours.push(Contour::new(std::mem::take(edges), closed));
            } else {
                edges.clear();
            }
        }

        for record in records {
            match *record {
                ShapeRecord::MoveTo { x, y } => {
                    if active {
                        finish(&mut contours, &mut edges, false);
                    }
                    current = Point::new(twips_to_pixels(x), twips_to_pixels(y));
                    active = true;
                }
                ShapeRecord::LineTo { x, y } => {
                    let to = Point::new(twips_to_pixels(x), twips_to_pixels(y));
                    if !active {
                        active = true;
                    }
                    edges.push(Edge::line(current, to));
                    current = to;
                }
                ShapeRecord::CurveTo {
                    control_x,
                    control_y,
                    anchor_x,
                    anchor_y,
                } => {
                    let control = Point::new(
                        twips_to_pixels(control_x),
                        twips_to_pixels(control_y),
                    );
                    let to = Point::new(twips_to_pixels(anchor_x), twips_to_pixels(anchor_y));
                    if !active {
                        active = true;
                    }
                    edges.push(Edge::quadratic(current, control, to));
                    current = to;
                }
                ShapeRecord::End => {
                    if active {
                        finish(&mut contours, &mut edges, true);
                        active = false;
                    }
                }
            }
        }
        if active {
            finish(&mut contours, &mut edges, false);
        }
        Shape { contours }
    }

    pub fn from_edges(edges: Vec<Edge>) -> Self {
        Shape {
            contours: vec![Contour::open(edges)],
        }
    }

    pub fn from_contours(contours: Vec<Contour>) -> Self {
        Shape { contours }
    }

    /// Fill edges, implicitly closing every contour.
    pub fn fill_edges(&self) -> Vec<Edge> {
        let mut result = Vec::new();
        for contour in &self.contours {
            result.extend(closed_edges(&contour.edges, true));
        }
        result
    }

    /// Stroke edges. Open contours retain their endpoints for caps; closed
    /// contours receive a closing segment when needed.
    pub fn stroke_edges(&self) -> Vec<Edge> {
        let mut result = Vec::new();
        for contour in &self.contours {
            result.extend(closed_edges(&contour.edges, contour.closed));
        }
        result
    }

    pub fn bounds(&self) -> Rect {
        let mut bounds: Option<Rect> = None;
        for contour in &self.contours {
            for edge in &contour.edges {
                let edge_bounds = edge.bounds();
                bounds = Some(match bounds {
                    Some(current) => current.union(&edge_bounds),
                    None => edge_bounds,
                });
            }
        }
        bounds.unwrap_or_default()
    }

    pub fn flattened(&self, tolerance: f64) -> Shape {
        let contours = self
            .contours
            .iter()
            .map(|contour| {
                let mut edges = Vec::new();
                for edge in &contour.edges {
                    let points = edge.flatten(tolerance);
                    for pair in points.windows(2) {
                        edges.push(Edge::line(pair[0], pair[1]));
                    }
                }
                Contour::new(edges, contour.closed)
            })
            .collect();
        Shape { contours }
    }
}

fn closed_edges(edges: &[Edge], close: bool) -> Vec<Edge> {
    let mut result = edges.to_vec();
    if close && !result.is_empty() {
        let start = result.first().map(Edge::start).unwrap_or_default();
        let end = result.last().map(Edge::end).unwrap_or(start);
        if start.distance_to(end) > 1.0e-9 {
            result.push(Edge::line(end, start));
        }
    }
    result
}

/// Adaptive quadratic Bezier flattening using de Casteljau subdivision.
/// The returned polyline includes both endpoints and has no duplicated join
/// points. Invalid tolerances use the default tolerance.
pub fn flatten_quadratic(from: Point, control: Point, to: Point, tolerance: f64) -> Vec<Point> {
    let tolerance = if tolerance.is_finite() && tolerance > 0.0 {
        tolerance
    } else {
        DEFAULT_FLATTEN_TOLERANCE
    };
    let mut output = vec![from];
    let mut stack = vec![(from, control, to, 0usize)];
    while let Some((p0, p1, p2, depth)) = stack.pop() {
        if output.len() >= MAX_CURVE_SEGMENTS {
            output.push(to);
            break;
        }
        let chord = p2.distance_to(p0);
        let flatness = if chord <= 1.0e-12 {
            p0.distance_to(p1)
        } else {
            point_segment_distance(p1, p0, p2)
        };
        if depth >= MAX_CURVE_DEPTH || flatness <= tolerance {
            output.push(p2);
            continue;
        }
        let p01 = p0.lerp(p1, 0.5);
        let p12 = p1.lerp(p2, 0.5);
        let p012 = p01.lerp(p12, 0.5);
        // LIFO: push right first so the left half is emitted first.
        stack.push((p012, p12, p2, depth + 1));
        stack.push((p0, p01, p012, depth + 1));
    }
    output
}

fn quadratic_bounds(from: Point, control: Point, to: Point) -> Rect {
    let mut bounds = Rect::from_points(from, to);
    for axis in 0..2 {
        let p0 = if axis == 0 { from.x } else { from.y };
        let p1 = if axis == 0 { control.x } else { control.y };
        let p2 = if axis == 0 { to.x } else { to.y };
        let denominator = p0 - 2.0 * p1 + p2;
        if denominator.abs() > 1.0e-12 {
            let t = (p0 - p1) / denominator;
            if t > 0.0 && t < 1.0 {
                let point = from.lerp(control, t).lerp(control.lerp(to, t), t);
                bounds = bounds.union(&Rect::from_points(point, point));
            }
        }
    }
    bounds
}

pub fn point_segment_distance(point: Point, a: Point, b: Point) -> f64 {
    let ab = Point::new(b.x - a.x, b.y - a.y);
    let length_squared = ab.dot(ab);
    if length_squared <= 1.0e-24 {
        return point.distance_to(a);
    }
    let ap = Point::new(point.x - a.x, point.y - a.y);
    let t = (ap.dot(ab) / length_squared).clamp(0.0, 1.0);
    point.distance_to(a.lerp(b, t))
}

pub fn point_on_segment(point: Point, a: Point, b: Point, epsilon: f64) -> bool {
    let epsilon = if epsilon.is_finite() && epsilon > 0.0 {
        epsilon
    } else {
        1.0e-9
    };
    point_segment_distance(point, a, b) <= epsilon
}

pub fn normalize_ratio(ratio: f64) -> f64 {
    if ratio.is_nan() {
        0.0
    } else {
        ratio.clamp(0.0, 1.0)
    }
}

/// Fill winding rule used by SWF shapes and graphics paths.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FillRule {
    EvenOdd,
    NonZero,
}

/// A collection of contours with a fill rule. Curves are flattened only for
/// hit testing; the original edges remain available for bounds and rendering.
#[derive(Clone, Debug, PartialEq)]
pub struct FillStylePath {
    pub contours: Vec<Contour>,
    pub rule: FillRule,
}

impl FillStylePath {
    pub fn new(rule: FillRule) -> Self {
        FillStylePath {
            contours: Vec::new(),
            rule,
        }
    }

    pub fn from_shape(shape: &Shape, rule: FillRule) -> Self {
        FillStylePath {
            contours: shape.contours.clone(),
            rule,
        }
    }

    pub fn push_shape(&mut self, shape: &Shape) {
        self.contours.extend(shape.contours.iter().cloned());
    }

    pub fn contains(&self, point: Point) -> bool {
        self.contains_with_tolerance(point, DEFAULT_FLATTEN_TOLERANCE)
    }

    pub fn contains_with_tolerance(&self, point: Point, tolerance: f64) -> bool {
        point_in_fill(&self.contours, point, self.rule, tolerance)
    }
}

/// Point-in-fill test with even-odd or non-zero winding. Boundaries are
/// considered inside. The ray is cast in the +x direction with half-open
/// endpoint rules to avoid counting shared vertices twice.
pub fn point_in_fill(
    contours: &[Contour],
    point: Point,
    rule: FillRule,
    tolerance: f64,
) -> bool {
    let tolerance = if tolerance.is_finite() && tolerance > 0.0 {
        tolerance
    } else {
        1.0e-9
    };
    let shape = Shape::from_contours(contours.to_vec());
    let mut crossings = 0i32;
    let mut winding = 0i32;
    for edge in shape.fill_edges() {
        let points = edge.flatten(tolerance);
        for pair in points.windows(2) {
            let a = pair[0];
            let b = pair[1];
            // Flattening tolerance approximates the curve; it must not inflate
            // the fill boundary by that distance.
            if point_on_segment(point, a, b, 1.0e-9) {
                return true;
            }
            if (a.y > point.y) == (b.y > point.y) {
                continue;
            }
            let denominator = b.y - a.y;
            if denominator.abs() <= 1.0e-12 {
                continue;
            }
            let intersection_x = a.x + (point.y - a.y) * (b.x - a.x) / denominator;
            if point.x < intersection_x {
                crossings += 1;
            }
            let edge = Point::new(b.x - a.x, b.y - a.y);
            let relative = Point::new(point.x - a.x, point.y - a.y);
            let cross = edge.cross(relative);
            if a.y <= point.y && b.y > point.y && cross > 0.0 {
                winding += 1;
            } else if a.y > point.y && b.y <= point.y && cross < 0.0 {
                winding -= 1;
            }
        }
    }
    match rule {
        FillRule::EvenOdd => crossings % 2 == 1,
        FillRule::NonZero => winding != 0,
    }
}

/// General even-odd polygon containment, inclusive of the boundary. Used for
/// stroke join polygons as well as host-side path helpers.
pub fn point_in_polygon(point: Point, polygon: &[Point]) -> bool {
    if polygon.len() < 3 {
        return polygon
            .windows(2)
            .any(|pair| point_on_segment(point, pair[0], pair[1], 1.0e-9));
    }
    let mut inside = false;
    for index in 0..polygon.len() {
        let a = polygon[index];
        let b = polygon[(index + 1) % polygon.len()];
        if point_on_segment(point, a, b, 1.0e-9) {
            return true;
        }
        if (a.y > point.y) != (b.y > point.y) {
            let denominator = b.y - a.y;
            if denominator.abs() <= 1.0e-12 {
                continue;
            }
            let x = a.x + (point.y - a.y) * (b.x - a.x) / denominator;
            if point.x < x {
                inside = !inside;
            }
        }
    }
    inside
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LineCap {
    Butt,
    Round,
    Square,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LineJoin {
    Miter,
    Round,
    Bevel,
}

/// Stroke style in pixel units. `width` is the full stroke width; hit testing
/// uses half of it as the radius.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct StrokeStyle {
    pub width: f64,
    pub cap: LineCap,
    pub join: LineJoin,
    pub miter_limit: f64,
}

impl StrokeStyle {
    pub fn new(width: f64) -> Self {
        StrokeStyle {
            width,
            ..Self::default()
        }
    }

    pub fn with_cap(mut self, cap: LineCap) -> Self {
        self.cap = cap;
        self
    }

    pub fn with_join(mut self, join: LineJoin) -> Self {
        self.join = join;
        self
    }

    pub fn with_miter_limit(mut self, limit: f64) -> Self {
        self.miter_limit = limit;
        self
    }

    /// Flash renders a minimum 1 pixel stroke width for shape hit testing.
    pub fn flash_width(&self) -> f64 {
        if self.width.is_finite() {
            self.width.max(1.0)
        } else {
            self.width
        }
    }
}

impl Default for StrokeStyle {
    fn default() -> Self {
        StrokeStyle {
            width: 1.0,
            cap: LineCap::Butt,
            join: LineJoin::Miter,
            miter_limit: 10.0,
        }
    }
}

/// Minimum distance from a point to the flattened stroke centerline.
/// Returns infinity for a shape with no edges.
pub fn stroke_centerline_distance(
    shape: &Shape,
    point: Point,
    tolerance: f64,
) -> f64 {
    let mut best = f64::INFINITY;
    for edge in shape.stroke_edges() {
        let points = edge.flatten(tolerance);
        for pair in points.windows(2) {
            best = best.min(point_segment_distance(point, pair[0], pair[1]));
        }
    }
    best
}

pub fn stroke_hit(shape: &Shape, point: Point, style: &StrokeStyle) -> bool {
    stroke_hit_with_tolerance(shape, point, style, DEFAULT_FLATTEN_TOLERANCE)
}

/// Flash-compatible shape stroke hit test with a 1 pixel minimum width.
pub fn stroke_hit_flash(shape: &Shape, point: Point, style: &StrokeStyle) -> bool {
    let mut flash_style = *style;
    flash_style.width = style.flash_width();
    stroke_hit(shape, point, &flash_style)
}

/// Stroke hit test as a union of segment rectangles, endpoint caps, and
/// round/bevel/miter joins. Curves are flattened adaptively before testing.
pub fn stroke_hit_with_tolerance(
    shape: &Shape,
    point: Point,
    style: &StrokeStyle,
    tolerance: f64,
) -> bool {
    let width = style.width;
    if !width.is_finite() || width <= 0.0 {
        return false;
    }
    let radius = width * 0.5;
    for contour in &shape.contours {
        let edges = closed_edges(&contour.edges, contour.closed);
        let mut points = Vec::<Point>::new();
        for edge in edges {
            let flattened = edge.flatten(tolerance);
            for (index, point) in flattened.iter().enumerate() {
                if index == 0 && !points.is_empty() {
                    continue;
                }
                points.push(*point);
            }
        }
        if points.is_empty() {
            continue;
        }
        if points.len() == 1 {
            if point.distance_to(points[0]) <= radius {
                return true;
            }
            continue;
        }
        let closed = contour.closed;
        if closed && points.first().unwrap().distance_to(*points.last().unwrap()) > 1.0e-9 {
            points.push(points[0]);
        }
        let segment_count = points.len() - 1;
        for index in 0..segment_count {
            let extend_start = if index == 0 && !closed {
                cap_extension(style.cap, radius)
            } else {
                0.0
            };
            let extend_end = if index + 1 == segment_count && !closed {
                cap_extension(style.cap, radius)
            } else {
                0.0
            };
            if segment_rect_hit(
                point,
                points[index],
                points[index + 1],
                radius,
                extend_start,
                extend_end,
            ) {
                return true;
            }
        }
        if !closed && style.cap == LineCap::Round {
            if point.distance_to(points[0]) <= radius
                || point.distance_to(*points.last().unwrap()) <= radius
            {
                return true;
            }
        }
        if closed {
            // Join each distinct vertex, including the closing vertex at 0.
            for index in 1..points.len() - 1 {
                if join_hit(
                    point,
                    points[index - 1],
                    points[index],
                    points[index + 1],
                    radius,
                    style,
                ) {
                    return true;
                }
            }
            if points.len() >= 3 {
                let last = points.len() - 2;
                if join_hit(point, points[last], points[0], points[1], radius, style) {
                    return true;
                }
            }
        } else {
            for index in 1..points.len() - 1 {
                if join_hit(
                    point,
                    points[index - 1],
                    points[index],
                    points[index + 1],
                    radius,
                    style,
                ) {
                    return true;
                }
            }
        }
    }
    false
}

fn cap_extension(cap: LineCap, radius: f64) -> f64 {
    match cap {
        LineCap::Square => radius,
        LineCap::Butt | LineCap::Round => 0.0,
    }
}

/// Rectangle/strip hit test for one segment. Extensions are in pixels and
/// implement square caps; round caps are separate circles.
fn segment_rect_hit(
    point: Point,
    a: Point,
    b: Point,
    radius: f64,
    extend_start: f64,
    extend_end: f64,
) -> bool {
    let delta = Point::new(b.x - a.x, b.y - a.y);
    let length = delta.x.hypot(delta.y);
    if length <= 1.0e-12 {
        return point.distance_to(a) <= radius;
    }
    let tangent = Point::new(delta.x / length, delta.y / length);
    let relative = Point::new(point.x - a.x, point.y - a.y);
    let along = relative.dot(tangent);
    let perpendicular = relative.cross(tangent).abs();
    along >= -extend_start
        && along <= length + extend_end
        && perpendicular <= radius + 1.0e-9
}

fn join_hit(
    point: Point,
    previous: Point,
    vertex: Point,
    next: Point,
    radius: f64,
    style: &StrokeStyle,
) -> bool {
    if style.join == LineJoin::Round {
        return point.distance_to(vertex) <= radius + 1.0e-9;
    }
    let incoming = Point::new(vertex.x - previous.x, vertex.y - previous.y);
    let outgoing = Point::new(next.x - vertex.x, next.y - vertex.y);
    let incoming_length = incoming.x.hypot(incoming.y);
    let outgoing_length = outgoing.x.hypot(outgoing.y);
    if incoming_length <= 1.0e-12 || outgoing_length <= 1.0e-12 {
        return point.distance_to(vertex) <= radius + 1.0e-9;
    }
    let t0 = Point::new(incoming.x / incoming_length, incoming.y / incoming_length);
    let t1 = Point::new(outgoing.x / outgoing_length, outgoing.y / outgoing_length);
    let cross = t0.cross(t1);
    if cross.abs() <= 1.0e-9 {
        // Parallel/reversing segments have no finite miter. Segment strips
        // already cover the join; do not turn a closed contour into a capped
        // open line by adding a circular endpoint here.
        return false;
    }
    // The outside of a left turn is the right side, and vice versa.
    let side = if cross > 0.0 { -1.0 } else { 1.0 };
    let n0 = Point::new(-t0.y * side * radius, t0.x * side * radius);
    let n1 = Point::new(-t1.y * side * radius, t1.x * side * radius);
    let offset0 = Point::new(vertex.x + n0.x, vertex.y + n0.y);
    let offset1 = Point::new(vertex.x + n1.x, vertex.y + n1.y);
    if style.join == LineJoin::Bevel {
        return point_in_polygon(point, &[vertex, offset0, offset1]);
    }
    let delta = Point::new(offset0.x - offset1.x, offset0.y - offset1.y);
    let miter_distance = -delta.cross(t1) / cross;
    let miter = Point::new(
        offset0.x + t0.x * miter_distance,
        offset0.y + t0.y * miter_distance,
    );
    let miter_length = vertex.distance_to(miter);
    let limit = if style.miter_limit.is_finite() {
        style.miter_limit.max(1.0)
    } else {
        1.0
    };
    if miter_length.is_finite() && miter_length <= radius * limit + 1.0e-9 {
        point_in_polygon(point, &[vertex, offset0, miter, offset1])
    } else {
        point_in_polygon(point, &[vertex, offset0, offset1])
    }
}

/// Approximate stroke bounds: centerline bounds expanded by the stroke radius
/// and square-cap extension. Miter tips can extend farther and are intentionally
/// left to the renderer for exact bounds.
pub fn stroke_bounds(shape: &Shape, style: &StrokeStyle) -> Rect {
    let radius = if style.width.is_finite() && style.width > 0.0 {
        style.width * 0.5
    } else {
        0.0
    };
    let cap = if style.cap == LineCap::Square { radius } else { 0.0 };
    shape.bounds().expanded(radius + cap)
}

/// RGBA color used by morph fill and line styles.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Color {
    pub r: u8,
    pub g: u8,
    pub b: u8,
    pub a: u8,
}

impl Color {
    pub fn new(r: u8, g: u8, b: u8, a: u8) -> Self {
        Color { r, g, b, a }
    }

    fn lerp(self, other: Color, t: f64) -> Color {
        Color {
            r: lerp_u8(self.r, other.r, t),
            g: lerp_u8(self.g, other.g, t),
            b: lerp_u8(self.b, other.b, t),
            a: lerp_u8(self.a, other.a, t),
        }
    }
}

fn lerp_u8(start: u8, end: u8, t: f64) -> u8 {
    (start as f64 * (1.0 - t) + end as f64 * t).round().clamp(0.0, 255.0) as u8
}

/// Fill style payload needed by morph interpolation. `Index` is a discrete
/// SWF style index; solid colors interpolate channel-by-channel.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FillStyle {
    Solid(Color),
    Index(u16),
}

impl FillStyle {
    fn lerp(self, other: FillStyle, t: f64) -> FillStyle {
        match (self, other) {
            (FillStyle::Solid(a), FillStyle::Solid(b)) => FillStyle::Solid(a.lerp(b, t)),
            (FillStyle::Index(a), FillStyle::Index(b)) if a == b => FillStyle::Index(a),
            (FillStyle::Index(_), FillStyle::Index(_)) => {
                if t < 0.5 { self } else { other }
            }
            _ if t >= 1.0 => other,
            _ => self,
        }
    }
}

/// Line style payload interpolated by a morph shape.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LineStyle {
    pub width: f64,
    pub color: Color,
}

impl LineStyle {
    pub fn new(width: f64, color: Color) -> Self {
        LineStyle { width, color }
    }

    fn lerp(self, other: LineStyle, t: f64) -> LineStyle {
        LineStyle {
            width: self.width + (other.width - self.width) * t,
            color: self.color.lerp(other.color, t),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MorphStyle {
    pub fill: FillStyle,
    pub line: LineStyle,
}

impl MorphStyle {
    fn lerp(self, other: MorphStyle, t: f64) -> MorphStyle {
        MorphStyle {
            fill: self.fill.lerp(other.fill, t),
            line: self.line.lerp(other.line, t),
        }
    }
}

/// Start/end geometry and styles for one morph edge.
#[derive(Clone, Debug, PartialEq)]
pub struct MorphEdge {
    pub start: Edge,
    pub end: Edge,
    pub start_style: MorphStyle,
    pub end_style: MorphStyle,
}

/// An edge and its interpolated style at a morph ratio.
#[derive(Clone, Debug, PartialEq)]
pub struct StyledEdge {
    pub edge: Edge,
    pub style: MorphStyle,
}

/// A flat morph shape. Host code can group interpolated edges into contours
/// when constructing a render shape.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct MorphShape {
    pub edges: Vec<MorphEdge>,
}

impl MorphShape {
    pub fn new(edges: Vec<MorphEdge>) -> Self {
        MorphShape { edges }
    }

    /// Normalized interpolation: 0 is `start`, 1 is `end`. Values outside the
    /// range and NaN are clamped to the nearest endpoint.
    pub fn at_ratio(&self, ratio: f64) -> Vec<StyledEdge> {
        let ratio = normalize_ratio(ratio);
        self.edges
            .iter()
            .map(|edge| StyledEdge {
                edge: edge.start.lerp(&edge.end, ratio),
                style: edge.start_style.lerp(edge.end_style, ratio),
            })
            .collect()
    }

    /// Geometry-only convenience for fill/hit testing. Styles are available
    /// through `at_ratio` when needed by the host.
    pub fn shape_at_ratio(&self, ratio: f64) -> Shape {
        Shape::from_edges(
            self.at_ratio(ratio)
                .into_iter()
                .map(|styled| styled.edge)
                .collect(),
        )
    }

    pub fn bounds_at_ratio(&self, ratio: f64) -> Rect {
        self.shape_at_ratio(ratio).bounds()
    }
}

/// A minimal display object for geometry and picking. `matrix` maps local
/// pixel coordinates to parent coordinates; children are stored back-to-front.
#[derive(Clone, Debug, PartialEq)]
pub struct DisplayObject {
    pub id: u64,
    pub shape: Option<Shape>,
    pub bounds: Rect,
    pub use_bounds: bool,
    pub matrix: Matrix,
    pub visible: bool,
    pub pickable: bool,
    pub fill: bool,
    pub fill_rule: FillRule,
    pub stroke: Option<StrokeStyle>,
    pub flatten_tolerance: f64,
    /// Optional local-space clipping rectangles. Both clip the object and its
    /// descendants when a point is transformed into this object's space.
    pub scroll_rect: Option<Rect>,
    pub mask_rect: Option<Rect>,
    pub children: Vec<DisplayObject>,
}

impl DisplayObject {
    pub fn new(id: u64) -> Self {
        DisplayObject {
            id,
            shape: None,
            bounds: Rect::default(),
            use_bounds: false,
            matrix: Matrix::IDENTITY,
            visible: true,
            pickable: true,
            fill: true,
            fill_rule: FillRule::EvenOdd,
            stroke: None,
            flatten_tolerance: DEFAULT_FLATTEN_TOLERANCE,
            scroll_rect: None,
            mask_rect: None,
            children: Vec::new(),
        }
    }

    pub fn with_shape(mut self, shape: Shape) -> Self {
        self.shape = Some(shape);
        self.use_bounds = false;
        self
    }

    pub fn with_bounds(mut self, bounds: Rect) -> Self {
        self.bounds = bounds;
        self.use_bounds = true;
        self.shape = None;
        self
    }

    pub fn with_matrix(mut self, matrix: Matrix) -> Self {
        self.matrix = matrix;
        self
    }

    pub fn with_child(mut self, child: DisplayObject) -> Self {
        self.children.push(child);
        self
    }

    pub fn with_visible(mut self, visible: bool) -> Self {
        self.visible = visible;
        self
    }

    pub fn with_pickable(mut self, pickable: bool) -> Self {
        self.pickable = pickable;
        self
    }

    pub fn with_fill(mut self, fill: bool) -> Self {
        self.fill = fill;
        self
    }

    pub fn with_fill_rule(mut self, rule: FillRule) -> Self {
        self.fill_rule = rule;
        self
    }

    pub fn with_stroke(mut self, stroke: StrokeStyle) -> Self {
        self.stroke = Some(stroke);
        self
    }

    pub fn with_scroll_rect(mut self, rect: Rect) -> Self {
        self.scroll_rect = Some(rect);
        self
    }

    pub fn with_mask_rect(mut self, rect: Rect) -> Self {
        self.mask_rect = Some(rect);
        self
    }

    pub fn with_flatten_tolerance(mut self, tolerance: f64) -> Self {
        self.flatten_tolerance = tolerance;
        self
    }

    fn clip_contains(&self, point: Point) -> bool {
        self.scroll_rect
            .as_ref()
            .is_none_or(|rect| rect.contains(point))
            && self
                .mask_rect
                .as_ref()
                .is_none_or(|rect| rect.contains(point))
    }

    fn hit_local_geometry(&self, point: Point) -> bool {
        if !self.clip_contains(point) {
            return false;
        }
        if let Some(shape) = &self.shape {
            let fill_hit = self.fill
                && FillStylePath::from_shape(shape, self.fill_rule)
                    .contains_with_tolerance(point, self.flatten_tolerance);
            let stroke_hit = self.stroke.as_ref().is_some_and(|style| {
                stroke_hit_with_tolerance(shape, point, style, self.flatten_tolerance)
            });
            fill_hit || stroke_hit
        } else {
            self.use_bounds && self.bounds.contains(point)
        }
    }

    /// Hit test in this object's local pixel coordinate system. Invisible and
    /// non-pickable objects do not hit themselves; descendants are handled by
    /// the tree picking helpers.
    pub fn hit_local(&self, point: Point) -> bool {
        self.visible && self.pickable && self.hit_local_geometry(point)
    }

    pub fn global_to_local(&self, global: Point, parent: &Matrix) -> Option<Point> {
        parent
            .concat(&self.matrix)
            .inverse()
            .map(|inverse| inverse.apply(global))
    }

    pub fn hit_test_global(&self, global: Point, parent: &Matrix) -> bool {
        self.global_to_local(global, parent)
            .is_some_and(|local| self.hit_local(local))
    }
}

/// Hit test an object whose matrix is local-to-global.
pub fn point_in_displayobject(object: &DisplayObject, global: Point) -> bool {
    object.hit_test_global(global, &Matrix::IDENTITY)
}

/// Hit test an object with a parent-to-global transform.
pub fn point_in_displayobject_with_parent(
    object: &DisplayObject,
    global: Point,
    parent: &Matrix,
) -> bool {
    object.hit_test_global(global, parent)
}

/// Return all picked object ids in topmost-first order. Children are visited
/// in reverse render-list order before their parent. Invisible subtrees are
/// skipped; `pickable = false` suppresses only the object itself, not children.
pub fn objects_under_point(root: &DisplayObject, global: Point) -> Vec<u64> {
    fn visit(
        object: &DisplayObject,
        parent: &Matrix,
        global: Point,
        output: &mut Vec<u64>,
    ) {
        if !object.visible {
            return;
        }
        let world = parent.concat(&object.matrix);
        let Some(local) = world.inverse().map(|inverse| inverse.apply(global)) else {
            // A singular transform cannot provide a meaningful local hit point.
            return;
        };
        if !object.clip_contains(local) {
            return;
        }
        for child in object.children.iter().rev() {
            visit(child, &world, global, output);
        }
        if object.pickable && object.hit_local_geometry(local) {
            output.push(object.id);
        }
    }
    let mut output = Vec::new();
    visit(root, &Matrix::IDENTITY, global, &mut output);
    output
}

/// Topmost object id at a global point, or `None` when nothing is hit.
pub fn topmost_object(root: &DisplayObject, global: Point) -> Option<u64> {
    objects_under_point(root, global).first().copied()
}

/// Alias emphasizing the AVM2 `getObjectsUnderPoint` use case.
pub fn objects_under_point_ordered(root: &DisplayObject, global: Point) -> Vec<u64> {
    objects_under_point(root, global)
}

