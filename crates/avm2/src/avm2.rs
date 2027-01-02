//! Minimal AVM2 runtime: a vertical slice that can execute method bodies
//! from an [`abc::AbcFile`] inside one global scope object.
//!
//! Scope of this slice:
//! - [`Value`]: AS3-ish dynamic values with the usual coercions, abstract and
//!   strict equality, and arithmetic/bitwise/comparison semantics (NaN, -0,
//!   int32/uint32 wrapping).
//! - [`Heap`]: an `ObjId(u32)` arena of [`ScriptObject`]s with named slots,
//!   dynamic properties and a prototype chain (lookup order: own slots, own
//!   properties, then prototypes).
//! - [`Avm2`]: a tiny interpreter for a useful subset of AVM2 opcodes
//!   (constants, stack ops, arithmetic, conversions, branches, locals,
//!   property access, calls, `Throw`), plus a native global `trace` function
//!   whose output is collected by [`Avm2::take_trace`].
//!
//! Not implemented yet: classes/traits/inheritance, scope chains beyond the
//! global object, DXNS/namespace resolution, activation records, exception
//! handling beyond propagating [`Avm2Error::Threw`], and deep script
//! recursion (bounded only by the Rust call stack).

use std::cell::RefCell;
use std::cmp::Ordering;
use std::collections::HashMap;
use std::fmt;
use std::rc::Rc;
use std::sync::Arc;

use crate::abc;
use crate::avm2_amf::{decode_amf0, decode_amf3, encode_amf0, encode_amf3, AmfValue};

// Keep the E4X model inside the AVM2 module so it can be integrated without
// changing the crate root (the runtime and the model share the same object
// heap through the wrappers below).
#[path = "avm2_e4x.rs"]
pub mod avm2_e4x;
/// AGAL codec (assembler / validator / disassembler) shared with the
/// standalone `src/avm2_agal.rs` harness.
#[path = "avm2_agal/agal_codec.rs"]
pub mod agal_codec;

include!("avm2/values.rs");
include!("avm2/display_object.rs");
include!("avm2/heap.rs");
include!("avm2/errors.rs");
include!("avm2/bytecode_verify.rs");
include!("avm2/types.rs");
include!("avm2/perspective_projection.rs");
include!("avm2/builtins_registry.rs");
include!("avm2/vector3d.rs");
include!("avm2/geom_vector_builtins.rs");
include!("avm2/script_execution.rs");
include!("avm2/timeline_events.rs");
include!("avm2/collections_display.rs");
include!("avm2/display_bounds_bitmapdata.rs");
include!("avm2/bitmapdata_graphics.rs");
include!("avm2/display_list_ops.rs");
include!("avm2/render_tree.rs");
include!("avm2/filter_classes.rs");
include!("avm2/json_serialize.rs");
include!("avm2/textfield_restrict.rs");
include!("avm2/textfield_runtime.rs");
include!("avm2/textfield_format_runtime.rs");
include!("avm2/textfield_render.rs");
include!("avm2/render_gpu.rs");
include!("avm2/stylesheet_runtime.rs");
include!("avm2/fte_runtime.rs");
include!("avm2/json_date_dispatch.rs");
include!("avm2/amf_graph_runtime.rs");
include!("avm2/builtin_methods_core.rs");
include!("avm2/builtin_methods_extended.rs");
include!("avm2/pixelbender_runtime.rs");
include!("avm2/net_socket.rs");
include!("avm2/sound_media.rs");
include!("avm2/av_automation_classes.rs");
include!("avm2/proxy_class_linking.rs");
include!("avm2/class_construction_domains.rs");
include!("avm2/interpreter.rs");
include!("avm2/xml_runtime.rs");
include!("avm2/legacy_xml_runtime.rs");
include!("avm2/xml_socket_runtime.rs");
include!("avm2/playerglobal.rs");
include!("avm2/input.rs");
include!("avm2/net.rs");
include!("avm2/worker_runtime.rs");
include!("avm2/localconnection_runtime.rs");
include!("avm2/loader.rs");
include!("avm2/domain.rs");

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;
    use crate::abc;
    use std::cmp::Ordering;

    // AVM2 opcode bytes used below (must match the decoder in abc.rs):
    // Nop=0x02 Throw=0x03 Dxns=0x06 PushByte=0x24 PushTrue=0x26 PushFalse=0x27
    // Pop=0x29 PushString=0x2c PushInt=0x2d GetLocal=0x62 SetLocal=0x63
    // GetGlobalScope=0x64 CallPropVoid=0x4f ReturnVoid=0x47 ReturnValue=0x48
    // Add=0xa0 IfFalse=0x12

    fn empty_abc() -> abc::AbcFile {
        abc::AbcFile {
            minor_version: 0,
            major_version: 46,
            constant_pool: abc::ConstantPool::default(),
            methods: Vec::new(),
            metadata: Vec::new(),
            instances: Vec::new(),
            classes: Vec::new(),
            scripts: Vec::new(),
            method_bodies: Vec::new(),
            body_issues: Vec::new(),
        }
    }

    fn method(param_count: u32) -> abc::MethodInfo {
        abc::MethodInfo {
            param_count,
            return_type: 0,
            params: Vec::new(),
            name: 0,
            flags: 0,
            optional_defaults: Vec::new(),
            param_names: None,
        }
    }

    fn body(method_idx: u32, num_locals: u32, code: Vec<u8>) -> abc::MethodBody {
        abc::MethodBody {
            method: method_idx,
            max_stack: 4,
            num_locals,
            init_scope_depth: 0,
            max_scope_depth: 1,
            code,
            exceptions: Vec::new(),
            traits: Vec::new(),
        }
    }

    fn num(v: &Value) -> f64 {
        match v {
            Value::Number(n) => *n,
            other => panic!("expected a number, got {other:?}"),
        }
    }

    #[test]
    fn value_coercions() {
        assert_eq!(Value::Number(3.7).as_int32(), 3);
        assert_eq!(Value::Number(-0.0).as_int32(), 0);
        assert_eq!(Value::String("42".into()).as_int32(), 42);
        assert_eq!(Value::String("abc".into()).as_int32(), 0);
        assert_eq!(Value::Undefined.as_int32(), 0);
        assert_eq!(Value::Number(f64::NAN).as_int32(), 0);
        assert_eq!(Value::Number(4294967296.0 + 5.0).as_int32(), 5); // wraps mod 2^32
        assert_eq!(Value::Number(-1.0).as_uint32(), 0xffff_ffff);
        assert_eq!(Value::Number(4294967296.0 + 5.0).as_uint32(), 5);

        assert_eq!(Value::String("  3.5 ".into()).as_number(), 3.5);
        assert!(Value::String("x".into()).as_number().is_nan());
        assert_eq!(Value::Bool(true).as_number(), 1.0);

        assert!(!Value::Number(0.0).as_bool());
        assert!(!Value::Number(-0.0).as_bool());
        assert!(!Value::Number(f64::NAN).as_bool());
        assert!(!Value::String("".into()).as_bool());
        assert!(Value::String("a".into()).as_bool());
        assert!(!Value::Null.as_bool());
        assert!(!Value::Undefined.as_bool());

        assert_eq!(Value::Number(42.0).as_string(), "42");
        assert_eq!(Value::Number(-0.0).as_string(), "0");
        assert_eq!(Value::Number(f64::NAN).as_string(), "NaN");
        assert_eq!(Value::Number(1.5).as_string(), "1.5");
        assert_eq!(Value::Bool(true).as_string(), "true");
        assert_eq!(Value::Undefined.as_string(), "undefined");
        assert_eq!(Value::Null.as_string(), "null");
        assert_eq!(Value::Null.as_number(), 0.0);
        assert!(Value::Undefined.as_number().is_nan());

        // -0 survives as_number bit-for-bit
        assert_eq!(Value::Number(-0.0).as_number().to_bits(), (-0.0f64).to_bits());
    }

    #[test]
    fn value_equality_and_comparison() {
        use Value as V;
        assert!(V::abstract_eq(&V::Undefined, &V::Null));
        assert!(V::abstract_eq(&V::Number(1.0), &V::Bool(true)));
        assert!(V::abstract_eq(&V::Number(1.0), &V::String("1".into())));
        assert!(!V::abstract_eq(&V::Number(f64::NAN), &V::Number(f64::NAN)));
        assert!(V::abstract_eq(&V::String("a".into()), &V::String("a".into())));
        assert!(!V::abstract_eq(&V::Object(ObjId(0)), &V::Object(ObjId(1))));

        assert!(V::strict_eq(&V::Number(-0.0), &V::Number(0.0)));
        assert!(!V::strict_eq(&V::Number(f64::NAN), &V::Number(f64::NAN)));
        assert!(!V::strict_eq(&V::Bool(true), &V::Number(1.0)));
        assert!(!V::strict_eq(&V::String("1".into()), &V::Number(1.0)));

        assert_eq!(
            V::compare(&V::String("a".into()), &V::String("b".into())),
            Some(Ordering::Less)
        );
        assert_eq!(V::compare(&V::Number(1.0), &V::String("2".into())), Some(Ordering::Less));
        assert_eq!(V::compare(&V::Number(f64::NAN), &V::Number(1.0)), None);
    }

    #[test]
    fn value_arithmetic() {
        use Value as V;
        let n = |x: f64| V::Number(x);
        assert_eq!(num(&V::add(&n(1.0), &n(2.0))), 3.0);
        assert_eq!(V::add(&V::String("a".into()), &n(1.0)), V::String("a1".into()));
        assert_eq!(V::add(&V::String("1".into()), &n(1.0)), V::String("11".into()));
        assert_eq!(num(&V::add(&V::Bool(true), &n(1.0))), 2.0);
        assert_eq!(V::add(&V::Null, &V::String("x".into())), V::String("nullx".into()));

        assert_eq!(num(&V::div(&n(1.0), &n(0.0))), f64::INFINITY);
        assert!(num(&V::div(&n(0.0), &n(0.0))).is_nan());
        assert_eq!(num(&V::rem(&n(7.0), &n(3.0))), 1.0);
        assert_eq!(num(&V::rem(&n(-7.0), &n(3.0))), -1.0);
        assert!(num(&V::rem(&n(7.0), &n(0.0))).is_nan());
        assert_eq!(num(&V::neg(&n(5.0))), -5.0);
        assert_eq!(V::not(&V::Bool(false)), V::Bool(true));

        assert_eq!(num(&V::bit_and(&n(240.0), &n(15.0))), 0.0);
        assert_eq!(num(&V::bit_or(&n(240.0), &n(15.0))), 255.0);
        assert_eq!(num(&V::bit_xor(&n(255.0), &n(15.0))), 240.0);
        assert_eq!(num(&V::bit_not(&n(0.0))), -1.0);
        assert_eq!(num(&V::lshift(&n(1.0), &n(31.0))), -2147483648.0);
        assert_eq!(num(&V::rshift(&n(-8.0), &n(1.0))), -4.0);
        assert_eq!(num(&V::urshift(&n(-1.0), &n(1.0))), 2147483647.0);
    }

    #[test]
    fn heap_slots_props_prototype() {
        let mut h = Heap::default();
        let parent = h.allocate(ScriptObject::default());
        let child = h.allocate(ScriptObject { prototype: Some(parent), ..Default::default() });

        h.set_prop(parent, Rc::from("p"), Value::Number(2.0));
        h.set_prop(child, Rc::from("c"), Value::Number(3.0));
        assert_eq!(h.lookup(child, "c"), Some(Value::Number(3.0)));
        assert_eq!(h.lookup(child, "p"), Some(Value::Number(2.0))); // via prototype
        assert_eq!(h.lookup(child, "missing"), None);

        // own slots shadow prototype entries; setting a named slot through
        // set_prop (setproperty/initproperty) updates that slot in place.
        let o = h.allocate(ScriptObject { prototype: Some(parent), ..Default::default() });
        h.set_slot(o, "x", Value::Number(10.0));
        h.set_prop(o, Rc::from("x"), Value::Number(20.0));
        assert_eq!(h.get_slot(o, "x"), Some(&Value::Number(20.0)));
        assert_eq!(h.lookup(o, "x"), Some(Value::Number(20.0)));
        h.set_slot(o, "p", Value::Number(99.0));
        assert_eq!(h.lookup(o, "p"), Some(Value::Number(99.0)));

        assert!(h.get(parent).is_some());
        h.get_mut(child).unwrap().slots.push(Value::Bool(true));
        assert_eq!(h.len(), 3);
    }

    #[test]
    fn heap_prototype_cycle_guard() {
        let mut h = Heap::default();
        let a = h.allocate(ScriptObject::default());
        let b = h.allocate(ScriptObject::default());
        h.get_mut(a).unwrap().prototype = Some(b);
        h.get_mut(b).unwrap().prototype = Some(a);
        assert_eq!(h.lookup(a, "nope"), None); // must terminate
    }

    #[test]
    fn interp_push_add_return() {
        let mut f = empty_abc();
        f.constant_pool.ints = vec![40, 2];
        f.methods = vec![method(0)];
        // PushInt 0; PushInt 1; Add; ReturnValue
        f.method_bodies = vec![body(0, 0, vec![0x2d, 0x00, 0x2d, 0x01, 0xa0, 0x48])];
        let mut vm = Avm2::new();
        let r = vm.call_method(&f, 0, Value::Undefined, vec![]).unwrap();
        assert_eq!(num(&r), 42.0);
    }

    #[test]
    fn interp_branch_and_locals() {
        // PushFalse; IfFalse -> 9; PushByte 9; ReturnValue; Nop; PushByte 7; ReturnValue
        let code = vec![
            0x27,                     // 0: PushFalse
            0x12, 0x04, 0x00, 0x00,   // 1: IfFalse +4 (relative to next insn at 5 -> byte 9)
            0x24, 0x09,               // 5: PushByte 9
            0x48,                     // 7: ReturnValue
            0x02,                     // 8: Nop
            0x24, 0x07,               // 9: PushByte 7
            0x48,                     // 11: ReturnValue
        ];
        let mut f = empty_abc();
        f.methods = vec![method(0)];
        f.method_bodies = vec![body(0, 0, code)];
        let mut vm = Avm2::new();
        assert_eq!(num(&vm.call_method(&f, 0, Value::Undefined, vec![]).unwrap()), 7.0);

        // SetLocal 0 <- PushByte 5; GetLocal 0; ReturnValue
        let code = vec![0x24, 0x05, 0x63, 0x00, 0x62, 0x00, 0x48];
        f.method_bodies = vec![body(0, 1, code)];
        assert_eq!(num(&vm.call_method(&f, 0, Value::Undefined, vec![]).unwrap()), 5.0);
    }

    #[test]
    fn interp_errors() {
        let mut f = empty_abc();
        f.methods = vec![method(0)];
        let mut vm = Avm2::new();

        // stack underflow
        f.method_bodies = vec![body(0, 0, vec![0x29])];
        assert!(matches!(vm.call_method(&f, 0, Value::Undefined, vec![]), Err(Avm2Error::StackUnderflow { .. })));

        // unknown opcode byte: surfaced as a catchable VerifyError #1011 at
        // first call (Ruffle `verify.rs` behavior).
        f.method_bodies = vec![body(0, 0, vec![0xff])];
        assert!(matches!(
            vm.call_method(&f, 0, Value::Undefined, vec![]),
            Err(Avm2Error::Threw { .. })
        ));

        // known but unimplemented opcode (Timestamp) hits the catch-all
        f.method_bodies = vec![body(0, 0, vec![0xf3])];
        assert!(matches!(vm.call_method(&f, 0, Value::Undefined, vec![]), Err(Avm2Error::UnsupportedOpcode { .. })));

        // Throw
        f.method_bodies = vec![body(0, 0, vec![0x24, 0x05, 0x03])];
        match vm.call_method(&f, 0, Value::Undefined, vec![]) {
            Err(Avm2Error::Threw { value, .. }) => assert_eq!(value, Value::Number(5.0)),
            other => panic!("expected Threw, got {other:?}"),
        }

        // out-of-range local
        f.method_bodies = vec![body(0, 0, vec![0x62, 0x63])]; // GetLocal 99
        assert!(matches!(vm.call_method(&f, 0, Value::Undefined, vec![]), Err(Avm2Error::InvalidIndex { .. })));
    }

    #[test]
    fn run_abc_trace_hello() {
        let mut f = empty_abc();
        f.constant_pool.strings = vec!["trace".to_string(), "hello".to_string()];
        f.constant_pool.multinames = vec![abc::Multiname::QName { namespace: 0, name: 0 }];
        f.methods = vec![method(0)];
        f.scripts = vec![abc::ScriptInfo { init_method: 0, traits: Vec::new() }];
        // getglobalscope; pushstring "hello"; callpropvoid trace, 1; returnvoid
        f.method_bodies = vec![body(0, 0, vec![0x64, 0x2c, 0x01, 0x4f, 0x00, 0x01, 0x47])];

        let mut vm = Avm2::new();
        vm.run_abc(&f).unwrap();
        assert_eq!(vm.take_trace(), vec!["hello".to_string()]);
        assert!(vm.heap_len() >= 2);
        assert!(vm.take_trace().is_empty()); // drained

        // a script pointing at a missing method body errors cleanly
        let mut bad = empty_abc();
        bad.scripts = vec![abc::ScriptInfo { init_method: 7, traits: Vec::new() }];
        let mut vm2 = Avm2::new();
        let badres = vm2.run_abc(&bad);
        // Missing method bodies surface as a catchable VerifyError #1001
        // (matching Flash) or, for unverifiable ABs, InvalidIndex.
        assert!(
            matches!(badres, Err(Avm2Error::InvalidIndex { .. }))
                || matches!(badres, Err(Avm2Error::Threw { .. })),
            "missing method body must error cleanly, got {badres:?}"
        );
    }

    #[test]
    fn escx_opcodes_use_ecma357_escaping() {
        let mut f = empty_abc();
        f.constant_pool.strings = vec!["\"<&>\n\r\t\0".to_string()];
        f.methods = vec![method(0), method(0)];
        f.method_bodies = vec![
            body(0, 0, vec![0x2c, 0x00, 0x72, 0x48]), // PushString; EscXAttr; ReturnValue
            body(1, 0, vec![0x2c, 0x00, 0x71, 0x48]), // PushString; EscXElem; ReturnValue
        ];
        let mut vm = Avm2::new();
        assert_eq!(
            vm.call_method(&f, 0, Value::Undefined, vec![]).unwrap(),
            Value::String(Rc::from("&quot;&lt;&amp;>&#xA;&#xD;&#x9;&#x0;"))
        );
        assert_eq!(
            vm.call_method(&f, 1, Value::Undefined, vec![]).unwrap(),
            Value::String(Rc::from("\"&lt;&amp;&gt;\n\r\t&#x0;"))
        );
    }

    #[test]
    fn loaded_method_body_is_decoded_once() {
        let mut f = empty_abc();
        f.methods = vec![method(0)];
        f.method_bodies = vec![body(0, 0, vec![0x24, 0x2a, 0x48])]; // PushByte 42; ReturnValue

        let mut vm = Avm2::new();
        vm.load_abc(&f).unwrap();
        let abc = Rc::clone(&vm.abcs[0]);
        for _ in 0..2 {
            assert_eq!(
                vm.call_method(&abc, 0, Value::Undefined, vec![]).unwrap(),
                Value::Number(42.0)
            );
        }
        assert_eq!(vm.decoded_bodies.len(), 1);
    }

    #[test]
    fn direct_initializer_arguments_callee_is_callable() {
        let mut f = empty_abc();
        f.constant_pool.strings = vec!["callee".to_string()];
        f.constant_pool.multinames = vec![abc::Multiname::QName { namespace: 0, name: 0 }];
        f.methods = vec![method(1)];
        f.methods[0].flags = abc::method_flags::NEED_ARGUMENTS;
        // GetLocal 2 (arguments); GetProperty "callee"; ReturnValue
        f.method_bodies = vec![body(0, 3, vec![0x62, 0x02, 0x66, 0x00, 0x48])];
        let mut vm = Avm2::new();
        let callee = vm
            .call_method(&f, 0, Value::Undefined, vec![Value::Number(9001.0)])
            .unwrap();
        assert!(vm.is_callable_value(&callee));
        let again = vm
            .call_value(&f, callee.clone(), Value::Undefined, vec![Value::Number(7.0)], 0)
            .unwrap();
        assert_eq!(obj(&again), obj(&callee));
    }

    #[test]
    fn native_trace_via_global_lookup() {
        let mut vm = Avm2::new();
        let trace = match vm.heap.lookup(vm.global_scope, "trace") {
            Some(Value::Object(id)) => id,
            other => panic!("trace not registered: {other:?}"),
        };
        let f = empty_abc();
        let r = vm
            .call_value(&f, Value::Object(trace), Value::Undefined, vec![Value::Number(1.0), Value::String("x".into())], 0)
            .unwrap();
        assert_eq!(r, Value::Undefined);
        assert_eq!(vm.take_trace(), vec!["1 x".to_string()]);
    }

    // -- class / trait / scope tests -----------------------------------------

    fn slot_trait(name: u32, value: Option<abc::DefaultValue>) -> abc::Trait {
        abc::Trait {
            name,
            kind: abc::TraitKind::Slot { slot_id: 0, type_name: 0, value },
            metadata: Vec::new(),
            flags: 0,
        }
    }

    fn method_trait(name: u32, method: u32) -> abc::Trait {
        abc::Trait {
            name,
            kind: abc::TraitKind::Method { disp_id: 0, method },
            metadata: Vec::new(),
            flags: 0,
        }
    }

    fn obj(v: &Value) -> ObjId {
        match v {
            Value::Object(id) => *id,
            other => panic!("expected an object, got {other:?}"),
        }
    }

    fn obj_of(vm: &Avm2, name: &str) -> ObjId {
        match vm.heap.lookup(vm.script_global, name).or_else(|| vm.heap.lookup(vm.global_scope, name)) {
            Some(Value::Object(id)) => id,
            other => panic!("{name} not bound on global: {other:?}"),
        }
    }

    /// Foo/Bar class ABC:
    /// - Foo: slot x, method getX (reads slot 0), static slot s, static
    ///   method staticGet, cinit sets static slot s = 5.
    /// - Bar extends Foo: slot y (offset 1), overrides getX (returns 99),
    ///   ctor calls ConstructSuper then sets y = 8.
    /// - Script init: creates Foo + Bar on the global, instantiates each,
    ///   calls getX via CallProperty and traces the results.
    fn class_abc() -> abc::AbcFile {
        let mut f = empty_abc();
        f.constant_pool.strings = vec![
            "Foo".to_string(),
            "x".to_string(),
            "getX".to_string(),
            "staticGet".to_string(),
            "hello".to_string(),
            "s".to_string(),
            "trace".to_string(),
            "Bar".to_string(),
            "y".to_string(),
        ];
        f.constant_pool.ints = vec![4242, 99];
        f.constant_pool.multinames = vec![
            abc::Multiname::QName { namespace: 0, name: 1 }, // 0: x
            abc::Multiname::QName { namespace: 0, name: 2 }, // 1: getX
            abc::Multiname::QName { namespace: 0, name: 3 }, // 2: staticGet
            abc::Multiname::QName { namespace: 0, name: 0 }, // 3: Foo
            abc::Multiname::QName { namespace: 0, name: 6 }, // 4: trace
            abc::Multiname::QName { namespace: 0, name: 7 }, // 5: Bar
            abc::Multiname::QName { namespace: 0, name: 5 }, // 6: s
            abc::Multiname::QName { namespace: 0, name: 8 }, // 7: y
        ];
        f.methods = vec![method(0); 7];
        f.method_bodies = vec![
            // 0: Foo ctor — this.x = 7 via SetSlot
            body(0, 0, vec![0xd0, 0x24, 0x07, 0x6d, 0x01, 0x47]),
            // 1: Foo getX — return this slot 0
            body(1, 0, vec![0xd0, 0x6c, 0x01, 0x48]),
            // 2: staticGet — return 4242
            body(2, 0, vec![0x2d, 0x00, 0x48]),
            // 3: Foo cinit — class_obj slot 0 (s) = 5
            body(3, 0, vec![0xd0, 0x24, 0x05, 0x6d, 0x01, 0x47]),
            // 4: script init — see comment above
            body(
                4,
                1, // one local: stash the getX result for the trace calls
                vec![
                    0x64, // GetGlobalScope (base for InitProperty)
                    0x21, // PushUndefined (no super)
                    0x58, 0x00, // NewClass 0 (Foo)
                    0x68, 0x03, // InitProperty "Foo" on global
                    0x5d, 0x03, // FindPropStrict "Foo" -> global scope object
                    0x4a, 0x03, 0x00, // ConstructProp "Foo", 0 args
                    0x46, 0x01, 0x00, // CallProperty "getX", 0
                    0x63, 0x00, // SetLocal 0 (result)
                    0x64, // GetGlobalScope
                    0x62, 0x00, // GetLocal 0
                    0x4f, 0x04, 0x01, // CallPropVoid trace, 1  -> "7"
                    0x64, // GetGlobalScope (base for InitProperty)
                    0x60, 0x03, // GetLex "Foo" (Bar's super)
                    0x58, 0x01, // NewClass 1 (Bar)
                    0x68, 0x05, // InitProperty "Bar" on global
                    0x5d, 0x05, // FindPropStrict "Bar" -> global scope object
                    0x4a, 0x05, 0x00, // ConstructProp "Bar", 0 args
                    0x46, 0x01, 0x00, // CallProperty "getX", 0 -> 99 (override)
                    0x63, 0x00, // SetLocal 0
                    0x64, // GetGlobalScope
                    0x62, 0x00, // GetLocal 0
                    0x4f, 0x04, 0x01, // CallPropVoid trace, 1  -> "99"
                    0x47, // ReturnVoid
                ],
            ),
            // 5: Bar getX override — return 99
            body(5, 0, vec![0x2d, 0x01, 0x48]),
            // 6: Bar ctor — ConstructSuper 0; this.y = 8 via SetSlot (abs 1)
            body(6, 0, vec![0x49, 0x00, 0xd0, 0x24, 0x08, 0x6d, 0x02, 0x47]),
        ];
        f.instances = vec![
            abc::InstanceInfo {
                name: 0,
                super_name: 4,
                flags: 0,
                protected_namespace: None,
                interfaces: Vec::new(),
                init_method: 0,
                traits: vec![slot_trait(0, None), method_trait(1, 1)],
            },
            abc::InstanceInfo {
                name: 7,
                super_name: 0,
                flags: 0,
                protected_namespace: None,
                interfaces: Vec::new(),
                init_method: 6,
                traits: vec![slot_trait(7, None), method_trait(1, 5)],
            },
        ];
        f.classes = vec![
            abc::ClassInfo {
                init_method: 3,
                traits: vec![
                    slot_trait(6, Some(abc::DefaultValue::Undefined)),
                    method_trait(2, 2),
                ],
            },
            // Bar: init_method 7 has no body -> cinit skipped
            abc::ClassInfo { init_method: 7, traits: Vec::new() },
        ];
        f.scripts = vec![abc::ScriptInfo { init_method: 4, traits: Vec::new() }];
        f
    }

    #[test]
    fn classes_traits_and_instantiation() {
        let f = class_abc();
        let mut vm = Avm2::new();
        vm.run_abc(&f).unwrap();
        assert_eq!(vm.take_trace(), vec!["7".to_string(), "99".to_string()]);

        let foo = obj_of(&vm, "Foo");
        let bar = obj_of(&vm, "Bar");

        // cinit ran once with this = class object: static slot s = 5
        assert_eq!(vm.heap.lookup(foo, "s"), Some(Value::Number(5.0)));

        // static method on the class object, called with this = class
        let sg = vm.heap.lookup(foo, "staticGet").unwrap();
        let r = vm.call_value(&f, sg, Value::Object(foo), vec![], 0).unwrap();
        assert_eq!(num(&r), 4242.0);

        // instance: ctor set slot x via SetSlot; method call receives this
        let inst = obj(&vm.construct_instance(&f, foo, vec![], 0).unwrap());
        assert_eq!(vm.heap.lookup(inst, "x"), Some(Value::Number(7.0)));
        let gx = vm.heap.lookup(inst, "getX").unwrap();
        let r = vm.call_value(&f, gx, Value::Object(inst), vec![], 0).unwrap();
        assert_eq!(num(&r), 7.0);

        // subclass: inherited slot (via ConstructSuper), own slot, override
        let binst = obj(&vm.construct_instance(&f, bar, vec![], 0).unwrap());
        assert_eq!(vm.heap.lookup(binst, "x"), Some(Value::Number(7.0)));
        assert_eq!(vm.heap.lookup(binst, "y"), Some(Value::Number(8.0)));
        let bgx = vm.heap.lookup(binst, "getX").unwrap();
        let r = vm.call_value(&f, bgx, Value::Object(binst), vec![], 0).unwrap();
        assert_eq!(num(&r), 99.0);

        // a fresh base instance still uses the base method
        let inst2 = obj(&vm.construct_instance(&f, foo, vec![], 0).unwrap());
        let gx2 = vm.heap.lookup(inst2, "getX").unwrap();
        let r = vm.call_value(&f, gx2, Value::Object(inst2), vec![], 0).unwrap();
        assert_eq!(num(&r), 7.0);
    }

    #[test]
    fn dxns_stack_effects() {
        // DxnsLate pops the runtime namespace URI (Ruffle `op_dxns_late`): on
        // an empty stack it must underflow, proving the pop. Dxns is a no-op
        // and must not pop, so a lone Dxns runs clean. The methods carry the
        // SET_DXNS flag so body verification accepts the dxns opcodes.
        let mut f = empty_abc();
        let mut vm = Avm2::new();
        let mut m = method(0);
        m.flags = abc::method_flags::SET_DXNS;
        f.methods = vec![m];
        f.method_bodies = vec![body(0, 0, vec![0x07])]; // DxnsLate
        assert!(matches!(
            vm.call_method(&f, 0, Value::Undefined, vec![]),
            Err(Avm2Error::StackUnderflow { .. })
        ));
        f.method_bodies = vec![body(0, 0, vec![0x06, 0x00])]; // Dxns 0
        assert!(vm.call_method(&f, 0, Value::Undefined, vec![]).is_ok());
    }

    #[test]
    fn class_error_cases() {
        let mut f = empty_abc();
        f.constant_pool.strings = vec!["x".to_string()];
        f.constant_pool.multinames = vec![abc::Multiname::QName { namespace: 0, name: 0 }];
        f.methods = vec![method(0)];
        let mut vm = Avm2::new();

        // ConstructProp on a non-object
        f.method_bodies = vec![body(0, 0, vec![0x24, 0x01, 0x4a, 0x00, 0x00])];
        // Constructing through a primitive receiver: a catchable TypeError
        // (Flash reports TypeError, not an internal error).
        assert!(matches!(
            vm.call_method(&f, 0, Value::Undefined, vec![]),
            Err(Avm2Error::Threw { .. })
        ));

        // ConstructProp on an object that is not a class
        f.method_bodies = vec![body(0, 0, vec![0x64, 0x4a, 0x00, 0x00])];
        assert!(matches!(
            vm.call_method(&f, 0, Value::Undefined, vec![]),
            Err(Avm2Error::Threw { .. })
        ));

        // NewClass with an out-of-range class index: VerifyError #1060
        // (Ruffle "ClassInfo %1 exceeds class_count=%2.").
        f.method_bodies = vec![body(0, 0, vec![0x21, 0x58, 0x63])];
        assert!(matches!(
            vm.call_method(&f, 0, Value::Undefined, vec![]),
            Err(Avm2Error::Threw { .. })
        ));

        // ConstructSuper with no current class
        f.method_bodies = vec![body(0, 0, vec![0x49, 0x00])];
        assert!(matches!(
            vm.call_method(&f, 0, Value::Undefined, vec![]),
            Err(Avm2Error::InvalidIndex { .. })
        ));

        // SetSlot out of range
        f.method_bodies = vec![body(0, 0, vec![0x64, 0x24, 0x01, 0x6d, 0x63])];
        assert!(matches!(
            vm.call_method(&f, 0, Value::Undefined, vec![]),
            Err(Avm2Error::InvalidIndex { .. })
        ));

        // GetSuper on an object without a class -> Undefined (lenient)
        f.method_bodies = vec![body(0, 0, vec![0x64, 0x04, 0x00, 0x48])];
        let r = vm.call_method(&f, 0, Value::Undefined, vec![]).unwrap();
        assert_eq!(r, Value::Undefined);
    }

    #[test]
    fn scope_ops_and_init_delete_property() {
        let mut f = empty_abc();
        f.constant_pool.strings = vec!["p".to_string(), "q".to_string()];
        f.constant_pool.multinames = vec![
            abc::Multiname::QName { namespace: 0, name: 0 },
            abc::Multiname::QName { namespace: 0, name: 1 },
        ];
        f.methods = vec![method(0)];

        // GetGlobalScope; PushScope; GetGlobalScope; PushByte 5;
        // InitProperty "p" (object, value); GetLex "p"; FindPropStrict "p"
        // (scope object); Pop; PopScope; GetGlobalScope; DeleteProperty "p";
        // Pop; Pop; ReturnVoid
        let code = vec![
            0x64,       // GetGlobalScope
            0x30,       // PushScope
            0x64,       // GetGlobalScope (object)
            0x24, 0x05, // PushByte 5
            0x68, 0x00, // InitProperty "p" (pops object, value)
            0x60, 0x00, // GetLex "p" -> 5
            0x5d, 0x00, // FindPropStrict "p" -> global scope object
            0x29,       // Pop
            0x1d,       // PopScope
            0x64,       // GetGlobalScope
            0x6a, 0x00, // DeleteProperty "p" -> Bool(true)
            0x29,       // Pop
            0x29,       // Pop (the 5 from GetLex)
            0x47,       // ReturnVoid
        ];
        f.method_bodies = vec![body(0, 0, code)];
        let mut vm = Avm2::new();
        vm.call_method(&f, 0, Value::Undefined, vec![]).unwrap();
        assert_eq!(vm.heap.lookup(vm.global_scope, "p"), None);

        // deleting a missing dynamic property yields true (AS3 semantics:
        // `delete` succeeds unless the name is a fixed trait; matches the
        // corpus's proxy_deleteproperty `delete (p.normal_fn)()` case).
        let code2 = vec![0x64, 0x6a, 0x00, 0x48];
        f.method_bodies = vec![body(0, 0, code2)];
        let r = vm.call_method(&f, 0, Value::Undefined, vec![]).unwrap();
        assert_eq!(r, Value::Bool(true));

        // FindPropStrict on a missing name errors with a catchable
        // ReferenceError #1065 (Variable "q" is not defined).
        let code3 = vec![0x5d, 0x01];
        f.method_bodies = vec![body(0, 0, code3)];
        assert!(matches!(
            vm.call_method(&f, 0, Value::Undefined, vec![]),
            Err(Avm2Error::Threw { .. })
        ));

        // GetScopeObject (operand: scope depth, ignored by this slice) with
        // an empty scope stack yields the global scope
        let code4 = vec![0x65, 0x00, 0x48];
        f.method_bodies = vec![body(0, 0, code4)];
        let r = vm.call_method(&f, 0, Value::Undefined, vec![]).unwrap();
        assert_eq!(r, Value::Object(vm.global_scope));
    }

    #[test]
    fn run_abc_installs_script_traits() {
        let mut f = empty_abc();
        f.constant_pool.strings = vec!["g".to_string(), "trace".to_string()];
        f.constant_pool.ints = vec![77];
        f.constant_pool.multinames = vec![
            abc::Multiname::QName { namespace: 0, name: 0 }, // 0: g
            abc::Multiname::QName { namespace: 0, name: 1 }, // 1: trace
        ];
        f.methods = vec![method(0)];
        // script init: GetGlobalScope; GetLex "g"; CallPropVoid trace, 1; ReturnVoid
        f.method_bodies = vec![body(0, 0, vec![0x64, 0x60, 0x00, 0x4f, 0x01, 0x01, 0x47])];
        f.scripts = vec![abc::ScriptInfo {
            init_method: 0,
            traits: vec![slot_trait(0, Some(abc::DefaultValue::Int(0)))],
        }];

        let mut vm = Avm2::new();
        vm.run_abc(&f).unwrap();
        // the script trait's default (int pool 77) is visible via GetLex
        assert_eq!(vm.take_trace(), vec!["77".to_string()]);
        assert_eq!(vm.heap.lookup(vm.script_global, "g"), Some(Value::Number(77.0)));
    }

    #[test]
    fn forward_class_reference_and_cinit_timing() {
        // Sub (idx 0) extends Base (idx 1) — a forward reference within the
        // file. Sub's cinit adds 1 to its static slot 0 each time it runs.
        let mut f = empty_abc();
        f.constant_pool.strings = vec!["Sub".to_string(), "Base".to_string(), "s".to_string()];
        f.constant_pool.ints = vec![0];
        f.constant_pool.multinames = vec![
            abc::Multiname::QName { namespace: 0, name: 0 }, // 0: Sub
            abc::Multiname::QName { namespace: 0, name: 1 }, // 1: Base
            abc::Multiname::QName { namespace: 0, name: 2 }, // 2: s
        ];
        f.methods = vec![method(0); 5];
        f.method_bodies = vec![
            body(0, 0, vec![0x47]), // Sub ctor: empty
            body(1, 0, vec![0x47]), // Base ctor: empty
            // Sub cinit: class slot 0 += 1 (Dup: GetSlot/SetSlot consume the base)
            body(2, 0, vec![0xd0, 0x2a, 0x6c, 0x01, 0x24, 0x01, 0xa0, 0x6d, 0x01, 0x47]),
            body(3, 0, vec![0x47]), // script init: does nothing
            body(4, 0, vec![0x21, 0x58, 0x00, 0x47]), // NewClass 0; ReturnVoid
        ];
        f.instances = vec![
            abc::InstanceInfo {
                name: 0,      // "Sub"
                super_name: 1, // "Base" — forward reference
                flags: 0,
                protected_namespace: None,
                interfaces: Vec::new(),
                init_method: 0,
                traits: Vec::new(),
            },
            abc::InstanceInfo {
                name: 1,        // "Base"
                super_name: 50, // invalid -> root
                flags: 0,
                protected_namespace: None,
                interfaces: Vec::new(),
                init_method: 1,
                traits: Vec::new(),
            },
        ];
        f.classes = vec![
            abc::ClassInfo {
                init_method: 2, // Sub cinit
                traits: vec![slot_trait(2, Some(abc::DefaultValue::Int(0)))],
            },
            abc::ClassInfo { init_method: 51, traits: Vec::new() }, // Base: no cinit body
        ];
        f.scripts = vec![abc::ScriptInfo { init_method: 3, traits: Vec::new() }];

        let mut vm = Avm2::new();
        vm.run_abc(&f).unwrap();

        // Forward reference resolved: Sub linked to Base, prototypes chained.
        let sub_ci = *vm.class_by_name.get(&Rc::from("Sub")).expect("Sub registered");
        let base_ci = *vm.class_by_name.get(&Rc::from("Base")).expect("Base registered");
        assert_eq!(vm.classes[sub_ci].super_idx, Some(base_ci));
        let sub_proto = vm.classes[sub_ci].proto_obj;
        let base_proto = vm.classes[base_ci].proto_obj;
        assert_eq!(vm.heap.get(sub_proto).unwrap().prototype, Some(base_proto));

        // Class names pre-bound on the global for cross-script references.
        assert!(vm.heap.lookup(vm.script_global, "Sub").is_some());
        assert!(vm.heap.lookup(vm.script_global, "Base").is_some());

        // cinit did NOT run during pre-creation/linking.
        assert!(!vm.classes[sub_ci].initialized);
        assert_eq!(
            vm.heap.get_slot(vm.classes[sub_ci].class_obj, "s"),
            Some(&Value::Number(0.0))
        );

        // NewClass triggers cinit exactly once; a second NewClass is a no-op.
        vm.call_method(&f, 4, Value::Undefined, vec![]).unwrap();
        assert!(vm.classes[sub_ci].initialized);
        assert_eq!(
            vm.heap.get_slot(vm.classes[sub_ci].class_obj, "s"),
            Some(&Value::Number(1.0))
        );
        vm.call_method(&f, 4, Value::Undefined, vec![]).unwrap();
        assert_eq!(
            vm.heap.get_slot(vm.classes[sub_ci].class_obj, "s"),
            Some(&Value::Number(1.0))
        );
    }

    #[test]
    fn cross_abc_loading() {
        // ABC 1 defines Base1 at class idx 0; ABC 2 defines Sub2 — also at
        // class idx 0 — extending Base1 by name. Both must coexist in one
        // runtime, and Sub2 must link to Base1 across files.
        let mut a1 = empty_abc();
        a1.constant_pool.strings = vec!["Base1".to_string()];
        a1.constant_pool.multinames = vec![abc::Multiname::QName { namespace: 0, name: 0 }];
        a1.methods = vec![method(0)];
        a1.method_bodies = vec![body(0, 0, vec![0x47])];
        a1.instances = vec![abc::InstanceInfo {
            name: 0,
            super_name: 50,
            flags: 0,
            protected_namespace: None,
            interfaces: Vec::new(),
            init_method: 0,
            traits: Vec::new(),
        }];
        a1.classes = vec![abc::ClassInfo { init_method: 51, traits: Vec::new() }];

        let mut a2 = empty_abc();
        a2.constant_pool.strings = vec!["Sub2".to_string(), "Base1".to_string()];
        a2.constant_pool.multinames = vec![
            abc::Multiname::QName { namespace: 0, name: 0 }, // Sub2
            abc::Multiname::QName { namespace: 0, name: 1 }, // Base1
        ];
        a2.methods = vec![method(0)];
        a2.method_bodies = vec![body(0, 0, vec![0x47])];
        a2.instances = vec![abc::InstanceInfo {
            name: 0, // "Sub2" — same class index as Base1, different file
            super_name: 1,
            flags: 0,
            protected_namespace: None,
            interfaces: Vec::new(),
            init_method: 0,
            traits: Vec::new(),
        }];
        a2.classes = vec![abc::ClassInfo { init_method: 51, traits: Vec::new() }];

        let mut vm = Avm2::new();
        vm.run_abc(&a1).unwrap();
        vm.run_abc(&a2).unwrap();

        // Both idx-0 classes from different files coexist (epoch keying),
        // alongside the builtin table registered in `Avm2::new`.
        assert!(vm.class_by_name.contains_key(&Rc::from("Base1")));
        assert!(vm.class_by_name.contains_key(&Rc::from("Sub2")));
        let base1 = match vm.heap.lookup(vm.script_global, "Base1") {
            Some(Value::Object(id)) => id,
            other => panic!("Base1 not bound: {other:?}"),
        };
        let sub2 = match vm.heap.lookup(vm.script_global, "Sub2") {
            Some(Value::Object(id)) => id,
            other => panic!("Sub2 not bound: {other:?}"),
        };
        // Sub2 linked to Base1 across ABCs.
        let ci = *vm.class_idx_by_obj.get(&sub2).unwrap();
        let bci = *vm.class_idx_by_obj.get(&base1).unwrap();
        assert_eq!(&*vm.classes[ci].name, "Sub2");
        assert_eq!(vm.classes[ci].super_idx, Some(bci));
        assert_eq!(&*vm.classes[bci].name, "Base1");
    }

    #[test]
    fn newobject_and_type_ops() {
        let mut f = empty_abc();
        f.constant_pool.strings = vec!["x".to_string(), "trace".to_string(), "hi".to_string()];
        f.constant_pool.multinames = vec![
            abc::Multiname::QName { namespace: 0, name: 0 }, // x
            abc::Multiname::QName { namespace: 0, name: 1 }, // trace
        ];
        f.methods = vec![method(0); 3];
        f.method_bodies = vec![
            // 0: PushString "x"; PushByte 5; NewObject 1; ReturnValue
            body(0, 0, vec![0x2c, 0x00, 0x24, 0x05, 0x55, 0x01, 0x48]),
            // 1: GetGlobalScope; PushString "hi"; CallPropLex trace, 1; ReturnVoid
            body(1, 0, vec![0x64, 0x2c, 0x02, 0x4c, 0x01, 0x01, 0x47]),
            // 2: PushUndefined; AsType "x"; ReturnValue -> Null
            body(2, 0, vec![0x21, 0x86, 0x00, 0x48]),
        ];
        let mut vm = Avm2::new();

        let r = vm.call_method(&f, 0, Value::Undefined, vec![]).unwrap();
        let id = obj(&r);
        assert_eq!(vm.heap.lookup(id, "x"), Some(Value::Number(5.0)));

        vm.call_method(&f, 1, Value::Undefined, vec![]).unwrap();
        assert_eq!(vm.take_trace(), vec!["hi".to_string()]);

        let r2 = vm.call_method(&f, 2, Value::Undefined, vec![]).unwrap();
        assert_eq!(r2, Value::Null);
    }

    #[test]
    fn domain_memory_opcodes_use_default_memory_and_stack_order() {
        let mut f = empty_abc();
        f.methods = vec![method(0)];
        // si8(42, 0); li8(0); return
        f.method_bodies = vec![body(
            0,
            0,
            vec![0x24, 42, 0x24, 0, 0x3a, 0x24, 0, 0x35, 0x48],
        )];
        let mut vm = Avm2::new();
        assert_eq!(
            vm.call_method(&f, 0, Value::Undefined, vec![]).unwrap(),
            Value::Number(42.0)
        );
        let domain = vm.current_application_domain().unwrap();
        assert!(!vm.domain_memory.contains_key(&domain));
        assert!(vm.default_domain_memory.contains_key(&domain));

        let bytearray_ci = vm.class_by_name["ByteArray"];
        let short = obj(&vm
            .construct_instance(&f, vm.classes[bytearray_ci].class_obj, vec![], 0)
            .unwrap());
        vm.heap
            .get_mut(short)
            .unwrap()
            .bytearray
            .as_mut()
            .unwrap()
            .set_length(1);
        let err = vm
            .set_property_vm(&f, domain, "domainMemory", Value::Object(short), 0)
            .expect_err("domain memory shorter than 1024 bytes must fail");
        match err {
            Avm2Error::Threw { value: Value::Object(id), .. } => {
                assert!(vm.format_error_object(id).contains("Error #1504"));
            }
            other => panic!("unexpected short-memory error: {other:?}"),
        }
        let domain_ci = vm.class_by_name["ApplicationDomain"];
        assert_eq!(
            vm.heap.lookup(vm.classes[domain_ci].class_obj, "MIN_DOMAIN_MEMORY_LENGTH"),
            Some(Value::Number(1024.0))
        );
    }

    #[test]
    fn domain_memory_casi32_compare_swap_and_bounds() {
        let mut vm = Avm2::new();
        let f = empty_abc();
        let bytearray_ci = vm.class_by_name["ByteArray"];
        let memory = obj(&vm
            .construct_instance(&f, vm.classes[bytearray_ci].class_obj, vec![], 0)
            .unwrap());
        vm.heap
            .get_mut(memory)
            .unwrap()
            .bytearray
            .as_mut()
            .unwrap()
            .set_length(1024);
        let domain = vm.current_application_domain().unwrap();
        vm.set_property_vm(
            &f,
            domain,
            "domainMemory",
            Value::Object(memory),
            0,
        )
        .unwrap();

        let old = vm
            .domain_memory_casi32(
                &[
                    Value::Number(0.0),
                    Value::Number(0.0),
                    Value::Number(0x0102_0304 as f64),
                ],
                0,
            )
            .unwrap();
        assert_eq!(old, Value::Number(0.0));
        assert_eq!(
            &vm.heap.get(memory).unwrap().bytearray.as_ref().unwrap().bytes[..4],
            &[4, 3, 2, 1]
        );

        let old = vm
            .domain_memory_casi32(
                &[
                    Value::Number(0.0),
                    Value::Number(0x0102_0304 as f64),
                    Value::Number(0x0506_0708 as f64),
                ],
                0,
            )
            .unwrap();
        assert_eq!(old, Value::Number(0x0102_0304 as f64));
        assert_eq!(
            &vm.heap.get(memory).unwrap().bytearray.as_ref().unwrap().bytes[..4],
            &[8, 7, 6, 5]
        );

        for address in [2.0, 1024.0, -4.0] {
            let err = vm
                .domain_memory_casi32(
                    &[Value::Number(address), Value::Number(0.0), Value::Number(0.0)],
                    0,
                )
                .expect_err("invalid domain-memory address must fail");
            match err {
                Avm2Error::Threw { value: Value::Object(id), .. } => {
                    assert!(vm.format_error_object(id).contains("Error #1506"));
                }
                other => panic!("unexpected domain-memory error: {other:?}"),
            }
        }
    }

    #[test]
    fn abstract_builtin_classes_have_flash_construction_errors() {
        let mut vm = Avm2::new();
        let f = empty_abc();
        for (name, expected) in [
            ("Accessibility", "Error #2012: Accessibility$ class cannot be instantiated."),
            ("DisplayObject", "Error #2012: DisplayObject$ class cannot be instantiated."),
            ("MorphShape", "Error #2012: MorphShape$ class cannot be instantiated."),
            ("Class", "Error #1115: Class$ is not a constructor."),
            ("Math", "Error #1076: Math is not a constructor."),
        ] {
            let ci = *vm.class_by_name.get(name).unwrap_or_else(|| panic!("missing {name}"));
            let class_obj = vm.classes[ci].class_obj;
            let err = vm
                .construct_instance(&f, class_obj, vec![], 0)
                .expect_err("abstract builtin must not construct");
            match err {
                Avm2Error::Threw { value: Value::Object(id), .. } => {
                    assert!(vm.format_error_object(id).contains(expected), "{name}: {}", vm.format_error_object(id));
                }
                other => panic!("unexpected error for {name}: {other:?}"),
            }
        }
        let accessibility = vm.class_by_name["Accessibility"];
        let class_obj = vm.classes[accessibility].class_obj;
        assert_eq!(
            vm.heap.lookup(class_obj, "active"),
            Some(Value::Bool(false))
        );

        // The SWF timeline can place a MorphShape even though ActionScript
        // cannot invoke its public constructor directly.
        let morph = vm.class_by_name["MorphShape"];
        let class_obj = vm.classes[morph].class_obj;
        let Value::Object(id) = vm
            .construct_timeline_instance(&f, class_obj, vec![], 0)
            .expect("timeline-created MorphShape must be constructible")
        else {
            panic!("timeline-created MorphShape must be an object");
        };
        assert!(vm.heap.get(id).unwrap().display.is_some());
    }

    #[test]
    fn builtin_object_exists() {
        let mut vm = Avm2::new();
        for name in ["Object", "Class", "Function", "String", "Number", "int", "uint", "Boolean", "Array", "Namespace"] {
            let v = vm.heap.lookup(vm.global_scope, name).unwrap_or_else(|| panic!("{name} not bound on global"));
            let id = obj(&v);
            assert!(vm.class_idx_by_obj.contains_key(&id), "{name} is not a class object");
        }
        // Object is the root of the builtin hierarchy.
        let object_id = obj(&vm.heap.lookup(vm.global_scope, "Object").unwrap());
        let oci = *vm.class_idx_by_obj.get(&object_id).unwrap();
        assert!(vm.classes[oci].super_idx.is_none());
        // String extends Object; int extends Number; Number extends Object.
        let string_id = obj(&vm.heap.lookup(vm.global_scope, "String").unwrap());
        let sci = *vm.class_idx_by_obj.get(&string_id).unwrap();
        assert_eq!(vm.classes[sci].super_idx, Some(oci));
        let int_id = obj(&vm.heap.lookup(vm.global_scope, "int").unwrap());
        let iici = *vm.class_idx_by_obj.get(&int_id).unwrap();
        let num_id = obj(&vm.heap.lookup(vm.global_scope, "Number").unwrap());
        let nci = *vm.class_idx_by_obj.get(&num_id).unwrap();
        assert_eq!(vm.classes[iici].super_idx, Some(nci));
        assert_eq!(vm.classes[nci].super_idx, Some(oci));
        // int instances type-match int, Number and Object via the proto chain.
        let _ = vm_class_of(&vm, int_id);
        let int_proto = vm.classes[iici].proto_obj;
        let inst = vm.heap.allocate(ScriptObject { prototype: Some(int_proto), ..Default::default() });
        assert!(vm.type_matches(&Value::Object(inst), "int"));
        assert!(vm.type_matches(&Value::Object(inst), "Number"));
        assert!(vm.type_matches(&Value::Object(inst), "Object"));
    }

    fn vm_class_of(vm: &Avm2, class_id: ObjId) -> ObjId {
        let ci = *vm.class_idx_by_obj.get(&class_id).unwrap();
        vm.classes[ci].class_obj
    }

    #[test]
    fn class_extends_builtin_object() {
        // Foo (user class) extends the builtin Object by name.
        let mut f = empty_abc();
        f.constant_pool.strings = vec!["Foo".to_string(), "Object".to_string(), "x".to_string()];
        f.constant_pool.multinames = vec![
            abc::Multiname::QName { namespace: 0, name: 0 }, // Foo
            abc::Multiname::QName { namespace: 0, name: 1 }, // Object
            abc::Multiname::QName { namespace: 0, name: 2 }, // x
        ];
        f.methods = vec![method(0); 2];
        f.method_bodies = vec![body(0, 0, vec![0x47]), body(1, 0, vec![0x47])];
        f.instances = vec![abc::InstanceInfo {
            name: 0,
            super_name: 1, // "Object" — resolved against the builtin table
            flags: 0,
            protected_namespace: None,
            interfaces: Vec::new(),
            init_method: 0,
            traits: vec![slot_trait(2, None)],
        }];
        f.classes = vec![abc::ClassInfo { init_method: 51, traits: Vec::new() }];

        let mut vm = Avm2::new();
        vm.run_abc(&f).unwrap();

        let foo_ci = *vm.class_by_name.get(&Rc::from("Foo")).expect("Foo registered");
        let oci = *vm.class_by_name.get(&Rc::from("Object")).expect("Object registered");
        // Prototype chains link into the builtin.
        assert_eq!(
            vm.heap.get(vm.classes[foo_ci].proto_obj).unwrap().prototype,
            Some(vm.classes[oci].proto_obj)
        );
        assert_eq!(
            vm.heap.get(vm.classes[foo_ci].class_obj).unwrap().prototype,
            Some(vm.classes[oci].class_obj)
        );
        // Object adds no slots, so Foo's slot layout starts at 0.
        assert_eq!(vm.classes[foo_ci].slot_base, 0);
        assert_eq!(vm.classes[foo_ci].slot_count, 1);

        // Instances get the laid-out slot and match both names via istype.
        let inst = obj(&vm.construct_instance(&f, vm.classes[foo_ci].class_obj, vec![], 0).unwrap());
        assert_eq!(vm.heap.get_slot(inst, "x"), Some(&Value::Undefined));
        assert!(vm.type_matches(&Value::Object(inst), "Foo"));
        assert!(vm.type_matches(&Value::Object(inst), "Object"));
        assert!(!vm.type_matches(&Value::Object(inst), "String"));
    }

    #[test]
    fn construct_and_getlex_object() {
        let mut f = empty_abc();
        f.constant_pool.strings = vec!["Object".to_string()];
        f.constant_pool.multinames = vec![abc::Multiname::QName { namespace: 0, name: 0 }];
        f.methods = vec![method(0); 2];
        f.method_bodies = vec![
            // 0: GetLex Object; PushScope; ReturnVoid — the MDI pattern.
            body(0, 0, vec![0x60, 0x00, 0x30, 0x47]),
            // 1: FindPropStrict Object; ConstructProp Object, 0; ReturnValue.
            body(1, 0, vec![0x5d, 0x00, 0x4a, 0x00, 0x00, 0x48]),
        ];
        let mut vm = Avm2::new();

        // getlex Object + pushscope must not error.
        vm.call_method(&f, 0, Value::Object(vm.global_scope), vec![]).unwrap();

        // ConstructProp on the builtin Object class produces a linked instance.
        let r = vm.call_method(&f, 1, Value::Undefined, vec![]).unwrap();
        let id = obj(&r);
        let object_id = obj(&vm.heap.lookup(vm.global_scope, "Object").unwrap());
        let oci = *vm.class_idx_by_obj.get(&object_id).unwrap();
        assert_eq!(vm.heap.get(id).unwrap().prototype, Some(vm.classes[oci].proto_obj));
        assert!(vm.type_matches(&r, "Object"));
    }

    #[test]
    fn class_object_call_coerces() {
        // Class objects are callable with exactly one argument: the value is
        // coerced to the class type (Object = identity; String/Boolean coerce),
        // mirroring Ruffle's `ClassObject::call`.
        let mut f = empty_abc();
        f.constant_pool.strings =
            vec!["Object".to_string(), "String".to_string(), "Boolean".to_string()];
        f.constant_pool.ints = vec![7, 0]; // PushInt operands index the int pool
        f.constant_pool.multinames = vec![
            abc::Multiname::QName { namespace: 0, name: 0 }, // Object
            abc::Multiname::QName { namespace: 0, name: 1 }, // String
            abc::Multiname::QName { namespace: 0, name: 2 }, // Boolean
        ];
        f.methods = vec![method(0); 3];
        f.method_bodies = vec![
            // 0: Object(7) -> 7   (PushInt 0 = ints[0] = 7)
            body(0, 0, vec![0x60, 0x00, 0x21, 0x2d, 0x00, 0x41, 0x01, 0x48]),
            // 1: String(7) -> "7"
            body(1, 0, vec![0x60, 0x01, 0x21, 0x2d, 0x00, 0x41, 0x01, 0x48]),
            // 2: Boolean(0) -> false   (PushInt 1 = ints[1] = 0)
            body(2, 0, vec![0x60, 0x02, 0x21, 0x2d, 0x01, 0x41, 0x01, 0x48]),
        ];
        let mut vm = Avm2::new();

        let r = vm.call_method(&f, 0, Value::Undefined, vec![]).unwrap();
        assert_eq!(r, Value::Number(7.0));
        let r = vm.call_method(&f, 1, Value::Undefined, vec![]).unwrap();
        assert_eq!(r, Value::String(Rc::from("7")));
        let r = vm.call_method(&f, 2, Value::Undefined, vec![]).unwrap();
        assert_eq!(r, Value::Bool(false));
    }

    #[test]
    fn lazy_name_getproperty_pops_stack() {
        // `getproperty` with a late (MultinameL) operand pops the property
        // name off the stack instead of reading it from the constant pool.
        let mut f = empty_abc();
        f.constant_pool.strings = vec!["foo".to_string()];
        f.constant_pool.multinames = vec![abc::Multiname::MultinameL { namespace_set: 0 }];
        f.methods = vec![method(0)];
        // GetGlobalScope; PushString "foo"; GetProperty <MultinameL>; ReturnValue
        f.method_bodies = vec![body(0, 0, vec![0x64, 0x2c, 0x00, 0x66, 0x00, 0x48])];
        let mut vm = Avm2::new();
        vm.heap.set_prop(vm.global_scope, Rc::from("foo"), Value::Number(42.0));

        let r = vm.call_method(&f, 0, Value::Undefined, vec![]).unwrap();
        assert_eq!(r, Value::Number(42.0));
    }

    #[test]
    fn qualified_names_fall_back_to_local_properties_and_scopes() {
        let abc = empty_abc();
        let mut vm = Avm2::new();
        let ci = vm.class_by_name["EventDispatcher"];
        let prototype = vm.classes[ci].proto_obj;
        let id = vm.heap.allocate(ScriptObject {
            prototype: Some(prototype),
            ..Default::default()
        });

        // Interface-qualified playerglobal calls resolve through the
        // implementing object's prototype, including builtin methods.
        let value = vm
            .resolve_property(
                &abc,
                &Value::Object(id),
                "flash.events:IEventDispatcher::dispatchEvent",
                0,
            )
            .unwrap();
        match value {
            Value::Object(fid) => assert_eq!(
                vm.heap.get(fid).unwrap().builtin,
                Some(BuiltinFn::EventDispatch)
            ),
            other => panic!("expected dispatchEvent function, got {other:?}"),
        }

        // An explicitly stored qualified property still wins over the local
        // fallback; fallback is not a blanket renaming of multinames.
        vm.heap.set_prop(
            id,
            Rc::from("flash.events:IEventDispatcher::dispatchEvent"),
            Value::Number(42.0),
        );
        assert_eq!(
            vm.resolve_property(
                &abc,
                &Value::Object(id),
                "flash.events:IEventDispatcher::dispatchEvent",
                0,
            )
            .unwrap(),
            Value::Number(42.0)
        );

        // GetLex/FindPropStrict use the same two-pass rule across scopes.
        let scope = vm.heap.allocate(ScriptObject::default());
        vm.heap
            .set_prop(scope, Rc::from("localValue"), Value::Number(7.0));
        vm.scopes.push(scope);
        assert_eq!(
            vm.lookup_scoped("example.ns::localValue"),
            Some(Value::Number(7.0))
        );
        assert_eq!(
            vm.find_scope_object(&abc, "example.ns::localValue"),
            Some(scope)
        );
    }

    #[test]
    fn newarray_stores_elements() {
        // `newarray N` builds an array: elements land as numeric props plus a
        // `length`, and the instance prototypes from the builtin Array.
        let mut f = empty_abc();
        f.constant_pool.ints = vec![10, 20]; // PushInt operands index the int pool
        f.methods = vec![method(0)];
        // PushInt 0 (=10); PushInt 1 (=20); NewArray 2; ReturnValue
        f.method_bodies = vec![body(0, 0, vec![0x2d, 0x00, 0x2d, 0x01, 0x56, 0x02, 0x48])];
        let mut vm = Avm2::new();

        let r = vm.call_method(&f, 0, Value::Undefined, vec![]).unwrap();
        let id = obj(&r);
        assert_eq!(vm.heap.lookup(id, "0"), Some(Value::Number(10.0)));
        assert_eq!(vm.heap.lookup(id, "1"), Some(Value::Number(20.0)));
        assert_eq!(vm.heap.lookup(id, "length"), Some(Value::Number(2.0)));
        let arr = obj(&vm.heap.lookup(vm.global_scope, "Array").unwrap());
        let aci = *vm.class_idx_by_obj.get(&arr).unwrap();
        assert_eq!(vm.heap.get(id).unwrap().prototype, Some(vm.classes[aci].proto_obj));
    }

    #[test]
    fn getscopeobject_uses_current_frame() {
        // A nested call's `getscopeobject i` must index the CURRENT activation's
        // scope frame (`scopes[frame_base + i]`), not caller frames. The inner
        // method pushes its own fresh object as a scope and reads it back with
        // `getscopeobject 0`; the result must be that object, not the caller's
        // global scope (which sits at index 0 of the shared stack).
        let mut f = empty_abc();
        f.methods = vec![method(0), method(0)];
        f.method_bodies = vec![
            // 0 (outer): GetGlobalScope; PushScope; NewFunction 1; Call 0; ReturnValue
            body(0, 0, vec![0x64, 0x30, 0x40, 0x01, 0x21, 0x41, 0x00, 0x48]),
            // 1 (inner): NewObject 0; PushScope; GetScopeObject 0; ReturnValue
            body(1, 0, vec![0x55, 0x00, 0x30, 0x65, 0x00, 0x48]),
        ];
        let mut vm = Avm2::new();

        let r = vm.call_method(&f, 0, Value::Undefined, vec![]).unwrap();
        // The inner frame's scope (a fresh object), not the caller's global.
        assert_ne!(obj(&r), vm.global_scope);
    }

    #[test]
    fn exception_try_catch_and_newcatch() {
        // try { throw 7; } catch (e) { trace(e); } using the compiled catch
        // prologue: exception table pushes the thrown value on the handler
        // stack; NewCatch creates the catch activation object with one slot
        // named by the exception's variable; SetSlot stores the value; the
        // catch body reads it back via GetProperty.
        let mut f = empty_abc();
        f.constant_pool.strings = vec!["trace".to_string(), "e".to_string()];
        f.constant_pool.multinames = vec![
            abc::Multiname::QName { namespace: 0, name: 0 }, // 0: trace
            abc::Multiname::QName { namespace: 0, name: 1 }, // 1: e
        ];
        f.methods = vec![method(0)];
        f.scripts = vec![abc::ScriptInfo { init_method: 0, traits: Vec::new() }];
        let mut b = body(
            0,
            2,
            vec![
                0x24, 0x07, // PushByte 7
                0x03, // Throw
                // handler (offset 3), initial stack [7]
                0x5a, 0x00, // NewCatch 0 -> [7, catchObj]
                0x2a, // Dup -> [7, catchObj, catchObj]
                0x63, 0x01, // SetLocal 1 -> locals[1] = catchObj
                0x2b, // Swap -> [catchObj, 7]
                0x6d, 0x01, // SetSlot 1 -> catchObj.slot0 = 7
                0x62, 0x01, // GetLocal 1
                0x66, 0x01, // GetProperty "e" -> 7
                0x63, 0x01, // SetLocal 1 = 7
                0x64, // GetGlobalScope
                0x62, 0x01, // GetLocal 1
                0x4f, 0x00, 0x01, // CallPropVoid trace, 1
                0x47, // ReturnVoid
            ],
        );
        b.exceptions = vec![abc::Exception {
            from_offset: 0,
            to_offset: 3,
            target_offset: 3,
            type_name: 0,
            variable_name: 1,
        }];
        f.method_bodies = vec![b];
        let mut vm = Avm2::new();
        vm.run_abc(&f).unwrap();
        assert_eq!(vm.take_trace(), vec!["7".to_string()]);

        // Typed catch only matches when the thrown value matches the type;
        // a mismatching type rethrows.
        let mut g = f.clone();
        g.constant_pool.strings = vec!["trace".to_string(), "e".to_string(), "String".to_string()];
        g.constant_pool.multinames.push(abc::Multiname::QName { namespace: 0, name: 2 });
        g.method_bodies[0].exceptions[0].type_name = 2;
        // thrown value is a Number, not a String, so it must propagate
        let mut vm2 = Avm2::new();
        assert!(matches!(vm2.run_abc(&g), Err(Avm2Error::Threw { value: Value::Number(_), .. })));
        // matching type catches: throw "boom" and trace it through the same
        // catch body (the exception table catches strings too).
        let mut h = g.clone();
        h.constant_pool.strings = vec![
            "trace".to_string(), "e".to_string(), "String".to_string(), "boom".to_string(),
        ];
        // pushstring "boom" (0x2c, 3); Throw at offset 2; handler at offset 3.
        let mut b = body(
            0,
            2,
            vec![
                0x2c, 0x03, // PushString "boom"
                0x03, // Throw
                // handler offset 3
                0x5a, 0x00, 0x2a, 0x63, 0x01, 0x2b, 0x6d, 0x01,
                0x62, 0x01, 0x66, 0x01, 0x63, 0x01,
                0x64, 0x62, 0x01, 0x4f, 0x00, 0x01, 0x47,
            ],
        );
        b.exceptions = vec![abc::Exception {
            from_offset: 0,
            to_offset: 3,
            target_offset: 3,
            type_name: 2,
            variable_name: 1,
        }];
        h.method_bodies = vec![b];
        let mut vm3 = Avm2::new();
        vm3.run_abc(&h).unwrap();
        assert_eq!(vm3.take_trace(), vec!["boom".to_string()]);
    }

    #[test]
    fn mdi_script_probe() {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../assets/flexlib/examples/MDI/MDI_Sample.swf");
        let data = std::fs::read(&path)
            .unwrap_or_else(|e| panic!("{}: {e}", path.display()));
        let swf = crate::swf::parse_swf(&data).expect("MDI_Sample.swf parses");
        let mut vm = Avm2::new();
        let mut parsed = Vec::new();
        for t in &swf.tags {
            if let crate::swf::Tag::DoAbc { name, data, .. } = t {
                let abc = match crate::abc::AbcFile::parse(data) {
                    Ok(a) => a,
                    Err(e) => { eprintln!("{name}: ABC parse error {e:?}"); continue; }
                };
                match vm.run_abc(&abc) {
                    Ok(()) => eprintln!(
                        "{name}: OK ({} scripts, {} classes) trace={:?}",
                        abc.scripts.len(), abc.instances.len(), vm.take_trace()
                    ),
                    Err(e) => eprintln!(
                        "{name}: run error {e:?} ({} scripts, {} classes)",
                        abc.scripts.len(), abc.instances.len()
                    ),
                }
                parsed.push((name.clone(), abc));
            }
        }
        let doc_name = swf.tags.iter().find_map(|tag| match tag {
            crate::swf::Tag::SymbolClass(classes) => classes
                .iter()
                .find(|(id, n)| *id == 0 && !n.is_empty())
                .map(|(_, n)| n.clone()),
            _ => None,
        });
        eprintln!("doc_name={doc_name:?}");
        if let Some(doc_name) = doc_name {
            for (label, abc) in &parsed {
                let r = vm.instantiate_by_name(abc, &doc_name);
                eprintln!("instantiate in {label}: {r:?} trace={:?}", vm.take_trace());
                if matches!(r, Ok(true)) { break; }
            }
        }
    }
}