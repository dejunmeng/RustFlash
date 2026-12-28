//! `mx.utils.NameUtil`：唯一实例名生成与显示对象路径字符串。
//!
//! 原版行为与保留的怪癖：
//! - `createUniqueName(obj)` 用 `getQualifiedClassName(obj)` 去掉 `"包::"` 前缀，
//!   若最后一个字符是 ASCII 数字（48..57）则补 `"_"`，再拼接 **全局静态** 计数器
//!   （先取值后自增）。`obj == null` 返回 null。空类名保持空，得到纯数字名字。
//! - `displayObjectToString(obj)` 沿 `parent` 链向根拼接，但遇到
//!   `parent && stage && parent == stage` 时立刻中断——因此 **直接挂在舞台下的
//!   对象返回 null**，舞台本身不会被写进路径。每级名字优先取动态属性 `id`
//!   （需为真值），否则取 `name`；实现 `IRepeaterClient` 且 `instanceIndices`
//!   非 null 时追加 `"[i][j]"`。拼接时若某级名字为 null，后续拼接会把它写成
//!   字面量 `"null"`；若首级（叶子）名字为 null 且结果仍为 null，下一级会直接
//!   覆盖而不是拼接（AS3 `_loc_2 == null ? _loc_4 : ...` 的三元语义）。
//! - `getUnqualifiedClassName(obj)` 对 String 参数直接用字符串内容（而不是
//!   类名 `"String"`）作为来源，再截掉第一个 `"::"` 及其之前部分。
//!
//! 说明：AS 中 `displayObjectToString` 的 `catch (e:SecurityError)` 吞掉异常并返回
//! 已累积部分；Rust 模型没有跨域安全检查，不产生该异常。

use crate::core::iflex_asset::ASSET_VERSION;
use crate::flash::DisplayObjectSnapshot;
use std::cell::Cell;

thread_local! {
    /// AS3 `NameUtil.counter:int` 静态计数器。Rust 模型按线程隔离并在 0 起始，
    /// 避免测试并行互相干扰；[`NameUtil::reset_counter`] 可显式归零。
    static COUNTER: Cell<i64> = const { Cell::new(0) };
}

pub struct NameUtil;

impl NameUtil {
    pub const VERSION: &'static str = ASSET_VERSION;

    /// 重置静态计数器（测试/重播场景用；原版无此方法）。
    pub fn reset_counter() {
        COUNTER.with(|c| c.set(0));
    }

    /// 当前静态计数器值（测试用）。
    pub fn counter() -> i64 {
        COUNTER.with(|c| c.get())
    }

    /// AS3 `getQualifiedClassName` 的包前缀剥离部分：
    /// 返回第一个 `"::"` 之后的部分，没有 `"::"` 时原样返回。
    ///
    /// 该函数也等价于 `getUnqualifiedClassName` 对字符串/限定类名的处理：
    /// 原版 `getUnqualifiedClassName("mx.core::BitmapAsset")` 因 String 分支直接
    /// 使用字符串内容，结果同样是 `"BitmapAsset"`。
    pub fn get_unqualified_class_name(qualified_or_string: &str) -> String {
        match qualified_or_string.find("::") {
            Some(i) => qualified_or_string[i + 2..].to_string(),
            None => qualified_or_string.to_string(),
        }
    }

    /// AS3 `createUniqueName(param1:Object):String`。
    ///
    /// `class_name` 为 `getQualifiedClassName(param1)`（`None` 表示 `param1` 为 null）。
    pub fn create_unique_name(class_name: Option<&str>) -> Option<String> {
        let qualified = class_name?;
        let mut name = Self::get_unqualified_class_name(qualified);
        if let Some(&b) = name.as_bytes().last() {
            // AS: charCodeAt(len-1) >= 48 && <= 57（空串得到 NaN，条件为 false）
            if (48..=57).contains(&b) {
                name.push('_');
            }
        }
        let current = COUNTER.with(|c| {
            let v = c.get();
            c.set(v + 1);
            v
        });
        Some(format!("{}{}", name, current))
    }

    /// AS3 `getUnqualifiedClassName(param1:Object):String`。
    ///
    /// `source_is_string = true` 对应 `param1 is String` 分支（直接使用字符串内容）；
    /// `false` 对应传入限定类名（如 `"mx.core::BitmapAsset"`）。
    pub fn get_unqualified_class_name_of(source: &str, source_is_string: bool) -> String {
        let _ = source_is_string; // 两种来源都按字符串内容截取 `"::"` 之后部分
        Self::get_unqualified_class_name(source)
    }

    /// AS3 `displayObjectToString(param1:DisplayObject):String`。
    ///
    /// `object` 为目标对象自身快照（`None` 对应 null 参数，返回 `None`）；
    /// `ancestors` 为最近的父对象在前的祖先链快照（已挂到舞台时链顶含舞台快照）。
    pub fn display_object_to_string(
        object: Option<&DisplayObjectSnapshot>,
        ancestors: &[DisplayObjectSnapshot],
    ) -> Option<String> {
        let object = object?;
        let mut chain: Vec<&DisplayObjectSnapshot> = Vec::with_capacity(1 + ancestors.len());
        chain.push(object);
        for a in ancestors {
            chain.push(a);
        }
        let stage_present = chain.iter().any(|n| n.is_stage);
        let mut result: Option<String> = None;
        for i in 0..chain.len() {
            let node = chain[i];
            let has_parent = i + 1 < chain.len();
            // AS: if (_loc_3.parent && _loc_3.stage && _loc_3.parent == _loc_3.stage) break;
            if has_parent && stage_present && chain[i + 1].is_stage {
                break;
            }
            let id = node.id.as_deref().filter(|s| !s.is_empty());
            let mut loc4: Option<String> = match id {
                Some(id) => Some(id.to_string()),
                None => node.name.clone(),
            };
            // AS: if (_loc_3 is IRepeaterClient) { _loc_5 = instanceIndices;
            //      if (_loc_5) _loc_4 = _loc_4 + ("[" + _loc_5.join("][") + "]"); }
            if node.is_repeater_client {
                if let Some(indices) = &node.instance_indices {
                    let joined = indices
                        .iter()
                        .map(|i| i.to_string())
                        .collect::<Vec<_>>()
                        .join("][");
                    let base = loc4.unwrap_or_else(|| "null".to_string());
                    loc4 = Some(format!("{}[{}]", base, joined));
                }
            }
            if result.is_none() {
                result = loc4;
            } else {
                let prev = result.take().unwrap();
                let lhs = loc4.unwrap_or_else(|| "null".to_string());
                result = Some(format!("{}.{}", lhs, prev));
            }
        }
        result
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::flash::Matrix;

    fn snap(name: Option<&str>) -> DisplayObjectSnapshot {
        DisplayObjectSnapshot {
            class_name: "mx.core::UIComponent".to_string(),
            name: name.map(|s| s.to_string()),
            global_matrix: Matrix::identity(),
            ..DisplayObjectSnapshot::default()
        }
    }

    fn stage() -> DisplayObjectSnapshot {
        DisplayObjectSnapshot {
            class_name: "flash.display::Stage".to_string(),
            is_stage: true,
            global_matrix: Matrix::identity(),
            ..DisplayObjectSnapshot::default()
        }
    }

    #[test]
    fn create_unique_name_null_and_counter() {
        NameUtil::reset_counter();
        assert_eq!(NameUtil::create_unique_name(None), None);
        assert_eq!(
            NameUtil::create_unique_name(Some("mx.core::BitmapAsset")),
            Some("BitmapAsset0".to_string())
        );
        assert_eq!(
            NameUtil::create_unique_name(Some("mx.core::BitmapAsset")),
            Some("BitmapAsset1".to_string())
        );
        assert_eq!(NameUtil::counter(), 2);
        assert_eq!(
            NameUtil::create_unique_name(Some("assets::Resources_addItemOff")),
            Some("Resources_addItemOff2".to_string())
        );
    }

    #[test]
    fn create_unique_name_digit_suffix_and_empty() {
        NameUtil::reset_counter();
        assert_eq!(
            NameUtil::create_unique_name(Some("mx.core::Foo2")),
            Some("Foo2_0".to_string())
        );
        assert_eq!(
            NameUtil::create_unique_name(Some("Object")),
            Some("Object1".to_string())
        );
        // 空类名：charCodeAt(-1) 为 NaN，不补 "_"，结果就是计数器。
        assert_eq!(NameUtil::create_unique_name(Some("")), Some("2".to_string()));
        assert_eq!(
            NameUtil::create_unique_name(Some("mx.core::123")),
            Some("123_3".to_string())
        );
    }

    #[test]
    fn unqualified_class_names() {
        assert_eq!(
            NameUtil::get_unqualified_class_name("mx.core::BitmapAsset"),
            "BitmapAsset"
        );
        assert_eq!(
            NameUtil::get_unqualified_class_name("Object"),
            "Object"
        );
        // indexOf("::") 只截第一个，后续 "::" 保留。
        assert_eq!(NameUtil::get_unqualified_class_name("a::b::c"), "b::c");
        // String 参数分支直接用字符串内容（而非 "String"）。
        assert_eq!(
            NameUtil::get_unqualified_class_name_of("mx.core::Foo", true),
            "Foo"
        );
        assert_eq!(NameUtil::get_unqualified_class_name_of("bar", true), "bar");
    }

    #[test]
    fn display_object_to_string_null_and_single() {
        assert_eq!(NameUtil::display_object_to_string(None, &[]), None);
        assert_eq!(
            NameUtil::display_object_to_string(Some(&snap(Some("foo"))), &[]),
            Some("foo".to_string())
        );
    }

    #[test]
    fn display_object_to_string_id_overrides_name() {
        let mut obj = snap(Some("fallback"));
        obj.id = Some("theId".to_string());
        assert_eq!(
            NameUtil::display_object_to_string(Some(&obj), &[]),
            Some("theId".to_string())
        );
        // 空字符串 id 在 AS 中为假值，回退 name。
        obj.id = Some(String::new());
        assert_eq!(
            NameUtil::display_object_to_string(Some(&obj), &[]),
            Some("fallback".to_string())
        );
    }

    #[test]
    fn display_object_to_string_builds_ancestor_path() {
        let leaf = snap(Some("leaf"));
        let panel = snap(Some("panel"));
        let app = snap(Some("app"));
        let st = stage();
        // leaf.parent = panel, panel.parent = app, app.parent = stage。
        // 遇到 parent == stage 的节点（app）时中断，舞台不写入路径。
        let result =
            NameUtil::display_object_to_string(Some(&leaf), &[panel.clone(), app.clone(), st.clone()]);
        assert_eq!(result, Some("panel.leaf".to_string()));
    }

    #[test]
    fn display_object_to_string_direct_child_of_stage_is_null() {
        let child = snap(Some("child"));
        let st = stage();
        assert_eq!(
            NameUtil::display_object_to_string(Some(&child), &[st]),
            None
        );
    }

    #[test]
    fn display_object_to_string_without_stage_includes_all() {
        let leaf = snap(Some("leaf"));
        let panel = snap(Some("panel"));
        let app = snap(Some("app"));
        assert_eq!(
            NameUtil::display_object_to_string(Some(&leaf), &[panel, app]),
            Some("app.panel.leaf".to_string())
        );
    }

    #[test]
    fn display_object_to_string_repeater_indices() {
        let mut leaf = snap(Some("item"));
        leaf.is_repeater_client = true;
        leaf.instance_indices = Some(vec![0, 2]);
        assert_eq!(
            NameUtil::display_object_to_string(Some(&leaf), &[]),
            Some("item[0][2]".to_string())
        );
        leaf.instance_indices = Some(vec![]);
        assert_eq!(
            NameUtil::display_object_to_string(Some(&leaf), &[]),
            Some("item[]".to_string())
        );
        // 非 IRepeaterClient 忽略 instanceIndices。
        leaf.is_repeater_client = false;
        leaf.instance_indices = Some(vec![1]);
        assert_eq!(
            NameUtil::display_object_to_string(Some(&leaf), &[]),
            Some("item".to_string())
        );
    }

    #[test]
    fn display_object_to_string_null_name_quirks() {
        // 叶子名字为 null：第一轮 result 仍为 None，父级名字直接覆盖（不拼接）。
        let leaf = snap(None);
        let parent = snap(Some("parent"));
        assert_eq!(
            NameUtil::display_object_to_string(Some(&leaf), &[parent]),
            Some("parent".to_string())
        );
        // 父级名字为 null 且已有结果：拼接成 "null.leaf"。
        let leaf = snap(Some("leaf"));
        let parent = snap(None);
        assert_eq!(
            NameUtil::display_object_to_string(Some(&leaf), &[parent]),
            Some("null.leaf".to_string())
        );
        // 单个 null 名字对象：返回 None。
        assert_eq!(
            NameUtil::display_object_to_string(Some(&snap(None)), &[]),
            None
        );
    }
}
