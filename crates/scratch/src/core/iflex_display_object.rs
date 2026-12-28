//! `mx.core.IFlexDisplayObject`：Flex 显示对象统一接口。
//!
//! 原接口继承 `flash.display.IBitmapDrawable` 与 `flash.events.IEventDispatcher`，
//! 并列出了 `DisplayObject` 的大部分属性/方法。Rust 侧用本 crate 的类型垫片
//! （[`Point`] / [`Rectangle`] / [`Transform`] / [`DisplayObjectSnapshot`]）表达；
//! 事件派发器与绘制接口不在此 crate 范围，故不列入 trait。
//!
//! 方法名映射：`move` → [`move_to`](IFlexDisplayObject::move_to)，
//! `getBounds` → [`bounds`](IFlexDisplayObject::bounds)，
//! `getRect` → [`rect`](IFlexDisplayObject::rect)。

use crate::flash::{
    AccessibilityProperties, DisplayObjectSnapshot, FilterPlaceholder, LoaderInfo, Point, Rectangle,
    Transform,
};

pub trait IFlexDisplayObject {
    fn root(&self) -> Option<DisplayObjectSnapshot>;
    fn stage(&self) -> Option<DisplayObjectSnapshot>;

    fn name(&self) -> Option<&str>;
    fn set_name(&mut self, name: Option<String>);

    fn parent(&self) -> Option<DisplayObjectSnapshot>;

    fn mask(&self) -> Option<DisplayObjectSnapshot>;
    fn set_mask(&mut self, mask: Option<DisplayObjectSnapshot>);

    fn visible(&self) -> bool;
    fn set_visible(&mut self, visible: bool);

    fn x(&self) -> f64;
    fn set_x(&mut self, value: f64);

    fn y(&self) -> f64;
    fn set_y(&mut self, value: f64);

    fn scale_x(&self) -> f64;
    fn set_scale_x(&mut self, value: f64);

    fn scale_y(&self) -> f64;
    fn set_scale_y(&mut self, value: f64);

    fn mouse_x(&self) -> f64;
    fn mouse_y(&self) -> f64;

    fn rotation(&self) -> f64;
    fn set_rotation(&mut self, value: f64);

    fn alpha(&self) -> f64;
    fn set_alpha(&mut self, value: f64);

    fn width(&self) -> f64;
    fn set_width(&mut self, value: f64);

    fn height(&self) -> f64;
    fn set_height(&mut self, value: f64);

    fn cache_as_bitmap(&self) -> bool;
    fn set_cache_as_bitmap(&mut self, value: bool);

    fn opaque_background(&self) -> Option<u32>;
    fn set_opaque_background(&mut self, color: Option<u32>);

    fn scroll_rect(&self) -> Option<Rectangle>;
    fn set_scroll_rect(&mut self, rect: Option<Rectangle>);

    fn filters(&self) -> &[FilterPlaceholder];
    fn set_filters(&mut self, filters: Vec<FilterPlaceholder>);

    fn blend_mode(&self) -> &str;
    fn set_blend_mode(&mut self, mode: String);

    fn transform(&self) -> Transform;
    fn set_transform(&mut self, transform: Transform);

    fn scale9_grid(&self) -> Option<Rectangle>;
    fn set_scale9_grid(&mut self, rect: Option<Rectangle>);

    fn global_to_local(&self, point: Point) -> Point;
    fn local_to_global(&self, point: Point) -> Point;

    /// `getBounds(target)`：不提供 target 时返回全局包围盒。
    fn bounds(&self, target: Option<&DisplayObjectSnapshot>) -> Rectangle;
    /// `getRect(target)`：位图无描边，与 `bounds` 相同。
    fn rect(&self, target: Option<&DisplayObjectSnapshot>) -> Rectangle;

    fn loader_info(&self) -> Option<LoaderInfo>;

    /// `hitTestObject`：以另一对象全局包围盒与本对象相交判定（简化模型）。
    fn hit_test_object(&self, other_global_bounds: &Rectangle) -> bool;

    fn hit_test_point(&self, x: f64, y: f64, shape_flag: bool) -> bool;

    fn accessibility_properties(&self) -> Option<&AccessibilityProperties>;
    fn set_accessibility_properties(&mut self, props: Option<AccessibilityProperties>);

    fn measured_width(&self) -> f64;
    fn measured_height(&self) -> f64;

    /// AS3 `move(x, y)`。
    fn move_to(&mut self, x: f64, y: f64);

    /// AS3 `setActualSize(w, h)`。
    fn set_actual_size(&mut self, width: f64, height: f64);
}
