//! `mx.core.IRepeaterClient`：Repeater 实例索引与重复器数组访问接口。
//!
//! `instanceIndices` / `repeaterIndices` 为 AS3 `Array`（元素为 int），
//! `repeaters` 为 AS3 `Array`（元素为 IRepeater 引用）；Rust 侧分别建模为
//! `Vec<i64>` 与 `Vec<String>`（重复器标识），null 数组用 `None`。
//! 默认方法 [`IRepeaterClient::initialize_repeater_arrays`] 复刻 Flex
//! `UIComponent.initializeRepeaterArrays` 的延迟创建复制逻辑。

pub trait IRepeaterClient {
    fn instance_indices(&self) -> Option<&[i64]>;
    fn set_instance_indices(&mut self, value: Option<Vec<i64>>);

    fn is_document(&self) -> bool;

    fn repeater_indices(&self) -> Option<&[i64]>;
    fn set_repeater_indices(&mut self, value: Option<Vec<i64>>);

    fn repeaters(&self) -> Option<&[String]>;
    fn set_repeaters(&mut self, value: Option<Vec<String>>);

    /// AS3 `initializeRepeaterArrays(parent:IRepeaterClient):void`：
    /// 父对象为 `IRepeaterClient` 且同时具有 `instanceIndices`、`repeaterIndices`
    /// 时，把自己这三项数组复制成父对象的同一份数组（null 时保持原值不动）。
    fn initialize_repeater_arrays(&mut self, parent: Option<&dyn IRepeaterClient>) {
        if let Some(p) = parent {
            if let (Some(indices), Some(repeater_indices)) = (p.instance_indices(), p.repeater_indices())
            {
                self.set_instance_indices(Some(indices.to_vec()));
                self.set_repeater_indices(Some(repeater_indices.to_vec()));
                self.set_repeaters(p.repeaters().map(|r| r.to_vec()));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Default)]
    struct DummyRepeaterClient {
        instance_indices: Option<Vec<i64>>,
        is_document: bool,
        repeater_indices: Option<Vec<i64>>,
        repeaters: Option<Vec<String>>,
    }

    impl IRepeaterClient for DummyRepeaterClient {
        fn instance_indices(&self) -> Option<&[i64]> {
            self.instance_indices.as_deref()
        }
        fn set_instance_indices(&mut self, value: Option<Vec<i64>>) {
            self.instance_indices = value;
        }
        fn is_document(&self) -> bool {
            self.is_document
        }
        fn repeater_indices(&self) -> Option<&[i64]> {
            self.repeater_indices.as_deref()
        }
        fn set_repeater_indices(&mut self, value: Option<Vec<i64>>) {
            self.repeater_indices = value;
        }
        fn repeaters(&self) -> Option<&[String]> {
            self.repeaters.as_deref()
        }
        fn set_repeaters(&mut self, value: Option<Vec<String>>) {
            self.repeaters = value;
        }
    }

    #[test]
    fn initialize_copies_when_parent_has_arrays() {
        let parent = DummyRepeaterClient {
            instance_indices: Some(vec![0, 1]),
            is_document: true,
            repeater_indices: Some(vec![5, 6]),
            repeaters: Some(vec!["r1".to_string(), "r2".to_string()]),
        };
        let mut child = DummyRepeaterClient {
            instance_indices: Some(vec![9]),
            is_document: false,
            repeater_indices: None,
            repeaters: None,
        };
        child.initialize_repeater_arrays(Some(&parent));
        assert_eq!(child.instance_indices(), Some(&[0, 1][..]));
        assert_eq!(child.repeater_indices(), Some(&[5, 6][..]));
        assert_eq!(
            child.repeaters(),
            Some(&["r1".to_string(), "r2".to_string()][..])
        );
        // isDocument 不受影响。
        assert!(!child.is_document());
    }

    #[test]
    fn initialize_noop_without_parent_or_missing_arrays() {
        let mut child = DummyRepeaterClient {
            instance_indices: Some(vec![9]),
            is_document: false,
            repeater_indices: Some(vec![8]),
            repeaters: Some(vec!["keep".to_string()]),
        };
        child.initialize_repeater_arrays(None);
        assert_eq!(child.instance_indices(), Some(&[9][..]));

        let parent_missing = DummyRepeaterClient {
            instance_indices: Some(vec![0]),
            is_document: true,
            repeater_indices: None,
            repeaters: Some(vec!["r".to_string()]),
        };
        child.initialize_repeater_arrays(Some(&parent_missing));
        assert_eq!(child.instance_indices(), Some(&[9][..]));
        assert_eq!(child.repeater_indices(), Some(&[8][..]));
    }
}
