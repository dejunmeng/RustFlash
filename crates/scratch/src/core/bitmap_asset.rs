//! `mx.core.BitmapAsset`：可嵌入位图资产（继承 `FlexBitmap`）。
//!
//! 实现 `IFlexAsset` / `IFlexDisplayObject` / `ILayoutDirectionElement`。
//! 原版要点与本移植对应：
//! - 构造器 `BitmapAsset(param1=null, param2="auto", param3=false)` 先调用
//!   `super(bitmapData, pixelSnapping, smoothing)`，再通过
//!   `ApplicationDomain.currentDomain` 查找 `mx.core::FlexVersion`；
//!   存在且 `compatibilityVersion >= VERSION_4_0` 时注册 `Event.ADDED` 监听
//!   （`addedHandler → invalidateLayoutDirection`）。Rust 侧用
//!   [`BitmapAsset::with_flex_version`] 接收兼容版本号（`None` = 类不存在）；
//!   [`BitmapAsset::new`] 按 Scratch2 运行环境（Flex 4.5.1）默认满足条件。
//! - 未启用 `layoutFeatures` 时，`x/y/z/rotation*/scale*/width/height` 全部转发给
//!   `super.*`（[`FlexBitmap`]/[`DisplayObjectBase`]）；启用后全部转发给
//!   `layoutFeatures`，并通过 `validateTransformMatrix()` 把
//!   `computedMatrix/computedMatrix3D` 写回 `transform.matrix/matrix3D`。
//! - `x/y/z/rotation*/scale*/width/height/layoutDirection` 的 setter 都有
//!   “新旧值相等直接 return” 的提前退出（`width/height` 的比较会先走 getter）。
//!
//! ## 保留的原版不寻常之处（未“修正”）
//! 1. `width` 与 `height` getter 都调用
//!    `MatrixUtil.transformSize(layoutWidth, _height, transform.matrix)`：
//!    高度没有 `layoutHeight`，`_height` 是 `BitmapAsset` 私有字段，由
//!    `set height`（写入目标高度）和 `initAdvancedLayoutFeatures`（从当前高度复制）
//!    维护；`height` 的原始值确实被忽略而改用 `_height`。
//! 2. `set width` 会同时更新 `layoutWidth` 与 `layoutScaleX = width / measuredWidth`
//!    （`measuredWidth == 0` 时写 0），而 `set height` 只更新 `_height` 和
//!    `layoutScaleY`，不写 `layoutWidth`。
//! 3. `scaleX` setter 写 `layoutWidth = |scaleX| * measuredWidth`；`scaleY` setter
//!    写 `_height = |scaleY| * measuredHeight`。
//! 4. `invalidateLayoutDirection` 只处理父链上 **第一个** 实现
//!    `ILayoutDirectionElement` 的祖先并立即 `break`；当镜像已开启且
//!    `layoutFeatures != null` 时两个分支都不命中（不会刷新 mirror/矩阵）。
//!    关闭镜像时先 `validateTransformMatrix()` 再把 `layoutFeatures = null`。
//! 5. `rotation` getter/setter 与 `rotationZ` 使用同一字段（`layoutRotationZ`）。

use super::advanced_layout_features::AdvancedLayoutFeatures;
use super::flex_bitmap::FlexBitmap;
use super::flex_version::FlexVersion;
use super::iasset_layout_features::IAssetLayoutFeatures;
use super::iflex_asset::{IFlexAsset, ASSET_VERSION};
use super::iflex_display_object::IFlexDisplayObject;
use super::ilayout_direction_element::ILayoutDirectionElement;
use crate::flash::{
    AccessibilityProperties, BitmapData, DisplayObjectSnapshot, FilterPlaceholder, LoaderInfo, Point,
    Rectangle, Transform,
};
use crate::utils::{MatrixUtil, NameUtil};

pub struct BitmapAsset {
    flex_bitmap: FlexBitmap,
    /// AS3 `layoutFeatures:IAssetLayoutFeatures`（null 表示未启用高级布局）。
    layout_features: Option<Box<dyn IAssetLayoutFeatures>>,
    /// AS3 私有字段 `_height`（仅宽度有 `layoutWidth`，高度用该字段）。
    height_override: f64,
    /// AS3 `_layoutDirection:String = "ltr"`。
    layout_direction: Option<String>,
    /// 是否已注册 `Event.ADDED` 监听（FlexVersion >= 4.0 时）。
    added_listener_registered: bool,
}

impl IFlexAsset for BitmapAsset {}

impl BitmapAsset {
    pub const VERSION: &'static str = ASSET_VERSION;

    /// AS3 构造器（Scratch2 运行环境：FlexVersion 存在且
    /// `compatibilityVersion = VERSION_4_5 >= VERSION_4_0`）。
    pub fn new(bitmap_data: Option<BitmapData>, pixel_snapping: &str, smoothing: bool) -> Self {
        Self::with_flex_version(
            bitmap_data,
            pixel_snapping,
            smoothing,
            Some(FlexVersion::SCRATCH2_COMPATIBILITY_VERSION),
        )
    }

    /// 带 `ApplicationDomain` 查找结果的构造器：`flex_compatibility_version` 为
    /// `None` 表示域中不存在 `mx.core::FlexVersion`（或取值 null）。
    pub fn with_flex_version(
        bitmap_data: Option<BitmapData>,
        pixel_snapping: &str,
        smoothing: bool,
        flex_compatibility_version: Option<u32>,
    ) -> Self {
        Self::with_class_name_and_version(
            bitmap_data,
            pixel_snapping,
            smoothing,
            "mx.core::BitmapAsset",
            flex_compatibility_version,
        )
    }

    /// 以指定限定类名构造（供生成的 `assets.*` 子类使用）。
    pub fn with_class_name(
        bitmap_data: Option<BitmapData>,
        pixel_snapping: &str,
        smoothing: bool,
        class_name: &str,
    ) -> Self {
        Self::with_class_name_and_version(
            bitmap_data,
            pixel_snapping,
            smoothing,
            class_name,
            Some(FlexVersion::SCRATCH2_COMPATIBILITY_VERSION),
        )
    }

    pub fn with_class_name_and_version(
        bitmap_data: Option<BitmapData>,
        pixel_snapping: &str,
        smoothing: bool,
        class_name: &str,
        flex_compatibility_version: Option<u32>,
    ) -> Self {
        let flex_bitmap = FlexBitmap::with_class_name(
            bitmap_data,
            pixel_snapping,
            smoothing,
            class_name,
        );
        let added_listener_registered = matches!(
            flex_compatibility_version,
            Some(v) if v >= FlexVersion::VERSION_4_0
        );
        Self {
            flex_bitmap,
            layout_features: None,
            height_override: 0.0,
            layout_direction: Some("ltr".to_string()),
            added_listener_registered,
        }
    }

    // ---- 访问器（供宿主/测试） ----

    pub fn flex_bitmap(&self) -> &FlexBitmap {
        &self.flex_bitmap
    }
    pub fn flex_bitmap_mut(&mut self) -> &mut FlexBitmap {
        &mut self.flex_bitmap
    }
    pub fn bitmap_data(&self) -> Option<&BitmapData> {
        self.flex_bitmap.bitmap_data()
    }
    pub fn set_bitmap_data(&mut self, data: Option<BitmapData>) {
        self.flex_bitmap.set_bitmap_data(data);
    }
    pub fn pixel_snapping(&self) -> &str {
        self.flex_bitmap.pixel_snapping()
    }
    pub fn smoothing(&self) -> bool {
        self.flex_bitmap.smoothing()
    }
    pub fn layout_features(&self) -> Option<&dyn IAssetLayoutFeatures> {
        self.layout_features.as_deref()
    }
    pub fn has_layout_features(&self) -> bool {
        self.layout_features.is_some()
    }
    pub fn added_listener_registered(&self) -> bool {
        self.added_listener_registered
    }
    /// 对应 `dispatchEvent(new Event(Event.ADDED))`：仅注册了监听时触发
    /// `addedHandler → invalidateLayoutDirection`。
    pub fn dispatch_added(&mut self) {
        if self.added_listener_registered {
            self.added_handler();
        }
    }

    pub fn class_name(&self) -> &str {
        self.flex_bitmap.class_name()
    }
    pub fn name(&self) -> Option<&str> {
        self.flex_bitmap.name()
    }
    pub fn set_name(&mut self, name: Option<String>) {
        self.flex_bitmap.set_name(name);
    }
    pub fn id(&self) -> Option<&str> {
        self.flex_bitmap.id()
    }
    pub fn set_id(&mut self, id: Option<String>) {
        self.flex_bitmap.set_id(id);
    }
    pub fn ancestors(&self) -> &[DisplayObjectSnapshot] {
        self.flex_bitmap.ancestors()
    }
    pub fn set_ancestors(&mut self, ancestors: Vec<DisplayObjectSnapshot>) {
        self.flex_bitmap.set_ancestors(ancestors);
    }
    pub fn parent(&self) -> Option<DisplayObjectSnapshot> {
        self.flex_bitmap.parent()
    }
    pub fn stage(&self) -> Option<DisplayObjectSnapshot> {
        self.flex_bitmap.stage()
    }
    pub fn root(&self) -> Option<DisplayObjectSnapshot> {
        self.flex_bitmap.root()
    }

    /// 自身快照（实现 `ILayoutDirectionElement`，携带当前 `layoutDirection`）。
    pub fn to_snapshot(&self) -> DisplayObjectSnapshot {
        self.flex_bitmap
            .base()
            .to_snapshot_with(true, self.layout_direction.clone())
    }

    /// AS3 `toString()`（继承自 `FlexBitmap`）：`NameUtil.displayObjectToString(this)`。
    pub fn display_string(&self) -> Option<String> {
        let snap = self.to_snapshot();
        NameUtil::display_object_to_string(Some(&snap), self.flex_bitmap.ancestors())
    }

    // ---- 覆盖的显示属性（layoutFeatures 存在时走高级布局） ----

    pub fn x(&self) -> f64 {
        match &self.layout_features {
            Some(lf) => lf.layout_x(),
            None => self.flex_bitmap.x(),
        }
    }
    pub fn set_x(&mut self, value: f64) {
        if self.x() == value {
            return;
        }
        if self.layout_features.is_some() {
            self.layout_features.as_mut().unwrap().set_layout_x(value);
            self.validate_transform_matrix();
        } else {
            self.flex_bitmap.set_x(value);
        }
    }

    pub fn y(&self) -> f64 {
        match &self.layout_features {
            Some(lf) => lf.layout_y(),
            None => self.flex_bitmap.y(),
        }
    }
    pub fn set_y(&mut self, value: f64) {
        if self.y() == value {
            return;
        }
        if self.layout_features.is_some() {
            self.layout_features.as_mut().unwrap().set_layout_y(value);
            self.validate_transform_matrix();
        } else {
            self.flex_bitmap.set_y(value);
        }
    }

    pub fn z(&self) -> f64 {
        match &self.layout_features {
            Some(lf) => lf.layout_z(),
            None => self.flex_bitmap.z(),
        }
    }
    pub fn set_z(&mut self, value: f64) {
        if self.z() == value {
            return;
        }
        if self.layout_features.is_some() {
            self.layout_features.as_mut().unwrap().set_layout_z(value);
            self.validate_transform_matrix();
        } else {
            self.flex_bitmap.set_z(value);
        }
    }

    pub fn rotation_x(&self) -> f64 {
        match &self.layout_features {
            Some(lf) => lf.layout_rotation_x(),
            None => self.flex_bitmap.rotation_x(),
        }
    }
    pub fn set_rotation_x(&mut self, value: f64) {
        if self.rotation_x() == value {
            return;
        }
        if self.layout_features.is_some() {
            self.layout_features
                .as_mut()
                .unwrap()
                .set_layout_rotation_x(value);
            self.validate_transform_matrix();
        } else {
            self.flex_bitmap.set_rotation_x(value);
        }
    }

    pub fn rotation_y(&self) -> f64 {
        match &self.layout_features {
            Some(lf) => lf.layout_rotation_y(),
            None => self.flex_bitmap.rotation_y(),
        }
    }
    pub fn set_rotation_y(&mut self, value: f64) {
        if self.rotation_y() == value {
            return;
        }
        if self.layout_features.is_some() {
            self.layout_features
                .as_mut()
                .unwrap()
                .set_layout_rotation_y(value);
            self.validate_transform_matrix();
        } else {
            self.flex_bitmap.set_rotation_y(value);
        }
    }

    pub fn rotation_z(&self) -> f64 {
        match &self.layout_features {
            Some(lf) => lf.layout_rotation_z(),
            None => self.flex_bitmap.rotation_z(),
        }
    }
    pub fn set_rotation_z(&mut self, value: f64) {
        if self.rotation_z() == value {
            return;
        }
        if self.layout_features.is_some() {
            self.layout_features
                .as_mut()
                .unwrap()
                .set_layout_rotation_z(value);
            self.validate_transform_matrix();
        } else {
            self.flex_bitmap.set_rotation_z(value);
        }
    }

    /// AS3 `rotation` getter/setter（与 `rotationZ` 同一字段）。
    pub fn rotation(&self) -> f64 {
        match &self.layout_features {
            Some(lf) => lf.layout_rotation_z(),
            None => self.flex_bitmap.rotation(),
        }
    }
    pub fn set_rotation(&mut self, value: f64) {
        if self.rotation() == value {
            return;
        }
        if self.layout_features.is_some() {
            self.layout_features
                .as_mut()
                .unwrap()
                .set_layout_rotation_z(value);
            self.validate_transform_matrix();
        } else {
            self.flex_bitmap.set_rotation(value);
        }
    }

    pub fn scale_x(&self) -> f64 {
        match &self.layout_features {
            Some(lf) => lf.layout_scale_x(),
            None => self.flex_bitmap.scale_x(),
        }
    }
    pub fn set_scale_x(&mut self, value: f64) {
        if self.scale_x() == value {
            return;
        }
        if self.layout_features.is_some() {
            let measured = self.measured_width();
            let lf = self.layout_features.as_mut().unwrap();
            lf.set_layout_scale_x(value);
            lf.set_layout_width(value.abs() * measured);
            self.validate_transform_matrix();
        } else {
            self.flex_bitmap.set_scale_x(value);
        }
    }

    pub fn scale_y(&self) -> f64 {
        match &self.layout_features {
            Some(lf) => lf.layout_scale_y(),
            None => self.flex_bitmap.scale_y(),
        }
    }
    pub fn set_scale_y(&mut self, value: f64) {
        if self.scale_y() == value {
            return;
        }
        if self.layout_features.is_some() {
            let measured = self.measured_height();
            let lf = self.layout_features.as_mut().unwrap();
            lf.set_layout_scale_y(value);
            self.height_override = value.abs() * measured;
            self.validate_transform_matrix();
        } else {
            self.flex_bitmap.set_scale_y(value);
        }
    }

    pub fn scale_z(&self) -> f64 {
        match &self.layout_features {
            Some(lf) => lf.layout_scale_z(),
            None => self.flex_bitmap.scale_z(),
        }
    }
    pub fn set_scale_z(&mut self, value: f64) {
        if self.scale_z() == value {
            return;
        }
        if self.layout_features.is_some() {
            let lf = self.layout_features.as_mut().unwrap();
            lf.set_layout_scale_z(value);
            self.validate_transform_matrix();
        } else {
            self.flex_bitmap.set_scale_z(value);
        }
    }

    pub fn width(&self) -> f64 {
        match &self.layout_features {
            None => self.flex_bitmap.width(),
            Some(lf) => {
                let matrix = self.flex_bitmap.transform().matrix;
                let size = MatrixUtil::transform_size(
                    lf.layout_width(),
                    self.height_override,
                    &matrix,
                );
                size.x
            }
        }
    }
    pub fn set_width(&mut self, value: f64) {
        if self.width() == value {
            return;
        }
        if self.layout_features.is_some() {
            let measured = self.measured_width();
            let lf = self.layout_features.as_mut().unwrap();
            lf.set_layout_width(value);
            lf.set_layout_scale_x(if measured != 0.0 {
                value / measured
            } else {
                0.0
            });
            self.validate_transform_matrix();
        } else {
            self.flex_bitmap.set_width(value);
        }
    }

    pub fn height(&self) -> f64 {
        match &self.layout_features {
            None => self.flex_bitmap.height(),
            Some(lf) => {
                // 原版 height getter 同样传入 layoutWidth 与 _height（见模块文档）。
                let matrix = self.flex_bitmap.transform().matrix;
                let size = MatrixUtil::transform_size(
                    lf.layout_width(),
                    self.height_override,
                    &matrix,
                );
                size.y
            }
        }
    }
    pub fn set_height(&mut self, value: f64) {
        if self.height() == value {
            return;
        }
        if self.layout_features.is_some() {
            let measured = self.measured_height();
            self.height_override = value;
            let lf = self.layout_features.as_mut().unwrap();
            lf.set_layout_scale_y(if measured != 0.0 {
                value / measured
            } else {
                0.0
            });
            self.validate_transform_matrix();
        } else {
            self.flex_bitmap.set_height(value);
        }
    }

    pub fn layout_direction(&self) -> Option<&str> {
        self.layout_direction.as_deref()
    }

    pub fn set_layout_direction(&mut self, value: Option<String>) {
        if value == self.layout_direction {
            return;
        }
        self.layout_direction = value;
        self.invalidate_layout_direction();
    }

    pub fn measured_height(&self) -> f64 {
        match self.flex_bitmap.bitmap_data() {
            Some(bd) => bd.height as f64,
            None => 0.0,
        }
    }

    pub fn measured_width(&self) -> f64 {
        match self.flex_bitmap.bitmap_data() {
            Some(bd) => bd.width as f64,
            None => 0.0,
        }
    }

    /// AS3 `invalidateLayoutDirection()`：沿父链找第一个实现
    /// `ILayoutDirectionElement` 的祖先并更新 mirror/layoutFeatures。
    pub fn invalidate_layout_direction(&mut self) {
        // 父链快照：最近父对象在前。
        let parent_dir = self
            .flex_bitmap
            .ancestors()
            .iter()
            .find(|a| a.implements_layout_direction)
            .map(|a| a.layout_direction.clone());
        let Some(parent_dir) = parent_dir else {
            return;
        };
        let own = self.layout_direction.clone();
        let mirror = own.is_some() && parent_dir.is_some() && own != parent_dir;
        if mirror && self.layout_features.is_none() {
            self.init_advanced_layout_features();
            if let Some(lf) = self.layout_features.as_mut() {
                lf.set_mirror(mirror);
                self.validate_transform_matrix();
            }
        } else if !mirror && self.layout_features.is_some() {
            if let Some(lf) = self.layout_features.as_mut() {
                lf.set_mirror(mirror);
            }
            self.validate_transform_matrix();
            self.layout_features = None;
        }
    }

    /// AS3 `IFlexDisplayObject.move`。
    pub fn move_to(&mut self, x: f64, y: f64) {
        self.set_x(x);
        self.set_y(y);
    }

    /// AS3 `IFlexDisplayObject.setActualSize`。
    pub fn set_actual_size(&mut self, width: f64, height: f64) {
        self.set_width(width);
        self.set_height(height);
    }

    // ---- 私有实现 ----

    fn added_handler(&mut self) {
        self.invalidate_layout_direction();
    }

    /// AS3 `initAdvancedLayoutFeatures()`：把当前（super）变换复制进新的
    /// `AdvancedLayoutFeatures`，并记录 `_height = this.height`。
    fn init_advanced_layout_features(&mut self) {
        let mut lf = AdvancedLayoutFeatures::new();
        lf.set_layout_scale_x(self.scale_x());
        lf.set_layout_scale_y(self.scale_y());
        lf.set_layout_scale_z(self.scale_z());
        lf.set_layout_rotation_x(self.rotation_x());
        lf.set_layout_rotation_y(self.rotation_y());
        lf.set_layout_rotation_z(self.rotation());
        lf.set_layout_x(self.x());
        lf.set_layout_y(self.y());
        lf.set_layout_z(self.z());
        lf.set_layout_width(self.width());
        self.height_override = self.height();
        self.layout_features = Some(Box::new(lf));
    }

    /// AS3 `validateTransformMatrix()`：把高级布局计算出的矩阵写回 `transform`。
    fn validate_transform_matrix(&mut self) {
        let Some(lf) = self.layout_features.as_ref() else {
            return;
        };
        let is_3d = lf.is_3d();
        let m2 = lf.computed_matrix();
        let m3 = lf.computed_matrix3d();
        if is_3d {
            self.flex_bitmap.set_transform_matrix3d(m3);
        } else {
            self.flex_bitmap.set_transform_matrix(m2);
        }
    }
}

impl ILayoutDirectionElement for BitmapAsset {
    fn layout_direction(&self) -> Option<&str> {
        BitmapAsset::layout_direction(self)
    }
    fn set_layout_direction(&mut self, direction: Option<String>) {
        BitmapAsset::set_layout_direction(self, direction)
    }
    fn invalidate_layout_direction(&mut self) {
        BitmapAsset::invalidate_layout_direction(self)
    }
}

impl IFlexDisplayObject for BitmapAsset {
    fn root(&self) -> Option<DisplayObjectSnapshot> {
        self.flex_bitmap.root()
    }
    fn stage(&self) -> Option<DisplayObjectSnapshot> {
        self.flex_bitmap.stage()
    }
    fn name(&self) -> Option<&str> {
        BitmapAsset::name(self)
    }
    fn set_name(&mut self, name: Option<String>) {
        BitmapAsset::set_name(self, name)
    }
    fn parent(&self) -> Option<DisplayObjectSnapshot> {
        self.flex_bitmap.parent()
    }
    fn mask(&self) -> Option<DisplayObjectSnapshot> {
        self.flex_bitmap.mask()
    }
    fn set_mask(&mut self, mask: Option<DisplayObjectSnapshot>) {
        self.flex_bitmap.set_mask(mask)
    }
    fn visible(&self) -> bool {
        self.flex_bitmap.visible()
    }
    fn set_visible(&mut self, visible: bool) {
        self.flex_bitmap.set_visible(visible)
    }
    fn x(&self) -> f64 {
        BitmapAsset::x(self)
    }
    fn set_x(&mut self, value: f64) {
        BitmapAsset::set_x(self, value)
    }
    fn y(&self) -> f64 {
        BitmapAsset::y(self)
    }
    fn set_y(&mut self, value: f64) {
        BitmapAsset::set_y(self, value)
    }
    fn scale_x(&self) -> f64 {
        BitmapAsset::scale_x(self)
    }
    fn set_scale_x(&mut self, value: f64) {
        BitmapAsset::set_scale_x(self, value)
    }
    fn scale_y(&self) -> f64 {
        BitmapAsset::scale_y(self)
    }
    fn set_scale_y(&mut self, value: f64) {
        BitmapAsset::set_scale_y(self, value)
    }
    fn mouse_x(&self) -> f64 {
        self.flex_bitmap.mouse_x()
    }
    fn mouse_y(&self) -> f64 {
        self.flex_bitmap.mouse_y()
    }
    fn rotation(&self) -> f64 {
        BitmapAsset::rotation(self)
    }
    fn set_rotation(&mut self, value: f64) {
        BitmapAsset::set_rotation(self, value)
    }
    fn alpha(&self) -> f64 {
        self.flex_bitmap.alpha()
    }
    fn set_alpha(&mut self, value: f64) {
        self.flex_bitmap.set_alpha(value)
    }
    fn width(&self) -> f64 {
        BitmapAsset::width(self)
    }
    fn set_width(&mut self, value: f64) {
        BitmapAsset::set_width(self, value)
    }
    fn height(&self) -> f64 {
        BitmapAsset::height(self)
    }
    fn set_height(&mut self, value: f64) {
        BitmapAsset::set_height(self, value)
    }
    fn cache_as_bitmap(&self) -> bool {
        self.flex_bitmap.cache_as_bitmap()
    }
    fn set_cache_as_bitmap(&mut self, value: bool) {
        self.flex_bitmap.set_cache_as_bitmap(value)
    }
    fn opaque_background(&self) -> Option<u32> {
        self.flex_bitmap.opaque_background()
    }
    fn set_opaque_background(&mut self, color: Option<u32>) {
        self.flex_bitmap.set_opaque_background(color)
    }
    fn scroll_rect(&self) -> Option<Rectangle> {
        self.flex_bitmap.scroll_rect()
    }
    fn set_scroll_rect(&mut self, rect: Option<Rectangle>) {
        self.flex_bitmap.set_scroll_rect(rect)
    }
    fn filters(&self) -> &[FilterPlaceholder] {
        self.flex_bitmap.filters()
    }
    fn set_filters(&mut self, filters: Vec<FilterPlaceholder>) {
        self.flex_bitmap.set_filters(filters)
    }
    fn blend_mode(&self) -> &str {
        self.flex_bitmap.blend_mode()
    }
    fn set_blend_mode(&mut self, mode: String) {
        self.flex_bitmap.set_blend_mode(mode)
    }
    fn transform(&self) -> Transform {
        self.flex_bitmap.transform()
    }
    fn set_transform(&mut self, transform: Transform) {
        self.flex_bitmap.set_transform(transform)
    }
    fn scale9_grid(&self) -> Option<Rectangle> {
        self.flex_bitmap.scale9_grid()
    }
    fn set_scale9_grid(&mut self, rect: Option<Rectangle>) {
        self.flex_bitmap.set_scale9_grid(rect)
    }
    fn global_to_local(&self, point: Point) -> Point {
        self.flex_bitmap.global_to_local(point)
    }
    fn local_to_global(&self, point: Point) -> Point {
        self.flex_bitmap.local_to_global(point)
    }
    fn bounds(&self, target: Option<&DisplayObjectSnapshot>) -> Rectangle {
        self.flex_bitmap.bounds(target)
    }
    fn rect(&self, target: Option<&DisplayObjectSnapshot>) -> Rectangle {
        self.flex_bitmap.rect(target)
    }
    fn loader_info(&self) -> Option<LoaderInfo> {
        self.flex_bitmap.loader_info()
    }
    fn hit_test_object(&self, other_global_bounds: &Rectangle) -> bool {
        self.flex_bitmap.bounds(None).intersects(other_global_bounds)
    }
    fn hit_test_point(&self, x: f64, y: f64, shape_flag: bool) -> bool {
        self.flex_bitmap.hit_test_point(x, y, shape_flag)
    }
    fn accessibility_properties(&self) -> Option<&AccessibilityProperties> {
        self.flex_bitmap.accessibility_properties()
    }
    fn set_accessibility_properties(&mut self, props: Option<AccessibilityProperties>) {
        self.flex_bitmap.set_accessibility_properties(props)
    }
    fn measured_width(&self) -> f64 {
        BitmapAsset::measured_width(self)
    }
    fn measured_height(&self) -> f64 {
        BitmapAsset::measured_height(self)
    }
    fn move_to(&mut self, x: f64, y: f64) {
        BitmapAsset::move_to(self, x, y)
    }
    fn set_actual_size(&mut self, width: f64, height: f64) {
        BitmapAsset::set_actual_size(self, width, height)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::{IFlexDisplayObject, ILayoutDirectionElement};
    use crate::flash::Matrix;

    fn approx(actual: f64, expected: f64) {
        assert!(
            (actual - expected).abs() < 1e-9,
            "expected {expected}, got {actual}"
        );
    }

    fn approx_matrix(actual: &Matrix, expected: &Matrix) {
        approx(actual.a, expected.a);
        approx(actual.b, expected.b);
        approx(actual.c, expected.c);
        approx(actual.d, expected.d);
        approx(actual.tx, expected.tx);
        approx(actual.ty, expected.ty);
    }

    fn bmp(w: u32, h: u32) -> BitmapData {
        BitmapData::new(w, h)
    }

    fn ancestor(name: &str, implements: bool, dir: Option<&str>) -> DisplayObjectSnapshot {
        DisplayObjectSnapshot {
            class_name: "mx.core::UIComponent".to_string(),
            name: Some(name.to_string()),
            implements_layout_direction: implements,
            layout_direction: dir.map(|s| s.to_string()),
            ..DisplayObjectSnapshot::default()
        }
    }

    fn stage_snapshot() -> DisplayObjectSnapshot {
        DisplayObjectSnapshot {
            class_name: "flash.display::Stage".to_string(),
            is_stage: true,
            ..DisplayObjectSnapshot::default()
        }
    }

    #[test]
    fn constructor_defaults_and_flex_version_listener() {
        NameUtil::reset_counter();
        let mut a = BitmapAsset::new(None, "auto", false);
        assert_eq!(a.class_name(), "mx.core::BitmapAsset");
        assert_eq!(a.name(), Some("BitmapAsset0"));
        assert_eq!(a.layout_direction(), Some("ltr"));
        assert!(a.added_listener_registered());
        assert!(!a.has_layout_features());
        assert_eq!(a.pixel_snapping(), "auto");
        assert!(!a.smoothing());
        assert_eq!(a.measured_width(), 0.0);
        assert_eq!(a.measured_height(), 0.0);

        let no_class = BitmapAsset::with_flex_version(None, "auto", false, None);
        assert!(!no_class.added_listener_registered());
        let v3 = BitmapAsset::with_flex_version(None, "auto", false, Some(FlexVersion::VERSION_3_0));
        assert!(!v3.added_listener_registered());
        let v40 = BitmapAsset::with_flex_version(None, "auto", false, Some(FlexVersion::VERSION_4_0));
        assert!(v40.added_listener_registered());
        let v45 = BitmapAsset::with_flex_version(None, "auto", false, Some(FlexVersion::VERSION_4_5));
        assert!(v45.added_listener_registered());

        NameUtil::reset_counter();
        let sub = BitmapAsset::with_class_name(None, "auto", false, "assets::Resources_addItemOff");
        assert_eq!(sub.class_name(), "assets::Resources_addItemOff");
        assert_eq!(sub.name(), Some("Resources_addItemOff0"));
        assert!(sub.added_listener_registered());

        let _ = &mut a;
    }

    #[test]
    fn measured_size_and_display_string() {
        let mut a = BitmapAsset::with_flex_version(
            Some(bmp(16, 8)),
            "auto",
            true,
            Some(FlexVersion::VERSION_4_5),
        );
        assert_eq!(a.measured_width(), 16.0);
        assert_eq!(a.measured_height(), 8.0);
        assert!(a.smoothing());
        a.set_name(Some("leaf".to_string()));
        a.set_ancestors(vec![
            ancestor("panel", false, None),
            ancestor("app", false, None),
            stage_snapshot(),
        ]);
        assert_eq!(a.display_string(), Some("panel.leaf".to_string()));

        let mut none = BitmapAsset::new(None, "auto", false);
        assert_eq!(none.measured_width(), 0.0);
        assert_eq!(none.measured_height(), 0.0);
        none.set_bitmap_data(Some(bmp(3, 4)));
        assert_eq!(none.measured_width(), 3.0);
        assert_eq!(none.measured_height(), 4.0);
    }

    #[test]
    fn without_layout_features_routes_to_super() {
        let mut a = BitmapAsset::new(Some(bmp(16, 8)), "auto", false);
        a.set_x(10.0);
        a.set_y(20.0);
        assert_eq!(a.x(), 10.0);
        assert_eq!(a.y(), 20.0);
        assert_eq!(a.flex_bitmap().x(), 10.0);
        assert!(!a.has_layout_features());
        assert_eq!(a.width(), 16.0);
        assert_eq!(a.height(), 8.0);

        a.set_rotation(90.0);
        assert_eq!(a.rotation(), 90.0);
        assert_eq!(a.rotation_z(), 90.0);
        approx(a.width(), 8.0);
        approx(a.height(), 16.0);
        a.set_rotation_z(0.0);
        assert_eq!(a.rotation(), 0.0);

        a.set_scale_x(2.0);
        assert_eq!(a.scale_x(), 2.0);
        assert_eq!(a.scale_y(), 1.0);
        assert_eq!(a.width(), 32.0);
        a.set_scale_y(0.5);
        assert_eq!(a.height(), 4.0);

        a.set_width(64.0);
        assert_eq!(a.width(), 64.0);
        assert_eq!(a.scale_x(), 4.0);
        a.set_height(8.0);
        assert_eq!(a.height(), 8.0);
        assert_eq!(a.scale_y(), 1.0);

        a.set_z(3.0);
        assert_eq!(a.z(), 3.0);
        a.set_rotation_x(10.0);
        assert_eq!(a.rotation_x(), 10.0);
        a.set_scale_z(2.0);
        assert_eq!(a.scale_z(), 2.0);
        assert!(!a.has_layout_features());

        a.move_to(5.0, 6.0);
        assert_eq!((a.x(), a.y()), (5.0, 6.0));
        a.set_actual_size(48.0, 12.0);
        assert_eq!(a.width(), 48.0);
        assert_eq!(a.height(), 12.0);
    }

    #[test]
    fn added_event_creates_mirror_layout_features() {
        let mut a = BitmapAsset::new(Some(bmp(16, 8)), "auto", false);
        a.set_x(10.0);
        a.set_ancestors(vec![ancestor("panel", true, Some("rtl")), stage_snapshot()]);
        // 尚未派发 ADDED：未创建 layoutFeatures。
        assert!(!a.has_layout_features());
        a.dispatch_added();
        assert!(a.has_layout_features());
        {
            let lf = a.layout_features().unwrap();
            assert!(lf.mirror());
            assert_eq!(lf.layout_x(), 10.0);
            assert_eq!(lf.layout_y(), 0.0);
            assert_eq!(lf.layout_scale_x(), 1.0);
            assert_eq!(lf.layout_scale_y(), 1.0);
            assert_eq!(lf.layout_rotation_z(), 0.0);
            assert_eq!(lf.layout_width(), 16.0);
            assert!(!lf.is_3d());
        }
        assert_eq!(a.height_override, 8.0);
        assert_eq!(a.x(), 10.0);
        assert_eq!(a.y(), 0.0);
        approx_matrix(
            &a.flex_bitmap().transform().matrix,
            &Matrix::new(-1.0, 0.0, 0.0, 1.0, 10.0, 0.0),
        );
        assert_eq!(a.width(), 16.0);
        assert_eq!(a.height(), 8.0);

        // 未注册监听（FlexVersion < 4.0 或类不存在）时 ADDED 不触发。
        let mut b = BitmapAsset::with_flex_version(
            Some(bmp(16, 8)),
            "auto",
            false,
            Some(FlexVersion::VERSION_3_0),
        );
        b.set_ancestors(vec![ancestor("panel", true, Some("rtl")), stage_snapshot()]);
        b.dispatch_added();
        assert!(!b.has_layout_features());
    }

    #[test]
    fn layout_direction_setter_and_equal_early_return() {
        let mut a = BitmapAsset::new(Some(bmp(16, 8)), "auto", false);
        a.set_ancestors(vec![ancestor("panel", true, Some("rtl")), stage_snapshot()]);
        // 与当前值相同：提前 return，不触发 invalidateLayoutDirection。
        a.set_layout_direction(Some("ltr".to_string()));
        assert_eq!(a.layout_direction(), Some("ltr"));
        assert!(!a.has_layout_features());
        // ADDED 事件触发后才创建。
        a.dispatch_added();
        assert!(a.has_layout_features());

        // 另一个方向：父 ltr，自身改为 rtl 同样进入镜像（own != parent 即镜像）。
        let mut b = BitmapAsset::new(Some(bmp(16, 8)), "auto", false);
        b.set_ancestors(vec![ancestor("panel", true, Some("ltr")), stage_snapshot()]);
        b.set_layout_direction(Some("rtl".to_string()));
        assert!(b.has_layout_features());
        assert!(b.layout_features().unwrap().mirror());
        // 设回 ltr（与父相同）：关闭镜像并清空 layoutFeatures。
        b.set_layout_direction(Some("ltr".to_string()));
        assert!(!b.has_layout_features());
        approx_matrix(
            &b.flex_bitmap().transform().matrix,
            &Matrix::identity(),
        );
    }

    #[test]
    fn null_layout_directions_never_mirror() {
        // 父方向为 null。
        let mut a = BitmapAsset::new(Some(bmp(4, 4)), "auto", false);
        a.set_ancestors(vec![ancestor("panel", true, None), stage_snapshot()]);
        a.dispatch_added();
        assert!(!a.has_layout_features());

        // 自身方向设为 null。
        let mut b = BitmapAsset::new(Some(bmp(4, 4)), "auto", false);
        b.set_ancestors(vec![ancestor("panel", true, Some("rtl")), stage_snapshot()]);
        b.set_layout_direction(None);
        assert_eq!(b.layout_direction(), None);
        assert!(!b.has_layout_features());
        b.dispatch_added();
        assert!(!b.has_layout_features());

        // 父链中没有任何 ILayoutDirectionElement。
        let mut c = BitmapAsset::new(Some(bmp(4, 4)), "auto", false);
        c.set_ancestors(vec![ancestor("plain", false, Some("rtl")), stage_snapshot()]);
        c.dispatch_added();
        assert!(!c.has_layout_features());
    }

    #[test]
    fn skips_ancestors_not_implementing_layout_direction() {
        let mut a = BitmapAsset::new(Some(bmp(4, 4)), "auto", false);
        a.set_ancestors(vec![
            ancestor("ui", false, Some("rtl")),
            ancestor("panel", true, Some("rtl")),
            stage_snapshot(),
        ]);
        a.dispatch_added();
        assert!(a.has_layout_features());
        assert!(a.layout_features().unwrap().mirror());
    }

    #[test]
    fn disabling_and_reenabling_mirror_updates_base_transform() {
        NameUtil::reset_counter();
        let mut a = BitmapAsset::new(Some(bmp(16, 8)), "auto", false);
        a.set_x(10.0);
        a.set_ancestors(vec![ancestor("panel", true, Some("rtl")), stage_snapshot()]);
        a.dispatch_added();
        assert!(a.has_layout_features());
        approx_matrix(
            &a.flex_bitmap().transform().matrix,
            &Matrix::new(-1.0, 0.0, 0.0, 1.0, 10.0, 0.0),
        );

        // 父方向改为 ltr → 清除镜像，先 validate 再 layoutFeatures = null。
        a.set_ancestors(vec![ancestor("panel", true, Some("ltr")), stage_snapshot()]);
        a.dispatch_added();
        assert!(!a.has_layout_features());
        approx_matrix(
            &a.flex_bitmap().transform().matrix,
            &Matrix::new(1.0, 0.0, 0.0, 1.0, 10.0, 0.0),
        );
        assert_eq!(a.x(), 10.0);
        assert_eq!(a.width(), 16.0);
        assert_eq!(a.height(), 8.0);

        // 再次 rtl：从当前 super 状态（x=10, 无旋转/缩放）重新初始化。
        a.set_ancestors(vec![ancestor("panel", true, Some("rtl")), stage_snapshot()]);
        a.dispatch_added();
        assert!(a.has_layout_features());
        {
            let lf = a.layout_features().unwrap();
            assert!(lf.mirror());
            assert_eq!(lf.layout_x(), 10.0);
            assert_eq!(lf.layout_rotation_z(), 0.0);
            assert_eq!(lf.layout_scale_x(), 1.0);
        }
        approx_matrix(
            &a.flex_bitmap().transform().matrix,
            &Matrix::new(-1.0, 0.0, 0.0, 1.0, 10.0, 0.0),
        );
    }

    #[test]
    fn already_active_mirror_is_not_refreshed() {
        let mut a = BitmapAsset::new(Some(bmp(16, 8)), "auto", false);
        a.set_x(10.0);
        a.set_ancestors(vec![ancestor("panel", true, Some("rtl")), stage_snapshot()]);
        a.dispatch_added();
        assert!(a.has_layout_features());

        // 破坏 base 矩阵以观察 invalidate 是否调用 validateTransformMatrix。
        a.flex_bitmap_mut().set_transform_matrix(Matrix::identity());
        // 改成仍与父不同的方向：mirror 仍为 true 且 layoutFeatures 已非空，
        // 原版两个分支都不进入（不刷新 mirror、不调用 validate）。
        a.set_layout_direction(Some("zh".to_string()));
        assert_eq!(a.layout_direction(), Some("zh"));
        assert_eq!(a.layout_features().unwrap().layout_x(), 10.0);
        approx_matrix(&a.flex_bitmap().transform().matrix, &Matrix::identity());
    }

    #[test]
    fn init_copies_current_base_transform() {
        let mut a = BitmapAsset::new(Some(bmp(16, 8)), "auto", false);
        a.set_x(10.0);
        a.set_scale_x(2.0);
        a.set_rotation(30.0);
        let base_w = a.flex_bitmap().width();
        let base_h = a.flex_bitmap().height();

        a.set_ancestors(vec![ancestor("panel", true, Some("ltr")), stage_snapshot()]);
        a.set_layout_direction(Some("rtl".to_string()));
        assert!(a.has_layout_features());
        {
            let lf = a.layout_features().unwrap();
            assert!(lf.mirror());
            approx(lf.layout_x(), 10.0);
            approx(lf.layout_y(), 0.0);
            approx(lf.layout_scale_x(), 2.0);
            approx(lf.layout_scale_y(), 1.0);
            approx(lf.layout_rotation_z(), 30.0);
            approx(lf.layout_width(), base_w);
        }
        approx(a.height_override, base_h);

        let mut expected = Matrix::identity();
        expected.scale(-2.0, 1.0);
        expected.rotate(30.0_f64.to_radians());
        expected.translate(10.0, 0.0);
        approx_matrix(&a.flex_bitmap().transform().matrix, &expected);
    }

    #[test]
    fn layout_feature_property_routing_and_size_formulas() {
        let mut a = BitmapAsset::new(Some(bmp(16, 8)), "auto", false);
        a.set_x(10.0);
        a.set_ancestors(vec![ancestor("panel", true, Some("rtl")), stage_snapshot()]);
        a.dispatch_added();
        assert!(a.has_layout_features());
        assert_eq!(a.width(), 16.0);
        assert_eq!(a.height(), 8.0);

        // x / y 走 layoutFeatures。
        a.set_x(20.0);
        a.set_y(5.0);
        assert_eq!(a.x(), 20.0);
        assert_eq!(a.y(), 5.0);
        assert_eq!(a.layout_features().unwrap().layout_x(), 20.0);
        assert_eq!(a.layout_features().unwrap().layout_y(), 5.0);
        approx(a.flex_bitmap().transform().matrix.tx, 20.0);
        approx(a.flex_bitmap().transform().matrix.ty, 5.0);

        // scaleX：layoutScaleX = 2，layoutWidth = |2| * measuredWidth = 32。
        a.set_scale_x(2.0);
        assert_eq!(a.scale_x(), 2.0);
        assert_eq!(a.layout_features().unwrap().layout_scale_x(), 2.0);
        assert_eq!(a.layout_features().unwrap().layout_width(), 32.0);
        approx(a.flex_bitmap().transform().matrix.a, -2.0);
        assert_eq!(a.width(), 64.0);
        assert_eq!(a.height(), 8.0);

        // scaleY：layoutScaleY = 3，_height = |3| * measuredHeight = 24。
        a.set_scale_y(3.0);
        assert_eq!(a.scale_y(), 3.0);
        approx(a.height_override, 24.0);
        approx(a.flex_bitmap().transform().matrix.d, 3.0);
        assert_eq!(a.width(), 64.0);
        assert_eq!(a.height(), 72.0);

        // set width：layoutWidth = 20、layoutScaleX = 20 / 16 = 1.25，
        // 而 width getter 再用矩阵求值（原版结构导致的 25）。
        a.set_width(20.0);
        assert_eq!(a.layout_features().unwrap().layout_width(), 20.0);
        approx(a.layout_features().unwrap().layout_scale_x(), 1.25);
        assert_eq!(a.width(), 25.0);
        assert_eq!(a.height(), 72.0);

        // set height：_height = 30、layoutScaleY = 30 / 8 = 3.75，不写 layoutWidth。
        a.set_height(30.0);
        assert_eq!(a.layout_features().unwrap().layout_width(), 20.0);
        approx(a.height_override, 30.0);
        approx(a.layout_features().unwrap().layout_scale_y(), 3.75);
        assert_eq!(a.width(), 25.0);
        approx(a.height(), 112.5);

        // rotation / rotationZ 使用同一 layoutRotationZ 字段。
        a.set_rotation(30.0);
        assert_eq!(a.rotation(), 30.0);
        assert_eq!(a.rotation_z(), 30.0);
        assert_eq!(a.layout_features().unwrap().layout_rotation_z(), 30.0);
        a.set_rotation_z(30.0); // 相等提前返回
        a.set_rotation_z(45.0);
        assert_eq!(a.rotation(), 45.0);

        // 宽高与 MatrixUtil.transformSize 公式一致。
        let matrix = a.flex_bitmap().transform().matrix;
        let size = MatrixUtil::transform_size(
            a.layout_features().unwrap().layout_width(),
            a.height_override,
            &matrix,
        );
        approx(a.width(), size.x);
        approx(a.height(), size.y);

        // 设置 z：AdvancedLayoutFeatures 进入 3D，validate 写回 matrix3D。
        a.set_z(7.0);
        assert_eq!(a.z(), 7.0);
        assert!(a.layout_features().unwrap().is_3d());
        approx(a.flex_bitmap().transform().matrix3d.raw[14], 7.0);
        assert_eq!(a.x(), 20.0);
    }

    #[test]
    fn measured_zero_scale_setters_write_zero_scale() {
        let mut a = BitmapAsset::new(None, "auto", false);
        a.set_ancestors(vec![ancestor("panel", true, Some("rtl")), stage_snapshot()]);
        a.dispatch_added();
        assert!(a.has_layout_features());

        a.set_scale_x(2.0);
        assert_eq!(a.layout_features().unwrap().layout_width(), 0.0);
        assert_eq!(a.width(), 0.0);

        a.set_width(10.0);
        assert_eq!(a.layout_features().unwrap().layout_width(), 10.0);
        assert_eq!(a.layout_features().unwrap().layout_scale_x(), 0.0);
        assert_eq!(a.width(), 0.0);
    }

    #[test]
    fn setters_early_return_when_equal() {
        let mut a = BitmapAsset::new(Some(bmp(16, 8)), "auto", false);
        a.set_x(10.0);
        a.set_ancestors(vec![ancestor("panel", true, Some("rtl")), stage_snapshot()]);
        a.dispatch_added();
        assert!(a.has_layout_features());

        // 覆盖 base 矩阵后设置相同 x：提前 return，不触发 validate。
        a.flex_bitmap_mut().set_transform_matrix(Matrix::identity());
        a.set_x(10.0);
        approx_matrix(&a.flex_bitmap().transform().matrix, &Matrix::identity());
        a.set_x(11.0);
        approx(a.flex_bitmap().transform().matrix.tx, 11.0);
        assert_eq!(a.layout_features().unwrap().layout_x(), 11.0);

        // width setter 先调用 getter 比较：相等时同样提前返回。
        let current_width = a.width();
        let layout_width_before = a.layout_features().unwrap().layout_width();
        a.set_width(current_width);
        assert_eq!(
            a.layout_features().unwrap().layout_width(),
            layout_width_before
        );
    }

    #[test]
    fn move_and_set_actual_size_with_layout_features() {
        let mut a = BitmapAsset::new(Some(bmp(16, 8)), "auto", false);
        a.set_ancestors(vec![ancestor("panel", true, Some("rtl")), stage_snapshot()]);
        a.dispatch_added();
        a.move_to(7.0, 8.0);
        assert_eq!((a.x(), a.y()), (7.0, 8.0));
        assert_eq!(a.layout_features().unwrap().layout_x(), 7.0);
        assert_eq!(a.layout_features().unwrap().layout_y(), 8.0);

        a.set_actual_size(32.0, 16.0);
        assert_eq!(a.layout_features().unwrap().layout_width(), 32.0);
        approx(a.layout_features().unwrap().layout_scale_x(), 2.0);
        approx(a.height_override, 16.0);
        approx(a.layout_features().unwrap().layout_scale_y(), 2.0);
        assert_eq!((a.x(), a.y()), (7.0, 8.0));
    }

    #[test]
    fn trait_objects_and_snapshot() {
        let mut a = BitmapAsset::new(Some(bmp(16, 8)), "auto", false);
        a.set_ancestors(vec![ancestor("panel", false, None), stage_snapshot()]);
        {
            let obj: &mut dyn IFlexDisplayObject = &mut a;
            obj.move_to(3.0, 4.0);
            obj.set_actual_size(32.0, 16.0);
            assert_eq!(obj.x(), 3.0);
            assert_eq!(obj.y(), 4.0);
            assert_eq!(obj.width(), 32.0);
            assert_eq!(obj.height(), 16.0);
            assert_eq!(obj.measured_width(), 16.0);
            assert_eq!(obj.measured_height(), 8.0);
        }
        {
            let dir: &dyn ILayoutDirectionElement = &a;
            assert_eq!(dir.layout_direction(), Some("ltr"));
        }
        fn assert_flex_asset<T: IFlexAsset>() {}
        assert_flex_asset::<BitmapAsset>();
        let marker: &dyn IFlexAsset = &a;
        let _ = marker;

        let snap = a.to_snapshot();
        assert_eq!(snap.class_name, "mx.core::BitmapAsset");
        assert_eq!(snap.name.as_deref(), Some("BitmapAsset0"));
        assert!(snap.implements_layout_direction);
        assert_eq!(snap.layout_direction.as_deref(), Some("ltr"));
        assert_eq!(snap.global_matrix.tx, 3.0);
        assert_eq!(snap.global_matrix.ty, 4.0);
    }
}
