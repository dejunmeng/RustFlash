/// Which part of [`Avm2::sync_timeline_children`] a reconciliation run
/// performs. The frame tick splits it so that removals (and their `removed`
/// events) run in the Enter phase before the enterFrame broadcast, while
/// placements (and their `added` events) run in the Construct phase after it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TimelineSyncPhase {
    /// Full reconciliation in one pass (initial construction, gotos, loads).
    All,
    /// Only detach vanished children and dispatch `removed` events.
    Enter,
    /// Only place new children (skip removals; the Enter pass ran them).
    Construct,
}

// A display-list seek (`TimelineCmd::Seek`, issued by gotos) rebuilds the
// DisplayList slots with fresh uids (`draw_frame(seek=true)` frees and
// replays the tags). The next walk reconciliation must relink surviving
// AVM2 children to the new snapshot uid instead of treating it as a
// timeline re-placement (movieclip_displayevents_* gotos).
thread_local! {
    static TIMELINE_SEEK_PENDING: std::cell::RefCell<std::collections::HashSet<ObjId>> =
        std::cell::RefCell::new(std::collections::HashSet::new());
}

pub(crate) fn mark_timeline_seek_pending(obj: ObjId) {
    TIMELINE_SEEK_PENDING.with(|s| s.borrow_mut().insert(obj));
}

fn timeline_seek_pending(obj: ObjId) -> bool {
    TIMELINE_SEEK_PENDING.with(|s| s.borrow().contains(&obj))
}

pub(crate) fn clear_timeline_seek_pending() {
    TIMELINE_SEEK_PENDING.with(|s| s.borrow_mut().clear());
}

// True only while goto_timeline_now reconciles the target frame: a
// depth's character may change in place (Ruffle `Replace`). Natural
// advances keep the strict character check (remove + re-create).
thread_local! {
    static GOTO_SYNC: std::cell::RefCell<bool> = const { std::cell::RefCell::new(false) };
}

fn in_goto_sync() -> bool {
    GOTO_SYNC.with(|g| *g.borrow())
}

// True while reconciling a rewind (wrap or backward goto): a depth
// whose character differs from the current object is removed and
// re-created (Ruffle `survives_rewind`). Forward advances keep the
// object and replace its character in place.
thread_local! {
    static REWIND_SYNC: std::cell::RefCell<bool> = const { std::cell::RefCell::new(false) };
}

fn in_rewind_sync() -> bool {
    REWIND_SYNC.with(|r| *r.borrow())
}

fn set_rewind_sync(active: bool) {
    REWIND_SYNC.with(|r| *r.borrow_mut() = active);
}

fn set_goto_sync(active: bool) {
    GOTO_SYNC.with(|g| *g.borrow_mut() = active);
}


// Clips whose frame scripts are currently on the call stack (any depth).
// A goto targeting one of them queues until its script unwinds (Ruffle
// `queued_goto` + `is_executing_avm2_frame_script`).
thread_local! {
    static FRAME_SCRIPT_STACK: std::cell::RefCell<Vec<ObjId>> =
        std::cell::RefCell::new(Vec::new());
}

pub(crate) fn frame_script_stack_push(obj: ObjId) {
    FRAME_SCRIPT_STACK.with(|s| s.borrow_mut().push(obj));
}

pub(crate) fn frame_script_stack_pop() {
    FRAME_SCRIPT_STACK.with(|s| {
        s.borrow_mut().pop();
    });
}

fn frame_script_stack_contains(obj: ObjId) -> bool {
    FRAME_SCRIPT_STACK.with(|s| s.borrow().contains(&obj))
}

// Goto rewind view: `removed` events dispatched while reconciling a goto's
// target frame must observe the pre-goto playhead (Ruffle rewinds before
// moving the playhead), while placements observe the target frame
// (movieclip_displayevents_constructframegoto line 67).
thread_local! {
    static REWIND_VIEW: std::cell::RefCell<Option<(ObjId, i32)>> =
        std::cell::RefCell::new(None);
}

pub(crate) fn set_rewind_view(obj: ObjId, frame: i32) {
    REWIND_VIEW.with(|s| *s.borrow_mut() = Some((obj, frame)));
}

pub(crate) fn clear_rewind_view() {
    REWIND_VIEW.with(|s| *s.borrow_mut() = None);
}

fn rewind_view_for(parent: ObjId) -> Option<i32> {
    REWIND_VIEW.with(|s| s.borrow().filter(|(o, _)| *o == parent).map(|(_, f)| f))
}

impl Avm2 {
    /// Builtin class-stem used in Vector stack frame names (`Vector$int`,
    /// `Vector$uint`, `Vector$double`, `Vector$object`).
    fn vector_frame_stem(elem: &VectorElem) -> &'static str {
        match elem {
            VectorElem::Int => "Vector$int",
            VectorElem::UInt => "Vector$uint",
            VectorElem::Number => "Vector$double",
            _ => "Vector$object",
        }
    }

    fn vector_op_method_name(op: VectorOp) -> &'static str {
        match op {
            VectorOp::Concat => "concat",
            VectorOp::Join => "join",
            VectorOp::ToLocaleString => "toLocaleString",
            VectorOp::Some => "some",
            VectorOp::Every => "every",
            VectorOp::Filter => "filter",
            VectorOp::ForEach => "forEach",
            VectorOp::Map => "map",
            VectorOp::IndexOf => "indexOf",
            VectorOp::LastIndexOf => "lastIndexOf",
            VectorOp::Pop => "pop",
            VectorOp::Push => "push",
            VectorOp::Shift => "shift",
            VectorOp::Unshift => "unshift",
            VectorOp::InsertAt => "insertAt",
            VectorOp::RemoveAt => "removeAt",
            VectorOp::Reverse => "reverse",
            VectorOp::Slice => "slice",
            VectorOp::Sort => "sort",
            VectorOp::Splice => "splice",
        }
    }

    /// Interned `Vector$<kind>/http://adobe.com/AS3/2006/builtin::<method>()`
    /// frame name. Bounded cache (one leaked string per unique pair).
    fn vector_frame_name(stem: &str, method: &str) -> &'static str {
        use std::sync::{Mutex, OnceLock};
        static CACHE: OnceLock<Mutex<HashMap<(String, String), &'static str>>> = OnceLock::new();
        let cache = CACHE.get_or_init(|| Mutex::new(HashMap::new()));
        let mut guard = cache.lock().unwrap();
        let key = (stem.to_string(), method.to_string());
        if let Some(&s) = guard.get(&key) {
            return s;
        }
        let s: &'static str = Box::leak(
            format!("{stem}/http://adobe.com/AS3/2006/builtin::{method}()").into_boxed_str(),
        );
        guard.insert(key, s);
        s
    }

    fn call_vector_op(
        &mut self,
        abc: &abc::AbcFile,
        op: VectorOp,
        this: &Value,
        args: &[Value],
        offset: usize,
    ) -> Result<Value, Avm2Error> {
        let elem = match this {
            Value::Object(rid) => self.vector_element_of(*rid),
            _ => None,
        };
        let stem = elem
            .as_ref()
            .map(Self::vector_frame_stem)
            .unwrap_or("Vector$object");
        let frame = Self::vector_frame_name(stem, Self::vector_op_method_name(op));
        // Flash's Vector.sort wrapper declares exactly one parameter; the
        // argument-count check happens before the AS3/_sort frame is entered.
        if matches!(op, VectorOp::Sort) && args.len() != 1 {
            return Err(self.arg_count_error(frame, 1, args.len()));
        }
        self.frames.push(FrameInfo {
            abc_id: 0,
            method: 0,
            class: None,
            builtin: Some(frame),
        });
        let r = self.call_vector_op_inner(abc, op, this, args, offset);
        self.frames.pop();
        r
    }

    fn call_vector_op_inner(
        &mut self,
        abc: &abc::AbcFile,
        op: VectorOp,
        this: &Value,
        args: &[Value],
        offset: usize,
    ) -> Result<Value, Avm2Error> {
        let Value::Object(rid) = this.clone() else {
            return Ok(Value::Undefined);
        };
        let Some((elem, fixed, mut items)) = self
            .heap
            .get(rid)
            .and_then(|o| o.vector.as_ref())
            .map(|v| (v.elem.clone(), v.fixed, v.items.clone()))
        else {
            return Ok(Value::Undefined);
        };
        let len = items.len();
        let clamp_index = |pos: i32, length: usize| -> usize {
            if pos < 0 {
                std::cmp::max(pos + length as i32, 0) as usize
            } else {
                std::cmp::min(pos as usize, length)
            }
        };
        let arg_num = |i: usize| -> f64 {
            args.get(i).map(|v| v.as_number()).unwrap_or(f64::NAN)
        };
        match op {
            VectorOp::Push => {
                if fixed {
                    return Err(self.vector_fixed_error(offset));
                }
                let mut coerced = Vec::with_capacity(args.len());
                for arg in args {
                    let v = self.vector_coerce_element(abc, &elem, arg.clone(), offset)?;
                    coerced.push(match v {
                        Value::Undefined | Value::Null => Self::vector_default(&elem),
                        v => v,
                    });
                }
                items.extend(coerced);
                let n = items.len();
                self.vector_write_items(rid, items);
                Ok(Value::Number(n as f64))
            }
            VectorOp::Pop => {
                if fixed {
                    return Err(self.vector_fixed_error(offset));
                }
                let popped = items.pop();
                self.vector_write_items(rid, items);
                Ok(match popped {
                    Some(v) => v,
                    None if elem.is_numeric() => Value::Number(0.0),
                    None => Value::Undefined,
                })
            }
            VectorOp::Shift => {
                if fixed {
                    return Err(self.vector_fixed_error(offset));
                }
                let popped = if items.is_empty() { None } else { Some(items.remove(0)) };
                self.vector_write_items(rid, items);
                Ok(match popped {
                    Some(v) => v,
                    None if elem.is_numeric() => Value::Number(0.0),
                    None => Value::Undefined,
                })
            }
            VectorOp::Unshift => {
                if fixed {
                    return Err(self.vector_fixed_error(offset));
                }
                let mut coerced = Vec::with_capacity(args.len());
                for arg in args {
                    let v = self.vector_coerce_element(abc, &elem, arg.clone(), offset)?;
                    coerced.push(match v {
                        Value::Undefined | Value::Null => Self::vector_default(&elem),
                        v => v,
                    });
                }
                coerced.extend(items);
                let n = coerced.len();
                self.vector_write_items(rid, coerced);
                Ok(Value::Number(n as f64))
            }
            VectorOp::InsertAt => {
                if fixed {
                    return Err(self.vector_fixed_error(offset));
                }
                let pos = args.get(0).map(|v| v.as_int32()).unwrap_or(0);
                let val = args.get(1).cloned().unwrap_or(Value::Undefined);
                let v = self.vector_coerce_element(abc, &elem, val, offset)?;
                let v = match v {
                    Value::Undefined | Value::Null => Self::vector_default(&elem),
                    v => v,
                };
                let index = clamp_index(pos, len);
                if index >= items.len() {
                    items.push(v);
                } else {
                    items.insert(index, v);
                }
                self.vector_write_items(rid, items);
                Ok(Value::Undefined)
            }
            VectorOp::RemoveAt => {
                if fixed {
                    return Err(self.vector_fixed_error(offset));
                }
                let pos = args.get(0).map(|v| v.as_int32()).unwrap_or(0);
                let index = if pos < 0 {
                    std::cmp::max(pos + len as i32, 0) as usize
                } else {
                    pos as usize
                };
                if index >= items.len() {
                    return Err(self.vector_range_error(index as f64, len, offset));
                }
                let removed = items.remove(index);
                self.vector_write_items(rid, items);
                Ok(removed)
            }
            VectorOp::Reverse => {
                items.reverse();
                self.vector_write_items(rid, items);
                Ok(this.clone())
            }
            VectorOp::Slice => {
                let from = clamp_index(args.get(0).map(|v| v.as_int32()).unwrap_or(0), len);
                let to = clamp_index(
                    args.get(1)
                        .filter(|v| !matches!(v, Value::Undefined))
                        .map(|v| v.as_int32())
                        .unwrap_or(i32::MAX),
                    len,
                );
                let out = if to > from {
                    items[from..to].to_vec()
                } else {
                    Vec::new()
                };
                Ok(self.new_vector_value(elem, false, out))
            }
            VectorOp::Concat => {
                let mut out = items.clone();
                for arg in args {
                    let Value::Object(aid) = arg else {
                        let target = format!("__AS3__.vec::Vector.<{}>", elem.qualified_name());
                        return Err(self.vector_type_error(arg, &target, offset));
                    };
                    let Some((aelem, _, aitems)) = self
                        .heap
                        .get(*aid)
                        .and_then(|o| o.vector.as_ref())
                        .map(|v| (v.elem.clone(), v.fixed, v.items.clone()))
                    else {
                        let target = format!("__AS3__.vec::Vector.<{}>", elem.qualified_name());
                        return Err(self.vector_type_error(arg, &target, offset));
                    };
                    let _ = aelem;
                    for item in aitems {
                        let v = self.vector_coerce_element(abc, &elem, item, offset)?;
                        out.push(match v {
                            Value::Undefined | Value::Null => Self::vector_default(&elem),
                            v => v,
                        });
                    }
                }
                Ok(self.new_vector_value(elem, false, out))
            }
            VectorOp::Join => {
                // The separator is coerced (invoking user toString) BEFORE
                // the initial length is captured; elements are then read
                // from live storage 0..initial_len and a shrink raises #1125.
                let sep = match args.first() {
                    None | Some(Value::Undefined) => ",".to_string(),
                    Some(v) => self.coerce_to_string_vm(abc, v, offset, 0)?,
                };
                let initial_len = self
                    .heap
                    .get(rid)
                    .and_then(|o| o.vector.as_ref())
                    .map(|v| v.items.len())
                    .unwrap_or(0);
                let mut out = Vec::with_capacity(initial_len);
                for i in 0..initial_len {
                    let cur_len = self
                        .heap
                        .get(rid)
                        .and_then(|o| o.vector.as_ref())
                        .map(|v| v.items.len())
                        .unwrap_or(0);
                    if i >= cur_len {
                        return Err(self.vector_range_error(i as f64, cur_len, offset));
                    }
                    let item = self
                        .heap
                        .get(rid)
                        .and_then(|o| o.vector.as_ref())
                        .and_then(|v| v.items.get(i).cloned())
                        .unwrap_or(Value::Undefined);
                    let s = match &item {
                        Value::Undefined | Value::Null => "null".to_string(),
                        _ => self.coerce_to_string_vm(abc, &item, offset, 0)?,
                    };
                    out.push(s);
                }
                Ok(Value::String(Rc::from(out.join(&sep))))
            }
            VectorOp::ToLocaleString => {
                let mut out = String::new();
                let mut i = 0usize;
                loop {
                    let cur_len = self
                        .heap
                        .get(rid)
                        .and_then(|o| o.vector.as_ref())
                        .map(|v| v.items.len())
                        .unwrap_or(0);
                    if i >= cur_len {
                        break;
                    }
                    let item = self
                        .heap
                        .get(rid)
                        .and_then(|o| o.vector.as_ref())
                        .and_then(|v| v.items.get(i).cloned())
                        .ok_or_else(|| self.vector_range_error(i as f64, cur_len, offset))?;
                    match item {
                        Value::Undefined => out.push_str("undefined"),
                        Value::Null => out.push_str("null"),
                        other => {
                            let f = self.resolve_property(abc, &other, "toLocaleString", offset)?;
                            let s = self.call_value(abc, f, other, Vec::new(), offset)?;
                            let s = self.coerce_to_string_vm(abc, &s, offset, 0)?;
                            out.push_str(&s);
                        }
                    }
                    if i + 1 < cur_len {
                        out.push(',');
                    }
                    i += 1;
                }
                Ok(Value::String(Rc::from(out)))
            }
            VectorOp::IndexOf | VectorOp::LastIndexOf => {
                let needle = args.first().cloned().unwrap_or(Value::Undefined);
                let start_f = match args.get(1) {
                    None | Some(Value::Undefined) => {
                        if matches!(op, VectorOp::IndexOf) { 0.0 } else { 2147483647.0 }
                    }
                    Some(v) => v.as_number(),
                };
                let from = if start_f < 0.0 {
                    std::cmp::max(len as i32 + start_f as i32, 0) as usize
                } else {
                    start_f as u32 as usize
                };
                let found = if matches!(op, VectorOp::IndexOf) {
                    let mut r = -1i64;
                    for i in from.min(len)..len {
                        if self.index_search_eq(&items[i], &needle) {
                            r = i as i64;
                            break;
                        }
                    }
                    r
                } else {
                    let mut r = -1i64;
                    let mut i = from.min(len.saturating_sub(1));
                    loop {
                        if self.index_search_eq(&items[i], &needle) {
                            r = i as i64;
                            break;
                        }
                        if i == 0 {
                            break;
                        }
                        i -= 1;
                    }
                    r
                };
                Ok(Value::Number(found as f64))
            }
            VectorOp::Every | VectorOp::Some | VectorOp::Filter | VectorOp::Map | VectorOp::ForEach => {
                let callback = args.first().cloned().unwrap_or(Value::Undefined);
                let receiver = args.get(1).cloned().unwrap_or(Value::Null);
                let callable = match &callback {
                    Value::Object(cid) => self
                        .heap
                        .get(*cid)
                        .map(|o| {
                            o.script_method.is_some()
                                || o.native.is_some()
                                || o.builtin.is_some()
                                || o.is_function_obj
                        })
                        .unwrap_or(false),
                    _ => false,
                };
                if !callable {
                    return match op {
                        VectorOp::Map => {
                            let out = vec![Self::vector_default(&elem); len];
                            Ok(self.new_vector_value(elem, false, out))
                        }
                        VectorOp::Filter => Ok(self.new_vector_value(elem, false, Vec::new())),
                        VectorOp::Every => Ok(Value::Bool(true)),
                        VectorOp::Some => Ok(Value::Bool(false)),
                        _ => Ok(Value::Undefined),
                    };
                }
                let mut new_items: Vec<Value> = Vec::new();
                let mut i = 0usize;
                while i < len {
                    let item = items[i].clone();
                    let ret = self.call_value(
                        abc,
                        callback.clone(),
                        receiver.clone(),
                        vec![item.clone(), Value::Number(i as f64), this.clone()],
                        offset,
                    )?;
                    match op {
                        VectorOp::Every => {
                            if !ret.as_bool() {
                                return Ok(Value::Bool(false));
                            }
                        }
                        VectorOp::Some => {
                            if ret.as_bool() {
                                return Ok(Value::Bool(true));
                            }
                        }
                        VectorOp::Filter => {
                            if ret.as_bool() {
                                new_items.push(item);
                            }
                        }
                        VectorOp::Map => {
                            let v = self.vector_coerce_element(abc, &elem, ret, offset)?;
                            new_items.push(match v {
                                Value::Undefined | Value::Null => Self::vector_default(&elem),
                                v => v,
                            });
                        }
                        _ => {}
                    }
                    i += 1;
                }
                match op {
                    VectorOp::Every => Ok(Value::Bool(true)),
                    VectorOp::Some => Ok(Value::Bool(false)),
                    VectorOp::Filter | VectorOp::Map => Ok(self.new_vector_value(elem, false, new_items)),
                    _ => Ok(Value::Undefined),
                }
            }
            VectorOp::Splice => {
                let start_i = args.get(0).map(|v| v.as_int32()).unwrap_or(0);
                let delete_i = args.get(1).map(|v| v.as_int32()).unwrap_or(0);
                let start = clamp_index(start_i, len);
                let end = std::cmp::max(
                    start,
                    std::cmp::min(
                        if delete_i < 0 {
                            clamp_index(delete_i, len)
                        } else {
                            start.saturating_add(delete_i as usize)
                        },
                        len,
                    ),
                );
                let mut coerced = Vec::new();
                for arg in args.iter().skip(2) {
                    let v = self.vector_coerce_element(abc, &elem, arg.clone(), offset)?;
                    coerced.push(match v {
                        Value::Undefined | Value::Null => Self::vector_default(&elem),
                        v => v,
                    });
                }
                let removed: Vec<Value> = items.splice(start..end, coerced).collect();
                self.vector_write_items(rid, items);
                Ok(self.new_vector_value(elem, false, removed))
            }
            VectorOp::Sort => {
                // Flash's AS3 wrapper for Vector.sort runs in an inner
                // `Vector.<T>$/_sort()` frame; argument validation errors are
                // thrown from inside it.
                let inner_frame = Self::vector_sort_inner_frame(&elem);
                self.frames.push(FrameInfo {
                    abc_id: 0,
                    method: 0,
                    class: None,
                    builtin: Some(inner_frame),
                });
                let result = (|| -> Result<Value, Avm2Error> {
                    let first = args.first().cloned().unwrap_or(Value::Undefined);
                    let mut compare_fn: Option<Value> = None;
                    let mut options: u8 = 0;
                    if matches!(first, Value::Number(_)) {
                        options = (first.as_int32() as u8) & 0x1f;
                    } else if self.is_sort_function(&first) {
                        compare_fn = Some(first);
                    } else {
                        let debug = self.sort_value_debug(&first);
                        let msg = format!(
                            "Error #1034: Type Coercion failed: cannot convert {} to Function.",
                            debug
                        );
                        let err = self.new_error_obj("TypeError", &msg, 1034);
                        return Err(Avm2Error::Threw { value: err, offset });
                    }
                    let numeric = options & 16 != 0;
                    let descending = options & 2 != 0;
                    let case_insensitive = options & 1 != 0;
                    let unique_sort = options & 4 != 0;
                    let return_indexed = options & 8 != 0;
                    // Flash's numeric sort rejects non-numeric primitive
                    // values up front; validate from the end so the reported
                    // offending element matches the player.
                    if numeric && compare_fn.is_none() && items.len() >= 2 {
                        for v in items.iter().rev() {
                            match v {
                                Value::Number(_) | Value::Object(_) => {}
                                _ => {
                                    self.sort_coerce_number(abc, v, offset)?;
                                }
                            }
                        }
                    }
                    let mut unique_satisfied = true;
                    let this_val = this.clone();
                    let sort_res = {
                        let mut cmp = |a: &Value, b: &Value| -> Result<Ordering, Avm2Error> {
                            let ord = if let Some(f) = &compare_fn {
                                let r = self.call_value(
                                    abc,
                                    f.clone(),
                                    this_val.clone(),
                                    vec![a.clone(), b.clone()],
                                    offset,
                                )?;
                                let n = self.coerce_to_number_vm(abc, &r, offset)?;
                                if n > 0.0 {
                                    Ordering::Greater
                                } else if n < 0.0 {
                                    Ordering::Less
                                } else {
                                    Ordering::Equal
                                }
                            } else if numeric {
                                self.sort_numeric_compare(abc, a, b, offset)?
                            } else {
                                let sa = self.coerce_to_string_vm(abc, a, offset, 0)?;
                                let sb = self.coerce_to_string_vm(abc, b, offset, 0)?;
                                if case_insensitive {
                                    sort_cmp_ignore_case(&sa, &sb)
                                } else {
                                    compare_utf16(&sa, &sb)
                                }
                            };
                            if ord == Ordering::Equal {
                                unique_satisfied = false;
                                Ok(Ordering::Equal)
                            } else if descending {
                                Ok(ord.reverse())
                            } else {
                                Ok(ord)
                            }
                        };
                        qsort_values(&mut items, &mut cmp)
                    };
                    sort_res?;
                    if return_indexed {
                        return Ok(this.clone());
                    }
                    if unique_sort && !unique_satisfied {
                        return Ok(this.clone());
                    }
                    self.vector_write_items(rid, items);
                    Ok(this.clone())
                })();
                self.frames.pop();
                return result;
            }
        }
    }

    fn register_date_builtins(&mut self) {
        use DateOp::*;
        self.add_date_static("Date", "parse", Parse);
        self.add_date_static("Date", "UTC", Utc);
        for (name, op) in [
            ("getTime", GetTime),
            ("valueOf", GetTime),
            ("setTime", SetTime),
            ("getTimezoneOffset", GetTimezoneOffset),
            ("getFullYear", GetFullYear),
            ("getMonth", GetMonth),
            ("getDate", GetDate),
            ("getDay", GetDay),
            ("getHours", GetHours),
            ("getMinutes", GetMinutes),
            ("getSeconds", GetSeconds),
            ("getMilliseconds", GetMilliseconds),
            ("getUTCFullYear", GetUTCFullYear),
            ("getUTCMonth", GetUTCMonth),
            ("getUTCDate", GetUTCDate),
            ("getUTCDay", GetUTCDay),
            ("getUTCHours", GetUTCHours),
            ("getUTCMinutes", GetUTCMinutes),
            ("getUTCSeconds", GetUTCSeconds),
            ("getUTCMilliseconds", GetUTCMilliseconds),
            ("setFullYear", SetFullYear),
            ("setMonth", SetMonth),
            ("setDate", SetDate),
            ("setHours", SetHours),
            ("setMinutes", SetMinutes),
            ("setSeconds", SetSeconds),
            ("setMilliseconds", SetMilliseconds),
            ("setUTCFullYear", SetUTCFullYear),
            ("setUTCMonth", SetUTCMonth),
            ("setUTCDate", SetUTCDate),
            ("setUTCHours", SetUTCHours),
            ("setUTCMinutes", SetUTCMinutes),
            ("setUTCSeconds", SetUTCSeconds),
            ("setUTCMilliseconds", SetUTCMilliseconds),
            ("toString", ToString),
            ("toDateString", ToDateString),
            ("toTimeString", ToTimeString),
            ("toLocaleString", ToLocaleString),
            ("toLocaleDateString", ToLocaleDateString),
            ("toLocaleTimeString", ToLocaleTimeString),
            ("toUTCString", ToUTCString),
            ("toJSON", ToJSON),
        ] {
            self.add_date_method("Date", name, op);
        }
        for (name, getter, setter) in [
            ("fullYear", Some(GetFullYear), Some(SetFullYear)),
            ("month", Some(GetMonth), Some(SetMonth)),
            ("date", Some(GetDate), Some(SetDate)),
            ("hours", Some(GetHours), Some(SetHours)),
            ("minutes", Some(GetMinutes), Some(SetMinutes)),
            ("seconds", Some(GetSeconds), Some(SetSeconds)),
            ("milliseconds", Some(GetMilliseconds), Some(SetMilliseconds)),
            ("fullYearUTC", Some(GetUTCFullYear), Some(SetUTCFullYear)),
            ("monthUTC", Some(GetUTCMonth), Some(SetUTCMonth)),
            ("dateUTC", Some(GetUTCDate), Some(SetUTCDate)),
            ("hoursUTC", Some(GetUTCHours), Some(SetUTCHours)),
            ("minutesUTC", Some(GetUTCMinutes), Some(SetUTCMinutes)),
            ("secondsUTC", Some(GetUTCSeconds), Some(SetUTCSeconds)),
            ("millisecondsUTC", Some(GetUTCMilliseconds), Some(SetUTCMilliseconds)),
            ("time", Some(GetTime), Some(SetTime)),
            ("day", Some(GetDay), None),
            ("dayUTC", Some(GetUTCDay), None),
            ("timezoneOffset", Some(GetTimezoneOffset), None),
        ] {
            self.add_date_accessor("Date", name, getter, setter);
        }
    }

    fn add_builtin_static_prop(&mut self, class_name: &str, name: &str, value: Value) {
        if let Some(&ci) = self.class_by_name.get(class_name) {
            let class_obj = self.classes[ci].class_obj;
            self.heap.set_prop(class_obj, Rc::from(name), value);
        }
    }

    /// Define one builtin class (idempotent by name) and register it in the
    /// class tables. Returns the class object.
    fn define_builtin(&mut self, name: &str, super_name: Option<&str>) -> ObjId {
        if let Some(&ci) = self.class_by_name.get(&Rc::from(name)) {
            return self.classes[ci].class_obj;
        }
        let super_idx = super_name.and_then(|s| self.class_by_name.get(&Rc::from(s)).copied());
        let proto_obj = self.heap.allocate(ScriptObject::default());
        let class_obj = self.heap.allocate(ScriptObject::default());
        if let Some(si) = super_idx {
            let (sp, sc) = {
                let src = &self.classes[si];
                (src.proto_obj, src.class_obj)
            };
            if let Some(p) = self.heap.get_mut(proto_obj) {
                p.prototype = Some(sp);
            }
            if let Some(c) = self.heap.get_mut(class_obj) {
                c.prototype = Some(sc);
            }
        }
        let ci = self.classes.len();
        let interfaces: Vec<Rc<str>> = match name {
            "GraphicsPath" | "GraphicsTrianglePath" => vec![
                Rc::from("IGraphicsPath"),
                Rc::from("IGraphicsData"),
            ],
            "GraphicsStroke" => vec![Rc::from("IGraphicsStroke"), Rc::from("IGraphicsData")],
            "GraphicsSolidFill" | "GraphicsGradientFill" | "GraphicsShaderFill"
            | "GraphicsEndFill" => vec![Rc::from("IGraphicsFill"), Rc::from("IGraphicsData")],
            "EventDispatcher" => vec![Rc::from("IEventDispatcher")],
            "ByteArray" => vec![Rc::from("IDataInput"), Rc::from("IDataOutput")],
            "BitmapData" | "DisplayObject" => vec![Rc::from("IBitmapDrawable")],
            _ => Vec::new(),
        };
        let is_interface = matches!(
            name,
            "IGraphicsData"
                | "IGraphicsFill"
                | "IGraphicsPath"
                | "IGraphicsStroke"
                | "IEventDispatcher"
                | "IBitmapDrawable"
                | "IDataInput"
                | "IDataOutput"
                | "IExternalizable"
        );
        self.classes.push(RuntimeClass {
            name: Rc::from(name),
            super_name: Rc::from(super_name.unwrap_or("")),
            abc_id: 0,
            class_obj,
            proto_obj,
            // Indices that can never match a method body: ctors/cinits of
            // builtins are no-ops.
            ctor: u32::MAX,
            cinit: u32::MAX,
            instance_traits: Vec::new(),
            class_traits: Vec::new(),
            super_idx,
            slot_base: 0,
            slot_count: 0,
            initialized: true,
            linked: true,
            interfaces,
            class_scope: Vec::new(),
            is_interface,
            is_builtin: true,
        });
        self.class_idx_by_obj.insert(class_obj, ci);
        self.class_idx_by_proto.insert(proto_obj, ci);
        self.class_by_name.insert(Rc::from(name), ci);
        self.heap.set_prop(class_obj, Rc::from("prototype"), Value::Object(proto_obj));
        self.heap.set_prop(proto_obj, Rc::from("constructor"), Value::Object(class_obj));
        if name == "Object" {
            // Class objects resolve through Class.prototype -> Object.prototype
            // in Ruffle; give the root class object that fallback so methods
            // like toString/valueOf/hasOwnProperty work on every class object.
            if let Some(c) = self.heap.get_mut(class_obj) {
                c.prototype = Some(proto_obj);
            }
        }
        class_obj
    }

    pub fn heap_len(&self) -> usize {
        self.heap.len()
    }

    /// Drain the trace output buffer.
    pub fn take_trace(&mut self) -> Vec<String> {
        std::mem::take(&mut *self.trace_buf.borrow_mut())
    }

    /// Run every script's `init_method` against the single global scope.
    ///
    /// Before any init runs, all classes of `abc` are created and linked
    /// (superclass chains resolved by name so forward references work) and
    /// every script's traits are installed on the global scope; class names
    /// are pre-bound on the global so `FindPropStrict`/`GetLex` resolve
    /// across scripts. Class initializers (cinit) are *not* run here — they
    /// run once, lazily, when `NewClass` first activates a class.
    ///
    /// The class table and global scope persist across `run_abc` calls so a
    /// second ABC can reference definitions from the first; a per-run epoch
    /// keeps class indices from different files from colliding.
    /// Store a private copy of `abc` and return its `Rc` plus table id.
    /// Only the stored `Rc`'s heap address is registered, so a caller's
    /// short-lived `&AbcFile` (which may be dropped and its address reused)
    /// can never alias an older ABC entry.
    fn store_abc(&mut self, abc: &abc::AbcFile) -> (Rc<abc::AbcFile>, u32) {
        let rc = Rc::new(abc.clone());
        let id = self.abcs.len() as u32;
        let domain = self
            .active_application_domain
            .or_else(|| self.current_application_domain());
        self.abc_ptrs.insert(Rc::as_ptr(&rc) as *const abc::AbcFile as usize, id);
        self.abcs.push(Rc::clone(&rc));
        if let Some(domain) = domain {
            self.abc_domains.insert(id, domain);
        }
        (rc, id)
    }

    /// Look up the ABC id for a borrow of an ABC already stored in `abcs`.
    fn abc_id_for(&self, abc: &abc::AbcFile) -> u32 {
        self.abc_ptrs
            .get(&(abc as *const abc::AbcFile as usize))
            .copied()
            .unwrap_or(0)
    }

    fn slot_base_for_method(&self, abc_id: u32, method: u32) -> u32 {
        self.method_slot_base
            .get(&(abc_id, method))
            .copied()
            .unwrap_or(0)
    }

    /// Run one script's initializer at most once.
    fn run_script_init(&mut self, abc_id: u32, script_idx: u32) -> Result<(), Avm2Error> {
        let key = (abc_id, script_idx);
        if self.script_initialized.get(&key).copied().unwrap_or(false) {
            return Ok(());
        }
        self.script_initialized.insert(key, true);
        let Some(abc_rc) = self.abcs.get(abc_id as usize).cloned() else {
            return Ok(());
        };
        let Some(init_method) = abc_rc.scripts.get(script_idx as usize).map(|s| s.init_method) else {
            return Ok(());
        };
        let global = self
            .abc_domains
            .get(&abc_id)
            .and_then(|domain| self.domain_global_for(*domain))
            .or_else(|| self.current_domain_global())
            .unwrap_or(self.script_global);
        // avmplus installs a script's traits with their defaults (null for
        // class traits) at the start of its initializer; the body's
        // InitProperty then assigns real values. A class trait the body
        // never assigns therefore stays null (avmplus,
        // `getouterscope_two_classobjects`: `trace(Class1)` is null).
        if let Some(script) = abc_rc.scripts.get(script_idx as usize) {
            for tr in &script.traits {
                if let abc::TraitKind::Class { .. } = tr.kind {
                    if let Some(n) = multiname_name(&abc_rc, tr.name) {
                        if !n.is_empty() {
                            self.heap.set_prop(global, Rc::from(n), Value::Null);
                        }
                    }
                }
            }
        }
        self.call_method(&abc_rc, init_method, Value::Object(global), Vec::new())?;
        Ok(())
    }

    /// If `v` is a class object whose defining script has not run yet, run
    /// that script's initializer (which creates the class and runs its cinit).
    fn ensure_script_for_value(&mut self, v: &Value) -> Result<(), Avm2Error> {
        if let Value::Object(id) = v {
            if let Some((abc_id, script_idx)) = self.class_script.get(id).copied() {
                self.run_script_init(abc_id, script_idx)?;
            }
        }
        Ok(())
    }

    pub fn run_abc(&mut self, abc_in: &abc::AbcFile) -> Result<(), Avm2Error> {
        self.load_abc(abc_in)?;
        self.run_pending_eager_scripts()
    }

    /// Parse/register an ABC's classes and scripts without running its eager
    /// final-script initializer yet. Flash loads every DoABC in the frame
    /// before any of their final scripts execute, so multi-ABC movies call
    /// this for all tags first and then [`Self::run_pending_eager_scripts`].
    pub fn load_abc(&mut self, abc_in: &abc::AbcFile) -> Result<Rc<abc::AbcFile>, Avm2Error> {
        let (abc_rc, abc_id) = self.store_abc(abc_in);
        let abc: &abc::AbcFile = &abc_rc;
        self.run_epoch = self.run_epoch.wrapping_add(1);
        self.scopes.clear();
        self.scope_static.clear();
        self.cur_class.clear();

        // Pre-create all classes (cinit deferred to NewClass) and pre-bind
        // their names on the global (first binding wins) so forward
        // references between scripts resolve.
        let global = self
            .abc_domains
            .get(&abc_id)
            .and_then(|domain| self.domain_global_for(*domain))
            .or_else(|| self.current_domain_global())
            .unwrap_or(self.script_global);
        for idx in 0..abc.instances.len() as u32 {
            let class_obj = self.create_class(abc, idx, None)?;
            if let Some(&ci) = self.class_idx_by_obj.get(&class_obj) {
                let name = Rc::clone(&self.classes[ci].name);
                if self.heap.lookup(global, &name).is_none() {
                    self.heap.set_prop(global, Rc::clone(&name), Value::Object(class_obj));
                }
            }
        }

        // Record non-private script traits in the application domain, like
        // Ruffle's `Script::load_traits` exporting trait names into `defs`.
        for script in abc.scripts.iter() {
            for tr in &script.traits {
                if let Some(name) = trait_export_name(abc, tr.name) {
                    if !self.domain_defined_names.contains(&name) {
                        self.domain_defined_names.push(name);
                    }
                }
            }
        }

        // Link supers that were registered after their subclasses.
        self.link_supers()?;

        // Map each class object to the script that defines it.
        for (si, script) in abc.scripts.iter().enumerate() {
            for tr in &script.traits {
                if let abc::TraitKind::Class { class, .. } = tr.kind {
                    if let Some(&ci) = self.created.get(&(abc_id, class)) {
                        let class_obj = self.classes[ci].class_obj;
                        self.class_script.insert(class_obj, (abc_id, si as u32));
                    }
                }
            }
        }

        // Pre-install every script's traits on the global scope. Script trait
        // slot ids are script-local, so give each script a disjoint global
        // slot range and remember its base for every method it defines.
        for (si, script) in abc.scripts.iter().enumerate() {
            let mut max_slot = 0u32;
            let mut slot_count = 0u32;
            for tr in &script.traits {
                match tr.kind {
                    abc::TraitKind::Slot { slot_id, .. }
                    | abc::TraitKind::Const { slot_id, .. }
                    | abc::TraitKind::Class { slot_id, .. }
                    | abc::TraitKind::Function { slot_id, .. } => {
                        max_slot = max_slot.max(slot_id);
                        slot_count = slot_count.saturating_add(1);
                    }
                    _ => {}
                }
            }
            let span = max_slot.max(slot_count);
            let base0 = self.next_script_slot.saturating_sub(1);
            self.next_script_slot = self.next_script_slot.saturating_add(span);
            self.method_slot_base.insert((abc_id, script.init_method), base0);
            for tr in &script.traits {
                match tr.kind {
                    abc::TraitKind::Method { method, .. }
                    | abc::TraitKind::Getter { method, .. }
                    | abc::TraitKind::Setter { method, .. }
                    | abc::TraitKind::Function { function: method, .. } => {
                        self.method_slot_base.insert((abc_id, method), base0);
                    }
                    abc::TraitKind::Class { class, .. } => {
                        let mut methods = Vec::new();
                        if let Some(&ci) = self.created.get(&(abc_id, class)) {
                            let c = &self.classes[ci];
                            methods.push(c.ctor);
                            methods.push(c.cinit);
                            for t in c.instance_traits.iter().chain(c.class_traits.iter()) {
                                match t.kind {
                                    abc::TraitKind::Method { method, .. }
                                    | abc::TraitKind::Getter { method, .. }
                                    | abc::TraitKind::Setter { method, .. }
                                    | abc::TraitKind::Function { function: method, .. } => {
                                        methods.push(method);
                                    }
                                    _ => {}
                                }
                            }
                        }
                        for m in methods {
                            self.method_slot_base.insert((abc_id, m), base0);
                        }
                    }
                    _ => {}
                }
            }
            for tr in &script.traits {
                if self.domain_script_trait_blocked(abc, abc_id, tr) {
                    continue;
                }
                self.install_trait(abc, global, tr, None, base0)?;
                if let Some(name) = multiname_property_name(abc, tr.name) {
                    if let Some(value) = self.heap.lookup(global, &name) {
                        self.register_domain_script_value(abc, abc_id, tr, value);
                    }
                }
            }
        }

        // Eager DoAbc runs the final script's initializer later (once all
        // ABCs in the movie are loaded); other scripts initialize lazily when
        // one of their classes is first used.
        if !abc.scripts.is_empty() {
            let last = (abc.scripts.len() - 1) as u32;
            self.pending_eager_scripts.push((abc_id, last));
        }
        Ok(abc_rc)
    }

    /// Load an ABC while remembering which (0-based) SWF frame its DoABC tag
    /// belongs to. Frame-0 eager scripts stay in the pending list (run after
    /// all frame-0 ABCs load); later frames' eager final scripts are deferred
    /// until that frame executes, matching Ruffle's per-frame eager tags.
    pub fn load_abc_for_frame(
        &mut self,
        abc_in: &abc::AbcFile,
        frame: i32,
        lazy: bool,
    ) -> Result<Option<Rc<abc::AbcFile>>, Avm2Error> {
        if frame > 0 {
            self.frame_abcs.push((frame, Rc::new(abc_in.clone()), lazy));
            return Ok(None);
        }
        let rc = self.load_abc(abc_in)?;
        if lazy {
            self.pending_eager_scripts.pop();
        }
        Ok(Some(rc))
    }

    /// Queue a SymbolClass class name attached to a later root frame.
    pub fn register_frame_symbol_class(&mut self, frame: i32, name: &str) {
        if frame > 0 && !name.is_empty() {
            self.frame_symbol_classes.push((frame, Rc::from(name)));
        }
    }

    /// Process the eager DoABC final scripts and SymbolClass class lookups of
    /// one 0-based root frame (only once per frame). SymbolClass lookups run
    /// before eager final-script initializers, matching Flash's tag order.
    pub fn run_frame_eager_tags(&mut self, frame: i32) -> Result<(), Avm2Error> {
        if frame <= 0 || self.processed_eager_frames.contains(&frame) {
            return Ok(());
        }
        let has_abcs = self.frame_abcs.iter().any(|(f, _, _)| *f == frame);
        let has_symbols = self.frame_symbol_classes.iter().any(|(f, _)| *f == frame);
        let has_scripts = self.frame_eager_scripts.iter().any(|(f, _, _)| *f == frame);
        if !has_abcs && !has_symbols && !has_scripts {
            return Ok(());
        }
        self.processed_eager_frames.push(frame);
        let mut first_err: Option<Avm2Error> = None;
        // Load this frame's DoABC tags before SymbolClass lookups (Flash
        // parses all of a frame's ABCs first, then resolves symbols, then
        // runs eager final scripts).
        let abcs: Vec<(Rc<abc::AbcFile>, bool)> = self
            .frame_abcs
            .iter()
            .filter(|(f, _, _)| *f == frame)
            .map(|(_, a, l)| (Rc::clone(a), *l))
            .collect();
        self.frame_abcs.retain(|(f, _, _)| *f != frame);
        for (abc_rc, lazy) in abcs {
            match self.load_abc(&abc_rc) {
                Ok(_) => {
                    if let Some((abc_id, script_idx)) = self.pending_eager_scripts.pop() {
                        if !lazy {
                            self.frame_eager_scripts.push((frame, abc_id, script_idx));
                        }
                    }
                }
                Err(e) => {
                    if first_err.is_none() {
                        first_err = Some(e);
                    }
                }
            }
        }
        let symbols: Vec<Rc<str>> = self
            .frame_symbol_classes
            .iter()
            .filter(|(f, _)| *f == frame)
            .map(|(_, n)| Rc::clone(n))
            .collect();
        self.frame_symbol_classes.retain(|(f, _)| *f != frame);
        for name in symbols {
            if let Err(e) = self.ensure_class_script_by_name(&name) {
                if first_err.is_none() {
                    first_err = Some(e);
                }
            }
        }
        let scripts: Vec<(u32, u32)> = self
            .frame_eager_scripts
            .iter()
            .filter(|(f, _, _)| *f == frame)
            .map(|(_, a, s)| (*a, *s))
            .collect();
        self.frame_eager_scripts.retain(|(f, _, _)| *f != frame);
        for (abc_id, script_idx) in scripts {
            if let Err(e) = self.run_script_init(abc_id, script_idx) {
                if first_err.is_none() {
                    first_err = Some(e);
                }
            }
        }
        match first_err {
            Some(e) => Err(e),
            None => Ok(()),
        }
    }

    fn ensure_class_script_by_name(&mut self, name: &str) -> Result<(), Avm2Error> {
        let local = if let Some(p) = name.rfind("::") {
            &name[p + 2..]
        } else if let Some(p) = name.rfind('.') {
            &name[p + 1..]
        } else {
            name
        };
        if let Some(&ci) = self.class_by_name.get(local) {
            let class_obj = self.classes[ci].class_obj;
            self.ensure_script_for_value(&Value::Object(class_obj))?;
        }
        Ok(())
    }

    /// Run the eager final-script initializers queued by [`Self::load_abc`]
    /// in tag order.
    pub fn run_pending_eager_scripts(&mut self) -> Result<(), Avm2Error> {
        let pending = std::mem::take(&mut self.pending_eager_scripts);
        let mut first_err: Option<Avm2Error> = None;
        for (abc_id, script_idx) in pending {
            if let Err(e) = self.run_script_init(abc_id, script_idx) {
                if first_err.is_none() {
                    first_err = Some(e);
                }
            }
        }
        match first_err {
            Some(e) => Err(e),
            None => Ok(()),
        }
    }

    /// Instantiate the document class with the given (local) name that is
    /// defined by `abc`. Returns `Ok(false)` when this ABC does not define a
    /// class with that name, so the caller can tell "not my class" apart from
    /// a genuine construction failure. Used to build the `SymbolClass` id 0
    /// document object after `run_abc` has loaded the ABC. The passed `abc`
    /// is authoritative for method execution.
    pub fn instantiate_by_name(
        &mut self,
        abc_in: &abc::AbcFile,
        name: &str,
    ) -> Result<bool, Avm2Error> {
        Ok(matches!(
            self.instantiate_impl(abc_in, name, false, None)?,
            RootInstantiation::Instantiated
        ))
    }

    /// Instantiate the SymbolClass document class for the root timeline,
    /// enforcing Flash's rule that it must inherit from `Sprite` (error
    /// #2023 otherwise).
    pub fn instantiate_root_by_name(
        &mut self,
        abc_in: &abc::AbcFile,
        name: &str,
    ) -> Result<RootInstantiation, Avm2Error> {
        self.instantiate_impl(abc_in, name, true, None)
    }

    /// Instantiate the document class and bridge the SWF's frame-1 timeline
    /// children into the AVM2 display tree before running frame scripts.
    pub fn instantiate_root_with_timeline(
        &mut self,
        abc_in: &abc::AbcFile,
        name: &str,
        timeline: &[TimelineChildSpec],
    ) -> Result<RootInstantiation, Avm2Error> {
        self.instantiate_impl(abc_in, name, true, Some(timeline))
    }

    /// Instantiate the root timeline when a SWF has no document-class entry.
    /// Such movies can still place a SymbolClass-linked MovieClip on their root
    /// timeline; a generic MovieClip root is required to construct that child
    /// and run its constructor.
    pub fn instantiate_root_without_document_class(
        &mut self,
        abc_in: &abc::AbcFile,
        timeline: &[TimelineChildSpec],
    ) -> Result<Option<ObjId>, Avm2Error> {
        let Some(ci) = self.class_by_name.get("MovieClip").copied() else {
            return Ok(None);
        };
        let class_obj = self.classes[ci].class_obj;
        // Built-in display classes return from their native constructor before
        // the user-class root-timeline hook, so install the root explicitly.
        let Value::Object(id) = self.construct_instance(abc_in, class_obj, Vec::new(), 0)? else {
            return Ok(None);
        };
        self.root_obj = Some(id);
        if let Some(d) = self.heap.display_object_mut(id) {
            d.root_self = true;
            d.stage = self.stage_obj;
            d.instantiated_by_timeline = true;
            if d.name.is_none() {
                d.name = Some(Rc::from("root1"));
            }
        }
        self.attach_root_to_stage(id);
        self.init_root_loader_info(id);
        let mut newly = Vec::new();
        self.sync_timeline_children(id, timeline, &mut newly, TimelineSyncPhase::All)?;
        self.prune_timeline_objs(timeline);
        self.dispatch_bare_event(id, "Event", "added", true, false, &[])?;
        self.dispatch_bare_event(id, "Event", "addedToStage", false, false, &[])?;
        self.broadcast_event_list("frameConstructed")?;
        self.run_frame_scripts(id, 0)?;
        self.broadcast_event_list("exitFrame")?;
        self.fire_root_loader_events()?;
        Ok(Some(id))
    }

    /// Set the directory used to resolve relative Loader URLs.
    pub fn set_loader_base_dir(&mut self, dir: Option<String>) {
        self.loader_base_dir = dir;
    }

    /// Instantiate the document class of a SWF loaded through `Loader` as a
    /// child root clip (does not replace the player root or attach to Stage).
    pub fn instantiate_loaded_root(
        &mut self,
        abc_in: &abc::AbcFile,
        name: &str,
        loader_info: ObjId,
        timeline: &[TimelineChildSpec],
    ) -> Result<RootInstantiation, Avm2Error> {
        let prev = self.pending_child_root;
        let prev_info = self.pending_loader_info.replace(loader_info);
        self.pending_child_root = true;
        let r = self.instantiate_impl(abc_in, name, false, Some(timeline));
        self.pending_child_root = prev;
        self.pending_loader_info = prev_info;
        r
    }

    /// Drain Loader.load requests queued during script execution.
    pub fn take_pending_loader_requests(&mut self) -> Vec<LoaderRequest> {
        std::mem::take(&mut self.pending_loaders)
    }

    pub fn queue_loader_request(&mut self, req: LoaderRequest) {
        self.pending_loaders.push(req);
    }

    /// Root clip produced by the latest `instantiate_loaded_root`.
    pub fn loaded_root_obj(&self) -> Option<ObjId> {
        self.last_loaded_root
    }

    fn timer_sync_props(&mut self, id: ObjId) {
        let Some((_, st)) = self.timer_states.iter().find(|(tid, _)| *tid == id).cloned() else {
            return;
        };
        self.heap
            .set_prop(id, Rc::from("currentCount"), Value::Number(f64::from(st.current_count)));
        self.heap
            .set_prop(id, Rc::from("running"), Value::Bool(st.running));
    }

    /// Raw virtual clock in milliseconds. Time advances by one frame's
    /// duration at each `tick_timers`, and by 1ms for every `getTimer()`
    /// call beyond the first within the same tick (see `timer_now_ms`).
    fn clock_now_ms(&self) -> f64 {
        self.clock_ms
    }

    /// `flash.utils.getTimer` with deterministic busy-wait support: the
    /// first call in a tick reports the clock unchanged, every further call
    /// within the same tick advances it by 1ms so loops like
    /// `while (getTimer() - start < 50) {}` terminate quickly.
    fn timer_now_ms(&mut self) -> f64 {
        if self.gettimer_calls >= 8 {
            // Deep in a busy-wait: let the clock spin forward.
            self.clock_ms += 1.0;
        } else {
            self.gettimer_calls += 1;
        }
        self.clock_ms
    }

    /// Advance all running Timers and due setTimeout/setInterval callbacks
    /// by one frame of virtual time, firing TIMER / TIMER_COMPLETE events
    /// and timeout callbacks when due. Called by the Player once per frame.
    pub fn tick_timers(&mut self, elapsed_ms: f64) -> Result<(), Avm2Error> {
        self.clock_ms += elapsed_ms.max(0.0);
        self.gettimer_calls = 0;
        let now = self.clock_ms;
        if self.timer_states.is_empty() && self.timeouts.is_empty() {
            return Ok(());
        }
        let Some(abc) = self.abcs.first().cloned() else {
            return Ok(());
        };
        // delay/repeatCount are ordinary properties and may be assigned from
        // ActionScript; fold changes into the scheduling state.
        for i in 0..self.timer_states.len() {
            let id = self.timer_states[i].0;
            if let Some(d) = self.heap.lookup(id, "delay").map(|v| v.as_number()) {
                if d.is_finite() && d >= 0.0 && d != self.timer_states[i].1.delay_ms {
                    self.timer_states[i].1.delay_ms = d;
                    // Changing the delay while running reschedules the next
                    // tick relative to now, ordering the timer after all
                    // other timers (Flash assigns a fresh order sequence).
                    if self.timer_states[i].1.running {
                        let seq = self.next_timer_seq;
                        self.next_timer_seq += 1;
                        self.timer_states[i].1.seq = seq;
                        self.timer_states[i].1.next_due_ms = now + Self::timer_interval(d);
                    }
                }
            }
            if let Some(r) = self.heap.lookup(id, "repeatCount").map(|v| v.as_int32()) {
                if r != self.timer_states[i].1.repeat_count {
                    self.timer_states[i].1.repeat_count = r;
                    // Setting repeatCount to an already-reached nonzero count
                    // stops the timer (without dispatching timerComplete).
                    if r != 0 && r <= self.timer_states[i].1.current_count {
                        self.timer_states[i].1.running = false;
                        self.timer_sync_props(id);
                    }
                }
            }
        }
        // Flash checks its timers in creation order, firing each due timer
        // at most once per check (even intervals that missed ticks). A timer
        // is due when its tick time is strictly before now.
        let mut due: Vec<(u64, bool, usize, u32)> = Vec::new();
        for (i, (_, st)) in self.timer_states.iter().enumerate() {
            if st.running && st.next_due_ms < now {
                due.push((st.seq, false, i, 0));
            }
        }
        for (i, t) in self.timeouts.iter().enumerate() {
            if t.deadline_ms < now {
                due.push((t.seq, true, i, t.id));
            }
        }
        due.sort_by_key(|&(seq, _, _, _)| seq);
        for (_, is_timeout, idx, tid) in due {
            if is_timeout {
                // Callbacks may clear other timeouts: re-resolve by id.
                let Some(pos) = self.timeouts.iter().position(|t| t.id == tid) else {
                    continue;
                };
                if !(self.timeouts[pos].deadline_ms < now) {
                    continue;
                }
                let entry = self.timeouts[pos].clone();
                match entry.interval_ms {
                    Some(interval) => {
                        let mut next = entry.deadline_ms + interval;
                        if next < now {
                            // Missed ticks are skipped.
                            next = now + interval;
                        }
                        self.timeouts[pos].deadline_ms = next;
                    }
                    None => {
                        self.timeouts.remove(pos);
                    }
                }
                // setTimeout/setInterval callbacks run through the native
                // timer and Function.apply frames.  Keep those frames in the
                // captured throw stack so uncaught-error traces have Flash's
                // full callback chain.
                for frame in [
                    "flash.utils::Timer/tick()",
                    "flash.utils::Timer/_timerDispatch()",
                    "SetIntervalTimer/onTimer()",
                    "Function/http://adobe.com/AS3/2006/builtin::apply()",
                ] {
                    self.frames.push(FrameInfo {
                        abc_id: 0,
                        method: 0,
                        class: None,
                        builtin: Some(frame),
                    });
                }
                let result = self.call_value(
                    &abc,
                    entry.callback,
                    Value::Null,
                    entry.args.clone(),
                    0,
                );
                for _ in 0..4 {
                    self.frames.pop();
                }
                if let Err(e) = result {
                    let formatted = self.format_uncaught_error(&e);
                    if let Some(t) = formatted {
                        // When stringification itself throws, Flash emits the
                        // second pass's side effects but no placeholder line.
                        if !t.starts_with("<failed to display AVM error>") {
                            self.trace_buf.borrow_mut().push(t);
                        }
                        self.stringify_uncaught_error_again(&e);
                    } else {
                        return Err(e);
                    }
                }
            } else {
                let id = self.timer_states[idx].0;
                let st = &self.timer_states[idx].1;
                if !st.running || !(st.next_due_ms < now) {
                    continue;
                }
                self.timer_states[idx].1.current_count += 1;
                let due_at = self.timer_states[idx].1.next_due_ms;
                self.timer_sync_props(id);
                if let Err(e) = self.dispatch_bare_event_class(
                    &abc, id, "TimerEvent", "timer", false, false, &[],
                ) {
                    if let Some(t) = self.format_uncaught_error(&e) {
                        self.trace_buf.borrow_mut().push(t);
                    } else {
                        return Err(e);
                    }
                }
                let st = &self.timer_states[idx].1;
                // repeatCount may have been assigned during the handler (and
                // an assignment of an already-reached count stops the timer).
                // The completion check runs regardless, so a listener's
                // reset()/repeatCount change affects it (like Flash).
                let repeat = self
                    .heap
                    .lookup(id, "repeatCount")
                    .map(|v| v.as_int32())
                    .unwrap_or(st.repeat_count);
                if repeat != 0 && st.current_count >= repeat {
                    self.timer_states[idx].1.running = false;
                    self.timer_sync_props(id);
                    if let Err(e) = self.dispatch_bare_event_class(
                        &abc, id, "TimerEvent", "timerComplete", false, false, &[],
                    ) {
                        if let Some(t) = self.format_uncaught_error(&e) {
                            self.trace_buf.borrow_mut().push(t);
                        } else {
                            return Err(e);
                        }
                    }
                } else if st.running && self.timer_states[idx].1.next_due_ms == due_at {
                    // Still running and no reschedule in the handler (a delay
                    // change or start() already scheduled the next tick).
                    let interval = Self::timer_interval(self.timer_states[idx].1.delay_ms);
                    let mut next = due_at + interval;
                    if next < now {
                        // Missed ticks are skipped.
                        next = now + interval;
                    }
                    self.timer_states[idx].1.next_due_ms = next;
                }
            }
        }
        Ok(())
    }

    /// Native timer interval for a `flash.utils.Timer` delay: truncated to
    /// whole milliseconds and clamped to the 10ms minimum (Ruffle).
    fn timer_interval(delay_ms: f64) -> f64 {
        let i = if delay_ms.is_finite() { delay_ms as i32 } else { 0 };
        i.max(10) as f64
    }

    fn timer_apply_method(&mut self, id: ObjId, kind: BuiltinFn) {
        let now = self.clock_now_ms();
        match kind {
            BuiltinFn::TimerStart => {
                let seq = self.next_timer_seq;
                self.next_timer_seq += 1;
                if let Some((_, st)) = self.timer_states.iter_mut().find(|(tid, _)| *tid == id) {
                    if !st.running {
                        // Starting a stopped timer schedules a fresh tick and
                        // orders it after all other timers (Flash assigns a
                        // new order sequence on every (re)schedule).
                        st.running = true;
                        st.next_due_ms = now + Self::timer_interval(st.delay_ms);
                        st.seq = seq;
                    }
                }
            }
            BuiltinFn::TimerStop => {
                if let Some((_, st)) = self.timer_states.iter_mut().find(|(tid, _)| *tid == id) {
                    st.running = false;
                }
            }
            BuiltinFn::TimerReset => {
                if let Some((_, st)) = self.timer_states.iter_mut().find(|(tid, _)| *tid == id) {
                    st.current_count = 0;
                    st.running = false;
                }
            }
            _ => {}
        }
        self.timer_sync_props(id);
    }

    /// Complete a pending Loader request with the instantiated content root:
    /// attach it to the Loader display list, publish LoaderInfo.content and
    /// dispatch Event.COMPLETE on the LoaderInfo object.
    pub fn complete_loader(&mut self, req: &LoaderRequest, content: ObjId) -> Result<(), Avm2Error> {
        self.complete_loader_with_version(req, content, 3.0)
    }

    fn complete_loader_with_version(
        &mut self,
        req: &LoaderRequest,
        content: ObjId,
        action_script_version: f64,
    ) -> Result<(), Avm2Error> {
        self.heap
            .set_prop(req.info, Rc::from("content"), Value::Object(content));
        self.heap
            .set_prop(req.info, Rc::from("loader"), Value::Object(req.loader));
        self.heap.set_prop(
            req.info,
            Rc::from("applicationDomain"),
            Value::Object(req.domain),
        );
        self.heap
            .set_prop(req.loader, Rc::from("content"), Value::Object(content));
        self.heap
            .set_prop(content, Rc::from("loaderInfo"), Value::Object(req.info));
        if let Some(o) = self.heap.get_mut(content) {
            if let Some(d) = o.display.as_mut() {
                if req.init_event {
                    d.root_self = true;
                }
                d.stage = self.stage_obj;
            }
        }
        if let Some(bytes) = &req.bytes {
            // loadBytes has already published the uncompressed representation
            // while emitting progress. Preserve that representation instead
            // of replacing it with the compressed source bytes here.
            let loaded = if req.from_bytes && req.started {
                match self.heap.lookup(req.info, "bytes") {
                    Some(value @ Value::Object(_)) => value,
                    _ => self.new_bytearray_value(bytes.clone()),
                }
            } else {
                self.new_bytearray_value(bytes.clone())
            };
            if let Value::Object(ba_id) = &loaded {
                if let Some(ba) = self.heap.get_mut(*ba_id).and_then(|o| o.bytearray.as_mut()) {
                    ba.position = 0;
                }
            }
            self.heap.set_prop(req.info, Rc::from("bytes"), loaded);
            self.heap.set_prop(
                req.info,
                Rc::from("bytesLoaded"),
                Value::Number(req.bytes_total as f64),
            );
            self.heap.set_prop(
                req.info,
                Rc::from("bytesTotal"),
                Value::Number(req.bytes_total as f64),
            );
        }
        let content_url = resolve_loader_content_url(req);
        self.heap.set_prop(
            req.info,
            Rc::from("url"),
            Value::String(Rc::from(content_url.as_str())),
        );
        self.heap.set_prop(
            req.info,
            Rc::from("loaderURL"),
            Value::String(Rc::from(req.loader_url.as_str())),
        );
        if req.init_event {
            self.heap.set_prop(
                req.info,
                Rc::from("contentType"),
                Value::String(Rc::from("application/x-shockwave-flash")),
            );
            self.heap.set_prop(
                req.info,
                Rc::from("actionScriptVersion"),
                Value::Number(action_script_version),
            );
        }
        let Some(abc) = self.abcs.first().cloned() else {
            return Ok(());
        };
        let len = self.heap.display_object(req.loader)
            .map(|d| d.children.len())
            .unwrap_or(0);
        let image_load = !req.init_event
            && matches!(
                self.heap.lookup(req.info, "contentType"),
                Some(Value::String(content_type)) if content_type.starts_with("image/")
            );
        if req.init_event {
            // Loaded document roots receive their own added notification before
            // being inserted into the Loader; insertion then emits the bubble.
            self.dispatch_bare_event_class(
                &abc, content, "Event", "added", true, false, &[],
            )?;
        }
        self.display_insert_child(&abc, req.loader, content, len, 0)?;
        if req.init_event {
            self.broadcast_event_rec(content, "frameConstructed")?;
            self.run_frame_scripts(content, 0)?;
            self.broadcast_event_rec(content, "exitFrame")?;
            self.dispatch_bare_event_class(
                &abc, req.info, "Event", "init", false, false, &[],
            )?;
            if !req.from_bytes {
                self.dispatch_bare_event_class(
                    &abc,
                    req.info,
                    "HTTPStatusEvent",
                    "httpStatus",
                    false,
                    false,
                    &[
                        ("status", Value::Number(0.0)),
                        ("redirected", Value::Bool(false)),
                        ("responseURL", Value::Null),
                    ],
                )?;
            }
        }
        if image_load {
            self.dispatch_bare_event_class(
                &abc, req.info, "Event", "init", false, false, &[],
            )?;
            if !req.from_bytes {
                self.dispatch_bare_event_class(
                    &abc,
                    req.info,
                    "HTTPStatusEvent",
                    "httpStatus",
                    false,
                    false,
                    &[
                        ("status", Value::Number(0.0)),
                        ("redirected", Value::Bool(false)),
                        ("responseURL", Value::Null),
                    ],
                )?;
            }
        }
        self.dispatch_bare_event_class(
            &abc, req.info, "Event", "complete", false, false, &[],
        )?;
        Ok(())
    }

    /// Complete a pending Loader request with decoded bitmap image data
    /// (PNG/JPEG loaded from a URL): creates BitmapData + Bitmap content,
    /// publishes LoaderInfo.contentType and dispatches Event.COMPLETE.
    pub fn complete_loader_with_bitmap(
        &mut self,
        req: &LoaderRequest,
        width: u32,
        height: u32,
        transparent: bool,
        pixels: Vec<u32>,
        content_type: &str,
        bytes_len: usize,
    ) -> Result<(), Avm2Error> {
        let bd = crate::avm2_bitmapdata::BitmapData::from_argb_pixels(
            width, height, transparent, pixels,
        )
        .map_err(|_| Avm2Error::Threw {
            value: Value::Undefined,
            offset: 0,
        })?;
        let bd_proto = self.class_proto_obj("BitmapData");
        let bd_id = self.heap.allocate(ScriptObject {
            prototype: bd_proto,
            bitmap_data: Some(bd),
            ..Default::default()
        });
        self.heap
            .set_prop(req.info, Rc::from("contentType"), Value::String(Rc::from(content_type)));
        self.heap
            .set_prop(req.info, Rc::from("bytesLoaded"), Value::Number(bytes_len as f64));
        self.heap
            .set_prop(req.info, Rc::from("bytesTotal"), Value::Number(bytes_len as f64));
        let content = match self.class_by_name.get("Bitmap").copied() {
            Some(bci) => {
                let class_obj = self.classes[bci].class_obj;
                let abc = self.abcs.first().cloned();
                let made = abc.and_then(|abc| {
                    self.construct_instance(&abc, class_obj, vec![Value::Object(bd_id)], 0)
                        .ok()
                });
                match made {
                    Some(Value::Object(cid)) => cid,
                    _ => {
                        let bproto = self.class_proto_obj("Bitmap");
                        self.heap.allocate(ScriptObject {
                            prototype: bproto,
                            bitmap: Some(BitmapObjState {
                                bitmap_data: Some(bd_id),
                                width,
                                height,
                                ..Default::default()
                            }),
                            ..Default::default()
                        })
                    }
                }
            }
            None => return Ok(()),
        };
        self.complete_loader(req, content)
    }

    fn init_loader_instance(&mut self, loader: ObjId) {
        let needs_default_name = self.heap.display_object(loader)
            .map(|d| d.name.is_none())
            .unwrap_or(false);
        if needs_default_name {
            let name = format!("instance{}", self.instance_counter);
            self.instance_counter = self.instance_counter.wrapping_add(1);
            if let Some(d) = self.heap.display_object_mut(loader) {
                d.name = Some(Rc::from(name));
            }
        }
        let movie_url = self.current_movie_url.clone();
        let li_proto = self
            .class_by_name
            .get("LoaderInfo")
            .map(|&ci| self.classes[ci].proto_obj);
        let info = self.heap.allocate(ScriptObject {
            prototype: li_proto,
            ..Default::default()
        });
        self.heap.set_prop(info, Rc::from("content"), Value::Null);
        if let Some(domain) = self.current_application_domain() {
            self.heap.set_prop(
                info,
                Rc::from("applicationDomain"),
                Value::Object(domain),
            );
        }
        self.heap
            .set_prop(info, Rc::from("loader"), Value::Object(loader));
        self.heap
            .set_prop(info, Rc::from("bytesLoaded"), Value::Number(0.0));
        self.heap
            .set_prop(info, Rc::from("bytesTotal"), Value::Number(0.0));
        self.heap.set_prop(info, Rc::from("bytes"), Value::Null);
        self.heap.set_prop(info, Rc::from("url"), Value::Null);
        self.heap.set_prop(
            info,
            Rc::from("loaderURL"),
            Value::String(Rc::from(movie_url.as_str())),
        );
        let params = self.loader_parameters_value("");
        self.heap.set_prop(info, Rc::from("parameters"), params);
        self.heap.set_prop(info, Rc::from("contentType"), Value::Null);
        self.heap
            .set_prop(loader, Rc::from("contentLoaderInfo"), Value::Object(info));
        self.heap.set_prop(loader, Rc::from("content"), Value::Null);
        self.loader_info_by_loader.insert(loader, info);
    }

    fn instantiate_impl(
        &mut self,
        abc_in: &abc::AbcFile,
        name: &str,
        require_sprite: bool,
        timeline: Option<&[TimelineChildSpec]>,
    ) -> Result<RootInstantiation, Avm2Error> {
        // SymbolClass/document names are package-qualified (`pkg.Class` or
        // `pkg::Class`); internal class tables use local names, so accept
        // either the exact local name or its trailing segment.
        let local_name = if let Some(p) = name.rfind("::") {
            &name[p + 2..]
        } else if let Some(p) = name.rfind('.') {
            &name[p + 1..]
        } else {
            name
        };
        // Prefer the stored ABC with the same content (found by the document
        // class name, which is unique) so class indices and the pointer-keyed
        // ABC table stay consistent; fall back to storing the passed ABC.
        let stored = self
            .abcs
            .iter()
            .find(|a| std::ptr::eq(&***a, abc_in))
            .cloned()
            .or_else(|| {
                self.abcs
                    .iter()
                    .find(|a| {
                        a.instances.iter().any(|inst| {
                            multiname_name(a, inst.name).as_deref() == Some(local_name)
                        })
                    })
                    .cloned()
            });
        let abc_rc = match stored {
            Some(rc) => rc,
            None => self.store_abc(abc_in).0,
        };
        let abc: &abc::AbcFile = &abc_rc;
        // Locate this ABC's instance whose (local) class name matches.
        let mut idx: Option<u32> = None;
        for (i, inst) in abc.instances.iter().enumerate() {
            if multiname_name(abc, inst.name).as_deref() == Some(local_name) {
                idx = Some(i as u32);
                break;
            }
        }
        let idx = match idx {
            Some(i) => i,
            None => return Ok(RootInstantiation::NotFound),
        };
        // `create_class` is idempotent per (run_epoch, idx): it returns the
        // class object `run_abc` already built, or creates it now. When the
        // document class cannot be defined (e.g. VerifyError #1121 from a
        // broken method body), Flash keeps the root timeline alive: the
        // error is reported and the timeline's scripts keep running (they
        // can emit follow-up errors such as ReferenceError #1065).
        let class_obj = match self.create_class(abc, idx, None).map_err(|e| e) {
            Ok(co) => co,
            Err(e) => {
                // The broken class definition is reported first.  Flash then
                // keeps the root timeline alive, but the document class is
                // absent, so resolving it produces the follow-up #1065.
                if let Some(t) = self.format_uncaught_error(&e) {
                    self.trace_buf.borrow_mut().push(t);
                }
                let err = self.new_error_obj(
                    "ReferenceError",
                    &format!("Error #1065: Variable {local_name} is not defined."),
                    1065,
                );
                return Err(Avm2Error::Threw { value: err, offset: 0 });
            }
        };
        // Accessing the document class initializes its defining script
        // (running top-level code) even if the class turns out not to be a
        // valid Sprite subclass.
        self.ensure_script_for_value(&Value::Object(class_obj))?;
        if require_sprite {
            let mut extends_sprite = false;
            if let Some(&ci) = self.class_idx_by_obj.get(&class_obj) {
                let mut cur = Some(ci);
                for _ in 0..MAX_PROTO_DEPTH {
                    let Some(c) = cur else { break };
                    if &*self.classes[c].name == "Sprite" {
                        extends_sprite = true;
                        break;
                    }
                    cur = self.classes[c].super_idx;
                }
            }
            if !extends_sprite {
                return Ok(RootInstantiation::NotSprite(format!(
                    "TypeError: Error #2023: Class {}$ must inherit from Sprite to link to the root.",
                    local_name
                )));
            }
        }
        self.pending_root_timeline = timeline.map(|t| t.to_vec());
        let obj = self.construct_instance(abc, class_obj, Vec::new(), 0)?;
        self.pending_root_timeline = None;
        // Frame 1 runs after the document constructor registers its frame
        // script and the frame-1 timeline children have been constructed.
        if let Value::Object(id) = obj {
            if require_sprite {
                // Construction is complete: timeline-placed roots now emit
                // their own added/addedToStage notifications before the
                // frameConstructed/frame-script phases.
                self.dispatch_bare_event(id, "Event", "added", true, false, &[])?;
                self.dispatch_bare_event(id, "Event", "addedToStage", false, false, &[])?;
            }
            if self.pending_child_root {
                self.last_loaded_root = Some(id);
            }
            if require_sprite {
                self.root_obj = Some(id);
                let root_name: Rc<str> = Rc::from(format!("root{}", 1));
                if let Some(o) = self.heap.get_mut(id) {
                    if let Some(d) = o.display.as_mut() {
                        d.root_self = true;
                        d.stage = self.stage_obj;
                        if d.name.is_none() {
                            d.name = Some(root_name);
                        }
                    }
                }
                self.attach_root_to_stage(id);
            }
            if !self.pending_child_root {
                // The document constructor may have issued a goto (SWF10
                // runs its nested frame immediately): the target frame's
                // children were placed by that sync, and a frame-1 walk
                // reconciliation would strip them again.
                let ctor_goto = self
                    .frame_info
                    .get(&id)
                    .map(|i| i.current_frame != 1)
                    .unwrap_or(false);
                if let Some(specs) = timeline {
                    if !ctor_goto {
                        let mut newly = Vec::new();
                        self.sync_timeline_children(id, specs, &mut newly, TimelineSyncPhase::All)?;
                        self.prune_timeline_objs(specs);
                    }
                }
                // End of the load-frame Construct phase: run the frame-script
                // gates and any SWF<=9 goto syncs deferred by the document
                // constructor before notifying listeners.
                self.collect_script_gates();
                self.flush_pending_goto_syncs()?;
                // Frame 1 construction phase completed: notify listeners before
                // running frame-1 scripts (Ruffle run_all_phases_avm2 order).
                self.broadcast_event_list("frameConstructed")?;
                let root_frame = self
                    .frame_info
                    .get(&id)
                    .map(|i| i.current_frame.saturating_sub(1))
                    .unwrap_or(0);
                self.run_frame_scripts(id, root_frame)?;
                self.broadcast_event_list("exitFrame")?;
            }
        }
        if require_sprite && !self.pending_child_root {
            self.fire_root_loader_events()?;
        }
        Ok(RootInstantiation::Instantiated)
    }

    fn lookup_class_timeline_id(&self, class_name: &str) -> Option<u16> {
        self.class_symbol_id_for(class_name)
    }

    /// Attach a symbol timeline to a freshly allocated instance and place
    /// its frame-1 children (before the constructor body runs).
    fn attach_symbol_timeline(&mut self, obj: ObjId, char_id: u16) -> Result<(), Avm2Error> {
        let Some(def) = self.symbol_timeline_for(char_id) else {
            return Ok(());
        };
        self.obj_timelines.insert(
            obj,
            ObjTimelineState {
                char_id,
                current_frame: 1,
                so_map: HashMap::new(),
            },
        );
        self.vm_timeline_owned.insert(obj);
        let total = def.frames.len() as i32;
        let playing = self
            .pending_playing
            .remove(&obj)
            .or_else(|| self.frame_info.get(&obj).map(|i| i.playing))
            .unwrap_or(true);
        self.frame_info.insert(
            obj,
            TimelineFrameInfo {
                current_frame: 1,
                total_frames: total,
                playing,
            },
        );
        if let Some(template) = def.frames.first().cloned() {
            let specs = self.instantiate_timeline_specs(obj, &template);
            // Place frame-1 children now (before the constructor body
            // runs), so `instanceN` allocation and `numChildren` see
            // the complete subtree; constructor bodies stay deferred
            // by the enclosing sync. Deferring the placement to
            // `super()` allocated nested instances after sibling
            // constructors had already run (construct_frame_list).
            let mut newly = Vec::new();
            let previous_hold = self.hold_timeline_ctors;
            self.hold_timeline_ctors = true;
            let result = self.sync_timeline_children(obj, &specs, &mut newly, TimelineSyncPhase::All);
            self.hold_timeline_ctors = previous_hold;
            result?;
            self.prune_timeline_objs(&specs);
            self.deferred_timeline_children.insert(obj, specs);
        }
        Ok(())
    }

    /// Clone template specs for one timeline instance, assigning fresh
    /// per-instance SObject ids (stable across frames of that instance).
    fn instantiate_timeline_specs(
        &mut self,
        obj: ObjId,
        specs: &[TimelineChildSpec],
    ) -> Vec<TimelineChildSpec> {
        let mut mapped = Vec::with_capacity(specs.len());
        for spec in specs {
            let id = if let Some(st) = self.obj_timelines.get_mut(&obj) {
                if let Some(&m) = st.so_map.get(&spec.so_id) {
                    m
                } else {
                    let m = self.next_vm_so_id;
                    self.next_vm_so_id = self.next_vm_so_id.wrapping_add(1);
                    st.so_map.insert(spec.so_id, m);
                    m
                }
            } else {
                spec.so_id
            };
            mapped.push(id);
        }
        let mut out = Vec::with_capacity(specs.len());
        for (spec, id) in specs.iter().zip(mapped) {
            let mut c = spec.clone();
            c.so_id = id;
            c.placement_uid = id as u64;
            c.children = self.instantiate_timeline_specs(obj, &spec.children);
            out.push(c);
        }
        out
    }

    /// MovieClip.gotoAndStop / gotoAndPlay for VM-timeline clips.
    fn goto_movieclip_frame(
        &mut self,
        obj: ObjId,
        frame_arg: &Value,
        play: bool,
    ) -> Result<(), Avm2Error> {
        if self.in_enter_frame_broadcast {
            self.skip_next_enter_frame.insert(obj);
        }
        let Some(st) = self.obj_timelines.get(&obj).cloned() else {
            return Ok(());
        };
        let Some(def) = self.symbol_timeline_for(st.char_id) else {
            return Ok(());
        };
        let total = def.frames.len() as i32;
        if total == 0 {
            // A zero-frame clip has nowhere to go (zero_frame_clip).
            return Ok(());
        }
        let requested: i32 = match frame_arg {
            Value::String(s) => {
                let key: &str = s;
                if let Some((idx, _)) = def.labels.iter().find(|(_, n)| n == key) {
                    *idx + 1
                } else {
                    key.trim().parse::<i32>().unwrap_or(1)
                }
            }
            Value::Undefined | Value::Null => 1,
            v => v.as_int32(),
        };
        let target = requested.max(1).min(total);
        let template = def
            .frames
            .get((target - 1) as usize)
            .cloned()
            .unwrap_or_default();
        let specs = self.instantiate_timeline_specs(obj, &template);
        let mut newly = Vec::new();
        self.sync_timeline_children(obj, &specs, &mut newly, TimelineSyncPhase::All)?;
        if let Some(st) = self.obj_timelines.get_mut(&obj) {
            st.current_frame = target;
        }
        self.frame_info.insert(
            obj,
            TimelineFrameInfo {
                current_frame: target,
                total_frames: total,
                playing: play,
            },
        );
        // Keep the Enter-phase frame view in sync with the seek so the next
        // tick's removals read the goto's frame, not a stale one.
        self.prev_frame_info.insert(
            obj,
            TimelineFrameInfo {
                current_frame: target,
                total_frames: total,
                playing: play,
            },
        );
        // Explicit goto retriggers the target frame's script and the frame-1
        // scripts of children placed on that frame.
        if let Some(o) = self.heap.get_mut(obj) {
            o.ran_frames.retain(|&f| f != target - 1);
        }
        self.run_own_frame_scripts(obj, target - 1)?;
        for kid in newly {
            self.run_frame_scripts(kid, 0)?;
        }
        Ok(())
    }

    /// Collect the SObject ids present in a timeline spec tree.
    fn timeline_spec_ids(specs: &[TimelineChildSpec], out: &mut Vec<usize>) {
        for s in specs {
            out.push(s.so_id);
            Self::timeline_spec_ids(&s.children, out);
        }
    }

    fn prune_timeline_objs(&mut self, _specs: &[TimelineChildSpec]) {
        // Timeline objects are kept alive and mapped by SObject id even after
        // the timeline removes them, so that a symbol re-added on a later
        // frame revives the same AVM2 object (Flash identity semantics).
    }

    /// DisplayList SObject index backing an AVM2 timeline object, if any.
    pub fn timeline_so_id(&self, obj: ObjId) -> Option<usize> {
        self.timeline_so_of.get(&obj).copied()
    }

    /// The AVM2 document-class root object, if instantiated.
    pub fn root_object(&self) -> Option<ObjId> {
        self.root_obj
    }

    pub fn set_root_total_frames(&mut self, n: i32) {
        if n > 0 {
            self.root_total_frames = n;
        }
    }

    /// Install DefineSceneAndFrameLabelData metadata for the root timeline
    /// (0-based scene starts, 0-based label frames).
    pub fn set_root_timeline_meta(
        &mut self,
        scenes: Vec<(i32, String)>,
        labels: Vec<(i32, String)>,
    ) {
        self.root_scenes = scenes;
        self.root_labels = labels;
    }

    /// Install the root timeline's per-frame spec templates (built from the
    /// root tag stream like symbol timelines).
    /// If the root clip's next enterFrame is suppressed, return the
    /// frame it should hold (1-based) so the Player can rewind the
    /// DisplayList thread to match before frame info is mirrored.
    pub fn root_skip_hold_frame(&self) -> Option<i32> {
        let obj = self.root_obj?;
        if !self.skip_next_enter_frame.contains(&obj) {
            return None;
        }
        // goto_timeline_now sets frame_info to the target frame; the
        // outer tick's prev_frame_info snapshot predates the goto.
        self.frame_info.get(&obj).map(|i| i.current_frame)
    }

    pub fn set_root_timeline_def(&mut self, def: Rc<SymbolTimelineDef>) {
        self.root_timeline_def = Some(def);
    }

    /// Dispatch a gotoAndStop/gotoAndPlay request: queued when the target's
    /// own frame script is executing (Flash queues only in that case),
    /// synchronous otherwise.
    pub fn goto_request(
        &mut self,
        id: ObjId,
        frame_arg: Value,
        scene_arg: Option<Value>,
        play: bool,
    ) -> Result<(), Avm2Error> {
        if let Some(err) = self.invalid_goto_label_error(id, &frame_arg, scene_arg.as_ref()) {
            return Err(err);
        }
        if self.executing_frame_script == Some(id) || frame_script_stack_contains(id) {
            // A queued goto overwrites any earlier queued goto for the object.
            self.queued_gotos.retain(|(o, ..)| *o != id);
            self.queued_gotos.push((id, frame_arg, scene_arg, play, None));
            return Ok(());
        }
        self.run_goto_now(id, &frame_arg, scene_arg.as_ref(), play)
    }

    /// Dispatch a nextFrame/prevFrame/nextScene/prevScene request (an
    /// absolute 0-based frame): queued when the target's own frame script is
    /// executing (Ruffle `goto_frame`), synchronous otherwise.
    pub fn goto_request_abs(
        &mut self,
        id: ObjId,
        frame0: i32,
        play: bool,
    ) -> Result<(), Avm2Error> {
        if self.executing_frame_script == Some(id) || frame_script_stack_contains(id) {
            self.queued_gotos.retain(|(o, ..)| *o != id);
            self
                .queued_gotos
                .push((id, Value::Undefined, None, play, Some(frame0)));
            return Ok(());
        }
        self.run_goto_abs_now(id, frame0, play)
    }

    /// Validate a frame label before a goto is queued or executed.  Ruffle
    /// reports #2109 for unknown labels from SWF 11 onward; older movies keep
    /// the historical silent jump to frame 1.
    fn invalid_goto_label_error(
        &mut self,
        id: ObjId,
        frame_arg: &Value,
        scene_arg: Option<&Value>,
    ) -> Option<Avm2Error> {
        if self.swf_version < 11 {
            return None;
        }
        let Value::String(label) = frame_arg else {
            return None;
        };
        let trimmed = label.trim();
        let digits = trimmed
            .strip_prefix('-')
            .or_else(|| trimmed.strip_prefix('+'))
            .unwrap_or(trimmed);
        if !digits.is_empty() && digits.bytes().all(|b| b.is_ascii_digit()) {
            return None;
        }
        let def = self.timeline_def_for(id)?;
        let total = def.frames.len() as i32;
        let label_frame = def
            .labels
            .iter()
            .find(|(_, name)| name.as_str() == &**label)
            .map(|(frame, _)| *frame + 1);
        let scene_name = match scene_arg {
            Some(Value::String(name)) => Some(&**name),
            _ => None,
        };
        let scene_ok = if let Some(scene) = scene_name {
            let Some((start, _)) = def.scenes.iter().find(|(_, name)| name == scene) else {
                return Some(self.goto_label_error(label, scene));
            };
            let end = def
                .scenes
                .iter()
                .filter(|(frame, _)| *frame > *start)
                .map(|(frame, _)| *frame)
                .next()
                .unwrap_or(total);
            label_frame.map(|frame| frame > *start && frame <= end).unwrap_or(false)
        } else {
            true
        };
        if label_frame.is_some() && scene_ok {
            return None;
        }
        Some(self.goto_label_error(label, scene_name.unwrap_or(label)))
    }

    fn goto_label_error(&mut self, label: &str, scene: &str) -> Avm2Error {
        let msg = format!("Error #2109: Frame label {label} not found in scene {scene}.");
        Avm2Error::Threw {
            value: self.new_error_obj("ArgumentError", &msg, 2109),
            offset: 0,
        }
    }

    fn run_goto_now(
        &mut self,
        id: ObjId,
        frame_arg: &Value,
        scene_arg: Option<&Value>,
        play: bool,
    ) -> Result<(), Avm2Error> {
        if let Some(err) = self.invalid_goto_label_error(id, frame_arg, scene_arg) {
            return Err(err);
        }
        match self.resolve_timeline_goto(id, frame_arg, scene_arg) {
            Some(frame0) => {
                // Queue the display seek BEFORE running the nested frame:
                // a chained goto inside the nested frame then queues after
                // it, so the flush applies seeks in logical order. Pushing
                // after the nested run enqueue LIFO and the display ends up
                // on the first goto's frame (gotoandstop load chains).
                self.timeline_cmds.push(TimelineCmd::Seek(id, frame0, play));
                self.goto_timeline_now(id, frame0, play)?;
            }
            None => {
                // No timeline definition to drive the nested frame inside the
                // VM; fall back to the Player-side path (display seek + the
                // nested frame at flush).
                self.timeline_cmds.retain(|c| {
                    !matches!(c, TimelineCmd::Goto(o, ..) | TimelineCmd::GotoAbs(o, ..) if *o == id)
                });
                self.timeline_cmds.push(TimelineCmd::Goto(
                    id,
                    frame_arg.clone(),
                    scene_arg.cloned(),
                    play,
                ));
            }
        }
        Ok(())
    }

    /// Run a goto to an absolute 0-based frame (nextFrame/prevFrame/
    /// nextScene/prevScene), synchronously when the timeline definition is
    /// available and through the Player otherwise.
    fn run_goto_abs_now(&mut self, id: ObjId, frame0: i32, play: bool) -> Result<(), Avm2Error> {
        if self.timeline_def_for(id).is_some() {
            // Same ordering rule as run_goto_now: queue the seek first.
            self.timeline_cmds.push(TimelineCmd::Seek(id, frame0, play));
            self.goto_timeline_now(id, frame0, play)?;
        } else {
            self.timeline_cmds.retain(|c| {
                !matches!(c, TimelineCmd::Goto(o, ..) | TimelineCmd::GotoAbs(o, ..) if *o == id)
            });
            self.timeline_cmds.push(TimelineCmd::GotoAbs(id, frame0, play));
        }
        Ok(())
    }

    /// The per-frame spec template source for a timeline object: the root
    /// timeline definition, or the symbol definition behind its character id.
    fn timeline_def_for(&self, obj: ObjId) -> Option<Rc<SymbolTimelineDef>> {
        if Some(obj) == self.root_obj {
            if let Some(def) = &self.root_timeline_def {
                return Some(Rc::clone(def));
            }
        }
        let char_id = self
            .timeline_char_of
            .get(&obj)
            .copied()
            .flatten()
            .or_else(|| self.obj_timelines.get(&obj).map(|t| t.char_id))?;
        self.symbol_timeline_for(char_id)
    }

    /// Ensure per-instance timeline bookkeeping exists for `obj` so gotos can
    /// map template so_ids onto this instance's objects.
    fn ensure_timeline_state(&mut self, obj: ObjId, char_id: Option<u16>) {
        if !self.obj_timelines.contains_key(&obj) {
            self.obj_timelines.insert(
                obj,
                ObjTimelineState {
                    char_id: char_id.unwrap_or(0),
                    current_frame: 1,
                    so_map: HashMap::new(),
                },
            );
        }
    }

    /// Resolve a gotoAndStop/gotoAndPlay frame argument (number or label,
    /// with optional scene) to a 0-based frame index on `obj`'s timeline,
    /// mirroring Ruffle `goto_frame`: integral numbers and strict-integer
    /// strings are scene-relative, anything else is a frame label.
    pub fn resolve_timeline_goto(
        &self,
        obj: ObjId,
        arg: &Value,
        scene_arg: Option<&Value>,
    ) -> Option<i32> {
        let def = self.timeline_def_for(obj)?;
        let total = def.frames.len() as i32;
        if total == 0 {
            // A zero-frame clip has nowhere to go (zero_frame_clip).
            return None;
        }
        // Labels map to 1-based goto targets (Ruffle frame_labels_map).
        let labels: Vec<(i32, String)> =
            def.labels.iter().map(|(f, n)| (*f + 1, n.clone())).collect();
        let cur = self
            .frame_info
            .get(&obj)
            .map(|i| i.current_frame.saturating_sub(1))
            .unwrap_or(0)
            .clamp(0, total - 1);
        let scene_start = match scene_arg {
            Some(v) => {
                let name = match v {
                    Value::String(s) => s.to_string(),
                    _ => String::new(),
                };
                def.scenes.iter().find(|(_, n)| *n == name).map(|(f, _)| *f)
            }
            None => def
                .scenes
                .iter()
                .filter(|(f, _)| *f <= cur)
                .map(|(f, _)| *f)
                .next_back(),
        }
        .unwrap_or(0);
        let requested: i32 = match arg {
            Value::Number(n) if n.fract() == 0.0 && n.abs() < 2147483648.0 => {
                (*n as i32).saturating_add(scene_start)
            }
            other => {
                let s = match other {
                    Value::String(s) => s.to_string(),
                    Value::Number(n) => format!("{n}"),
                    Value::Bool(b) => b.to_string(),
                    _ => String::new(),
                };
                let strict_int = {
                    let t = s.trim();
                    let t = t
                        .strip_prefix('-')
                        .or_else(|| t.strip_prefix('+'))
                        .unwrap_or(t);
                    !t.is_empty() && t.bytes().all(|b| b.is_ascii_digit())
                };
                if strict_int {
                    s.trim()
                        .parse::<i32>()
                        .unwrap_or(1)
                        .saturating_add(scene_start)
                } else {
                    match labels.iter().find(|(_, n)| *n == s) {
                        Some((f, _)) => *f,
                        None => 0,
                    }
                }
            }
        };
        Some(
            requested
                .saturating_sub(1)
                .max(0)
                .min(total.saturating_sub(1)),
        )
    }

    /// Run a goto's nested frame synchronously in the VM (Ruffle
    /// `run_inner_goto_frame`): reconcile the target frame's children,
    /// replay its frame script, then run the nested frame's
    /// frameConstructed / frame scripts / exitFrame phases. The DisplayList
    /// seek is queued for the Player (`TimelineCmd::Seek`), which only
    /// updates rendering state.
    pub fn goto_timeline_now(&mut self, obj: ObjId, frame0: i32, play: bool) -> Result<(), Avm2Error> {
        // The display-side seek issued below rebuilds snapshot uids; the next
        // walk sync must relink instead of re-placing.
        mark_timeline_seek_pending(obj);
        // A goto issued during an enterFrame handler runs the target
        // frame's lifecycle in the nested frame below; suppress the
        // next tick's enterFrame broadcast.
        if self.in_enter_frame_broadcast {
            self.skip_next_enter_frame.insert(obj);
        }
        let Some(def) = self.timeline_def_for(obj) else {
            return Ok(());
        };
        let total = def.frames.len() as i32;
        if total == 0 {
            // A zero-frame clip has nowhere to go (zero_frame_clip).
            return Ok(());
        }
        let frame0 = frame0.max(0).min(total - 1);
        let old_cur = self
            .frame_info
            .get(&obj)
            .map(|i| i.current_frame.saturating_sub(1))
            .unwrap_or(0);
        // AVM2 same-frame gotos are no-ops for the timeline: they only
        // update stop/play and run the nested frame, without replaying
        // placements or frame scripts (Ruffle goto_frame_now -> no_op_goto;
        // issue_8630).
        let same_frame = frame0 == old_cur;
        if Some(obj) == self.root_obj && frame0 > 0 {
            // A root goto passes through the intervening frames' tags:
            // process their deferred DoABC/SymbolClass eager tags in order
            // (Ruffle decodes tags while seeking; each frame runs once).
            if frame0 >= old_cur {
                for f in (old_cur + 1)..=frame0 {
                    self.run_frame_eager_tags(f)?;
                }
            } else {
                self.run_frame_eager_tags(frame0)?;
            }
        }
        let char_id = self.timeline_char_of.get(&obj).copied().flatten();
        self.ensure_timeline_state(obj, char_id);
        // Rewind view: removed events of the reconciliation below observe
        // the playhead Ruffle reaches first — rewinds pass through frame 1,
        // forward gotos still read the source frame
        // (constructframegoto line 67: goto(3) from 1 reads 1;
        // line 33: goto(1) from 3 reads 1).
        if !same_frame {
            set_rewind_view(obj, (old_cur + 1).min(frame0 + 1));
        }
        // Move the playhead first: a nested goto issued from an event handler
        // during the placement events below must not be clobbered when this
        // frame resumes (goto_in_constructframe).
        let info = self.frame_info.entry(obj).or_insert(TimelineFrameInfo {
            current_frame: frame0 + 1,
            total_frames: total,
            playing: play,
        });
        info.current_frame = frame0 + 1;
        info.playing = play;
        let tf = info.total_frames;
        self.prev_frame_info.insert(
            obj,
            TimelineFrameInfo {
                current_frame: frame0 + 1,
                total_frames: tf,
                playing: play,
            },
        );
        if let Some(st) = self.obj_timelines.get_mut(&obj) {
            st.current_frame = frame0 + 1;
        }
        // SWF<=9: a goto runs no nested frame (Ruffle `run_inner_goto_frame`
        // returns immediately, only queueing the target's frame script). The
        // display seek and child reconciliation still happen; without this
        // early return, a goto issued from a frameConstructed handler
        // re-enters the same broadcast and recurses forever
        // (swf_9_goto_in_construct_frame). The child sync is deferred to the
        // next Construct phase: Ruffle places the children immediately but
        // only constructs their AVM2 side in the next `construct_frame`
        // pass, so `kid` reads back null until then.
        if self.swf_version <= 9 {
            clear_rewind_view();
            if !same_frame {
                self.pending_goto_syncs.retain(|(o, ..)| *o != obj);
                self.pending_goto_syncs.push((obj, frame0, old_cur));
            }
            // The target frame's script runs at the next frame's script
            // phase (Ruffle queues it instead of running it now).
            if frame0 != old_cur {
                self.replay_frame_script(obj, frame0);
            }
            return Ok(());
        }
        if frame0 != old_cur {
            // A goto replays the target frame's script.
            self.replay_frame_script(obj, frame0);
        }
        if !same_frame {
            let specs = self.instantiate_timeline_specs(obj, &def.frames[frame0 as usize]);
            let mut newly = Vec::new();
            let prev_goto = in_goto_sync();
            let prev_rewind = in_rewind_sync();
            let previous_defer_fields = self.defer_timeline_parent_fields;
            self.defer_timeline_parent_fields |= self.specs_have_movie_button(&specs);
            set_goto_sync(true);
            set_rewind_sync(frame0 < old_cur);
            let sync_res = self.sync_timeline_children(obj, &specs, &mut newly, TimelineSyncPhase::All);
            self.defer_timeline_parent_fields = previous_defer_fields;
            set_goto_sync(prev_goto);
            set_rewind_sync(prev_rewind);
            sync_res?;
            self.prune_timeline_objs(&specs);
        }
        clear_rewind_view();
        // The nested frame's phases run for the whole stage (Ruffle).
        self.broadcast_event_list("frameConstructed")?;
        if let Some(root) = self.root_obj {
            self.run_subtree_frame_scripts(root)?;
        }
        self.broadcast_event_list("exitFrame")?;
        Ok(())
    }

    /// Ruffle `check_has_pending_script`: at the Construct phase each clip
    /// records whether its construct-check frame has a frame script. The
    /// FrameScripts phase only runs gated clips, so a goto issued after the
    /// check (during the construct pass or a later handler) cannot pull its
    /// target frame's script into the same tick.
    pub fn collect_script_gates(&mut self) {
        self.script_gate.clear();
        let ids: Vec<ObjId> = self
            .heap
            .ids()
            .filter(|id| {
                self.heap
                    .get(*id)
                    .map(|o| !o.frame_scripts.is_empty())
                    .unwrap_or(false)
            })
            .collect();
        for id in ids {
            self.script_gate.insert(id, self.clip_script_gate(id));
        }
    }

    /// Whether `id`'s construct-check frame has a frame script.
    fn clip_script_gate(&self, id: ObjId) -> bool {
        let idx = self
            .frame_info
            .get(&id)
            .map(|i| i.current_frame.saturating_sub(1))
            .unwrap_or(0);
        self.heap
            .get(id)
            .map(|o| o.frame_scripts.iter().any(|(f, _)| *f == idx))
            .unwrap_or(false)
    }

    /// Run one deferred SWF<=9 goto child sync now (the placed children are
    /// created and their constructors run, mirroring Ruffle's
    /// `construct_frame` after a queued goto).
    fn flush_pending_goto_sync_for(&mut self, obj: ObjId) -> Result<(), Avm2Error> {
        let Some(pos) = self
            .pending_goto_syncs
            .iter()
            .position(|(o, ..)| *o == obj)
        else {
            return Ok(());
        };
        let (_, frame0, old_cur) = self.pending_goto_syncs.remove(pos);
        self.run_pending_goto_sync(obj, frame0, old_cur)
    }

    /// Construct the children placed by deferred SWF<=9 gotos (Ruffle runs
    /// no nested frame; the next Construct phase constructs them). Called
    /// at the start of the Construct phase, before the frame's placements.
    pub fn flush_pending_goto_syncs(&mut self) -> Result<(), Avm2Error> {
        let entries = std::mem::take(&mut self.pending_goto_syncs);
        for (obj, frame0, old_cur) in entries {
            self.run_pending_goto_sync(obj, frame0, old_cur)?;
        }
        Ok(())
    }

    /// Display-order position of a timeline clip (parent object id, depth),
    /// the same key `construct_vm_timeline_children` sorts by.
    fn clip_position_key(&self, obj: ObjId) -> (u32, i32) {
        self.heap
            .display_object(obj)
            .map(|d| (d.parent.map(|p| p.0).unwrap_or(u32::MAX), d.depth))
            .unwrap_or((u32::MAX, i32::MAX))
    }

    /// Mid-pass SWF<=9 goto syncs run at their display position: a child
    /// placed behind the construct walk's current position waits for the
    /// next tick (Ruffle's `construct_frame` walk only constructs children
    /// it has not passed yet).
    pub fn flush_pending_goto_syncs_after(&mut self, key: (u32, i32)) -> Result<(), Avm2Error> {
        for _ in 0..32 {
            let Some(pos) = self
                .pending_goto_syncs
                .iter()
                .position(|(o, ..)| self.clip_position_key(*o) > key)
            else {
                return Ok(());
            };
            let (obj, frame0, old_cur) = self.pending_goto_syncs.remove(pos);
            self.run_pending_goto_sync(obj, frame0, old_cur)?;
        }
        Ok(())
    }

    fn run_pending_goto_sync(
        &mut self,
        obj: ObjId,
        frame0: i32,
        old_cur: i32,
    ) -> Result<(), Avm2Error> {
        let template = self
            .timeline_def_for(obj)
            .and_then(|def| def.frames.get(frame0 as usize).cloned())
            .unwrap_or_default();
        let specs = self.instantiate_timeline_specs(obj, &template);
        let mut newly = Vec::new();
        let prev_goto = in_goto_sync();
        let prev_rewind = in_rewind_sync();
        let previous_defer_fields = self.defer_timeline_parent_fields;
        self.defer_timeline_parent_fields |= self.specs_have_movie_button(&specs);
        set_goto_sync(true);
        set_rewind_sync(frame0 < old_cur);
        // Removals of the goto observe the pre-goto playhead (Ruffle
        // `run_goto` removals run before the frame counter settles).
        set_rewind_view(obj, (old_cur + 1).min(frame0 + 1));
        let sync_res =
            self.sync_timeline_children(obj, &specs, &mut newly, TimelineSyncPhase::All);
        self.defer_timeline_parent_fields = previous_defer_fields;
        set_goto_sync(prev_goto);
        set_rewind_sync(prev_rewind);
        sync_res?;
        clear_rewind_view();
        self.prune_timeline_objs(&specs);
        // Ruffle's `construct_frame` walk ends with the clip's own
        // `check_has_pending_script`, evaluated after its children were
        // constructed (a goto may have moved it to a script-bearing frame).
        let gate = self.clip_script_gate(obj);
        self.script_gate.insert(obj, gate);
        Ok(())
    }

    /// Scene metadata for a timeline object: (scene starts with names
    /// (0-based), labels (0-based absolute frames), total frames).
    fn timeline_scene_meta(&self, id: ObjId) -> (Vec<(i32, String)>, Vec<(i32, String)>, i32) {
        // The main root's scene/label metadata comes from the root tags, even
        // when the document class is linked to a symbol timeline.
        if Some(id) == self.root_obj {
            let total = self
                .frame_info
                .get(&id)
                .map(|i| i.total_frames)
                .unwrap_or(self.root_total_frames)
                .max(1);
            return (self.root_scenes.clone(), self.root_labels.clone(), total);
        }
        let char_id = self
            .timeline_char_of
            .get(&id)
            .copied()
            .flatten()
            .or_else(|| self.obj_timelines.get(&id).map(|t| t.char_id));
        if let Some(def) = char_id.and_then(|cid| self.symbol_timeline_for(cid)) {
            return (
                def.scenes.clone(),
                def.labels.clone(),
                def.frames.len() as i32,
            );
        }
        let total = self
            .frame_info
            .get(&id)
            .map(|i| i.total_frames)
            .unwrap_or(1)
            .max(1);
        (Vec::new(), Vec::new(), total)
    }

    /// Scene descriptors for `flash.display.Scene` construction:
    /// (name, numFrames, labels as (scene-local 1-based frame, name)).
    /// Clips without scene data expose one implicit scene covering the whole
    /// timeline (Flash `MovieClip.scenes`).
    fn scene_descriptors(&self, id: ObjId) -> Vec<(String, i32, Vec<(i32, String)>)> {
        let (scenes, labels, total) = self.timeline_scene_meta(id);
        if scenes.is_empty() {
            let local = labels.iter().map(|(f, n)| (*f + 1, n.clone())).collect();
            return vec![(String::new(), total, local)];
        }
        let mut out = Vec::new();
        for (i, (start, name)) in scenes.iter().enumerate() {
            let end = scenes.get(i + 1).map(|(f, _)| *f).unwrap_or(total);
            let length = (end - *start).max(1);
            let local: Vec<(i32, String)> = labels
                .iter()
                .filter(|(f, _)| *f >= *start && *f < end)
                .map(|(f, n)| (f - start + 1, n.clone()))
                .collect();
            out.push((name.clone(), length, local));
        }
        out
    }

    /// Index of the scene containing the current frame (0 when unknown).
    fn current_scene_index(&self, id: ObjId) -> usize {
        let (scenes, _, total) = self.timeline_scene_meta(id);
        let cur = self
            .frame_info
            .get(&id)
            .map(|i| i.current_frame.saturating_sub(1))
            .unwrap_or(0)
            .clamp(0, total - 1);
        let mut best = 0usize;
        for (i, (start, _)) in scenes.iter().enumerate() {
            if *start <= cur {
                best = i;
            }
        }
        best
    }

    /// A `flash.display.FrameLabel` instance ({name, frame}).
    fn make_frame_label_obj(&mut self, name: &str, frame: i32) -> Value {
        let proto = self.class_proto_obj("FrameLabel");
        let id = self.heap.allocate(ScriptObject {
            prototype: proto,
            ..Default::default()
        });
        self.heap
            .set_prop(id, Rc::from("name"), Value::String(Rc::from(name)));
        self.heap
            .set_prop(id, Rc::from("frame"), Value::Number(f64::from(frame)));
        Value::Object(id)
    }

    /// A `flash.display.Scene` instance ({name, labels, numFrames}).
    fn make_scene_obj(&mut self, name: &str, labels: Vec<Value>, num_frames: i32) -> Value {
        let proto = self.class_proto_obj("Scene");
        let id = self.heap.allocate(ScriptObject {
            prototype: proto,
            ..Default::default()
        });
        self.heap
            .set_prop(id, Rc::from("name"), Value::String(Rc::from(name)));
        let arr = self.new_array_with(labels, None);
        self.heap.set_prop(id, Rc::from("labels"), arr);
        self.heap.set_prop(
            id,
            Rc::from("numFrames"),
            Value::Number(f64::from(num_frames)),
        );
        Value::Object(id)
    }

    pub fn set_timeline_frame_info(&mut self, obj: ObjId, info: TimelineFrameInfo) {
        self.frame_info.insert(obj, info);
    }

    /// All AVM2 timeline objects mapped to DisplayList SObject indices.
    pub fn timeline_object_pairs(&self) -> Vec<(ObjId, usize)> {
        self.timeline_so_of.iter().map(|(o, so)| (*o, *so)).collect()
    }

    /// Whether the VM drives this clip's timeline from symbol templates
    /// (its DisplayList thread is a rendering shadow only).
    pub fn vm_timeline_owned(&self, obj: ObjId) -> bool {
        self.vm_timeline_owned.contains(&obj)
    }
    pub fn timeline_obj_for_so(&self, so: usize) -> Option<ObjId> {
        self.timeline_objs.get(&so).copied()
    }

    /// Mark a timeline object playing/stopped from the Player side.
    pub fn set_timeline_playing(&mut self, obj: ObjId, playing: bool) {
        if let Some(info) = self.frame_info.get_mut(&obj) {
            info.playing = playing;
        } else {
            // Constructor-time stop()/play() before the VM timeline
            // attaches; remember it for attach_symbol_timeline.
            self.pending_playing.insert(obj, playing);
        }
    }

    /// Reconcile a container's timeline child objects with the DisplayList's
    /// current frame tree: reuse existing AVM2 objects by SObject id, create
    /// new ones (pushing them into `newly`), recurse, preserve children added
    /// from ActionScript, and refresh compiler-generated instance-name slots.
    ///
    /// The frame tick splits this into two phases (Ruffle Enter/Construct):
    /// removals and their `removed` events run before the enterFrame
    /// broadcast, placements and their `added` events run after it.
    /// Resolve a timeline spec to the existing AVM2 child it reuses (strict
    /// SObject-id mapping first, then depth/character/name candidates).
    /// Read-only: safe to run as a pre-pass so removals can be dispatched
    /// before placements (Ruffle rewinds a goto before placing).
    fn resolve_timeline_spec(
        &self,
        parent: ObjId,
        spec: &TimelineChildSpec,
        old: &[ObjId],
        old_render: &[ObjId],
        old_depth_list: &std::collections::BTreeMap<i32, ObjId>,
        new_kids: &[ObjId],
    ) -> Option<ObjId> {
        let live_contains = self
            .timeline_children_of
            .get(&parent)
            .map(|l| {
                self.timeline_objs
                    .get(&spec.so_id)
                    .is_some_and(|id| l.contains(id))
            })
            .unwrap_or(false);
        let strict = self.timeline_objs.get(&spec.so_id).copied().filter(|id| {
            ((old.contains(id) && old_render.contains(id)) || live_contains)
                && self.display_parent_of(*id) == Some(parent)
                && (old_depth_list.get(&spec.depth) == Some(id)
                    || self
                        .timeline_depth_lists
                        .get(&parent)
                        .and_then(|m| m.get(&spec.depth))
                        == Some(id))
                && self.timeline_uid_of.get(id) == Some(&spec.placement_uid)
                // Forward advances replace a depth's character in place
                // (Ruffle `Replace`); rewinds remove and re-create when
                // the character differs (Ruffle `survives_rewind`).
                && (!in_rewind_sync()
                    || self.timeline_char_of.get(id).copied().unwrap_or(None)
                        == spec.character_id)
        });
        strict.or_else(|| {
            let mut candidates: Vec<ObjId> = self
                .timeline_children_of
                .get(&parent)
                .cloned()
                .unwrap_or_default();
            for &id in self.timeline_uid_of.keys() {
                if !candidates.contains(&id) && self.display_parent_of(id) == Some(parent) {
                    candidates.push(id);
                }
            }
            for &id in old_render {
                if !candidates.contains(&id) {
                    candidates.push(id);
                }
            }
            candidates.into_iter().find(|&id| {
                let ok = !new_kids.contains(&id)
                    // A child taken over by addChild is no longer a
                    // timeline child: re-placement must create a fresh
                    // instance instead of reusing it (timelinepull).
                    && !self
                        .heap
                        .display_object(id)
                        .map(|d| d.script_owned)
                        .unwrap_or(false)
                    && self.display_parent_of(id) == Some(parent)
                    && match self.timeline_uid_of.get(&id) {
                        // Placement identity is (depth, character, name);
                        // the generation uid churns whenever the
                        // DisplayList rebuilds a slot (seek/walk), so it
                        // must not veto an otherwise identical placement.
                        Some(u) => {
                            *u == spec.placement_uid
                                || (*u >= (1u64 << 30)) != (spec.placement_uid >= (1u64 << 30))
                                || timeline_seek_pending(parent)
                                || (spec.character_id.is_some()
                                    && self.timeline_char_of.get(&id).copied().flatten()
                                        == spec.character_id)
                        }
                        None => true,
                    }
                    && self.heap.display_object(id)
                        .map(|d| d.depth)
                        == Some(spec.depth)
                    // Forward passes allow a depth's character to change in
                    // place (Ruffle `Replace` keeps the object identity);
                    // rewinds must match (`survives_rewind`). A `Place`
                    // after a RemoveObject keeps its object fresh through
                    // the re-applied placement payload (text/transform).
                    && (!in_rewind_sync()
                        || self.timeline_char_of.get(&id).copied().unwrap_or(None)
                            == spec.character_id);
                ok && match &spec.name {
                        Some(n) => self.heap.display_object(id)
                            .and_then(|d| d.name.clone())
                            .map(|nm| &*nm == n.as_str())
                            .unwrap_or(false),
                        None => true,
                    }
            })
        })
    }

    /// Reserve timeline placements without constructing their AVM2 objects.
    /// `ConstructSuper` later calls `construct_deferred_timeline_children`.
    fn defer_timeline_children(&mut self, id: ObjId, specs: &[TimelineChildSpec]) {
        if specs.is_empty() {
            return;
        }
        if let Some(display) = self.heap.display_object_mut(id) {
            display.pending_placements = specs.len() as u32;
        }
        self.deferred_timeline_children
            .insert(id, specs.to_vec());
    }

    fn timeline_button_has_movie_state(&self, spec: &TimelineChildSpec) -> bool {
        let Some(char_id) = spec.character_id else {
            return false;
        };
        let Some(bytes) = self.root_loader_bytes.as_deref() else {
            return false;
        };
        let Ok(swf) = crate::swf::parse_swf(bytes) else {
            return false;
        };
        let Some(character) = swf.dictionary.get(&char_id) else {
            return false;
        };
        let crate::swf::Character::Button(button) = &**character else {
            return false;
        };
        button.records.iter().any(|record| {
            (record.up || record.over || record.down || record.hit_test)
                && swf
                    .dictionary
                    .get(&record.char_id)
                    .map(|child| matches!(&**child, crate::swf::Character::Sprite(_)))
                    .unwrap_or(false)
        })
    }

    fn specs_have_movie_button(&self, specs: &[TimelineChildSpec]) -> bool {
        specs.iter().any(|spec| {
            (spec.kind == TimelineChildKind::Button && self.timeline_button_has_movie_state(spec))
                || self.specs_have_movie_button(&spec.children)
                || spec
                    .character_id
                    .and_then(|cid| self.symbol_timeline_for(cid))
                    .map(|def| {
                        def.frames
                            .iter()
                            .any(|frame| self.specs_have_movie_button(frame))
                    })
                    .unwrap_or(false)
        })
    }

    fn run_nested_button_frame_phase(&mut self, expose: Option<ObjId>) -> Result<(), Avm2Error> {
        self.broadcast_event_list("frameConstructed")?;
        if let Some(child) = expose {
            // The first movie-clip button is exposed after frameConstructed
            // and before the root frame scripts, but not during the event.
            self.assign_pending_timeline_parent_field(child);
        }
        if let Some(root) = self.root_obj {
            self.run_subtree_frame_scripts(root)?;
        }
        self.broadcast_event_list("exitFrame")
    }

    fn construct_nested_button_children(
        &mut self,
        parent: ObjId,
        specs: &[TimelineChildSpec],
    ) -> Result<(), Avm2Error> {
        let already_placed = self
            .timeline_children_of
            .get(&parent)
            .map(|children| !children.is_empty())
            .unwrap_or(false);
        if !already_placed {
            let previous_hold = self.hold_timeline_ctors;
            self.hold_timeline_ctors = true;
            let result = self.sync_timeline_children(
                parent,
                specs,
                &mut Vec::new(),
                TimelineSyncPhase::All,
            );
            self.hold_timeline_ctors = previous_hold;
            result?;
        }
        let direct: Vec<(TimelineChildSpec, ObjId)> = specs
            .iter()
            .filter_map(|spec| {
                let child = self.timeline_objs.get(&spec.so_id).copied().or_else(|| {
                    self.timeline_depth_lists
                        .get(&parent)
                        .and_then(|depths| depths.get(&spec.depth))
                        .copied()
                })?;
                Some((spec.clone(), child))
            })
            .collect();
        // Non-button children finish before the first nested frame phase.
        for (spec, child) in &direct {
            if spec.kind != TimelineChildKind::Button {
                self.flush_deferred_timeline_ctor(*child)?;
            }
        }
        let mut exposed_movie_button = false;
        for (spec, child) in direct
            .iter()
            .filter(|(spec, _)| spec.kind == TimelineChildKind::Button)
        {
            if self.timeline_button_has_movie_state(spec) {
                self.run_nested_button_frame_phase(if exposed_movie_button {
                    None
                } else {
                    Some(*child)
                })?;
                exposed_movie_button = true;
            }
            self.flush_deferred_timeline_ctor(*child)?;
            self.assign_pending_timeline_parent_field(*child);
        }
        // Drain root siblings and any remaining non-button constructors only
        // after all button nested phases. This is what makes mainSideChild
        // undefined before super() but visible immediately after it.
        self.flush_deferred_timeline_ctors_from(0)?;
        for (_, child) in &direct {
            if let Some(display) = self.heap.display_object_mut(*child) {
                display.avm2_constructed = true;
            }
        }
        let pending_children: Vec<ObjId> = self
            .pending_timeline_parent_fields
            .iter()
            .map(|(_, _, child)| *child)
            .collect();
        for child in pending_children {
            self.assign_pending_timeline_parent_field(child);
        }
        let events = std::mem::take(&mut self.deferred_added_events);
        for (_, p, c) in events {
            self.dispatch_added_display_stored(p, c, false)?;
        }
        Ok(())
    }

    fn construct_deferred_timeline_children(&mut self, id: ObjId) -> Result<(), Avm2Error> {
        let Some(specs) = self.deferred_timeline_children.get(&id).cloned() else {
            return Ok(());
        };
        if in_goto_sync() && self.specs_have_movie_button(&specs) {
            let result = self.construct_nested_button_children(id, &specs);
            self.deferred_timeline_children.remove(&id);
            result?;
            self.prune_timeline_objs(&specs);
            return Ok(());
        }
        // Let sync_timeline_children own the pending-placement count from
        // this point onward; otherwise its saved value would be restored
        // after all children have been linked.
        if let Some(display) = self.heap.display_object_mut(id) {
            display.pending_placements = 0;
        }
        let mut newly = Vec::new();
        let result = self.sync_timeline_children(id, &specs, &mut newly, TimelineSyncPhase::All);
        self.deferred_timeline_children.remove(&id);
        result?;
        // Children queued by the attach-time placement run now, during
        // `super()` (Ruffle `constructChildren`): their `added` events
        // bubble through `id` before its constructor body continues.
        // The sync above found them already placed, so its post-loop
        // flush (base recorded at entry) skipped them.
        let mut spec_children: Vec<ObjId> = Vec::new();
        for spec in &specs {
            let child = self.timeline_objs.get(&spec.so_id).copied().or_else(|| {
                self.timeline_depth_lists
                    .get(&id)
                    .and_then(|depths| depths.get(&spec.depth))
                    .copied()
            });
            if let Some(child) = child {
                spec_children.push(child);
            }
        }
        for child in &spec_children {
            if let Some(index) = self
                .deferred_timeline_ctors
                .iter()
                .position(|d| d.inst == *child)
            {
                self.run_one_deferred_timeline_ctor(index)?;
            }
        }
        for child in &spec_children {
            if !self
                .deferred_timeline_ctors
                .iter()
                .any(|d| d.inst == *child)
            {
                if let Some(display) = self.heap.display_object_mut(*child) {
                    display.avm2_constructed = true;
                }
            }
        }
        // Children placed at attach time but constructed here (during the
        // clip's `super()`) fire their `added` events now, before the
        // constructor body continues (Ruffle `Sprite.constructChildren`:
        // button state children observe `parent == null` here).
        self.flush_deferred_added_for_children_of(id)?;
        self.prune_timeline_objs(&specs);
        Ok(())
    }

    fn assign_pending_timeline_parent_field(&mut self, child: ObjId) {
        let assignments: Vec<(ObjId, Rc<str>)> = self
            .pending_timeline_parent_fields
            .iter()
            .filter(|(_, _, candidate)| *candidate == child)
            .map(|(parent, name, _)| (*parent, name.clone()))
            .collect();
        self.pending_timeline_parent_fields
            .retain(|(_, _, candidate)| *candidate != child);
        for (parent, name) in assignments {
            self.heap.set_prop(parent, name, Value::Object(child));
        }
    }

    fn prepare_timeline_ctor(&mut self, inst: ObjId) {
        let is_button = self
            .class_idx_for_instance(inst)
            .map(|ci| self.class_is_kind(ci, "SimpleButton"))
            .unwrap_or(false);
        if is_button {
            // SimpleButton exposes its unconstructed object through the
            // parent instance field before its constructor body runs.
            self.assign_pending_timeline_parent_field(inst);
        }
    }

    fn complete_timeline_ctor(&mut self, inst: ObjId) {
        if let Some(display) = self.heap.display_object_mut(inst) {
            display.avm2_constructed = true;
        }
        self.assign_pending_timeline_parent_field(inst);
        // Ruffle's `construct_frame` ends with `check_has_pending_script`:
        // a freshly constructed clip's frame script gate is evaluated
        // after its constructor (which may register scripts or goto).
        let gate = self.clip_script_gate(inst);
        self.script_gate.insert(inst, gate);
    }

    /// Run deferred timeline-child constructor bodies queued from
    /// `base` onward, in placement order. Nested syncs flush only
    /// their own entries, so a parent's flush runs after every direct
    /// child is allocated but before any sibling's `added` event.
    /// A body may trigger a goto that syncs further placements; those
    /// flush at their own sync's end. During a flush
    /// `constructing_timeline_child` is zero, so `new`-created objects
    /// run their bodies immediately.
    fn flush_deferred_timeline_ctors_from(&mut self, base: usize) -> Result<(), Avm2Error> {
        while self.deferred_timeline_ctors.len() > base {
            // A nested button container must start before its descendants:
            // its ConstructSuper drives their nested frame phases. Other
            // constructors retain placement order.
            let priority = if in_goto_sync() && self.defer_timeline_parent_fields {
                self.deferred_timeline_ctors
                    .iter()
                    .enumerate()
                    .skip(base)
                    .find_map(|(index, d)| {
                        let nested = self
                            .deferred_timeline_children
                            .get(&d.inst)
                            .map(|specs| self.specs_have_movie_button(specs))
                            .unwrap_or(false);
                        nested.then_some(index)
                    })
            } else {
                None
            };
            let mut index = priority.unwrap_or(base);
            // Attach places children before the parent's ctor is queued,
            // so a child may precede its parent in the queue. Prefer a
            // ctor whose parent has no queued ctor (parent constructs
            // first, as in Ruffle's constructChildren during super()).
            if priority.is_none() {
                for cand in base..self.deferred_timeline_ctors.len() {
                    let parent = self
                        .heap
                        .display_object(self.deferred_timeline_ctors[cand].inst)
                        .and_then(|d| d.parent);
                    let parent_queued = parent.is_some_and(|p| {
                        self.deferred_timeline_ctors
                            .iter()
                            .skip(base)
                            .any(|d| d.inst == p)
                    });
                    if !parent_queued {
                        index = cand;
                        break;
                    }
                }
            }
            self.run_one_deferred_timeline_ctor(index)?;
        }
        Ok(())
    }

    /// Run the queued constructor at `index`: body, then its deferred
    /// children (during `super()`), then its `added` events. Shared by
    /// the placement-order flush and by `construct_deferred_timeline_children`,
    /// which runs a clip's children during its `super()` so their `added`
    /// events bubble through the parent before the parent's own setup.
    fn run_one_deferred_timeline_ctor(&mut self, index: usize) -> Result<(), Avm2Error> {
        let d = self.deferred_timeline_ctors.remove(index);
        // Children without a constructor body (Shapes) fire `added`
        // during the parent's `super()` -> constructChildren, i.e.
        // before the parent's own setup registers handlers.
        self.flush_deferred_added_for_children_of(d.inst)?;
        self.prepare_timeline_ctor(d.inst);
        self.cur_class.push(d.class_obj);
        let r = self.call_method(&d.class_abc, d.ctor, Value::Object(d.inst), Vec::new());
        self.cur_class.pop();
        r?;
        self.complete_timeline_ctor(d.inst);
        self.construct_deferred_timeline_children(d.inst)?;
        // Fire this child's `added` events now, before the next
        // sibling's constructor: a child's added must not bubble
        // through an ancestor whose handler is registered later
        // (Ruffle fires `added` from `fire_added_events` right
        // after each construction, during `super()`).
        self.flush_deferred_added_for(d.inst)?;
        Ok(())
    }

    /// Dispatch deferred `added` events for children of `parent`
    /// that have no constructor body queued (Shapes, etc.).
    fn flush_deferred_added_for_children_of(&mut self, parent: ObjId) -> Result<(), Avm2Error> {
        let mut pending = Vec::new();
        let mut rest = Vec::new();
        for ev in std::mem::take(&mut self.deferred_added_events) {
            let has_ctor = self
                .deferred_timeline_ctors
                .iter()
                .any(|d| d.inst == ev.2);
            if ev.1 == parent && !has_ctor {
                pending.push(ev);
            } else {
                rest.push(ev);
            }
        }
        self.deferred_added_events = rest;
        for (_, p, c) in pending {
            self.dispatch_added_display_stored(p, c, false)?;
        }
        Ok(())
    }

    /// Dispatch deferred `added` events recorded for one child.
    fn flush_deferred_added_for(&mut self, inst: ObjId) -> Result<(), Avm2Error> {
        let mut pending = Vec::new();
        let mut rest = Vec::new();
        for ev in std::mem::take(&mut self.deferred_added_events) {
            if ev.2 == inst {
                pending.push(ev);
            } else {
                rest.push(ev);
            }
        }
        self.deferred_added_events = rest;
        for (_, p, c) in pending {
            self.dispatch_added_display_stored(p, c, false)?;
        }
        Ok(())
    }

    /// Run one queued timeline constructor immediately, without draining
    /// unrelated siblings. Button state construction uses this to preserve
    /// Flash's state-before-button ordering.
    fn flush_deferred_timeline_ctor(&mut self, inst: ObjId) -> Result<(), Avm2Error> {
        let Some(index) = self.deferred_timeline_ctors.iter().position(|d| d.inst == inst) else {
            return Ok(());
        };
        let d = self.deferred_timeline_ctors.remove(index);
        self.prepare_timeline_ctor(d.inst);
        self.cur_class.push(d.class_obj);
        let result = self.call_method(&d.class_abc, d.ctor, Value::Object(d.inst), Vec::new());
        self.cur_class.pop();
        result?;
        self.complete_timeline_ctor(d.inst);
        self.construct_deferred_timeline_children(d.inst)?;
        self.flush_deferred_added_for(d.inst)
    }

    fn sync_timeline_children(
        &mut self,
        parent: ObjId,
        specs: &[TimelineChildSpec],
        newly: &mut Vec<ObjId>,
        phase: TimelineSyncPhase,
    ) -> Result<(), Avm2Error> {
        // Bases for the deferred ctor / added flush at the end of this
        // sync: nested syncs drain only their own entries.
        let ctor_base = self.deferred_timeline_ctors.len();
        let added_base = self.deferred_added_seq;
        let old = self
            .timeline_children_of
            .get(&parent)
            .cloned()
            .unwrap_or_default();
        let old_depth_list = self
            .timeline_depth_lists
            .get(&parent)
            .cloned()
            .unwrap_or_default();
        let old_render: Vec<ObjId> = self.heap.display_object(parent)
            .map(|d| d.children.clone())
            .unwrap_or_default();
        let mut new_kids: Vec<ObjId> = Vec::new();
        let mut created: Vec<(ObjId, Option<Rc<str>>)> = Vec::new();
        // (depth, resolved child) for active specs, in depth order.
        let mut resolved: Vec<(i32, ObjId)> = Vec::new();
        let mut new_depth_list: std::collections::BTreeMap<i32, ObjId> =
            std::collections::BTreeMap::new();
        // The render list already counts the placements this sync will
        // construct (Flash places children before their AVM2 side exists):
        // getChildAt returns null for the not-yet-constructed ones.
        let prev_pending = self.heap.display_object(parent)
            .map(|d| d.pending_placements)
            .unwrap_or(0);
        if !matches!(phase, TimelineSyncPhase::Enter) {
            if let Some(d) = self.heap.display_object_mut(parent) {
                d.pending_placements = specs.len() as u32;
            }
        }
        // Phase 1: resolve every spec against the current children (read-only)
        // so removals can run before placements (Ruffle rewinds a goto first).
        let mut resolved_map: Vec<Option<ObjId>> = Vec::with_capacity(specs.len());
        for spec in specs {
            if self.timeline_removed_uids.contains(&spec.placement_uid) {
                resolved_map.push(None);
                continue;
            }
            let m = self.resolve_timeline_spec(
                parent,
                spec,
                &old,
                &old_render,
                &old_depth_list,
                &new_kids,
            );
            if let Some(id) = m {
                new_kids.push(id);
            }
            resolved_map.push(m);
        }
        // Phase 2: detach children that vanished from the timeline, before
        // any `added` events of this pass.
        if !matches!(phase, TimelineSyncPhase::Construct) {
            // A goto's rewind removals observe the pre-goto playhead.
            let rewind_saved = rewind_view_for(parent).and_then(|old| {
                self.frame_info.get_mut(&parent).map(|i| {
                    let cur = i.current_frame;
                    i.current_frame = old;
                    cur
                })
            });
            let removed: Vec<ObjId> = old
                .iter()
                .copied()
                .filter(|c| !new_kids.contains(c))
                .collect();
            for &child in &removed {
                let (still_here, script_owned) = self.heap.display_object(child)
                    .map(|d| (d.parent == Some(parent), d.script_owned))
                    .unwrap_or((false, false));
                let clear_timeline_name =
                    !script_owned && self.timeline_uid_of.contains_key(&child);
                if script_owned {
                    if let Some(so) = self.timeline_so_of.remove(&child) {
                        self.timeline_objs.remove(&so);
                    }
                } else if still_here {
                    self.dispatch_removed_display_stored(child)?;
                    let still_here = self.heap.display_object(child)
                        .map(|d| d.parent == Some(parent))
                        .unwrap_or(false);
                    if still_here {
                        if let Some(d) = self.heap.display_object_mut(child) {
                            d.parent = None;
                        }
                    }
                    if let Some(d) = self.heap.display_object_mut(parent) {
                        d.unlink_child(child);
                    }
                } else if !script_owned {
                    let stale_parent = self.heap.display_object(child)
                        .map(|d| d.parent == Some(parent))
                        .unwrap_or(false);
                    if stale_parent {
                        if self.focus_target == Some(child) {
                            self.focus_target = None;
                        }
                        if let Some(d) = self.heap.display_object_mut(child) {
                            d.parent = None;
                        }
                        if let Some(d) = self.heap.display_object_mut(parent) {
                            d.unlink_child(child);
                        }
                    }
                }
                if clear_timeline_name {
                    let name = self.heap.display_object(child)
                        .and_then(|d| d.name.clone());
                    if let Some(name) = name {
                        let current = self.heap.lookup(parent, &name);
                        if matches!(current, Some(Value::Object(id)) if id == child) {
                            self.heap.set_prop(parent, name, Value::Null);
                        }
                    }
                }
            }
            if let Some(saved) = rewind_saved {
                if let Some(i) = self.frame_info.get_mut(&parent) {
                    i.current_frame = saved;
                }
            }
        }
        // Phase 3: place/construct the surviving and new children.
        let mut enter_unplaced: u32 = 0;
        for (spec_idx, spec) in specs.iter().enumerate() {
            // A timeline child removed by ActionScript removeChild is no
            // longer in the timeline's depth list; persistence specs for its
            // SObject id must not recreate it (a later re-placement receives
            // a fresh SObject id and is instantiated normally).
            if self.timeline_removed_uids.contains(&spec.placement_uid) {
                continue;
            }
            let mapped = match resolved_map[spec_idx] {
                Some(id) => Some(id),
                // Re-resolve misses: an `added` handler during this pass may
                // have re-entered sync and placed the child already.
                None => self.resolve_timeline_spec(
                    parent,
                    spec,
                    &old,
                    &old_render,
                    &old_depth_list,
                    &new_kids,
                ),
            };
            let mut is_new = false;
            let child = match mapped {
                Some(id) => {
                    // Ruffle `Replace`/re-placement: the placement's
                    // transform (and shape) is re-applied when the
                    // placement's matrix changed or the character changed;
                    // unchanged placements keep script-assigned transforms.
                    let char_changed = self.timeline_char_of.get(&id).copied().flatten()
                        != spec.character_id;
                    let spec_mat = [
                        spec.mat_a,
                        spec.mat_b,
                        spec.mat_c,
                        spec.mat_d,
                        spec.tx as f32,
                        spec.ty as f32,
                    ];
                    let mat_changed =
                        self.timeline_place_mat.get(&id).copied() != Some(spec_mat);
                    // Track the current placement generation: the
                    // template builder bumps the uid on Replace, so a
                    // later rewind to the older generation fails the
                    // strict uid check and removes + re-creates.
                    self.timeline_uid_of.insert(id, spec.placement_uid);
                    if let Some(d) = self.heap.display_object_mut(id) {
                        d.parent = Some(parent);
                        d.depth = spec.depth;
                        d.clip_depth = spec.clip_depth;
                        if char_changed || mat_changed {
                            d.mat_a = spec.mat_a;
                            d.mat_b = spec.mat_b;
                            d.mat_c = spec.mat_c;
                            d.mat_d = spec.mat_d;
                            d.mat_tx = spec.tx;
                            d.mat_ty = spec.ty;
                            d.transform_cached = false;
                        }
                        if char_changed {
                            d.shape_edges = Rc::clone(&spec.shape_edges);
                            if let Some((bx, by, bw, bh)) = spec.bounds {
                                d.bounds = (bx, by, bw, bh);
                                d.bounds_valid = true;
                                let (rx, ry, rw, rh) =
                                    spec.edge_bounds.unwrap_or((bx, by, bw, bh));
                                d.rect_bounds = (rx, ry, rw, rh);
                                d.rect_bounds_valid = true;
                            }
                        }
                    }
                    if char_changed || mat_changed {
                        // A re-placement also replaces the text payload
                        // (the frame's `initial_text`), like the creation
                        // path (goto_nested_framescript).
                        if let Some(html) = spec.initial_html.clone() {
                            self.text_field_set_html(id, html);
                        } else if let Some(text) = spec.initial_text.clone() {
                            self.heap.set_prop(id, Rc::from("text"), Value::String(Rc::from(text)));
                            self.text_field_reset_spans(id);
                        }
                    }
                    self.timeline_place_mat.insert(id, spec_mat);
                    // Adopt the DisplayList snapshot's identity: an object
                    // created from a symbol-definition template (goto) is
                    // later walked by its display slot; linking both id
                    // spaces keeps strict reuse working across passes.
                    if spec.so_id < (1usize << 30) {
                        self.timeline_objs.insert(spec.so_id, id);
                        self.timeline_so_of.insert(id, spec.so_id);
                    }
                    // Keep the stored character current: a depth whose
                    // character changed in place (Ruffle `Replace`) must
                    // not look stale to the next walk sync.
                    self.timeline_char_of.insert(id, spec.character_id);
                    self.set_timeline_filters(id, spec.filters.clone());
                    id
                }
                None => {
                    if matches!(phase, TimelineSyncPhase::Enter) {
                        // Placements (and their `added` events) belong to the
                        // Construct phase; the removal pass only computes
                        // which existing children survive.
                        enter_unplaced += 1;
                        continue;
                    }
                    // Drop stale bookkeeping for a previous object at
                    // this so_id, but never wipe a child that is still
                    // live under this parent (so_id is a DisplayList
                    // index and gets reused across rebuilds).
                    if let Some(id) = self.timeline_objs.remove(&spec.so_id) {
                        if !old.contains(&id) {
                            self.timeline_so_of.remove(&id);
                            self.timeline_char_of.remove(&id);
                            self.timeline_uid_of.remove(&id);
                        } else {
                            self.timeline_objs.insert(spec.so_id, id);
                        }
                    }
                    match self.construct_timeline_child_obj(spec, parent)? {
                        Some(id) => {
                            let constructor_deferred = self
                                .deferred_timeline_ctors
                                .iter()
                                .any(|d| d.inst == id);
                            if !constructor_deferred && !self.hold_timeline_ctors {
                                if let Some(display) = self.heap.display_object_mut(id) {
                                    display.avm2_constructed = true;
                                }
                            }
                            self.timeline_objs.insert(spec.so_id, id);
                            self.timeline_so_of.insert(id, spec.so_id);
                            self.timeline_char_of.insert(id, spec.character_id);
                            self.timeline_uid_of.insert(id, spec.placement_uid);
                            // Mirror the PlaceObject3 filter list into the new
                            // object so `filters` reads see them at construct
                            // time (before its constructor body runs).
                            self.apply_placement_filters(id, spec.so_id);
                            self.set_timeline_filters(id, spec.filters.clone());
                            newly.push(id);
                            created.push((id, spec.name.as_deref().map(Rc::from)));
                            is_new = true;
                            id
                        }
                        None => continue,
                    }
                }
            };
            new_kids.push(child);
            new_depth_list.insert(spec.depth, child);
            resolved.push((spec.depth, child));
            // Commit partial bookkeeping before any events: an `added`
            // handler may run a goto that re-enters timeline sync, and that
            // pass must see this child -- otherwise it re-creates the child
            // and re-enters the handler, looping forever
            // (goto_in_constructframe).
            {
                let kids = self.timeline_children_of.entry(parent).or_default();
                if !kids.contains(&child) {
                    kids.push(child);
                }
                self.timeline_depth_lists
                    .entry(parent)
                    .or_default()
                    .insert(spec.depth, child);
            }
            if let Some(d) = self.heap.display_object_mut(parent) {
                d.link_child(child);
                if d.pending_placements > 0 {
                    d.pending_placements -= 1;
                }
            }
            // Reconcile nested placements even for VM-timeline children:
            // their frame-1 children are installed by the pre-constructor
            // attach, but later frames must still be reconciled from the
            // DisplayList snapshot (a multi-frame symbol's second frame
            // places more children). The identity fallback above keeps the
            // already-installed children stable (zero_frame_clip).
            //
            // A symbol-definition template (goto) whose child list is empty
            // carries no information about the reused child's own timeline;
            // recursing with it would strip the child's live children
            // (movieclip_displayevents_constructframegoto line 22).
            if spec.children.is_empty() && spec.placement_uid >= (1u64 << 30) {
                // keep the reused child's subtree as-is
            } else if self.vm_timeline_owned.contains(&child) {
                // VM-owned timelines advance from symbol templates in
                // advance_vm_timeline_children / goto_timeline_now; the
                // DisplayList snapshot for this clip is re-created on
                // seeks and would fight the VM's frame state.
            } else if spec.kind == TimelineChildKind::Button {
                // A button's state children are built by
                // init_simple_button_instance and are not timeline specs;
                // reconciling an empty spec list here would strip them
                // (simplebutton_childevents).
            } else {
                self.sync_timeline_children(child, &spec.children, newly, phase)?;
            }
            if is_new {
                // Defer the `added` event until this sync's constructor
                // bodies have run: Ruffle fires `added` from
                // `fire_added_events` after the constructor, and the
                // constructor is deferred during placement. The event is
                // dispatched in creation order after the flush below.
                let seq = self.deferred_added_seq;
                self.deferred_added_seq = self.deferred_added_seq.wrapping_add(1);
                self.deferred_added_events.push((seq, parent, child));
                // Instance-name properties: explicitly named timeline
                // children are installed on their parent (Flash
                // `set_on_parent_field`) after their events; declared slots
                // additionally track the most recently placed child.
                let explicit = spec.name.as_deref().map(Rc::from);
                let child_name: Option<Rc<str>> = explicit.clone().or_else(|| {
                    self.heap.display_object(child)
                        .and_then(|d| d.name.clone())
                });
                if let Some(name) = child_name {
                    let has_slot = self
                        .heap
                        .get(parent)
                        .map(|o| o.slot_names.iter().any(|n| **n == *name))
                        .unwrap_or(false);
                    if has_slot || explicit.is_some() {
                        if self.defer_timeline_parent_fields {
                            self.pending_timeline_parent_fields
                                .push((parent, name.clone(), child));
                            self.heap.set_prop(parent, name, Value::Undefined);
                        } else {
                            self.heap.set_prop(parent, name, Value::Object(child));
                        }
                    }
                }
            }
        }
        // All direct children of this parent are allocated; run their
        // deferred constructor bodies, then fire `added` in creation
        // order. Nested syncs already flushed their own entries.
        if !self.hold_timeline_ctors {
            self.flush_deferred_timeline_ctors_from(ctor_base)?;
            // The dispatch set is keyed by sequence number (not vec
            // position): nested flushes may have removed older entries.
            let mut events = Vec::new();
            let mut rest = Vec::new();
            for ev in std::mem::take(&mut self.deferred_added_events) {
                if ev.0 >= added_base {
                    events.push(ev);
                } else {
                    rest.push(ev);
                }
            }
            self.deferred_added_events = rest;
            for (_, p, c) in events {
                self.dispatch_added_display_stored(p, c, false)?;
            }
        }
        if matches!(phase, TimelineSyncPhase::Enter) {
            // The DisplayList already places these children; enterFrame
            // handlers must count them (getChildAt reads them as null)
            // until the Construct phase constructs them.
            if let Some(d) = self.heap.display_object_mut(parent) {
                d.pending_placements = enter_unplaced;
            }
            self.pending_preview_parents.insert(parent);
            return Ok(());
        }
        // Preserve ActionScript ordering/extra children while dropping removed
        // timeline children and inserting newly placed ones at their depth
        // anchors (mirrors Ruffle's ChildContainer::replace_at_depth).
        let mut merged: Vec<ObjId> = Vec::new();
        for c in &old_render {
            if new_kids.contains(c) {
                if !merged.contains(c) {
                    merged.push(*c);
                }
            } else if old.contains(c) {
                // Script-owned timeline child whose timeline placement ended
                // stays in the render list; other removed timeline children
                // are dropped. The ownership flag is read live: the Enter and
                // Construct phases reconcile in separate passes.
                let script_owned = self.heap.display_object(*c)
                    .map(|d| d.script_owned)
                    .unwrap_or(false);
                if script_owned && !merged.contains(c) {
                    merged.push(*c);
                }
            } else if !merged.contains(c) {
                // ActionScript-added child or pre-existing display child.
                merged.push(*c);
            }
        }
        for (depth, c) in resolved.iter() {
            let depth = *depth;
            let c = *c;
            if !created.iter().any(|(cid, _)| *cid == c) {
                if !merged.contains(&c) {
                    merged.push(c);
                }
                continue;
            }
            if merged.contains(&c) {
                continue;
            }
            let old_prev = old_depth_list.get(&depth).copied();
            let insert_at = if let Some(prev) = old_prev {
                if prev != c {
                    if merged.contains(&prev) {
                        merged.iter().position(|x| *x == prev).map(|p| p + 1)
                    } else if let Some(old_pos) = old_render.iter().position(|x| *x == prev) {
                        // Replace at the old child's slot: insert before the
                        // first surviving old child that followed it.
                        old_render[old_pos + 1..]
                            .iter()
                            .find_map(|x| merged.iter().position(|m| m == x))
                    } else {
                        None
                    }
                } else {
                    None
                }
            } else {
                // No previous child at this depth: insert before the next
                // higher-depth child from the old depth list, if any.
                let above = old_depth_list
                    .range((std::ops::Bound::Excluded(depth), std::ops::Bound::Unbounded))
                    .map(|(_, v)| *v)
                    .find(|v| merged.contains(v));
                above.and_then(|a| merged.iter().position(|x| *x == a))
            };
            match insert_at {
                Some(pos) => merged.insert(pos.min(merged.len()), c),
                None => merged.push(c),
            }
        }
        if self.deferred_timeline_children.contains_key(&parent) {
            // A script child added while timeline placements are reserved
            // follows those placements; it must not jump ahead of them when
            // the reserved children are constructed at super().
            let script_only: Vec<ObjId> = old_render
                .iter()
                .copied()
                .filter(|c| !old.contains(c) && !new_kids.contains(c))
                .collect();
            merged.retain(|c| !script_only.contains(c));
            for child in script_only {
                if !merged.contains(&child) {
                    merged.push(child);
                }
            }
        }
        if let Some(d) = self.heap.display_object_mut(parent) {
            d.children = merged;
            if self.pending_preview_parents.remove(&parent) {
                // The Enter-phase preview is now realized; all specs are
                // placed, so no placements remain pending.
                d.pending_placements = 0;
            } else {
                d.pending_placements = prev_pending;
            }
        }
        // Authoritative final bookkeeping (the incremental updates above
        // covered the re-entrancy window during event dispatch).
        self.timeline_children_of.insert(parent, new_kids);
        self.timeline_depth_lists.insert(parent, new_depth_list);
        Ok(())
    }

}
