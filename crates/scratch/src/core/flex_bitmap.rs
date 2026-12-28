//! `mx.core.FlexBitmap`：`flash.display.Bitmap` 的 Flex 子类。
//!
//! AS3 行为：
//! - 构造器 `FlexBitmap(bitmapData=null, pixelSnapping="auto", smoothing=false)`
//!   调用 `super(...)` 后用 `NameUtil.createUniqueName(this)` 设置 `name`，
//!   外层 `try/catch (e:Error)` 吞掉异常（Rust 模型中 NameUtil 不会失败）。
//! - 覆盖 `toString()` 返回 `NameUtil.displayObjectToString(this)`。
//!
//! 继承自 `Bitmap`/`DisplayObject` 的属性由 [`DisplayObjectBase`] 承载；宽高按
//! `Bitmap` 的局部内容 `(0,0,bitmapData.width,bitmapData.height)` 经当前矩阵
//! 变换后的包围盒计算（与 Flash `DisplayObject.width/height` 的度量方式一致）。
//! 注意：宽高 setter 在本模型中通过沿局部轴缩放实现，对带旋转的对象是包围盒
//! 近似（轴对齐时精确），属于文档化的移植简化。

use super::iflex_asset::ASSET_VERSION;
use crate::flash::{
    BitmapData, DisplayObjectBase, DisplayObjectSnapshot, Matrix, Point, Rectangle, Transform,
};
use crate::utils::NameUtil;

#[derive(Clone, Debug, PartialEq)]
pub struct FlexBitmap {
    bitmap_data: Option<BitmapData>,
    pixel_snapping: String,
    smoothing: bool,
    base: DisplayObjectBase,
}

impl FlexBitmap {
    pub const VERSION: &'static str = ASSET_VERSION;

    /// AS3 `FlexBitmap(param1=null, param2="auto", param3=false)`。
    pub fn new(bitmap_data: Option<BitmapData>, pixel_snapping: &str, smoothing: bool) -> Self {
        Self::with_class_name(
            bitmap_data,
            pixel_snapping,
            smoothing,
            "mx.core::FlexBitmap",
        )
    }

    /// 以指定限定类名构造（供子类 `BitmapAsset` 及生成的 `assets.*` 子类复用，
    /// 使 `NameUtil.createUniqueName(this)` 反映实际实例类名）。
    pub fn with_class_name(
        bitmap_data: Option<BitmapData>,
        pixel_snapping: &str,
        smoothing: bool,
        class_name: &str,
    ) -> Self {
        let mut fb = Self {
            bitmap_data,
            pixel_snapping: pixel_snapping.to_string(),
            smoothing,
            base: DisplayObjectBase::new(class_name),
        };
        // AS: try { name = NameUtil.createUniqueName(this); } catch (e:Error) {}
        if let Some(unique) = NameUtil::create_unique_name(Some(class_name)) {
            fb.base.set_name(Some(unique));
        }
        fb
    }

    pub fn bitmap_data(&self) -> Option<&BitmapData> {
        self.bitmap_data.as_ref()
    }
    pub fn set_bitmap_data(&mut self, data: Option<BitmapData>) {
        self.bitmap_data = data;
    }
    pub fn pixel_snapping(&self) -> &str {
        &self.pixel_snapping
    }
    pub fn set_pixel_snapping(&mut self, v: impl Into<String>) {
        self.pixel_snapping = v.into();
    }
    pub fn smoothing(&self) -> bool {
        self.smoothing
    }
    pub fn set_smoothing(&mut self, v: bool) {
        self.smoothing = v;
    }

    pub fn base(&self) -> &DisplayObjectBase {
        &self.base
    }

    // ---- 身份/显示树 ----

    pub fn class_name(&self) -> &str {
        self.base.class_name()
    }
    pub fn name(&self) -> Option<&str> {
        self.base.name()
    }
    pub fn set_name(&mut self, name: Option<String>) {
        self.base.set_name(name);
    }
    pub fn id(&self) -> Option<&str> {
        self.base.id()
    }
    pub fn set_id(&mut self, id: Option<String>) {
        self.base.set_id(id);
    }
    pub fn ancestors(&self) -> &[DisplayObjectSnapshot] {
        self.base.ancestors()
    }
    pub fn set_ancestors(&mut self, ancestors: Vec<DisplayObjectSnapshot>) {
        self.base.set_ancestors(ancestors);
    }
    pub fn parent(&self) -> Option<DisplayObjectSnapshot> {
        self.base.parent()
    }
    pub fn stage(&self) -> Option<DisplayObjectSnapshot> {
        self.base.stage()
    }
    pub fn root(&self) -> Option<DisplayObjectSnapshot> {
        self.base.root()
    }
    pub fn to_snapshot(&self) -> DisplayObjectSnapshot {
        self.base.to_snapshot()
    }

    // ---- 变换属性（super.*） ----

    pub fn x(&self) -> f64 {
        self.base.x()
    }
    pub fn set_x(&mut self, v: f64) {
        self.base.set_x(v);
    }
    pub fn y(&self) -> f64 {
        self.base.y()
    }
    pub fn set_y(&mut self, v: f64) {
        self.base.set_y(v);
    }
    pub fn z(&self) -> f64 {
        self.base.z()
    }
    pub fn set_z(&mut self, v: f64) {
        self.base.set_z(v);
    }
    pub fn rotation(&self) -> f64 {
        self.base.rotation_z()
    }
    pub fn set_rotation(&mut self, v: f64) {
        self.base.set_rotation_z(v);
    }
    pub fn rotation_x(&self) -> f64 {
        self.base.rotation_x()
    }
    pub fn set_rotation_x(&mut self, v: f64) {
        self.base.set_rotation_x(v);
    }
    pub fn rotation_y(&self) -> f64 {
        self.base.rotation_y()
    }
    pub fn set_rotation_y(&mut self, v: f64) {
        self.base.set_rotation_y(v);
    }
    pub fn rotation_z(&self) -> f64 {
        self.base.rotation_z()
    }
    pub fn set_rotation_z(&mut self, v: f64) {
        self.base.set_rotation_z(v);
    }
    pub fn scale_x(&self) -> f64 {
        self.base.scale_x()
    }
    pub fn set_scale_x(&mut self, v: f64) {
        self.base.set_scale_x(v);
    }
    pub fn scale_y(&self) -> f64 {
        self.base.scale_y()
    }
    pub fn set_scale_y(&mut self, v: f64) {
        self.base.set_scale_y(v);
    }
    pub fn scale_z(&self) -> f64 {
        self.base.scale_z()
    }
    pub fn set_scale_z(&mut self, v: f64) {
        self.base.set_scale_z(v);
    }
    pub fn transform(&self) -> Transform {
        self.base.transform()
    }
    pub fn set_transform(&mut self, t: Transform) {
        self.base.set_transform(t);
    }
    pub fn set_transform_matrix(&mut self, m: Matrix) {
        self.base.set_transform_matrix(m);
    }
    pub fn set_transform_matrix3d(&mut self, m: crate::flash::Matrix3D) {
        self.base.set_transform_matrix3d(m);
    }

    // ---- 其它显示属性 ----

    pub fn alpha(&self) -> f64 {
        self.base.alpha()
    }
    pub fn set_alpha(&mut self, v: f64) {
        self.base.set_alpha(v);
    }
    pub fn visible(&self) -> bool {
        self.base.visible()
    }
    pub fn set_visible(&mut self, v: bool) {
        self.base.set_visible(v);
    }
    pub fn mouse_x(&self) -> f64 {
        self.base.mouse_x()
    }
    pub fn mouse_y(&self) -> f64 {
        self.base.mouse_y()
    }
    pub fn set_mouse_position(&mut self, x: f64, y: f64) {
        self.base.set_mouse_position(x, y);
    }
    pub fn cache_as_bitmap(&self) -> bool {
        self.base.cache_as_bitmap()
    }
    pub fn set_cache_as_bitmap(&mut self, v: bool) {
        self.base.set_cache_as_bitmap(v);
    }
    pub fn opaque_background(&self) -> Option<u32> {
        self.base.opaque_background()
    }
    pub fn set_opaque_background(&mut self, v: Option<u32>) {
        self.base.set_opaque_background(v);
    }
    pub fn scroll_rect(&self) -> Option<Rectangle> {
        self.base.scroll_rect()
    }
    pub fn set_scroll_rect(&mut self, v: Option<Rectangle>) {
        self.base.set_scroll_rect(v);
    }
    pub fn filters(&self) -> &[crate::flash::FilterPlaceholder] {
        self.base.filters()
    }
    pub fn set_filters(&mut self, v: Vec<crate::flash::FilterPlaceholder>) {
        self.base.set_filters(v);
    }
    pub fn blend_mode(&self) -> &str {
        self.base.blend_mode()
    }
    pub fn set_blend_mode(&mut self, v: impl Into<String>) {
        self.base.set_blend_mode(v.into());
    }
    pub fn scale9_grid(&self) -> Option<Rectangle> {
        self.base.scale9_grid()
    }
    pub fn set_scale9_grid(&mut self, v: Option<Rectangle>) {
        self.base.set_scale9_grid(v);
    }
    pub fn mask(&self) -> Option<DisplayObjectSnapshot> {
        self.base.mask()
    }
    pub fn set_mask(&mut self, v: Option<DisplayObjectSnapshot>) {
        self.base.set_mask(v);
    }
    pub fn loader_info(&self) -> Option<crate::flash::LoaderInfo> {
        self.base.loader_info()
    }
    pub fn set_loader_info(&mut self, v: Option<crate::flash::LoaderInfo>) {
        self.base.set_loader_info(v);
    }
    pub fn accessibility_properties(&self) -> Option<&crate::flash::AccessibilityProperties> {
        self.base.accessibility_properties()
    }
    pub fn set_accessibility_properties(
        &mut self,
        v: Option<crate::flash::AccessibilityProperties>,
    ) {
        self.base.set_accessibility_properties(v);
    }

    // ---- 位图尺寸 / 坐标 / 命中 ----

    /// 位图局部内容矩形 `(0, 0, width, height)`；无位图数据时为空矩形。
    pub fn local_rect(&self) -> Rectangle {
        match &self.bitmap_data {
            Some(bd) => Rectangle::new(0.0, 0.0, bd.width as f64, bd.height as f64),
            None => Rectangle::default(),
        }
    }

    /// `DisplayObject.width`：位图局部矩形经当前变换后的包围盒宽。
    pub fn width(&self) -> f64 {
        self.base.bounds_of_local(self.local_rect()).width
    }

    /// `DisplayObject.width = value`：按局部 x 轴缩放使包围盒宽等于 value。
    /// 包围盒宽为 0（无位图或缩放为 0）时不动作。
    pub fn set_width(&mut self, value: f64) {
        let cur = self.width();
        if cur == 0.0 {
            return;
        }
        let factor = value / cur;
        self.base.set_scale_x(self.base.scale_x() * factor);
    }

    /// `DisplayObject.height`：位图局部矩形经当前变换后的包围盒高。
    pub fn height(&self) -> f64 {
        self.base.bounds_of_local(self.local_rect()).height
    }

    /// `DisplayObject.height = value`：按局部 y 轴缩放使包围盒高等于 value。
    pub fn set_height(&mut self, value: f64) {
        let cur = self.height();
        if cur == 0.0 {
            return;
        }
        let factor = value / cur;
        self.base.set_scale_y(self.base.scale_y() * factor);
    }

    pub fn global_to_local(&self, p: Point) -> Point {
        self.base.global_to_local(p)
    }
    pub fn local_to_global(&self, p: Point) -> Point {
        self.base.local_to_global(p)
    }
    pub fn bounds(&self, target: Option<&DisplayObjectSnapshot>) -> Rectangle {
        self.base.bounds_in(self.local_rect(), target)
    }
    pub fn rect(&self, target: Option<&DisplayObjectSnapshot>) -> Rectangle {
        self.bounds(target)
    }
    pub fn hit_test_point(&self, x: f64, y: f64, shape_flag: bool) -> bool {
        self.base
            .hit_test_point_rect(self.local_rect(), x, y, shape_flag)
    }

    /// AS3 `toString()` 覆盖：`NameUtil.displayObjectToString(this)`。
    pub fn display_string(&self) -> Option<String> {
        let snap = self.body_snapshot();
        NameUtil::display_object_to_string(Some(&snap), self.base.ancestors())
    }

    /// 自身快照（FlexBitmap 不实现 `ILayoutDirectionElement` / `IRepeaterClient`）。
    pub(crate) fn body_snapshot(&self) -> DisplayObjectSnapshot {
        self.base.to_snapshot()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::flash::Matrix;
    use crate::utils::NameUtil;

    fn bmp(w: u32, h: u32) -> BitmapData {
        BitmapData::new(w, h)
    }

    fn ancestor_with_matrix(name: &str, matrix: Matrix) -> DisplayObjectSnapshot {
        DisplayObjectSnapshot {
            class_name: "mx.core::UIComponent".to_string(),
            name: Some(name.to_string()),
            global_matrix: matrix,
            ..DisplayObjectSnapshot::default()
        }
    }

    #[test]
    fn constructor_sets_unique_name_and_fields() {
        NameUtil::reset_counter();
        let fb = FlexBitmap::new(Some(bmp(4, 6)), "auto", false);
        assert_eq!(fb.class_name(), "mx.core::FlexBitmap");
        assert_eq!(fb.name(), Some("FlexBitmap0"));
        assert_eq!(fb.pixel_snapping(), "auto");
        assert!(!fb.smoothing());
        assert_eq!(fb.bitmap_data().unwrap().width, 4);
        assert_eq!(fb.bitmap_data().unwrap().height, 6);

        let fb2 = FlexBitmap::new(None, "never", true);
        assert_eq!(fb2.name(), Some("FlexBitmap1"));
        assert_eq!(fb2.pixel_snapping(), "never");
        assert!(fb2.smoothing());
        assert!(fb2.bitmap_data().is_none());
    }

    #[test]
    fn constructor_with_subclass_name() {
        NameUtil::reset_counter();
        let fb = FlexBitmap::with_class_name(None, "auto", false, "assets::Resources_addItemOff");
        assert_eq!(fb.class_name(), "assets::Resources_addItemOff");
        assert_eq!(fb.name(), Some("Resources_addItemOff0"));
    }

    #[test]
    fn width_height_follow_bitmap_and_transform() {
        let mut fb = FlexBitmap::new(Some(bmp(10, 20)), "auto", false);
        assert_eq!(fb.width(), 10.0);
        assert_eq!(fb.height(), 20.0);
        assert_eq!(fb.local_rect(), Rectangle::new(0.0, 0.0, 10.0, 20.0));

        fb.set_scale_x(2.0);
        assert_eq!(fb.width(), 20.0);
        assert_eq!(fb.height(), 20.0);

        fb.set_scale_y(0.5);
        assert_eq!(fb.height(), 10.0);

        // 旋转 90°：包围盒宽高互换（10*2=20 与 20*0.5=10）。
        fb.set_rotation(90.0);
        assert!((fb.width() - 10.0).abs() < 1e-9);
        assert!((fb.height() - 20.0).abs() < 1e-9);
    }

    #[test]
    fn set_width_height_scale_locally() {
        let mut fb = FlexBitmap::new(Some(bmp(10, 20)), "auto", false);
        fb.set_width(30.0);
        assert_eq!(fb.scale_x(), 3.0);
        assert_eq!(fb.width(), 30.0);
        fb.set_height(10.0);
        assert_eq!(fb.scale_y(), 0.5);
        assert_eq!(fb.height(), 10.0);
        assert_eq!(fb.x(), 0.0);

        // 无位图数据时包围盒宽高为 0，setter 不动作。
        let mut empty = FlexBitmap::new(None, "auto", false);
        empty.set_width(100.0);
        empty.set_height(100.0);
        assert_eq!(empty.width(), 0.0);
        assert_eq!(empty.height(), 0.0);
        assert_eq!(empty.scale_x(), 1.0);
        assert_eq!(empty.scale_y(), 1.0);
    }

    #[test]
    fn transform_matrix_sync_and_decompose() {
        let mut fb = FlexBitmap::new(Some(bmp(10, 20)), "auto", false);
        fb.set_x(5.0);
        fb.set_y(6.0);
        fb.set_rotation(30.0);
        fb.set_scale_x(2.0);
        fb.set_scale_y(3.0);
        let m = fb.transform().matrix;
        let p = fb.local_to_global(Point::new(1.0, 0.0));
        let expected = m.transform_point(Point::new(1.0, 0.0));
        assert!((p.x - expected.x).abs() < 1e-9);
        assert!((p.y - expected.y).abs() < 1e-9);

        // 通过 transform.matrix 赋值时字段随矩阵分解更新。
        let mut target = Matrix::identity();
        target.scale(4.0, 5.0);
        target.translate(7.0, 8.0);
        fb.set_transform_matrix(target);
        assert_eq!(fb.x(), 7.0);
        assert_eq!(fb.y(), 8.0);
        assert!((fb.scale_x() - 4.0).abs() < 1e-9);
        assert!((fb.scale_y() - 5.0).abs() < 1e-9);
        assert!(fb.rotation().abs() < 1e-9);
    }

    #[test]
    fn ancestor_snapshots_coordinates_and_bounds() {
        let mut parent_matrix = Matrix::identity();
        parent_matrix.translate(100.0, 50.0);
        let mut fb = FlexBitmap::new(Some(bmp(10, 20)), "auto", false);
        fb.set_ancestors(vec![
            ancestor_with_matrix("panel", parent_matrix),
            DisplayObjectSnapshot {
                class_name: "flash.display::Stage".to_string(),
                is_stage: true,
                global_matrix: Matrix::identity(),
                ..DisplayObjectSnapshot::default()
            },
        ]);
        fb.set_x(5.0);
        fb.set_y(7.0);

        // local (0,0) -> panel 偏移 (100,50) + 自身 (5,7) = (105,57)
        let g = fb.local_to_global(Point::new(0.0, 0.0));
        assert!((g.x - 105.0).abs() < 1e-9);
        assert!((g.y - 57.0).abs() < 1e-9);
        let l = fb.global_to_local(g);
        assert!(l.x.abs() < 1e-9);
        assert!(l.y.abs() < 1e-9);

        // stage()/parent()/root() 来自快照链。
        assert_eq!(fb.parent().unwrap().name.as_deref(), Some("panel"));
        assert!(fb.stage().unwrap().is_stage);
        assert!(fb.root().is_some());

        let b = fb.bounds(None);
        assert!((b.x - 105.0).abs() < 1e-9);
        assert!((b.y - 57.0).abs() < 1e-9);
        assert!((b.width - 10.0).abs() < 1e-9);
        assert!((b.height - 20.0).abs() < 1e-9);

        assert!(fb.hit_test_point(106.0, 58.0, true));
        assert!(!fb.hit_test_point(120.0, 58.0, true));
    }

    #[test]
    fn display_string_uses_name_util_parent_path() {
        let mut fb = FlexBitmap::new(Some(bmp(2, 2)), "auto", false);
        fb.set_name(Some("leaf".to_string()));
        fb.set_ancestors(vec![
            DisplayObjectSnapshot {
                class_name: "mx.core::UIComponent".to_string(),
                name: Some("panel".to_string()),
                ..DisplayObjectSnapshot::default()
            },
            DisplayObjectSnapshot {
                class_name: "mx.core::UIComponent".to_string(),
                name: Some("app".to_string()),
                ..DisplayObjectSnapshot::default()
            },
            DisplayObjectSnapshot {
                class_name: "flash.display::Stage".to_string(),
                is_stage: true,
                ..DisplayObjectSnapshot::default()
            },
        ]);
        assert_eq!(fb.display_string(), Some("panel.leaf".to_string()));

        // 未挂到舞台时所有祖先都写入路径。
        fb.set_ancestors(vec![DisplayObjectSnapshot {
            class_name: "mx.core::UIComponent".to_string(),
            name: Some("panel".to_string()),
            ..DisplayObjectSnapshot::default()
        }]);
        assert_eq!(fb.display_string(), Some("panel.leaf".to_string()));
    }
}
