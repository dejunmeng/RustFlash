//! `ui/media/MediaPane.as` 的 Rust 移植。
//!
//! 造型/声音列表的滚动内容区（继承 `ScrollFrameContents`）：把当前查看对象的
//! 造型或声音包装成 [`MediaInfo`] 卡片纵排（间距 = 卡片高度 + 17，左侧带序号
//! 标签），并维护高亮选中、拖拽重排与从背包拖入。
//!
//! 原版通过 `app.viewedObj()` / `parent.parent as SoundsPart` 获取状态；这里
//! 用 `viewed_obj: Option<ObjRef>` 与 `sound_current_index` 代替（宿主调用
//! [`MediaPane::refresh_for`] 装入对象）。无显示树，子对象列表用 `items` 与
//! `item_labels` 保存并同步到 `contents.children`。

use std::ops::{Deref, DerefMut};

use crate::css;
use crate::scratch::obj::ObjRef;
use crate::ui::media::media_info::MediaInfo;
use crate::ui::parts::ui_part::{UIPart, UIPartLabel};
use crate::uiwidgets::scroll_frame_contents::{FrameChild, ScrollFrameContents};
use crate::watchers::approx_text_width;

pub struct MediaPane {
    pub contents: ScrollFrameContents,
    pub app: Option<String>,
    pub is_sound: bool,
    pub viewed_obj: Option<ObjRef>,
    pub sound_current_index: usize,
    pub items: Vec<MediaInfo>,
    pub item_labels: Vec<UIPartLabel>,
    pub drop_media_requests: Vec<()>,
    pub save_needed_requests: u32,
}

impl MediaPane {
    /// 对应 `new MediaPane(app, "costumes"|"sounds")`。
    pub fn new(app: Option<&str>, pane_type: &str) -> Self {
        let mut p = MediaPane {
            contents: ScrollFrameContents::new(),
            app: app.map(|s| s.to_string()),
            is_sound: pane_type == "sounds",
            viewed_obj: None,
            sound_current_index: 0,
            items: Vec::new(),
            item_labels: Vec::new(),
            drop_media_requests: Vec::new(),
            save_needed_requests: 0,
        };
        p.refresh();
        p
    }

    /// 绑定当前查看对象并刷新（代替原版 `app.viewedObj()`）。
    pub fn refresh_for(&mut self, obj: &ObjRef) {
        self.viewed_obj = Some(obj.clone());
        self.refresh();
    }

    /// 对应 `refresh()`：无 viewedObj 时直接返回；否则重建卡片并更新选中。
    pub fn refresh(&mut self) {
        let Some(obj) = self.viewed_obj.clone() else {
            return;
        };
        let items = if self.is_sound {
            self.sound_items(&obj)
        } else {
            self.costume_items(&obj)
        };
        self.replace_contents(items);
        self.update_selection();
    }

    fn costume_items(&self, obj: &ObjRef) -> Vec<MediaInfo> {
        let ob = obj.borrow();
        let mut out = Vec::new();
        for (i, c) in ob.costumes.iter().enumerate() {
            let mut mi = MediaInfo::from_costume(Some(obj.clone()), c.clone());
            mi.source_index = Some(i);
            out.push(mi);
        }
        out
    }

    fn sound_items(&self, obj: &ObjRef) -> Vec<MediaInfo> {
        let ob = obj.borrow();
        let mut out = Vec::new();
        for (i, s) in ob.sounds.iter().enumerate() {
            let mut mi = MediaInfo::from_sound(Some(obj.clone()), s.clone());
            mi.source_index = Some(i);
            out.push(mi);
        }
        out
    }

    /// 对应 `updateSelection()`。
    pub fn update_selection(&mut self) {
        if self.is_sound {
            self.update_sound_selection();
        } else {
            self.update_costume_selection();
        }
    }

    fn update_costume_selection(&mut self) {
        if self.is_sound {
            return;
        }
        let Some(obj) = self.viewed_obj.clone() else {
            return;
        };
        let (cur_name, cur_idx) = {
            let ob = obj.borrow();
            let name = ob.current_costume().map(|c| c.costume_name.clone());
            let idx = ((ob.current_costume_index.round() as i64)
                % ob.costumes.len().max(1) as i64
                + ob.costumes.len().max(1) as i64) as usize
                % ob.costumes.len().max(1);
            (name, idx)
        };
        for item in self.items.iter_mut() {
            let matched = match (&item.mycostume, item.source_index) {
                (Some(c), Some(i)) => {
                    // 原版按对象身份比较；Rust 侧克隆后优先用来源下标，再退化到名称
                    i == cur_idx || Some(&c.costume_name) == cur_name.as_ref()
                }
                (Some(c), None) => Some(&c.costume_name) == cur_name.as_ref(),
                _ => false,
            };
            if matched {
                item.highlight();
            } else {
                item.unhighlight();
            }
        }
    }

    fn update_sound_selection(&mut self) {
        if !self.is_sound {
            return;
        }
        let Some(obj) = self.viewed_obj.clone() else {
            return;
        };
        let (len, cur_name) = {
            let ob = obj.borrow();
            if ob.sounds.is_empty() {
                return;
            }
            let len = ob.sounds.len();
            self.sound_current_index = self.sound_current_index.min(len - 1);
            let name = ob.sounds[self.sound_current_index].sound_name.clone();
            (len, name)
        };
        let _ = len;
        // 原版检查 parent/parent.parent 存在且为 SoundsPart；无显示树不检查。
        for item in self.items.iter_mut() {
            let matched = match (&item.mysound, item.source_index) {
                (Some(s), Some(i)) => {
                    i == self.sound_current_index || s.sound_name == cur_name
                }
                (Some(s), None) => s.sound_name == cur_name,
                _ => false,
            };
            if matched {
                item.highlight();
            } else {
                item.unhighlight();
            }
        }
    }

    /// 对应 `replaceContents(param1)`：清空、重排卡片并加序号标签。
    fn replace_contents(&mut self, items: Vec<MediaInfo>) {
        self.items.clear();
        self.item_labels.clear();
        self.contents.children.clear();
        let mut loc2 = 10.0f64;
        let mut loc3 = 1i32;
        let fmt = css::normal_text_format();
        for mut item in items {
            let mut label = UIPart::make_label(&loc3.to_string(), &fmt, 1.0, loc2 - 16.0);
            label.width = approx_text_width(&loc3.to_string(), fmt.size as i32, fmt.bold) as f64;
            label.height = crate::watchers::approx_text_height(fmt.size as i32) as f64;
            // addChild(label) 先于 item
            self.item_labels.push(label);
            loc3 += 1;
            item.x = 10.0;
            item.y = loc2;
            loc2 += item.frame_height as f64 + 17.0;
            self.items.push(item);
        }
        self.update_size();
        self.contents.y = 0.0;
        self.contents.x = 0.0;
        // 同步显示列表到 ScrollFrameContents.children
        self.sync_children();
    }

    fn sync_children(&mut self) {
        self.contents.children.clear();
        for (i, label) in self.item_labels.iter().enumerate() {
            self.contents.children.push(FrameChild {
                name: format!("label{}", i),
                x: label.x,
                y: label.y,
                width: label.width,
                height: label.height,
                visible: true,
            });
        }
        for (i, item) in self.items.iter().enumerate() {
            self.contents.children.push(FrameChild {
                name: format!("item{}", i),
                x: item.x,
                y: item.y,
                width: item.frame_width as f64,
                height: item.frame_height as f64,
                visible: true,
            });
        }
    }

    /// 原版继承的 `updateSize()`：同步子项后计算滚动区尺寸。
    pub fn update_size(&mut self) {
        self.sync_children();
        self.contents.update_size();
    }

    /// 对应 `handleDrop(param1)`：背包项交给 app.dropMediaInfo；
    /// 来自其它对象的媒体则重排到当前对象。
    pub fn handle_drop(&mut self, dropped: Option<MediaInfo>) -> bool {
        let Some(item) = dropped else {
            return false;
        };
        if item.from_backpack {
            self.drop_media_requests.push(());
            return true;
        }
        let same_target = match (&item.target_obj, &self.viewed_obj) {
            (Some(a), Some(b)) => std::rc::Rc::ptr_eq(a, b),
            (None, None) => true,
            _ => false,
        };
        if !same_target {
            self.change_media_order(item);
        }
        true
    }

    fn same_media(a: &MediaInfo, b: &MediaInfo) -> bool {
        if let (Some(ca), Some(cb)) = (&a.mycostume, &b.mycostume) {
            if let (Some(ia), Some(ib)) = (a.source_index, b.source_index) {
                return ia == ib;
            }
            return ca.costume_name == cb.costume_name;
        }
        if let (Some(sa), Some(sb)) = (&a.mysound, &b.mysound) {
            if let (Some(ia), Some(ib)) = (a.source_index, b.source_index) {
                return ia == ib;
            }
            return sa.sound_name == sb.sound_name;
        }
        false
    }

    /// 对应私有 `changeMediaOrder(param1)`。
    pub fn change_media_order(&mut self, dropped: MediaInfo) {
        // globalToLocal(new Point(dropped.x, dropped.y)).y
        let loc4 = dropped.y - self.contents.y;
        let mut inserted = false;
        let mut loc3: Vec<MediaInfo> = Vec::new();
        let items: Vec<MediaInfo> = self.items.clone();
        for item in items {
            if !inserted && loc4 < item.y {
                loc3.push(dropped.clone());
                inserted = true;
            }
            if !Self::same_media(&item, &dropped) {
                loc3.push(item);
            }
        }
        if !inserted {
            loc3.push(dropped);
        }
        self.replaced_media(loc3);
    }

    /// 对应私有 `replacedMedia(param1)`：写回对象的 sounds/costumes，保持当前选中，
    /// 记录保存请求并刷新。
    pub fn replaced_media(&mut self, items: Vec<MediaInfo>) {
        let Some(obj) = self.viewed_obj.clone() else {
            return;
        };
        if self.is_sound {
            {
                let mut ob = obj.borrow_mut();
                ob.sounds.clear();
                for item in &items {
                    if let Some(s) = &item.mysound {
                        ob.sounds.push(s.clone());
                    }
                }
            }
        } else {
            let old_cur_name = {
                let ob = obj.borrow();
                ob.current_costume().map(|c| c.costume_name.clone())
            };
            {
                let mut ob = obj.borrow_mut();
                ob.costumes.clear();
                for item in &items {
                    if let Some(c) = &item.mycostume {
                        ob.costumes.push(c.clone());
                    }
                }
                let idx = old_cur_name.as_ref().and_then(|name| {
                    ob.costumes
                        .iter()
                        .position(|c| &c.costume_name == name)
                });
                if let Some(i) = idx {
                    ob.current_costume_index = i as f64;
                }
            }
        }
        self.save_needed_requests += 1;
        self.refresh();
    }

    pub fn num_children(&self) -> usize {
        self.items.len()
    }
}

impl Default for MediaPane {
    fn default() -> Self {
        Self::new(None, "costumes")
    }
}

impl Deref for MediaPane {
    type Target = ScrollFrameContents;
    fn deref(&self) -> &Self::Target {
        &self.contents
    }
}

impl DerefMut for MediaPane {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.contents
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::flash::BitmapData;
    use crate::scratch::costume::ScratchCostume;
    use crate::scratch::obj::ScratchObj;
    use crate::scratch::sound::ScratchSound;

    fn obj_with_two_costumes() -> ObjRef {
        let obj = ScratchObj::new_sprite("Sprite1");
        {
            let mut ob = obj.borrow_mut();
            if let Some(c0) = ob.costumes.get_mut(0) {
                c0.costume_name = "c1".to_string();
            }
            let mut c2 = ScratchCostume::new_bitmap("c2", BitmapData::new(8, 8), 4.0, 4.0);
            c2.costume_name = "c2".to_string();
            ob.costumes.push(c2);
            ob.current_costume_index = 1.0;
        }
        obj
    }

    #[test]
    fn refresh_layout_selection_and_drop_reorder() {
        let obj = obj_with_two_costumes();
        let mut pane = MediaPane::new(None, "costumes");
        assert_eq!(pane.items.len(), 0);
        pane.refresh_for(&obj);
        assert_eq!(pane.items.len(), 2);
        assert_eq!(pane.item_labels.len(), 2);
        assert_eq!(pane.item_labels[0].text, "1");
        assert_eq!(pane.item_labels[0].x, 1.0);
        assert_eq!(pane.item_labels[0].y, 10.0 - 16.0);
        assert_eq!((pane.items[0].x, pane.items[0].y), (10.0, 10.0));
        assert_eq!(pane.items[1].y, 10.0 + 84.0 + 17.0);
        assert_eq!(pane.item_labels[1].text, "2");
        // 当前造型 index=1 (c2) 高亮
        assert!(!pane.items[0].is_highlighted());
        assert!(pane.items[1].is_highlighted());
        assert_eq!(pane.contents.y, 0.0);
        assert_eq!(pane.contents.x, 0.0);
        // 内容尺寸含额外 10/10
        assert!(pane.contents.width >= 10.0 + 75.0 + 10.0);

        // 拖拽重排：c1 从另一对象拖到 y=0（c2 前）
        let other = ScratchObj::new_sprite("Other");
        let mut moved = pane.items[0].clone();
        moved.target_obj = Some(other.clone());
        moved.y = 0.0;
        assert!(pane.handle_drop(Some(moved)));
        // 新顺序: c1, c2（c1 原本就在前；再测试把 c2 拖到最前）
        let mut moved2 = pane.items[1].clone();
        moved2.target_obj = Some(other.clone());
        moved2.source_index = Some(1);
        moved2.y = 0.0;
        assert!(pane.handle_drop(Some(moved2)));
        assert_eq!(obj.borrow().costumes[0].costume_name, "c2");
        assert_eq!(obj.borrow().costumes[1].costume_name, "c1");
        assert_eq!(obj.borrow().current_costume_index, 0.0);
        assert_eq!(pane.save_needed_requests, 2);

        // 背包拖入只记录请求
        let mut bp = pane.items[0].clone();
        bp.from_backpack = true;
        assert!(pane.handle_drop(Some(bp)));
        assert_eq!(pane.drop_media_requests.len(), 1);
        assert!(!pane.handle_drop(None));
    }

    #[test]
    fn sound_pane_selection_and_refresh() {
        let obj = ScratchObj::new_sprite("Sprite1");
        {
            let mut ob = obj.borrow_mut();
            ob.sounds = vec![
                ScratchSound::new("s1", None),
                ScratchSound::new("s2", None),
            ];
        }
        let mut pane = MediaPane::new(None, "sounds");
        assert!(pane.is_sound);
        pane.sound_current_index = 5; // 越界夹紧到 len-1
        pane.refresh_for(&obj);
        assert_eq!(pane.sound_current_index, 1);
        assert_eq!(pane.items.len(), 2);
        assert!(!pane.items[0].is_highlighted());
        assert!(pane.items[1].is_highlighted());
        pane.sound_current_index = 0;
        pane.update_selection();
        assert!(pane.items[0].is_highlighted());
        assert!(!pane.items[1].is_highlighted());
    }
}
