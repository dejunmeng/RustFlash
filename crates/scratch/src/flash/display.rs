//! `flash.display.*` 最小垫片：`BitmapData`、显示对象基类状态与显示树快照。
//!
//! 原版 `mx.core` 的类继承 `flash.display.Bitmap` / `DisplayObject` 等运行时类。
//! 本 crate 不依赖 AVM2/渲染器，因此用 [`DisplayObjectBase`] 承载 DisplayObject
//! 的属性与变换矩阵，用 [`DisplayObjectSnapshot`] 作为父链/舞台/布局方向的快照，
//! 宿主在显示树变化后刷新 `ancestors` 即可（不保留跨对象引用）。

use super::geom::{Matrix, Matrix3D, Point, Rectangle, Transform};

/// `flash.display.BitmapData` 最小模型（像素按 0xAARRGGBB 存储）。
#[derive(Clone, Debug, Default, PartialEq)]
pub struct BitmapData {
    pub width: u32,
    pub height: u32,
    pub pixels: Vec<u32>,
}

impl BitmapData {
    pub fn new(width: u32, height: u32) -> Self {
        Self {
            width,
            height,
            pixels: vec![0; (width as usize) * (height as usize)],
        }
    }
    pub fn from_pixels(width: u32, height: u32, pixels: Vec<u32>) -> Self {
        Self { width, height, pixels }
    }
}

/// `flash.display.LoaderInfo` 最小垫片。
#[derive(Clone, Debug, Default, PartialEq)]
pub struct LoaderInfo {
    pub url: String,
    pub width: f64,
    pub height: f64,
}

/// `flash.accessibility.AccessibilityProperties` 最小垫片。
#[derive(Clone, Debug, Default, PartialEq)]
pub struct AccessibilityProperties {
    pub name: Option<String>,
    pub description: Option<String>,
    pub shortcut: Option<String>,
    pub silent: bool,
}

/// `flash.filters.*` 占位（滤镜未移植，仅保留列表槽位）。
#[derive(Clone, Debug, Default, PartialEq)]
pub struct FilterPlaceholder;

/// 显示对象快照（父链/舞台/布局方向/重复器索引/全局矩阵）。
///
/// 宿主维护：挂载、移动、改名后刷新 [`DisplayObjectBase::set_ancestors`]，链的
/// 顺序为 **最近父对象在前**，若对象已挂到舞台，链顶端应包含 `is_stage = true`
/// 的舞台节点快照。
#[derive(Clone, Debug, Default, PartialEq)]
pub struct DisplayObjectSnapshot {
    /// 限定 AS 类名（如 `"mx.core::BitmapAsset"`）。
    pub class_name: String,
    pub name: Option<String>,
    /// 动态属性 `id`（`"id" in obj && obj["id"]`）。
    pub id: Option<String>,
    pub is_stage: bool,
    /// 该祖先是否实现 `ILayoutDirectionElement`。
    pub implements_layout_direction: bool,
    /// 实现 `ILayoutDirectionElement` 时的 `layoutDirection`（可为 null）。
    pub layout_direction: Option<String>,
    /// 该祖先是否实现 `IRepeaterClient`。
    pub is_repeater_client: bool,
    /// 实现 `IRepeaterClient` 时的 `instanceIndices`（可为 null）。
    pub instance_indices: Option<Vec<i64>>,
    /// 祖先自身的局部到全局（舞台）变换矩阵。
    pub global_matrix: Matrix,
}

impl DisplayObjectSnapshot {
    pub fn new(class_name: impl Into<String>) -> Self {
        Self {
            class_name: class_name.into(),
            global_matrix: Matrix::identity(),
            ..Self::default()
        }
    }
}

/// `flash.display.DisplayObject` 的最小状态模型。
///
/// ## 变换同步约定
/// 变换属性（`x/y/z`、`rotation_x/y/z`、`scale_x/y/z`）是字段事实来源，
/// 每次 setter 都会按 `T * Rz * Ry * Rx * S` 重建 `transform.matrix3d`，并把
/// 其 2D 投影写入 `transform.matrix`。反过来，
/// [`set_transform_matrix`](Self::set_transform_matrix) /
/// [`set_transform_matrix3d`](Self::set_transform_matrix3d) 会把矩阵分解回字段
/// （对应 Flash 中 `transform.matrix/matrix3D` 赋值后 `x/rotation/scale` 随之变化）。
#[derive(Clone, Debug, PartialEq)]
pub struct DisplayObjectBase {
    class_name: String,
    name: Option<String>,
    id: Option<String>,
    is_stage: bool,
    ancestors: Vec<DisplayObjectSnapshot>,
    x: f64,
    y: f64,
    z: f64,
    rotation_x: f64,
    rotation_y: f64,
    rotation_z: f64,
    scale_x: f64,
    scale_y: f64,
    scale_z: f64,
    alpha: f64,
    visible: bool,
    mouse_x: f64,
    mouse_y: f64,
    cache_as_bitmap: bool,
    opaque_background: Option<u32>,
    scroll_rect: Option<Rectangle>,
    filters: Vec<FilterPlaceholder>,
    blend_mode: String,
    scale9_grid: Option<Rectangle>,
    mask: Option<DisplayObjectSnapshot>,
    loader_info: Option<LoaderInfo>,
    accessibility_properties: Option<AccessibilityProperties>,
    transform: Transform,
}

impl DisplayObjectBase {
    pub fn new(class_name: impl Into<String>) -> Self {
        Self {
            class_name: class_name.into(),
            name: None,
            id: None,
            is_stage: false,
            ancestors: Vec::new(),
            x: 0.0,
            y: 0.0,
            z: 0.0,
            rotation_x: 0.0,
            rotation_y: 0.0,
            rotation_z: 0.0,
            scale_x: 1.0,
            scale_y: 1.0,
            scale_z: 1.0,
            alpha: 1.0,
            visible: true,
            mouse_x: 0.0,
            mouse_y: 0.0,
            cache_as_bitmap: false,
            opaque_background: None,
            scroll_rect: None,
            filters: Vec::new(),
            blend_mode: "normal".to_string(),
            scale9_grid: None,
            mask: None,
            loader_info: None,
            accessibility_properties: None,
            transform: Transform::default(),
        }
    }

    fn sync_matrices(&mut self) {
        let m3 = Matrix3D::from_trs(
            self.x,
            self.y,
            self.z,
            self.rotation_x,
            self.rotation_y,
            self.rotation_z,
            self.scale_x,
            self.scale_y,
            self.scale_z,
        );
        self.transform.matrix3d = m3;
        self.transform.matrix = m3.to_2d_matrix();
    }

    // ---- 身份 ----

    pub fn class_name(&self) -> &str {
        &self.class_name
    }
    pub fn name(&self) -> Option<&str> {
        self.name.as_deref()
    }
    pub fn set_name(&mut self, name: Option<String>) {
        self.name = name;
    }
    pub fn id(&self) -> Option<&str> {
        self.id.as_deref()
    }
    pub fn set_id(&mut self, id: Option<String>) {
        self.id = id;
    }
    pub fn is_stage(&self) -> bool {
        self.is_stage
    }
    pub fn set_is_stage(&mut self, v: bool) {
        self.is_stage = v;
    }

    // ---- 显示树快照 ----

    pub fn ancestors(&self) -> &[DisplayObjectSnapshot] {
        &self.ancestors
    }
    pub fn set_ancestors(&mut self, ancestors: Vec<DisplayObjectSnapshot>) {
        self.ancestors = ancestors;
    }
    pub fn parent(&self) -> Option<DisplayObjectSnapshot> {
        self.ancestors.first().cloned()
    }
    pub fn stage(&self) -> Option<DisplayObjectSnapshot> {
        self.ancestors.iter().find(|a| a.is_stage).cloned()
    }
    pub fn root(&self) -> Option<DisplayObjectSnapshot> {
        self.ancestors.last().cloned()
    }

    /// 生成代表自身当前状态的快照（`layoutDirection` 相关字段由调用方传入）。
    pub fn to_snapshot_with(
        &self,
        implements_layout_direction: bool,
        layout_direction: Option<String>,
    ) -> DisplayObjectSnapshot {
        let global_matrix = match self.ancestors.first() {
            Some(parent) => Matrix::mul(&parent.global_matrix, &self.transform.matrix),
            None => self.transform.matrix,
        };
        DisplayObjectSnapshot {
            class_name: self.class_name.clone(),
            name: self.name.clone(),
            id: self.id.clone(),
            is_stage: self.is_stage,
            implements_layout_direction,
            layout_direction,
            is_repeater_client: false,
            instance_indices: None,
            global_matrix,
        }
    }

    pub fn to_snapshot(&self) -> DisplayObjectSnapshot {
        self.to_snapshot_with(false, None)
    }

    // ---- 变换属性 ----

    pub fn x(&self) -> f64 {
        self.x
    }
    pub fn set_x(&mut self, v: f64) {
        self.x = v;
        self.sync_matrices();
    }
    pub fn y(&self) -> f64 {
        self.y
    }
    pub fn set_y(&mut self, v: f64) {
        self.y = v;
        self.sync_matrices();
    }
    pub fn z(&self) -> f64 {
        self.z
    }
    pub fn set_z(&mut self, v: f64) {
        self.z = v;
        self.sync_matrices();
    }
    pub fn rotation_x(&self) -> f64 {
        self.rotation_x
    }
    pub fn set_rotation_x(&mut self, v: f64) {
        self.rotation_x = v;
        self.sync_matrices();
    }
    pub fn rotation_y(&self) -> f64 {
        self.rotation_y
    }
    pub fn set_rotation_y(&mut self, v: f64) {
        self.rotation_y = v;
        self.sync_matrices();
    }
    pub fn rotation_z(&self) -> f64 {
        self.rotation_z
    }
    pub fn set_rotation_z(&mut self, v: f64) {
        self.rotation_z = v;
        self.sync_matrices();
    }
    pub fn scale_x(&self) -> f64 {
        self.scale_x
    }
    pub fn set_scale_x(&mut self, v: f64) {
        self.scale_x = v;
        self.sync_matrices();
    }
    pub fn scale_y(&self) -> f64 {
        self.scale_y
    }
    pub fn set_scale_y(&mut self, v: f64) {
        self.scale_y = v;
        self.sync_matrices();
    }
    pub fn scale_z(&self) -> f64 {
        self.scale_z
    }
    pub fn set_scale_z(&mut self, v: f64) {
        self.scale_z = v;
        self.sync_matrices();
    }

    pub fn transform(&self) -> Transform {
        self.transform
    }

    /// 对应 `transform.matrix = m`（2D）：矩阵分解回 x/y/rotationZ/scaleX/scaleY。
    pub fn set_transform_matrix(&mut self, m: Matrix) {
        self.x = m.tx;
        self.y = m.ty;
        let sx = (m.a * m.a + m.b * m.b).sqrt();
        let sy = (m.c * m.c + m.d * m.d).sqrt();
        self.rotation_z = if m.a == 0.0 && m.b == 0.0 {
            0.0
        } else {
            m.b.atan2(m.a).to_degrees()
        };
        self.scale_x = sx;
        let det = m.a * m.d - m.b * m.c;
        self.scale_y = if det < 0.0 { -sy } else { sy };
        self.z = 0.0;
        self.rotation_x = 0.0;
        self.rotation_y = 0.0;
        self.scale_z = 1.0;
        self.transform.matrix = m;
        self.transform.matrix3d = Matrix3D::from_2d_matrix(&m);
    }

    /// 对应 `transform.matrix3D = m`：按 `T*Rz*Ry*Rx*S` 分解回全部变换字段。
    pub fn set_transform_matrix3d(&mut self, m: Matrix3D) {
        let d = m.decompose_euler();
        self.x = d.x;
        self.y = d.y;
        self.z = d.z;
        self.rotation_x = d.rotation_x;
        self.rotation_y = d.rotation_y;
        self.rotation_z = d.rotation_z;
        self.scale_x = d.scale_x;
        self.scale_y = d.scale_y;
        self.scale_z = d.scale_z;
        self.transform.matrix3d = m;
        self.transform.matrix = m.to_2d_matrix();
    }

    pub fn set_transform(&mut self, t: Transform) {
        if t.matrix3d == Matrix3D::new() {
            self.set_transform_matrix(t.matrix);
        } else {
            self.set_transform_matrix3d(t.matrix3d);
        }
    }

    // ---- 其它显示属性 ----

    pub fn alpha(&self) -> f64 {
        self.alpha
    }
    pub fn set_alpha(&mut self, v: f64) {
        self.alpha = v;
    }
    pub fn visible(&self) -> bool {
        self.visible
    }
    pub fn set_visible(&mut self, v: bool) {
        self.visible = v;
    }
    pub fn mouse_x(&self) -> f64 {
        self.mouse_x
    }
    pub fn mouse_y(&self) -> f64 {
        self.mouse_y
    }
    pub fn set_mouse_position(&mut self, x: f64, y: f64) {
        self.mouse_x = x;
        self.mouse_y = y;
    }
    pub fn cache_as_bitmap(&self) -> bool {
        self.cache_as_bitmap
    }
    pub fn set_cache_as_bitmap(&mut self, v: bool) {
        self.cache_as_bitmap = v;
    }
    pub fn opaque_background(&self) -> Option<u32> {
        self.opaque_background
    }
    pub fn set_opaque_background(&mut self, v: Option<u32>) {
        self.opaque_background = v;
    }
    pub fn scroll_rect(&self) -> Option<Rectangle> {
        self.scroll_rect
    }
    pub fn set_scroll_rect(&mut self, v: Option<Rectangle>) {
        self.scroll_rect = v;
    }
    pub fn filters(&self) -> &[FilterPlaceholder] {
        &self.filters
    }
    pub fn set_filters(&mut self, v: Vec<FilterPlaceholder>) {
        self.filters = v;
    }
    pub fn blend_mode(&self) -> &str {
        &self.blend_mode
    }
    pub fn set_blend_mode(&mut self, v: String) {
        self.blend_mode = v;
    }
    pub fn scale9_grid(&self) -> Option<Rectangle> {
        self.scale9_grid
    }
    pub fn set_scale9_grid(&mut self, v: Option<Rectangle>) {
        self.scale9_grid = v;
    }
    pub fn mask(&self) -> Option<DisplayObjectSnapshot> {
        self.mask.clone()
    }
    pub fn set_mask(&mut self, v: Option<DisplayObjectSnapshot>) {
        self.mask = v;
    }
    pub fn loader_info(&self) -> Option<LoaderInfo> {
        self.loader_info.clone()
    }
    pub fn set_loader_info(&mut self, v: Option<LoaderInfo>) {
        self.loader_info = v;
    }
    pub fn accessibility_properties(&self) -> Option<&AccessibilityProperties> {
        self.accessibility_properties.as_ref()
    }
    pub fn set_accessibility_properties(&mut self, v: Option<AccessibilityProperties>) {
        self.accessibility_properties = v;
    }

    // ---- 坐标变换与包围盒 ----

    pub fn global_matrix(&self) -> Matrix {
        match self.ancestors.first() {
            Some(parent) => Matrix::mul(&parent.global_matrix, &self.transform.matrix),
            None => self.transform.matrix,
        }
    }

    pub fn local_to_global(&self, p: Point) -> Point {
        self.global_matrix().transform_point(p)
    }

    pub fn global_to_local(&self, p: Point) -> Point {
        let mut inv = self.global_matrix();
        inv.invert();
        inv.transform_point(p)
    }

    /// 把自身局部内容矩形（如位图 0,0,w,h）变换到全局坐标系的包围盒。
    pub fn bounds_of_local(&self, local: Rectangle) -> Rectangle {
        if local.is_empty() {
            return Rectangle::default();
        }
        let m = self.global_matrix();
        bbox_of_transformed_rect(local, &m)
    }

    /// `getBounds(target)`：全局包围盒，若给出目标快照则转换到目标坐标系。
    pub fn bounds_in(&self, local: Rectangle, target: Option<&DisplayObjectSnapshot>) -> Rectangle {
        let mut r = self.bounds_of_local(local);
        if let Some(t) = target {
            let mut inv = t.global_matrix;
            inv.invert();
            r = bbox_of_transformed_rect(r, &inv);
        }
        r
    }

    /// `hitTestPoint`：用全局包围盒做命中判定（位图按矩形命中，忽略 `shape_flag`）。
    pub fn hit_test_point_rect(&self, local: Rectangle, x: f64, y: f64, _shape_flag: bool) -> bool {
        if local.is_empty() {
            return false;
        }
        let p = self.global_to_local(Point::new(x, y));
        local.contains(p.x, p.y)
    }
}

/// 用矩阵变换矩形的四个角并求轴对齐包围盒。
pub fn bbox_of_transformed_rect(r: Rectangle, m: &Matrix) -> Rectangle {
    let corners = [
        Point::new(r.x, r.y),
        Point::new(r.x + r.width, r.y),
        Point::new(r.x + r.width, r.y + r.height),
        Point::new(r.x, r.y + r.height),
    ];
    let mut min_x = f64::INFINITY;
    let mut min_y = f64::INFINITY;
    let mut max_x = f64::NEG_INFINITY;
    let mut max_y = f64::NEG_INFINITY;
    for c in corners {
        let p = m.transform_point(c);
        min_x = min_x.min(p.x);
        min_y = min_y.min(p.y);
        max_x = max_x.max(p.x);
        max_y = max_y.max(p.y);
    }
    Rectangle::new(min_x, min_y, max_x - min_x, max_y - min_y)
}
