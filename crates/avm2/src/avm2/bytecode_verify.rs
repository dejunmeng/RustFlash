// Bytecode verification for AVM2 method bodies (Ruffle `verify.rs` +
// `optimizer/type_aware.rs` semantics), producing catchable `VerifyError`
// failures. Runs once per decoded body (see `decode_body`), with the error
// thrown on every call of the offending method, like Flash.
//
// Checks (message ids match `avm2_error_messages.rs`):
// * #1021 — every branch/switch/exception target must land on an
//   instruction start (`pos_of` key).
// * #1015 — `dxns`/`dxnslate` in a method without the HAS_DXNS flag.
// * #1032 — `pushstring`/`pushint`/`pushuint`/`pushdouble` operand index 0
//   or past the pool (Ruffle `pool_*_or_err`: index 0 is invalid for these
//   opcodes even though name resolution allows it).
// * #1060 — `newclass` operand past the class count.
// * #1023 / #1030 — abstract interpretation of the operand stack: depth
//   over `max_stack` is a stack overflow, and a step reached with two
//   different depths (including exception-handler targets) is unbalanced.
// * #1011 — an illegal opcode byte in the stream (captured at decode).
//
// Only *reachable* code is checked (unreachable overflows must not throw).



/// A verification failure; formatted into a `VerifyError` object by
/// `Avm2::verify_failure_error`.
#[derive(Clone, Debug, PartialEq)]
pub enum VerifyFailure {
    /// #1021: a branch/switch/exception target is not an instruction start.
    BranchTarget,
    /// #1015: dxns in a method without the HAS_DXNS flag.
    DxnsFlag,
    /// #1032: constant-pool operand out of range.
    CpoolIndex { index: u32, len: u32 },
    /// #1060: newclass operand past the class count.
    ClassInfoIndex { index: u32, count: u32 },
    /// #1023: stack overflow.
    StackOverflow,
    /// #1030: stack depth unbalanced at a merge point.
    StackUnbalanced { first: u32, second: u32 },
    /// #1011: illegal opcode byte.
    IllegalOpcode { byte: u8, offset: usize },
    /// #1020: a reachable path falls off the end of the method.
    CodeFallOff,
    /// #1058: an operand's static type is wrong for the opcode.
    IllegalOperandType { expected: &'static str },
    /// #1051: GetSlot/SetSlot base is an explicit `*` (no vtable).
    EarlyBinding,
    /// #1026: slot index past the base class's slot count.
    SlotRange { slot: u32, count: u32, class: String },
}

/// True for instructions that end control flow (no fall-through).
fn is_terminator(op: &abc::Op) -> bool {
    matches!(
        op,
        abc::Op::Jump { .. }
            | abc::Op::ReturnValue
            | abc::Op::ReturnVoid
            | abc::Op::Throw
            | abc::Op::LookupSwitch { .. }
    )
}

/// Branch targets (absolute byte offsets) of one instruction.
fn branch_targets(op: &abc::Op) -> Vec<i32> {
    match op {
        abc::Op::Jump { offset }
        | abc::Op::IfTrue { offset }
        | abc::Op::IfFalse { offset }
        | abc::Op::IfEq { offset }
        | abc::Op::IfNe { offset }
        | abc::Op::IfLt { offset }
        | abc::Op::IfLe { offset }
        | abc::Op::IfGt { offset }
        | abc::Op::IfGe { offset }
        | abc::Op::IfNge { offset }
        | abc::Op::IfNgt { offset }
        | abc::Op::IfNle { offset }
        | abc::Op::IfNlt { offset }
        | abc::Op::IfStrictEq { offset }
        | abc::Op::IfStrictNe { offset } => vec![*offset],
        abc::Op::LookupSwitch { default_offset, case_offsets } => {
            let mut out = vec![*default_offset];
            out.extend_from_slice(case_offsets);
            out
        }
        _ => Vec::new(),
    }
}

// Extra stack values a runtime ("lazy") multiname pops as the dynamic
// name/namespace (Ruffle `pop_dynamic_key`): RTQNameL/LA pop name+namespace,
// the other runtime kinds pop the name only.
fn mn_lazy_pops(abc: &abc::AbcFile, index: u32) -> i32 {
    match abc.multiname(index) {
        Some(abc::Multiname::RTQNameL) | Some(abc::Multiname::RTQNameLA) => 2,
        Some(abc::Multiname::RTQName { .. })
        | Some(abc::Multiname::RTQNameA { .. })
        | Some(abc::Multiname::MultinameL { .. })
        | Some(abc::Multiname::MultinameLA { .. }) => 1,
        _ => 0,
    }
}

// Instructions that cannot throw (conservative set: everything else is
// assumed throw-capable, e.g. `increment` may call valueOf).
fn op_is_safe(op: &abc::Op) -> bool {
    use abc::Op as O;
    matches!(
        op,
        O::Bkpt
            | O::BkptLine { .. }
            | O::Debug { .. }
            | O::DebugFile { .. }
            | O::DebugLine { .. }
            | O::Label
            | O::Nop
            | O::Timestamp
            | O::PushByte { .. }
            | O::PushShort { .. }
            | O::PushInt { .. }
            | O::PushUint { .. }
            | O::PushDouble { .. }
            | O::PushString { .. }
            | O::PushNamespace { .. }
            | O::PushTrue
            | O::PushFalse
            | O::PushNull
            | O::PushNaN
            | O::PushUndefined
            | O::Pop
            | O::Dup
            | O::Swap
            | O::Jump { .. }
            | O::ReturnVoid
            | O::GetLocal { .. }
            | O::SetLocal { .. }
            | O::Kill { .. }
            | O::IncLocal { .. }
            | O::IncLocalI { .. }
            | O::DecLocal { .. }
            | O::DecLocalI { .. }
            | O::GetGlobalScope
            | O::GetScopeObject { .. }
    )
}

/// `(values popped, values pushed)` for one decoded instruction (AVM2 spec:
/// `constructsuper`'s receiver is `this`, `callstatic`'s receiver is the
/// global scope).
fn op_effect(op: &abc::Op, abc: &abc::AbcFile) -> (i32, i32) {
    use abc::Op as O;
    match op {
        // stack-neutral
        O::Bkpt
        | O::BkptLine { .. }
        | O::Debug { .. }
        | O::DebugFile { .. }
        | O::DebugLine { .. }
        | O::Label
        | O::Nop
        | O::Timestamp
        | O::PopScope
        | O::ReturnVoid
        | O::IncLocal { .. }
        | O::IncLocalI { .. }
        | O::DecLocal { .. }
        | O::DecLocalI { .. }
        | O::Kill { .. }
        | O::Jump { .. } => (0, 0),

        // producers
        O::PushByte { .. }
        | O::PushShort { .. }
        | O::PushInt { .. }
        | O::PushUint { .. }
        | O::PushDouble { .. }
        | O::PushString { .. }
        | O::PushNamespace { .. }
        | O::PushTrue
        | O::PushFalse
        | O::PushNull
        | O::PushNaN
        | O::PushUndefined
        | O::GetGlobalScope
        | O::GetLocal { .. }
        | O::GetOuterScope { .. }
        | O::GetScopeObject { .. }
        | O::NewActivation
        | O::NewCatch { .. }
        | O::NewFunction { .. }
        | O::FindDef { .. }
        | O::GetLex { .. } => (0, 1),
        O::FindProperty { index } | O::FindPropStrict { index } => {
            (mn_lazy_pops(abc, *index), 1)
        }

        // consumers without push
        O::Pop | O::ReturnValue | O::Throw | O::SetLocal { .. } | O::PushWith | O::PushScope
        | O::Dxns { .. }
        | O::DxnsLate => (1, 0),

        // iterators
        O::NextName | O::NextValue => (2, 1),
        O::IsType { .. } => (1, 1),

        // unary 1 -> 1
        O::AddI
        | O::Add
        | O::BitAnd
        | O::BitNot
        | O::BitOr
        | O::BitXor
        | O::Decrement
        | O::DecrementI
        | O::Divide
        | O::Equals
        | O::EscXAttr
        | O::EscXElem
        | O::GreaterThan
        | O::GreaterEquals
        | O::In
        | O::Increment
        | O::IncrementI
        | O::InstanceOf
        | O::IsTypeLate
        | O::LShift
        | O::LessThan
        | O::LessEquals
        | O::Modulo
        | O::Multiply
        | O::MultiplyI
        | O::Negate
        | O::NegateI
        | O::Not
        | O::RShift
        | O::StrictEquals
        | O::Subtract
        | O::SubtractI
        | O::URShift
        | O::AsTypeLate
        | O::Sxi1
        | O::Sxi16
        | O::Sxi8
        | O::TypeOf
        | O::CheckFilter
        | O::CoerceA
        | O::CoerceB
        | O::CoerceD
        | O::CoerceI
        | O::CoerceO
        | O::CoerceS
        | O::CoerceU
        | O::ConvertB
        | O::ConvertD
        | O::ConvertI
        | O::ConvertO
        | O::ConvertS
        | O::ConvertU
        | O::AsType { .. }
        | O::Coerce { .. } => {
            if matches!(
                op,
                O::Add | O::AddI | O::BitAnd | O::BitOr | O::BitXor | O::Divide | O::Equals
                    | O::GreaterThan | O::GreaterEquals | O::In | O::InstanceOf | O::IsTypeLate
                    | O::LShift | O::LessThan | O::LessEquals | O::Modulo | O::Multiply
                    | O::MultiplyI | O::RShift | O::StrictEquals | O::Subtract | O::SubtractI
                    | O::URShift | O::AsTypeLate
            ) {
                (2, 1)
            } else {
                (1, 1)
            }
        }

        // 2 -> 0
        O::Si8 | O::Si16 | O::Si32 | O::Sf32 | O::Sf64 | O::SetSlot { .. } | O::SetGlobalSlot { .. } => (2, 0),
        O::SetProperty { index } | O::SetSuper { index } => {
            (2 + mn_lazy_pops(abc, *index), 0)
        }
        O::IfEq { .. }
        | O::IfNe { .. }
        | O::IfLt { .. }
        | O::IfLe { .. }
        | O::IfGt { .. }
        | O::IfGe { .. }
        | O::IfNge { .. }
        | O::IfNgt { .. }
        | O::IfNle { .. }
        | O::IfNlt { .. }
        | O::IfStrictEq { .. }
        | O::IfStrictNe { .. } => (2, 0),

        // 1 -> 0 branches
        O::IfTrue { .. } | O::IfFalse { .. } => (1, 0),

        // swaps / duplicates
        O::Dup => (1, 2),
        O::Swap => (2, 2),
        O::HasNext => (2, 1),
        O::HasNext2 { .. } => (2, 2),

        // getters / deleters 1 -> 1 (runtime multinames pop the name too)
        O::GetProperty { index } | O::GetSuper { index } | O::GetDescendants { index } => {
            (1 + mn_lazy_pops(abc, *index), 1)
        }
        O::DeleteProperty { index } | O::InitProperty { index } => {
            let extra = mn_lazy_pops(abc, *index);
            (2 + extra, 0)
        }
        O::GetSlot { .. } => (1, 1),
        O::GetGlobalSlot { .. } => (0, 1),
        O::Li8 | O::Li16 | O::Li32 | O::Lf32 | O::Lf64 => (1, 1),

        // calls / constructs: receiver + args in, result out
        O::Call { num_args } => (*num_args as i32 + 2, 1),
        O::CallMethod { num_args, .. } => (*num_args as i32 + 1, 1),
        O::CallProperty { index, num_args }
        | O::CallPropLex { index, num_args } => {
            (*num_args as i32 + 1 + mn_lazy_pops(abc, *index), 1)
        }
        O::CallSuper { index, num_args } => {
            (*num_args as i32 + 1 + mn_lazy_pops(abc, *index), 1)
        }
        O::CallPropVoid { index, num_args } | O::CallSuperVoid { index, num_args } => {
            (*num_args as i32 + 1 + mn_lazy_pops(abc, *index), 0)
        }
        O::CallStatic { num_args, .. } => (*num_args as i32 + 1, 1),
        O::Construct { num_args } => (*num_args as i32 + 1, 1),
        O::ConstructProp { index, num_args } => {
            (*num_args as i32 + 1 + mn_lazy_pops(abc, *index), 1)
        }
        O::ConstructSuper { num_args } => (*num_args as i32 + 1, 0),
        O::NewArray { num_args } => (*num_args as i32, 1),
        O::NewObject { num_args } => (*num_args as i32 * 2, 1),
        O::NewClass { .. } => (1, 1),
        O::ApplyType { num_types } => (*num_types as i32 + 1, 1),
        O::LookupSwitch { .. } => (1, 0),
    }
}

/// Pool sizes used by the #1032 / #1060 checks.
#[derive(Clone, Copy, Debug, Default)]
pub struct PoolSizes {
    pub strings: u32,
    pub ints: u32,
    pub uints: u32,
    pub doubles: u32,
    pub classes: u32,
}

impl Avm2 {
    /// TypeError #1009 for property access on null/undefined (AS3:
    /// "Cannot access a property or method of a null object reference.").
    /// Catchable, unlike internal `NotAnObject` errors.
    pub fn null_reference_error(&mut self, offset: usize) -> Avm2Error {
        let err = self.new_error_obj(
            "TypeError",
            "Error #1009: Cannot access a property or method of a null object reference.",
            1009,
        );
        Avm2Error::Threw { value: err, offset }
    }

    /// TypeError #1010 for property access on `undefined`. Ruffle keeps
    /// this distinct from null (#1009) in `Value::null_check`.
    pub fn undefined_reference_error(&mut self, offset: usize) -> Avm2Error {
        let err = self.new_error_obj(
            "TypeError",
            "Error #1010: A term is undefined and has no properties.",
            1010,
        );
        Avm2Error::Threw { value: err, offset }
    }

    /// Null-check helper for bytecode operations which reject both null and
    /// undefined, preserving Ruffle's distinct error IDs.
    pub fn null_or_undefined_error(&mut self, value: &Value, offset: usize) -> Avm2Error {
        if matches!(value, Value::Undefined) {
            self.undefined_reference_error(offset)
        } else {
            self.null_reference_error(offset)
        }
    }

    /// Writing a new property through a primitive receiver is a sealed
    /// [[Put]] failure (#1056), not a null-reference error.
    pub fn primitive_write_error(&mut self, value: &Value, name: &str, offset: usize) -> Avm2Error {
        let class = match value {
            Value::Number(_) => "Number",
            Value::String(_) => "String",
            Value::Bool(_) => "Boolean",
            _ => "Object",
        };
        let err = self.new_error_obj(
            "ReferenceError",
            &format!("Error #1056: Cannot create property {name} on {class}."),
            1056,
        );
        Avm2Error::Threw { value: err, offset }
    }

    /// Build the catchable `VerifyError` object for a verification failure
    /// (message text matches Flash / Ruffle `error_messages.rs`).
    pub fn verify_failure_error(
        &mut self,
        abc: &abc::AbcFile,
        method: u32,
        failure: &VerifyFailure,
        offset: usize,
    ) -> Avm2Error {
        let display = self.method_display_name(abc, method);
        let (code, message) = match failure {
            VerifyFailure::BranchTarget => (
                1021,
                "Error #1021: At least one branch target was not on a valid instruction in the method.".to_string(),
            ),
            VerifyFailure::DxnsFlag => (
                1015,
                format!("Error #1015: Method {display} cannot set default xml namespace"),
            ),
            VerifyFailure::CpoolIndex { index, len } => (
                1032,
                format!("Error #1032: Cpool index {index} is out of range {len}."),
            ),
            VerifyFailure::ClassInfoIndex { index, count } => (
                1060,
                format!("Error #1060: ClassInfo {index} exceeds class_count={count}."),
            ),
            VerifyFailure::StackOverflow => (1023, "Error #1023: Stack overflow occurred.".to_string()),
            VerifyFailure::StackUnbalanced { first, second } => (
                1030,
                format!("Error #1030: Stack depth is unbalanced. {first} != {second}."),
            ),
            VerifyFailure::IllegalOpcode { byte, offset: off } => (
                1011,
                format!(
                    "Error #1011: Method {display} contained illegal opcode {byte} at offset {off}."
                ),
            ),
            VerifyFailure::CodeFallOff => (
                1020,
                "Error #1020: Code cannot fall off the end of a method.".to_string(),
            ),
            VerifyFailure::IllegalOperandType { expected } => (
                1058,
                format!("Error #1058: Illegal operand type: must be {expected}."),
            ),
            VerifyFailure::EarlyBinding => (
                1051,
                "Error #1051: Illegal early binding access.".to_string(),
            ),
            VerifyFailure::SlotRange { slot, count, class } => (
                1026,
                format!("Error #1026: Slot {slot} exceeds slotCount={count} of {class}."),
            ),
        };
        let err = self.new_error_obj("VerifyError", &message, code);
        // Uncaught verify errors print as a single message line (Ruffle's
        // test-runner output); don't drag the captured stack tail along.
        if let Value::Object(eid) = &err {
            if let Some(o) = self.heap.get_mut(*eid) {
                o.captured_stack = None;
            }
        }
        Avm2Error::Threw { value: err, offset }
    }
}

/// Verify one decoded body. Returns the first failure in check order
/// (#1021, #1015, #1032/#1060, then the stack-depth pass #1023/#1030).
// `sentinel_pools`: parsed ABCs carry sentinel pool entries at index 0
// (Ruffle rejects pool index 0 for `push*` opcodes); hand-built test pools
// do not.
pub fn verify_decoded(
    abc: &abc::AbcFile,
    prog: &[(usize, abc::Op)],
    pos_of: &HashMap<usize, usize>,
    body: &abc::MethodBody,
    method_flags: u8,
    sentinel_pools: bool,
) -> Option<VerifyFailure> {
    let cp = &abc.constant_pool;
    let pools = PoolSizes {
        strings: cp.strings.len() as u32,
        ints: cp.ints.len() as u32,
        uints: cp.uints.len() as u32,
        doubles: cp.doubles.len() as u32,
        classes: abc.classes.len() as u32,
    };
    // #1021: every branch/switch/exception target of *reachable* code must
    // land on an instruction start. Unreachable padding after a return (for
    // example Flex compiler method padding) is never parsed by Flash/Ruffle,
    // so its operands must not be validated.
    let mut reachable: std::collections::HashSet<usize> = std::collections::HashSet::new();
    let mut work: Vec<usize> = Vec::new();
    if pos_of.contains_key(&0usize) {
        work.push(0);
    }
    while let Some(off) = work.pop() {
        if !reachable.insert(off) {
            continue;
        }
        let Some(&step) = pos_of.get(&off) else {
            continue;
        };
        let Some((_, op)) = prog.get(step) else {
            continue;
        };
        if !op_is_safe(op) {
            for ex in &body.exceptions {
                if off >= ex.from_offset as usize && off < ex.to_offset as usize {
                    if !pos_of.contains_key(&(ex.target_offset as usize)) {
                        return Some(VerifyFailure::BranchTarget);
                    }
                    work.push(ex.target_offset as usize);
                }
            }
        }
        for target in branch_targets(op) {
            // A backwards jump to a not-yet-seen target must land on a
            // `label`; in particular, a self-loop is not a valid label target.
            if target == off as i32 {
                return Some(VerifyFailure::BranchTarget);
            }
            if target < 0 || !pos_of.contains_key(&(target as usize)) {
                return Some(VerifyFailure::BranchTarget);
            }
            work.push(target as usize);
        }
        if !is_terminator(op) {
            if let Some((next_off, _)) = prog.get(step + 1) {
                work.push(*next_off);
            }
        }
    }

    // #1015 / #1032 / #1060: per-instruction operand checks (reachable only).
    let has_dxns = method_flags & abc::method_flags::SET_DXNS != 0;
    for (off, op) in prog {
        if !reachable.contains(off) {
            continue;
        }
        match op {
            abc::Op::Dxns { .. } | abc::Op::DxnsLate if !has_dxns => {
                return Some(VerifyFailure::DxnsFlag);
            }
            abc::Op::PushString { value } => {
                if *value >= pools.strings || (sentinel_pools && *value == 0) {
                    return Some(VerifyFailure::CpoolIndex {
                        index: *value,
                        len: pools.strings,
                    });
                }
            }
            abc::Op::PushInt { value } => {
                if *value >= pools.ints || (sentinel_pools && *value == 0) {
                    return Some(VerifyFailure::CpoolIndex {
                        index: *value,
                        len: pools.ints,
                    });
                }
            }
            abc::Op::PushUint { value } => {
                if *value >= pools.uints || (sentinel_pools && *value == 0) {
                    return Some(VerifyFailure::CpoolIndex {
                        index: *value,
                        len: pools.uints,
                    });
                }
            }
            abc::Op::PushDouble { value } => {
                if *value >= pools.doubles || (sentinel_pools && *value == 0) {
                    return Some(VerifyFailure::CpoolIndex {
                        index: *value,
                        len: pools.doubles,
                    });
                }
            }
            abc::Op::NewClass { index } => {
                if *index >= pools.classes {
                    return Some(VerifyFailure::ClassInfoIndex {
                        index: *index,
                        count: pools.classes,
                    });
                }
            }
            _ => {
                // #1032: every multiname operand must lie inside the
                // multiname constant pool (index 0 is the parser sentinel;
                // the range reported is the full pool length).
                let mn = match op {
                    abc::Op::AsType { type_name } => Some(*type_name),
                    abc::Op::Coerce { index }
                    | abc::Op::DeleteProperty { index }
                    | abc::Op::FindDef { index }
                    | abc::Op::FindProperty { index }
                    | abc::Op::FindPropStrict { index }
                    | abc::Op::GetDescendants { index }
                    | abc::Op::GetLex { index }
                    | abc::Op::GetProperty { index }
                    | abc::Op::GetSuper { index }
                    | abc::Op::InitProperty { index }
                    | abc::Op::IsType { index }
                    | abc::Op::SetProperty { index }
                    | abc::Op::SetSuper { index }
                    | abc::Op::CallProperty { index, .. }
                    | abc::Op::CallPropLex { index, .. }
                    | abc::Op::CallPropVoid { index, .. }
                    | abc::Op::CallSuper { index, .. }
                    | abc::Op::CallSuperVoid { index, .. }
                    | abc::Op::ConstructProp { index, .. } => Some(*index),
                    _ => None,
                };
                if let Some(index) = mn {
                    let len = cp.multinames.len() as u32;
                    if index >= len {
                        return Some(VerifyFailure::CpoolIndex { index, len });
                    }
                }
            }
        }
    }

    // #1023 / #1030: reachable-only operand-stack depth simulation.
    let max_stack = body.max_stack as i32;
    // Pass 1: reachability from the entry (ignoring depths).
    let mut seen: HashMap<usize, ()> = HashMap::new();
    let mut reach: Vec<usize> = Vec::new();
    if let Some(&entry) = pos_of.get(&0usize) {
        seen.insert(entry, ());
        reach.push(entry);
    }
    while let Some(step) = reach.pop() {
        let Some((_, op)) = prog.get(step) else { continue };
        let mut targets: Vec<usize> = Vec::new();
        for t in branch_targets(op) {
            if let Some(&s) = pos_of.get(&(t as usize)) {
                targets.push(s);
            }
        }
        if !is_terminator(op) {
            if let Some(&s) = prog.get(step + 1).map(|(o, _)| pos_of.get(o)).flatten() {
                targets.push(s);
            }
        }
        for s in targets {
            if seen.insert(s, ()).is_none() {
                reach.push(s);
            }
        }
    }
    let mut depth: HashMap<usize, i32> = HashMap::new();
    let mut work: Vec<(usize, i32)> = Vec::new();
    // Exception handler targets arrive with exactly the caught value, but
    // only when the covered range is reachable *and* can actually throw
    // (Ruffle/Flash skip handlers behind non-throwing ranges; e.g. an
    // overflowing handler over `push/pop` must not reject the method).
    for ex in &body.exceptions {
        let from = ex.from_offset as usize;
        let to = ex.to_offset as usize;
        let can_throw = prog.iter().any(|(off, op)| {
            *off >= from && *off < to && seen.contains_key(off) && !op_is_safe(op)
        });
        if !can_throw {
            continue;
        }
        if let Some(&step) = pos_of.get(&(ex.target_offset as usize)) {
            match depth.get(&step) {
                None => {
                    depth.insert(step, 1);
                    work.push((step, 1));
                }
                Some(&first) => {
                    return Some(VerifyFailure::StackUnbalanced { first: first as u32, second: 1 });
                }
            }
        }
    }
    if let Some(&entry) = pos_of.get(&0usize) {
        if depth.insert(entry, 0).is_none() {
            work.push((entry, 0));
        }
    }
    let mut visited_steps = 0usize;
    while let Some((step, d)) = work.pop() {
        visited_steps += 1;
        if visited_steps > prog.len().saturating_mul(8).saturating_add(1024) {
            // Safety valve: never let verification itself run away.
            return None;
        }
        if d > max_stack {
            return Some(VerifyFailure::StackOverflow);
        }
        let Some((_, op)) = prog.get(step) else { continue };
        let (pops, pushes) = op_effect(op, abc);
        let after = d - pops;
        if after < 0 {
            // Underflow on the simulated path: reported at runtime as a
            // stack underflow; ignore here.
            continue;
        }
        let out = after + pushes;
        if out > max_stack {
            return Some(VerifyFailure::StackOverflow);
        }
        // Real SWF ABCs use sentinel constant-pool entries.  Synthetic ABCs
        // used by the standalone VM tests intentionally retain their historical
        // runtime underflow/fall-through behavior.
        if sentinel_pools && !is_terminator(op) && step + 1 >= prog.len() {
            return Some(VerifyFailure::CodeFallOff);
        }
        let mut targets: Vec<usize> = Vec::new();
        for t in branch_targets(op) {
            if let Some(&s) = pos_of.get(&(t as usize)) {
                targets.push(s);
            }
        }
        if !is_terminator(op) {
            if let Some(&s) = prog.get(step + 1).map(|(o, _)| pos_of.get(o)).flatten() {
                targets.push(s);
            }
        }
        for s in targets {
            match depth.get(&s) {
                None => {
                    depth.insert(s, out);
                    work.push((s, out));
                }
                Some(&first) if first != out => {
                    return Some(VerifyFailure::StackUnbalanced {
                        first: first as u32,
                        second: out as u32,
                    });
                }
                Some(_) => {}
            }
        }
    }
    verify_operand_types(abc, prog, pos_of, body)
}

/// Conservative static-type checks for a few opcodes (Ruffle
/// `optimizer/type_aware.rs` semantics; corpus test `verify_typecheck`):
/// `LookupSwitch` on a literal double (#1058), `GetSlot`/`SetSlot` on an
/// explicit `*` base (#1051) or past the base class's slot count (#1026).
/// Types are tracked linearly inside basic blocks only; anything not
/// established locally is `Untracked` and never fails, so ordinary
/// compiled code is unaffected.
fn verify_operand_types(
    abc: &abc::AbcFile,
    prog: &[(usize, abc::Op)],
    pos_of: &HashMap<usize, usize>,
    body: &abc::MethodBody,
) -> Option<VerifyFailure> {
    #[derive(Clone, Copy, PartialEq)]
    enum T {
        Untracked,
        Any,
        Double,
        ClassObj(u32),
        Instance(u32),
    }

    fn multiname_local(abc: &abc::AbcFile, index: u32) -> Option<String> {
        match abc.multiname(index)? {
            abc::Multiname::QName { name, .. }
            | abc::Multiname::QNameA { name, .. }
            | abc::Multiname::RTQName { name }
            | abc::Multiname::RTQNameA { name }
            | abc::Multiname::Multiname { name, .. }
            | abc::Multiname::MultinameA { name, .. } => abc.string(*name).map(str::to_owned),
            abc::Multiname::TypeName { base_type, .. } => multiname_local(abc, *base_type),
            _ => None,
        }
    }

    // Basic-block leaders: entry, branch/switch targets, the instruction
    // after a terminator, and exception handler targets.
    let mut leaders: std::collections::HashSet<usize> = std::collections::HashSet::new();
    if let Some(&s) = pos_of.get(&0usize) {
        leaders.insert(s);
    }
    for ex in &body.exceptions {
        if let Some(&s) = pos_of.get(&(ex.target_offset as usize)) {
            leaders.insert(s);
        }
    }
    for (step, (_, op)) in prog.iter().enumerate() {
        for t in branch_targets(op) {
            if let Some(&s) = pos_of.get(&(t as usize)) {
                leaders.insert(s);
            }
        }
        if is_terminator(op) && step + 1 < prog.len() {
            leaders.insert(step + 1);
        }
    }

    let slot_count = |ci: u32| -> Option<u32> {
        let inst = abc.instances.get(ci as usize)?;
        inst.traits
            .iter()
            .filter_map(|tr| match tr.kind {
                abc::TraitKind::Slot { slot_id, .. } | abc::TraitKind::Const { slot_id, .. } => {
                    Some(slot_id)
                }
                _ => None,
            })
            .max()
            .map(|m| m + 1)
    };
    let check_slot = |base: T, index: u32| -> Option<VerifyFailure> {
        match base {
            T::Any => Some(VerifyFailure::EarlyBinding),
            T::Instance(ci) => {
                let count = slot_count(ci)?;
                if index >= count {
                    let class = abc
                        .instances
                        .get(ci as usize)
                        .and_then(|inst| multiname_local(abc, inst.name))
                        .unwrap_or_default();
                    Some(VerifyFailure::SlotRange {
                        slot: index,
                        count,
                        class,
                    })
                } else {
                    None
                }
            }
            _ => None,
        }
    };

    let mut types: Vec<T> = Vec::new();
    let mut locals: Vec<T> = vec![T::Untracked; body.num_locals as usize];
    for (step, (_, op)) in prog.iter().enumerate() {
        if leaders.contains(&step) {
            types.clear();
            for l in locals.iter_mut() {
                *l = T::Untracked;
            }
        }
        match op {
            abc::Op::PushDouble { .. } => types.push(T::Double),
            abc::Op::NewObject { .. } => {
                // An anonymous object is a known non-Namespace value.
                let (pops, pushes) = op_effect(op, abc);
                let start = types.len().saturating_sub(pops as usize);
                types.truncate(start);
                for _ in 0..pushes {
                    types.push(T::Instance(u32::MAX));
                }
            }
            abc::Op::GetLex { index } => {
                let t = multiname_local(abc, *index)
                    .and_then(|n| {
                        abc.instances.iter().position(|inst| {
                            multiname_local(abc, inst.name).as_deref() == Some(n.as_str())
                        })
                    })
                    .map(|ci| T::ClassObj(ci as u32))
                    .unwrap_or(T::Untracked);
                types.push(t);
            }
            abc::Op::Construct { .. } => {
                let (pops, pushes) = op_effect(op, abc);
                let start = types.len().saturating_sub(pops as usize);
                let base = types.get(start).copied().unwrap_or(T::Untracked);
                types.truncate(start);
                for _ in 0..pushes {
                    types.push(match base {
                        T::ClassObj(ci) => T::Instance(ci),
                        _ => T::Untracked,
                    });
                }
            }
            abc::Op::CoerceA => {
                types.pop();
                types.push(T::Any);
            }
            abc::Op::Coerce { index } => {
                if multiname_local(abc, *index).as_deref() == Some("*") {
                    types.pop();
                    types.push(T::Any);
                } else {
                    let t = multiname_local(abc, *index)
                        .and_then(|n| {
                            abc.instances.iter().position(|inst| {
                                multiname_local(abc, inst.name).as_deref() == Some(n.as_str())
                            })
                        })
                        .map(|ci| T::Instance(ci as u32))
                        .unwrap_or(T::Untracked);
                    let (pops, pushes) = op_effect(op, abc);
                    let start = types.len().saturating_sub(pops as usize);
                    types.truncate(start);
                    for _ in 0..pushes {
                        types.push(t);
                    }
                }
            }
            abc::Op::GetLocal { index } => {
                types.push(
                    locals
                        .get(*index as usize)
                        .copied()
                        .unwrap_or(T::Untracked),
                );
            }
            abc::Op::SetLocal { index } => {
                let v = types.pop().unwrap_or(T::Untracked);
                if let Some(l) = locals.get_mut(*index as usize) {
                    *l = v;
                }
            }
            abc::Op::LookupSwitch { .. } => {
                if types.last() == Some(&T::Double) {
                    return Some(VerifyFailure::IllegalOperandType { expected: "int" });
                }
                let (pops, pushes) = op_effect(op, abc);
                let start = types.len().saturating_sub(pops as usize);
                types.truncate(start);
                for _ in 0..pushes {
                    types.push(T::Untracked);
                }
            }
            abc::Op::GetSlot { index } => {
                let base = types.pop().unwrap_or(T::Untracked);
                if let Some(f) = check_slot(base, *index) {
                    return Some(f);
                }
                types.push(T::Untracked);
            }
            abc::Op::GetProperty { index } | abc::Op::SetProperty { index } => {
                // Lazy-namespace multinames (`RTQName*`) pop the namespace
                // operand at the bottom of the popped range; a statically
                // known non-Namespace value is VerifyError #1058 (Ruffle
                // `pop_for_multiname`; corpus `rtqname_not_namespace`).
                let lazy_ns = matches!(
                    abc.multiname(*index),
                    Some(
                        abc::Multiname::RTQName { .. }
                            | abc::Multiname::RTQNameA { .. }
                            | abc::Multiname::RTQNameL
                            | abc::Multiname::RTQNameLA { .. }
                    )
                );
                if lazy_ns {
                    let (pops, _) = op_effect(op, abc);
                    let start = types.len().saturating_sub(pops as usize);
                    // Pop order: the multiname components come off the top
                    // first (name, then ns), the base last — so the namespace
                    // sits directly above the base at `start + 1`.
                    let ns_t = types.get(start + 1).copied().unwrap_or(T::Untracked);
                    let is_ns = matches!(ns_t, T::Untracked)
                        || matches!(ns_t, T::Instance(ci)
                            if ci != u32::MAX
                                && abc.instances.get(ci as usize)
                                    .and_then(|inst| multiname_local(abc, inst.name))
                                    .as_deref() == Some("Namespace"));
                    if !is_ns {
                        return Some(VerifyFailure::IllegalOperandType {
                            expected: "Namespace",
                        });
                    }
                }
                let (pops, pushes) = op_effect(op, abc);
                let start = types.len().saturating_sub(pops as usize);
                types.truncate(start);
                for _ in 0..pushes {
                    types.push(T::Untracked);
                }
            }
            abc::Op::SetSlot { index } => {
                types.pop(); // the value being stored
                let base = types.pop().unwrap_or(T::Untracked);
                if let Some(f) = check_slot(base, *index) {
                    return Some(f);
                }
            }
            _ => {
                let (pops, pushes) = op_effect(op, abc);
                let start = types.len().saturating_sub(pops as usize);
                types.truncate(start);
                for _ in 0..pushes {
                    types.push(T::Untracked);
                }
            }
        }
    }
    None
}
