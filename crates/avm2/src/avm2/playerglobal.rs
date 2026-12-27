impl Avm2 {
    /// Constants exported by the playerglobal packages which are represented
    /// as global-scope aliases by this VM.
    fn register_playerglobal_constants(&mut self) {
        for (name, value) in [
            ("TEXT", "text"),
            ("BINARY", "binary"),
            ("VARIABLES", "variables"),
        ] {
            self.add_builtin_static_prop("URLLoaderDataFormat", name, Value::String(Rc::from(value)));
        }
        for (name, value) in [
            ("NO_OP", 0),
            ("MOVE_TO", 1),
            ("LINE_TO", 2),
            ("CURVE_TO", 3),
            ("WIDE_MOVE_TO", 4),
            ("WIDE_LINE_TO", 5),
            ("CUBIC_CURVE_TO", 6),
        ] {
            self.add_builtin_static_prop("GraphicsPathCommand", name, Value::Number(value as f64));
        }
        for (name, value) in [("EVEN_ODD", "evenOdd"), ("NON_ZERO", "nonZero")] {
            self.add_builtin_static_prop("GraphicsPathWinding", name, Value::String(Rc::from(value)));
        }
        // `avmplus` constants are package members in playerglobal, but the
        // VM's global scope is the compatibility alias used for imports.
        for (name, value) in [
            ("HIDE_NSURI_METHODS", 0x0001),
            ("INCLUDE_BASES", 0x0002),
            ("INCLUDE_INTERFACES", 0x0004),
            ("INCLUDE_VARIABLES", 0x0008),
            ("INCLUDE_ACCESSORS", 0x0010),
            ("INCLUDE_METHODS", 0x0020),
            ("INCLUDE_METADATA", 0x0040),
            ("INCLUDE_CONSTRUCTOR", 0x0080),
            ("INCLUDE_TRAITS", 0x0100),
            ("USE_ITRAITS", 0x0200),
            ("HIDE_OBJECT", 0x0400),
            ("FLASH10_FLAGS", 0x07ff),
        ] {
            self.heap.set_prop(
                self.global_scope,
                Rc::from(name),
                Value::Number(value as f64),
            );
        }
        self.register_playerglobal_misc();
    }

    fn add_native_static_fn(&mut self, class: &str, name: &str, f: NativeFn, length: u32) {
        if let Some(&ci) = self.class_by_name.get(class) {
            let class_obj = self.classes[ci].class_obj;
            let id = self.heap.allocate(ScriptObject {
                native: Some(f),
                ..Default::default()
            });
            self.ensure_function_object(id, length);
            self.heap.set_prop(class_obj, Rc::from(name), Value::Object(id));
        }
    }

    fn add_builtin_static_fn_with_length(
        &mut self,
        class: &str,
        name: &str,
        kind: BuiltinFn,
        length: u32,
    ) {
        if let Some(&ci) = self.class_by_name.get(class) {
            let class_obj = self.classes[ci].class_obj;
            let id = self.heap.allocate(ScriptObject {
                builtin: Some(kind),
                ..Default::default()
            });
            self.ensure_function_object(id, length);
            self.heap.set_prop(class_obj, Rc::from(name), Value::Object(id));
        }
    }

    fn register_playerglobal_misc(&mut self) {
        for (name, value) in [
            ("OFF", 0),
            ("METHODS", 1),
            ("METHODS_WITH_ARGS", 2),
            ("METHODS_AND_LINES", 3),
            ("METHODS_AND_LINES_WITH_ARGS", 4),
            ("FILE", 1),
            ("LISTENER", 2),
        ] {
            self.add_builtin_static_prop("Trace", name, Value::Number(value as f64));
        }
        // The release Flash player exposes these Trace setters as no-ops;
        // the getters therefore retain their initial values.
        self.add_native_static_fn("Trace", "getLevel", Rc::new(|_| Value::Number(0.0)), 1);
        self.add_native_static_fn("Trace", "getListener", Rc::new(|_| Value::Null), 0);
        self.add_native_static_fn("Trace", "setLevel", Rc::new(|_| Value::Undefined), 2);
        self.add_native_static_fn("Trace", "setListener", Rc::new(|_| Value::Undefined), 1);

        self.add_builtin_static_prop("GameInput", "isSupported", Value::Bool(false));
        self.add_builtin_static_prop("GameInput", "numDevices", Value::Number(0.0));
        self.add_builtin_static_fn_with_length(
            "GameInput",
            "getDeviceAt",
            BuiltinFn::GameInputGetDeviceAt,
            1,
        );

        let random = self.heap.allocate(ScriptObject {
            builtin: Some(BuiltinFn::GenerateRandomBytes),
            ..Default::default()
        });
        self.ensure_function_object(random, 1);
        self.heap.set_prop(
            self.global_scope,
            Rc::from("generateRandomBytes"),
            Value::Object(random),
        );
    }

    fn object_clone(&mut self, id: ObjId) -> Value {
        let Some(obj) = self.heap.get(id).cloned() else {
            return Value::Undefined;
        };
        let class_name = self
            .class_idx_for_instance(id)
            .map(|ci| self.classes[ci].name.to_string())
            .unwrap_or_default();
        let mut cloned = ScriptObject {
            prototype: obj.prototype,
            slot_names: obj.slot_names,
            slots: obj.slots,
            props: obj.props,
            non_enumerable: obj.non_enumerable,
            trait_names: obj.trait_names,
            ..Default::default()
        };
        if class_name == "FontDescription" {
            // `locked` is a construction-time guard, not part of the cloned
            // description's persistent state.
            if let Some(i) = cloned.slot_names.iter().position(|n| &**n == "locked") {
                if let Some(slot) = cloned.slots.get_mut(i) {
                    *slot = Value::Bool(false);
                }
            }
            if let Some((_, value)) = cloned.props.iter_mut().find(|(n, _)| &**n == "locked") {
                *value = Value::Bool(false);
            } else {
                cloned.props.push((Rc::from("locked"), Value::Bool(false)));
            }
        }
        Value::Object(self.heap.allocate(cloned))
    }

    fn generate_random_bytes_value(&mut self, args: &[Value]) -> Value {
        use std::sync::atomic::{AtomicU64, Ordering};
        static STATE: AtomicU64 = AtomicU64::new(0x9e3779b97f4a7c15);
        let count = args.first().map(|v| v.as_uint32() as usize).unwrap_or(0);
        let mut state = STATE.load(Ordering::Relaxed);
        if state == 0 {
            state = 0x9e3779b97f4a7c15;
        }
        let mut bytes = Vec::with_capacity(count);
        for _ in 0..count {
            // A small xorshift generator keeps this std-only and deterministic
            // across runs while providing the byte stream expected by callers.
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            bytes.push((state >> 24) as u8);
        }
        STATE.store(state, Ordering::Relaxed);
        self.new_bytearray_value(bytes)
    }
}
