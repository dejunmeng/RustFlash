//! `SVGEditTool.as`：编辑类工具基类，按标签筛选当前对象并维护高亮状态。

use crate::svgeditor::objs::SvgEditable;

#[derive(Default)]
pub struct SVGEditTool {
    pub object: Option<Box<dyn SvgEditable>>,
    pub edit_tag: Option<Vec<String>>,
    pub glow_enabled: bool,
}

impl SVGEditTool {
    pub fn new(edit_tag: Option<Vec<&str>>) -> Self {
        Self {
            object: None,
            edit_tag: edit_tag.map(|v| v.into_iter().map(|s| s.to_string()).collect()),
            glow_enabled: false,
        }
    }

    /// 对应 `edit(param1)`：仅当对象标签被允许时选中；类型需外部先转换。
    pub fn edit(&mut self, candidate: Option<Box<dyn SvgEditable>>) {
        let Some(mut cand) = candidate else {
            self.object = None;
            self.glow_enabled = false;
            return;
        };
        let tag = cand.get_element().tag;
        let allowed = match &self.edit_tag {
            None => true,
            Some(tags) => tags.iter().any(|t| t == &tag),
        };
        if allowed {
            self.object = Some(cand);
            self.glow_enabled = true;
        } else {
            self.object = None;
            self.glow_enabled = false;
        }
    }

    pub fn set_object(&mut self, candidate: Option<Box<dyn SvgEditable>>) {
        self.edit(candidate);
    }

    pub fn get_object(&self) -> Option<&dyn SvgEditable> {
        self.object.as_deref()
    }

    pub fn get_object_mut(&mut self) -> Option<&mut Box<dyn SvgEditable>> {
        self.object.as_mut()
    }

    pub fn shutdown(&mut self) {
        self.object = None;
        self.glow_enabled = false;
    }
}
