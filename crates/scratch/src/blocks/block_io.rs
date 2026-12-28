//! `BlockIO.as` 的 Rust 移植：积木栈与 Scratch 2.0 `.sb2` JSON 数组互转。

use crate::blocks::block::{append_block, block_ref, Arg, Block, BlockArgInput, BlockRef};
use crate::json::Json;
use crate::specs;
use crate::value::Value;

pub struct BlockIO;

impl BlockIO {
    pub fn stack_to_string(block: Option<&BlockRef>) -> String {
        match Self::stack_to_array(block) {
            Some(v) => v.stringify(),
            None => "null".to_string(),
        }
    }

    pub fn string_to_stack(s: &str) -> Result<Option<BlockRef>, String> {
        let j = Json::parse(s)?;
        match j {
            Json::Array(items) => Ok(Self::array_to_stack(&items, false)),
            Json::Null => Ok(None),
            _ => Err("BlockIO: stack JSON must be an array".to_string()),
        }
    }

    pub fn stack_to_array(block: Option<&BlockRef>) -> Option<Json> {
        let mut first = block?.clone();
        let mut out = Vec::new();
        loop {
            out.push(Self::block_to_array(&first));
            let next = first.borrow().next_block.clone();
            match next {
                Some(n) => first = n,
                None => break,
            }
        }
        Some(Json::Array(out))
    }

    pub fn array_to_stack(items: &[Json], reverse: bool) -> Option<BlockRef> {
        let mut head: Option<BlockRef> = None;
        let mut prev: Option<BlockRef> = None;
        for item in items {
            let block = match Self::array_to_block(item, "", reverse) {
                Some(b) => b,
                None => continue,
            };
            match (&head, &prev) {
                (None, _) => head = Some(block.clone()),
                (_, Some(p)) => append_block(p, block.clone()),
                _ => {}
            }
            prev = Some(block);
        }
        head
    }

    fn block_to_array(block: &BlockRef) -> Json {
        let b = block.borrow().clone();
        if b.op == specs::GET_VAR
            || b.op == specs::GET_LIST
            || b.op == specs::GET_PARAM
        {
            return Json::Array(vec![
                Json::String(b.op),
                Json::String(b.spec),
            ]);
        }
        if b.op == specs::PROCEDURE_DEF {
            return Json::Array(vec![
                Json::String(specs::PROCEDURE_DEF.to_string()),
                Json::String(b.spec.clone()),
                Json::Array(
                    b.parameter_names
                        .iter()
                        .map(|s| Json::String(s.clone()))
                        .collect(),
                ),
                Json::Array(b.default_arg_values.iter().map(Json::from).collect()),
                Json::Bool(b.warp_proc_flag),
            ]);
        }
        let mut out = vec![Json::String(b.op.clone())];
        if b.op == specs::CALL {
            out.push(Json::String(b.spec.clone()));
        }
        for arg in &b.args {
            match arg {
                Arg::Block(nested) => out.push(Self::block_to_array(nested)),
                Arg::Literal(a) => out.push(Json::from(&a.arg_value)),
            }
        }
        if b.shape.can_have_substack1() {
            out.push(
                Self::stack_to_array(b.sub_stack1.as_ref()).unwrap_or(Json::Null),
            );
        }
        if b.shape.can_have_substack2() {
            out.push(
                Self::stack_to_array(b.sub_stack2.as_ref()).unwrap_or(Json::Null),
            );
        }
        Json::Array(out)
    }

    fn array_to_block(item: &Json, parent_kind: &str, reverse: bool) -> Option<BlockRef> {
        let arr = item.as_array()?;
        if arr.is_empty() {
            return None;
        }
        let op_val = arr[0].as_str()?;
        if let Some(special) = Self::special_cmd(arr, op_val, reverse) {
            return Some(special);
        }
        // call 积木：第一项是操作码，JSON 形如 ["call", "proc spec", args...]
        let (spec, kind, category, op_owned, defaults) = if op_val == specs::CALL {
            (
                arr.get(1).and_then(|v| v.as_str()).unwrap_or("").to_string(),
                String::new(),
                specs::PROCEDURE_COLOR,
                specs::CALL.to_string(),
                Vec::new(),
            )
        } else {
            let op_norm = if op_val == "\\\\" { "%" } else { op_val };
            match specs::spec_for_op(op_norm) {
                Some(cs) => (
                    cs.spec,
                    cs.kind,
                    specs::block_color(cs.category),
                    cs.op,
                    cs.defaults,
                ),
                None => (
                    op_val.to_string(),
                    parent_kind.to_string(),
                    0,
                    "undefined".to_string(),
                    Vec::new(),
                ),
            }
        };

        let args_values = Self::args_for_cmd(arr, reverse);
        let sub1 = Self::substack_for_cmd(arr, 0, reverse);
        let sub2 = Self::substack_for_cmd(arr, 1, reverse);

        let block = Block::new_ref(spec, kind, category, op_owned);
        {
            let mut b = block.borrow_mut();
            b.x = 0.0;
            b.y = 0.0;
            let mut provided = 0usize;
            for (i, v) in args_values.iter().enumerate() {
                let arg_input = match v {
                    Json::Array(_) => {
                        if let Some(nested) = Self::array_to_block(v, "r", reverse) {
                            BlockArgInput::Block(nested)
                        } else {
                            BlockArgInput::Value(Value::from(""))
                        }
                    }
                    other => BlockArgInput::Value(Value::from(other)),
                };
                b.set_arg(i, arg_input);
                provided += 1;
            }
            // 补齐 spec 中未在 JSON 中出现的参数（默认空值或 Specs 默认值）
            let placeholders = specs::parse_spec_args(&b.spec);
            for i in provided..placeholders.len().max(b.args.len()) {
                let kind_c = placeholders.get(i).map(|(c, _)| *c).unwrap_or('s');
                let empty = match kind_c {
                    'n' | 'd' => Value::Number(0.0),
                    'b' => Value::Bool(false),
                    'c' => Value::String("".into()),
                    _ => Value::String(String::new()),
                };
                if i < b.args.len() {
                    if let Arg::Literal(a) = &mut b.args[i] {
                        a.arg_value = empty;
                    }
                } else {
                    b.set_arg(i, BlockArgInput::Value(empty));
                }
            }
            // 原版 `argsForCmd` 对每个非子栈项都调用 setArg，数组里通常不缺项；
            // 这里把 Specs.defaults 仅在对应参数仍为空字符串时填入（编辑/旧项目兼容）。
            for (i, d) in defaults.iter().enumerate() {
                if i >= b.args.len() {
                    b.set_arg(i, BlockArgInput::Value(d.to_value()));
                } else if let Arg::Literal(a) = &mut b.args[i] {
                    if matches!(&a.arg_value, Value::String(s) if s.is_empty()) {
                        a.arg_value = d.to_value();
                    }
                }
            }
            // 特殊：PROCEDURE_DEF 的声明参数块（getParam 子积木）
            if b.op == specs::PROCEDURE_DEF {
                // parameterNames/defaultArgValues 由 special_cmd 写入；参数声明块
                // 在解释器中通过 parameterNames 查索引，不必真正挂在 args 里。
            }
            b.fix_mouse_edge_refs();
        }
        if let Some(s1) = sub1 {
            block.borrow_mut().insert_block_sub1(s1);
        }
        if let Some(s2) = sub2 {
            block.borrow_mut().insert_block_sub2(s2);
        }
        Some(block)
    }

    fn special_cmd(arr: &[Json], op: &str, reverse: bool) -> Option<BlockRef> {
        match op {
            specs::GET_VAR | specs::GET_LIST | specs::GET_PARAM => {
                let spec = arr.get(1).and_then(|v| v.as_str()).unwrap_or("").to_string();
                let color = if op == specs::GET_PARAM {
                    specs::PARAMETER_COLOR
                } else {
                    specs::block_color(specs::DATA_CATEGORY)
                };
                Some(Block::new_ref(spec, "r", color, op))
            }
            specs::PROCEDURE_DEF => {
                let spec = arr.get(1).and_then(|v| v.as_str()).unwrap_or("").to_string();
                let color = specs::block_color(specs::CONTROL_CATEGORY);
                let block = Block::new_ref("", "p", color, specs::PROCEDURE_DEF);
                {
                    let mut b = block.borrow_mut();
                    b.parameter_names = arr
                        .get(2)
                        .and_then(|v| v.as_array())
                        .map(|a| {
                            a.iter()
                                .map(|x| x.as_str().unwrap_or("").to_string())
                                .collect()
                        })
                        .unwrap_or_default();
                    b.default_arg_values = arr
                        .get(3)
                        .and_then(|v| v.as_array())
                        .map(|a| a.iter().map(Value::from).collect())
                        .unwrap_or_default();
                    b.warp_proc_flag = arr.get(4).and_then(|v| v.as_bool()).unwrap_or(false);
                    b.set_spec(spec);
                    // 为每个参数创建声明用 getParam 积木挂在参数列表位置；
                    // 解释器用 parameter_names 索引，UI 可用 parameter_names 渲染。
                }
                Some(block)
            }
            "changeVariable" => {
                // BYOB 旧格式: ["changeVariable", varName, "setVar:to:"/"changeVar:by:", expr]
                let var_name = arr.get(1).cloned().unwrap_or(Json::String(String::new()));
                let setter = arr.get(2).and_then(|v| v.as_str()).unwrap_or(specs::SET_VAR);
                let spec = if setter == specs::SET_VAR {
                    "set %m.var to %s"
                } else if setter == specs::CHANGE_VAR {
                    "change %m.var by %n"
                } else {
                    return None;
                };
                let color = specs::block_color(specs::DATA_CATEGORY);
                let block = Block::new_ref(spec, " ", color, setter);
                {
                    let mut b = block.borrow_mut();
                    b.set_arg(0, BlockArgInput::Value(Value::from(&var_name)));
                    let expr = arr.get(3).cloned().unwrap_or(Json::Number(0.0));
                    if expr.as_array().is_some() {
                        let nested = Self::array_to_block(&expr, "r", reverse)?;
                        b.set_arg(1, BlockArgInput::Block(nested));
                    } else {
                        b.set_arg(1, BlockArgInput::Value(Value::from(&expr)));
                    }
                }
                Some(block)
            }
            "EventHatMorph" => {
                let color = specs::block_color(specs::CONTROL_CATEGORY);
                let arg = arr.get(1).and_then(|v| v.as_str()).unwrap_or("");
                if arg == "Scratch-StartClicked" {
                    Some(Block::new_ref("when @greenFlag clicked", "h", color, "whenGreenFlag"))
                } else {
                    let block = Block::new_ref("when I receive %m.broadcast", "h", color, "whenIReceive");
                    block.borrow_mut().set_arg(0, BlockArgInput::Value(Value::from(arg)));
                    Some(block)
                }
            }
            "MouseClickEventHatMorph" => {
                let color = specs::block_color(specs::CONTROL_CATEGORY);
                Some(Block::new_ref("when I am clicked", "h", color, "whenClicked"))
            }
            "KeyEventHatMorph" => {
                let color = specs::block_color(specs::CONTROL_CATEGORY);
                let block = Block::new_ref("when %m.key key pressed", "h", color, "whenKeyPressed");
                let arg = arr.get(1).and_then(|v| v.as_str()).unwrap_or("space");
                block.borrow_mut().set_arg(0, BlockArgInput::Value(Value::from(arg)));
                Some(block)
            }
            _ => None,
        }
    }

    fn args_for_cmd(arr: &[Json], reverse: bool) -> Vec<Json> {
        let mut args = Vec::new();
        for v in arr.iter().skip(1) {
            match v {
                Json::Null => {}
                Json::Array(inner) => {
                    // 第一个元素是数组 -> substack，不是 reporter 参数
                    if inner.first().map(|x| x.as_array().is_some()).unwrap_or(false) {
                        continue;
                    }
                    // 空数组也可能被当作空 reporter 栈？原版 `_loc_5[0] is Array`
                    // 对 [] 为 false，因此 [] 会作为参数传给 arrayToBlock（返回 null）。
                    args.push(v.clone());
                }
                _ => args.push(v.clone()),
            }
        }
        if reverse {
            args.reverse();
        }
        args
    }

    fn substack_for_cmd(arr: &[Json], index: usize, reverse: bool) -> Option<BlockRef> {
        let mut found = 0usize;
        for v in arr.iter().skip(1) {
            if let Json::Array(inner) = v {
                if inner.is_empty() || inner.first().map(|x| x.as_array().is_some()).unwrap_or(false) {
                    if found == index {
                        return Self::array_to_stack(inner, reverse);
                    }
                    found += 1;
                }
            } else if v.is_null() {
                if found == index {
                    return None;
                }
                found += 1;
            }
        }
        None
    }
}

/// 供 UI/BlockMenus 构造单块积木的辅助函数。
pub fn make_block(spec: &str, kind: &str, color: i32, op: &str) -> BlockRef {
    block_ref(Block::new(spec, kind, color, op))
}

#[allow(unused_imports)]
use crate::blocks::BlockArg as _BlockArgReexport;
