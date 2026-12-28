//! `mx.core.ILayoutDirectionElement`：支持 RTL/LTR 镜像布局的元素接口。

pub trait ILayoutDirectionElement {
    /// `layoutDirection` getter：`"ltr"` / `"rtl"`（可为 null）。
    fn layout_direction(&self) -> Option<&str>;

    /// `layoutDirection` setter：值变化时触发 [`invalidate_layout_direction`](Self::invalidate_layout_direction)。
    fn set_layout_direction(&mut self, direction: Option<String>);

    /// `invalidateLayoutDirection()`：沿父链查找最近的 `ILayoutDirectionElement`
    /// 祖先并更新镜像布局特性。
    fn invalidate_layout_direction(&mut self);
}
