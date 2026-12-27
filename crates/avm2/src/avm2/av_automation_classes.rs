// flash.media.AV* and flash.automation.* class support (corpus
// av_classes / automation_classes): table-driven typed properties,
// static constants and constructor argument-count validation
// (ArgumentError #1063). Property values coerce like the declared
// types (uint truncates, String coerces, Boolean tests truthiness).

/// Declared property kind of an AV/automation class member.
#[derive(Clone, Copy, PartialEq)]
pub enum AvPropKind {
    Str,
    Num,
    Int,
    UInt,
    Bool,
    Obj,
}

pub struct AvProp {
    pub name: &'static str,
    pub kind: AvPropKind,
    pub read_only: bool,
    /// Default as printed by the corpus (interpreted per `kind`).
    pub default: &'static str,
}

pub struct AvConst {
    pub name: &'static str,
    pub kind: AvPropKind,
    pub value: &'static str,
}

pub struct AvClass {
    pub name: &'static str,
    pub package: &'static str,
    /// Required argument count and the largest accepted count.
    pub required: usize,
    pub max: usize,
    pub props: &'static [AvProp],
    pub consts: &'static [AvConst],
}

include!("av_automation_classes_table.rs");

impl Avm2 {
    fn av_prop_default(kind: AvPropKind, raw: &str) -> Value {
        match kind {
            AvPropKind::Str => Value::String(Rc::from(raw)),
            AvPropKind::Num => Value::Number(raw.parse::<f64>().unwrap_or(0.0)),
            AvPropKind::Int => Value::Number(raw.parse::<f64>().unwrap_or(0.0).trunc()),
            AvPropKind::UInt => Value::Number(raw.parse::<f64>().unwrap_or(0.0).trunc()),
            AvPropKind::Bool => Value::Bool(raw == "true"),
            AvPropKind::Obj => Value::Null,
        }
    }

    fn av_coerce(kind: AvPropKind, v: &Value, vm: &Avm2) -> Value {
        match kind {
            AvPropKind::Str => Value::String(Rc::from(vm.value_to_string(v))),
            AvPropKind::Num => Value::Number(v.as_number()),
            AvPropKind::Int => {
                let n = v.as_number();
                Value::Number(if n.is_finite() { n.trunc() } else { 0.0 })
            }
            AvPropKind::UInt => {
                // AS3 `uint` wraps modulo 2^32 (corpus automation_classes:
                // -500 reads back as 4294966796).
                let n = v.as_number();
                let wrapped = if n.is_finite() {
                    (n.trunc() as i64).rem_euclid(1i64 << 32) as u32 as f64
                } else {
                    0.0
                };
                Value::Number(wrapped)
            }
            AvPropKind::Bool => Value::Bool(v.as_bool()),
            AvPropKind::Obj => v.clone(),
        }
    }

    /// Qualified error name (e.g. "flash.media.AVABRProfileInfo") for the
    /// AV/automation classes; other classes fall back to `class_error_name`.
    pub fn av_error_class_name(&self, ci: usize) -> String {
        let name = self.classes[ci].name.to_string();
        if let Some(c) = AV_CLASSES.iter().find(|c| c.name == name) {
            return format!("{}.{}", c.package, name);
        }
        self.class_error_name(ci)
    }

    /// Register the AV/automation class stubs, their accessor pairs and
    /// static constants (called once from the builtins registry).
    pub fn av_register_classes(&mut self) {
        for class in AV_CLASSES {
            if self.class_by_name.get(class.name).is_none() {
                let super_name = match class.name {
                    "KeyboardAutomationAction" | "MouseAutomationAction" => "AutomationAction",
                    "StageCaptureEvent" => "Event",
                    "StageCapture" => "EventDispatcher",
                    "AVInsertionResult" => "AVResult",
                    "AVSegmentedSource" => "AVSource",
                    "AVSource" | "AVStream" => "EventDispatcher",
                    _ => "Object",
                };
                let class_obj = self.define_builtin(class.name, Some(super_name));
                if self.heap.lookup(self.global_scope, class.name).is_none() {
                    self.heap
                        .set_prop(self.global_scope, Rc::from(class.name), Value::Object(class_obj));
                }
            }
            let ci = self.class_by_name[class.name];
            let proto = self.classes[ci].proto_obj;
            let class_obj = self.classes[ci].class_obj;
            for prop in class.props {
                let g = self.heap.allocate(ScriptObject {
                    is_function_obj: true,
                    ..Default::default()
                });
                self.ensure_function_object(g, 0);
                self.heap.set_prop(
                    g,
                    Rc::from("__native_method"),
                    Value::String(Rc::from(format!(
                        "AV.get {}.{}",
                        class.name, prop.name
                    ))),
                );
                if let Some(o) = self.heap.get_mut(proto) {
                    o.getters.push((Rc::from(prop.name), Value::Object(g)));
                }
                if prop.read_only {
                    // Read-only members still get a setter that reports
                    // Flash's #1074 (the stub classes are not "sealed" in
                    // the AVM2 sense, so the generic guard does not fire).
                    let s = self.heap.allocate(ScriptObject {
                        is_function_obj: true,
                        ..Default::default()
                    });
                    self.ensure_function_object(s, 1);
                    self.heap.set_prop(
                        s,
                        Rc::from("__native_method"),
                        Value::String(Rc::from(format!("AV.setRO {}.{}", class.name, prop.name))),
                    );
                    if let Some(o) = self.heap.get_mut(proto) {
                        o.setters.push((Rc::from(prop.name), Value::Object(s)));
                    }
                    continue;
                }
                let s = self.heap.allocate(ScriptObject {
                    is_function_obj: true,
                    ..Default::default()
                });
                self.ensure_function_object(s, 1);
                self.heap.set_prop(
                    s,
                    Rc::from("__native_method"),
                    Value::String(Rc::from(format!(
                        "AV.set {}.{}",
                        class.name, prop.name
                    ))),
                );
                if let Some(o) = self.heap.get_mut(proto) {
                    o.setters.push((Rc::from(prop.name), Value::Object(s)));
                }
            }
            for k in class.consts {
                let value = Self::av_prop_default(k.kind, k.value);
                self.heap.set_prop(class_obj, Rc::from(k.name), value);
                if let Some(o) = self.heap.get_mut(class_obj) {
                    o.non_enumerable.push(Rc::from(k.name));
                }
            }
        }
    }

    /// Constructor for an AV/automation class (returns `None` for other
    /// class names). Flash rejects wrong argument counts with #1063.
    pub fn av_construct(
        &mut self,
        class_name: &str,
        proto: ObjId,
        args: &[Value],
        offset: usize,
    ) -> Result<Option<Value>, Avm2Error> {
        let Some(class) = AV_CLASSES.iter().find(|c| c.name == class_name) else {
            return Ok(None);
        };
        if args.len() < class.required || args.len() > class.max {
            let err = self.new_error_obj(
                "ArgumentError",
                &format!(
                    "Error #1063: Argument count mismatch on {}::{}(). Expected {}, got {}.",
                    class.package,
                    class.name,
                    class.required,
                    args.len()
                ),
                1063,
            );
            return Err(Avm2Error::Threw {
                value: err,
                offset,
            });
        }
        let id = self.heap.allocate(ScriptObject {
            prototype: Some(proto),
            ..Default::default()
        });
        for (i, prop) in class.props.iter().enumerate() {
            let value = match args.get(i) {
                Some(v) => Self::av_coerce(prop.kind, v, self),
                None => Self::av_prop_default(prop.kind, prop.default),
            };
            self.heap.set_prop(id, Rc::from(prop.name), value);
        }
        // Flash events report eventPhase=2 (AT_TARGET) even before
        // dispatch (corpus automation_classes).
        if class.name.ends_with("Event") {
            self.heap
                .set_prop(id, Rc::from("eventPhase"), Value::Number(2.0));
        }
        Ok(Some(Value::Object(id)))
    }

    /// Property getter dispatch ("AV.get Class.prop").
    pub fn av_get_prop(&mut self, rid: ObjId, class_name: &str, prop: &str) -> Value {
        let Some(class) = AV_CLASSES.iter().find(|c| c.name == class_name) else {
            return Value::Undefined;
        };
        let Some(p) = class.props.iter().find(|p| p.name == prop) else {
            return Value::Undefined;
        };
        match self.heap.lookup(rid, prop) {
            Some(v) => v,
            None => Self::av_prop_default(p.kind, p.default),
        }
    }

    /// Property setter dispatch ("AV.set Class.prop"); read-only members
    /// raise #1074 through "AV.setRO".
    pub fn av_set_prop(&mut self, rid: ObjId, class_name: &str, prop: &str, value: Value) {
        let Some(class) = AV_CLASSES.iter().find(|c| c.name == class_name) else {
            return;
        };
        let Some(p) = class.props.iter().find(|p| p.name == prop) else {
            return;
        };
        let coerced = Self::av_coerce(p.kind, &value, self);
        self.heap.set_prop(rid, Rc::from(prop), coerced);
    }

    /// Read-only property write ("AV.setRO Class.prop") → #1074.
    pub fn av_set_ro_prop(
        &mut self,
        class_name: &str,
        prop: &str,
        offset: usize,
    ) -> Result<(), Avm2Error> {
        let Some(class) = AV_CLASSES.iter().find(|c| c.name == class_name) else {
            return Ok(());
        };
        let err = self.new_error_obj(
            "ReferenceError",
            &format!(
                "Error #1074: Illegal write to read-only property {prop} on {}.{}.",
                class.package, class.name
            ),
            1074,
        );
        Err(Avm2Error::Threw {
            value: err,
            offset,
        })
    }
}
