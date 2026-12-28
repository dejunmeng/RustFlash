//! `primitives/ListPrims.as` 的 Rust 移植。

use super::as3_round;
use crate::blocks::BlockRef;
use crate::interpreter::Interpreter;
use crate::scratch::obj::ListRef;
use crate::value::Value;

pub fn dispatch_list(interp: &mut Interpreter, op: &str, block: &BlockRef) -> Value {
    match op {
        "contentsOfList:" => interp.prim_list_contents(block),
        "append:toList:" => {
            interp.prim_list_append(block);
            Value::Null
        }
        "deleteLine:ofList:" => {
            interp.prim_list_delete(block);
            Value::Null
        }
        "insert:at:ofList:" => {
            interp.prim_list_insert(block);
            Value::Null
        }
        "setLine:ofList:to:" => {
            interp.prim_list_replace(block);
            Value::Null
        }
        "getLine:ofList:" => interp.prim_list_get_item(block),
        "lineCountOfList:" => Value::Number(interp.listarg_value(block, 0).borrow().contents.len() as f64),
        "list:contains:" => interp.prim_list_contains(block),
        _ => Value::Null,
    }
}

impl Interpreter {
    pub fn listarg_value(&mut self, block: &BlockRef, arg_index: usize) -> ListRef {
        let name = self.arg(block, arg_index).to_string_value();
        let target = self.target_obj();
        match target {
            Some(t) => self.lookup_or_create_list(&t, &name),
            None => {
                // 没有活动目标时退回到舞台作用域，避免 panic。
                let stage = self.stage.clone();
                self.lookup_or_create_list(&stage, &name)
            }
        }
    }

    fn prim_list_contents(&mut self, block: &BlockRef) -> Value {
        let name = block.borrow().spec.clone();
        let target = self.target_obj();
        let list = match target {
            Some(t) => self.lookup_or_create_list(&t, &name),
            None => return Value::String(String::new()),
        };
        let contents = list.borrow().contents.clone();
        let all_single = contents.iter().all(|v| match v {
            Value::String(s) => s.encode_utf16().count() == 1,
            _ => false,
        });
        let sep = if all_single { "" } else { " " };
        let text = contents
            .iter()
            .map(|v| match v {
                Value::Null => String::new(),
                _ => v.to_string_value(),
            })
            .collect::<Vec<_>>()
            .join(sep);
        Value::String(text)
    }

    fn prim_list_append(&mut self, block: &BlockRef) {
        let item = self.arg(block, 0);
        let list = self.listarg_value(block, 1);
        list.borrow_mut().contents.push(item);
    }

    fn prim_list_delete(&mut self, block: &BlockRef) {
        let idx_val = self.arg(block, 0);
        let list = self.listarg_value(block, 1);
        let len = list.borrow().contents.len();
        if let Value::String(s) = &idx_val {
            if s == "all" {
                list.borrow_mut().contents.clear();
                return;
            }
        }
        let idx_num = if idx_val.to_string_value() == "last" {
            len as f64
        } else {
            idx_val.to_number()
        };
        if idx_num.is_nan() {
            return;
        }
        let rounded = as3_round(idx_num);
        if rounded < 1.0 || rounded > len as f64 {
            return;
        }
        let pos = rounded as usize - 1;
        let mut lb = list.borrow_mut();
        if pos < lb.contents.len() {
            lb.contents.remove(pos);
        }
    }

    fn prim_list_insert(&mut self, block: &BlockRef) {
        let item = self.arg(block, 0);
        let idx_val = self.arg(block, 1);
        let list = self.listarg_value(block, 2);
        if idx_val.to_string_value() == "last" && matches!(idx_val, Value::String(_)) {
            list.borrow_mut().contents.push(item);
            return;
        }
        let len_plus = list.borrow().contents.len() + 1;
        let idx = self.compute_list_index(&idx_val, len_plus);
        if idx < 0 {
            return;
        }
        let pos = (idx - 1) as usize;
        let mut lb = list.borrow_mut();
        let pos = pos.min(lb.contents.len());
        lb.contents.insert(pos, item);
    }

    fn prim_list_replace(&mut self, block: &BlockRef) {
        let list = self.listarg_value(block, 1);
        let idx_val = self.arg(block, 0);
        let value = self.arg(block, 2);
        let len = list.borrow().contents.len();
        let idx = self.compute_list_index(&idx_val, len);
        if idx < 0 {
            return;
        }
        let pos = idx as usize - 1;
        let mut lb = list.borrow_mut();
        if pos < lb.contents.len() {
            lb.contents[pos] = value;
        }
    }

    fn prim_list_get_item(&mut self, block: &BlockRef) -> Value {
        let list = self.listarg_value(block, 1);
        let idx_val = self.arg(block, 0);
        let len = list.borrow().contents.len();
        let idx = self.compute_list_index(&idx_val, len);
        if idx < 0 {
            return Value::String(String::new());
        }
        let val = list
            .borrow()
            .contents
            .get(idx as usize - 1)
            .cloned()
            .unwrap_or(Value::Null);
        // 原版返回类型为 String，AVM2 会做隐式字符串转换。
        Value::String(val.to_string_value())
    }

    fn prim_list_contains(&mut self, block: &BlockRef) -> Value {
        let list = self.listarg_value(block, 0);
        let value = self.arg(block, 1);
        let contents = list.borrow().contents.clone();
        for item in &contents {
            if *item == value {
                return Value::Bool(true);
            }
        }
        for item in &contents {
            if Value::compare(item, &value) == 0 {
                return Value::Bool(true);
            }
        }
        Value::Bool(false)
    }

    fn compute_list_index(&mut self, value: &Value, len: usize) -> i32 {
        let num = if !matches!(value, Value::Number(_)) {
            let s = value.to_string_value();
            if matches!(value, Value::String(_)) && s == "last" {
                return if len == 0 { -1 } else { len as i32 };
            }
            if matches!(value, Value::String(_)) && s == "any" {
                if len == 0 {
                    return -1;
                }
                return 1 + (self.next_random() * len as f64).floor() as i32;
            }
            let n = value.to_number();
            if n.is_nan() {
                return -1;
            }
            n
        } else {
            value.to_number()
        };
        let rounded = as3_round(num);
        if rounded.is_nan() || rounded < 1.0 || rounded > len as f64 {
            return -1;
        }
        rounded as i32
    }
}
