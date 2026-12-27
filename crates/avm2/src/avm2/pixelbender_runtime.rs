// AVM2 glue for the `flash.display` Pixel Bender classes: `Shader`,
// `ShaderData`, `ShaderJob`, `ShaderParameter`, `ShaderInput` and
// `ShaderFilter`. The bytecode parser and interpreter live in
// `crate::avm2_pixelbender`; this file maps them onto the heap object
// model (Flash's `ShaderData._setByteCode` semantics — see Ruffle
// `globals/flash/display/shader_data.rs`).

use crate::avm2_pixelbender::pbj_parser::{self as pbj, PbType, PbTypeKind};
use crate::avm2_pixelbender::pbj_vm::{self as pbvm, PbImage};

impl Avm2 {
    // -----------------------------------------------------------------
    // ShaderData
    // -----------------------------------------------------------------

    /// `ShaderData._setByteCode(bytecode)`: parse the Pixel Bender
    /// bytecode and populate the object with metadata + parameter
    /// objects (corpus pixelbender_shaderdata).
    pub fn pixelbender_set_bytecode(
        &mut self,
        data_id: ObjId,
        bytecode: Option<&Value>,
        offset: usize,
    ) -> Result<(), Avm2Error> {
        let bytes: Vec<u8> = match bytecode {
            Some(Value::Object(id)) => self
                .heap
                .get(*id)
                .and_then(|o| o.bytearray.as_ref())
                .map(|b| b.bytes.clone())
                .unwrap_or_default(),
            _ => Vec::new(),
        };
        let shader = match pbj::parse_shader(&bytes, true) {
            Ok(shader) => shader,
            Err(err) => {
                // Ruffle maps truncated data to EOFError #2030 and every
                // other parse/validation failure to ArgumentError #2004.
                let (class_name, code, message) = match err {
                    pbj::PbParseError::Truncated => (
                        "EOFError",
                        2030,
                        "Error #2030: End of file was encountered.".to_string(),
                    ),
                    _ => (
                        "ArgumentError",
                        2004,
                        "Error #2004: One of the parameters is invalid.".to_string(),
                    ),
                };
                let err_obj = self.new_error_obj(class_name, &message, code);
                return Err(Avm2Error::Threw {
                    value: err_obj,
                    offset,
                });
            }
        };
        // Keep the raw bytes so ShaderJob can re-parse at execution time.
        if let Some(v) = bytecode.cloned() {
            self.heap.set_prop(data_id, Rc::from("__pbj"), v);
            if let Some(o) = self.heap.get_mut(data_id) {
                o.non_enumerable.push(Rc::from("__pbj"));
            }
        }
        self.pixelbender_populate_shader_data(data_id, &shader);
        Ok(())
    }

    /// Install metadata + parameter objects on a ShaderData instance.
    fn pixelbender_populate_shader_data(&mut self, data_id: ObjId, shader: &pbj::PbShader) {
        // Top-level metadata: integers appear as plain values here.
        for meta in &shader.metadata {
            let value = self.pixelbender_pb_to_value(&meta.value, true);
            self.heap.set_prop(data_id, Rc::from(meta.key.as_str()), value);
        }
        self.heap.set_prop(
            data_id,
            Rc::from("name"),
            Value::String(Rc::from(shader.name.as_str())),
        );
        let mut normal_index = 0usize;
        let mut texture_index = 0usize;
        for param in shader.params.iter() {
            match param {
                pbj::Param::Normal {
                    name,
                    qualifier,
                    param_type,
                    metadata,
                    ..
                } => {
                    if name == pbj::OUT_COORD_NAME
                        || *qualifier == pbj::Qualifier::Output
                    {
                        continue;
                    }
                    let index = normal_index;
                    normal_index += 1;
                    let obj = self.pixelbender_make_parameter(
                        name,
                        *param_type,
                        index,
                        metadata,
                    );
                    self.heap
                        .set_prop(data_id, Rc::from(name.as_str()), Value::Object(obj));
                }
                pbj::Param::Texture {
                    index,
                    channels,
                    name,
                } => {
                    let tindex = texture_index;
                    texture_index += 1;
                    let obj = self.pixelbender_make_input(name, *channels, tindex);
                    let _ = index;
                    self.heap
                        .set_prop(data_id, Rc::from(name.as_str()), Value::Object(obj));
                }
            }
        }
    }

    fn pixelbender_make_parameter(
        &mut self,
        name: &str,
        param_type: PbTypeKind,
        index: usize,
        metadata: &[pbj::Metadata],
    ) -> ObjId {
        let id = self
            .alloc_class_instance("ShaderParameter")
            .unwrap_or_else(|| self.heap.allocate(ScriptObject::default()));
        for meta in metadata {
            let value = self.pixelbender_pb_to_value(&meta.value, false);
            self.heap.set_prop(id, Rc::from(meta.key.as_str()), value);
        }
        if metadata
            .iter()
            .all(|m| m.key != "defaultValue")
        {
            let dflt = pbvm::default_value(param_type, metadata);
            let value = self.pixelbender_pb_to_value(&dflt, false);
            self.heap.set_prop(id, Rc::from("defaultValue"), value);
        }
        self.heap.set_prop(
            id,
            Rc::from("name"),
            Value::String(Rc::from(name)),
        );
        // `index`, `type` and `value` are fixed (non-enumerable) members.
        self.heap
            .set_prop(id, Rc::from("index"), Value::Number(index as f64));
        self.heap.set_prop(
            id,
            Rc::from("type"),
            Value::String(Rc::from(param_type.type_name())),
        );
        let dflt = metadata
            .iter()
            .find(|m| m.key == "defaultValue")
            .map(|m| self.pixelbender_pb_to_value(&m.value, false))
            .unwrap_or_else(|| self.pixelbender_pb_to_value(&pbvm::default_value(param_type, metadata), false));
        self.heap.set_prop(id, Rc::from("value"), dflt);
        if let Some(o) = self.heap.get_mut(id) {
            for key in ["index", "type", "value"] {
                o.non_enumerable.push(Rc::from(key));
            }
        }
        id
    }

    fn pixelbender_make_input(&mut self, name: &str, channels: u8, index: usize) -> ObjId {
        let id = self
            .alloc_class_instance("ShaderInput")
            .unwrap_or_else(|| self.heap.allocate(ScriptObject::default()));
        self.heap
            .set_prop(id, Rc::from("name"), Value::String(Rc::from(name)));
        self.heap
            .set_prop(id, Rc::from("channels"), Value::Number(f64::from(channels)));
        self.heap
            .set_prop(id, Rc::from("index"), Value::Number(index as f64));
        self.heap.set_prop(id, Rc::from("input"), Value::Null);
        self.heap.set_prop(id, Rc::from("width"), Value::Number(0.0));
        self.heap.set_prop(id, Rc::from("height"), Value::Number(0.0));
        if let Some(o) = self.heap.get_mut(id) {
            for key in ["channels", "index", "input", "width", "height"] {
                o.non_enumerable.push(Rc::from(key));
            }
        }
        id
    }

    // -----------------------------------------------------------------
    // value mapping
    // -----------------------------------------------------------------

    /// Pixel Bender value -> AVM2 value (top-level ints are scalars).
    pub fn pixelbender_pb_to_value(&mut self, v: &PbType, top_level_int: bool) -> Value {
        // Flash reports whole floats as integers.
        fn cv(f: f32) -> Value {
            if f.fract() == 0.0 && f.abs() < 2147483648.0 {
                Value::Number(f as i32 as f64)
            } else {
                Value::Number(f as f64)
            }
        }
        let mut arr = |items: Vec<Value>| -> Value { self.new_array_with(items, None) };
        match v {
            PbType::Str(s) => Value::String(Rc::from(s.as_str())),
            PbType::Int(i) => {
                if top_level_int {
                    Value::Number(f64::from(*i))
                } else {
                    arr(vec![Value::Number(f64::from(*i))])
                }
            }
            PbType::Float(f) => arr(vec![cv(*f)]),
            PbType::Float2(a, b) => arr(vec![cv(*a), cv(*b)]),
            PbType::Float3(a, b, c) => arr(vec![cv(*a), cv(*b), cv(*c)]),
            PbType::Float4(a, b, c, d) => arr(vec![cv(*a), cv(*b), cv(*c), cv(*d)]),
            PbType::Float2x2(a) => arr(a.iter().map(|&f| cv(f)).collect()),
            PbType::Float3x3(a) => arr(a.iter().map(|&f| cv(f)).collect()),
            PbType::Float4x4(a) => arr(a.iter().map(|&f| cv(f)).collect()),
            PbType::Int2(a, b) => arr(vec![
                Value::Number(f64::from(*a)),
                Value::Number(f64::from(*b)),
            ]),
            PbType::Int3(a, b, c) => arr(vec![
                Value::Number(f64::from(*a)),
                Value::Number(f64::from(*b)),
                Value::Number(f64::from(*c)),
            ]),
            PbType::Int4(a, b, c, d) => arr(vec![
                Value::Number(f64::from(*a)),
                Value::Number(f64::from(*b)),
                Value::Number(f64::from(*c)),
                Value::Number(f64::from(*d)),
            ]),
            PbType::Bool(b) => arr(vec![Value::Number(f64::from(*b))]),
            PbType::Bool2(a, b) => arr(vec![
                Value::Number(f64::from(*a)),
                Value::Number(f64::from(*b)),
            ]),
            PbType::Bool3(a, b, c) => arr(vec![
                Value::Number(f64::from(*a)),
                Value::Number(f64::from(*b)),
                Value::Number(f64::from(*c)),
            ]),
            PbType::Bool4(a, b, c, d) => arr(vec![
                Value::Number(f64::from(*a)),
                Value::Number(f64::from(*b)),
                Value::Number(f64::from(*c)),
                Value::Number(f64::from(*d)),
            ]),
        }
    }

    /// AVM2 value (Array/scalar/null) -> Pixel Bender value of `kind`.
    /// Missing components read as 0 (Ruffle `from_avm2_value`).
    pub fn pixelbender_value_to_pb(&self, kind: PbTypeKind, v: Option<&Value>) -> PbType {
        let mut items: Vec<f64> = Vec::new();
        match v {
            Some(Value::Object(id)) => {
                items.extend(self.array_items_for_graphics(*id));
            }
            Some(Value::Number(n)) => items.push(*n),
            Some(Value::Bool(b)) => items.push(if *b { 1.0 } else { 0.0 }),
            _ => {}
        }
        let get = |i: usize| items.get(i).copied().unwrap_or(0.0);
        use PbTypeKind::*;
        match kind {
            Float => PbType::Float(get(0) as f32),
            Float2 => PbType::Float2(get(0) as f32, get(1) as f32),
            Float3 => PbType::Float3(get(0) as f32, get(1) as f32, get(2) as f32),
            Float4 => PbType::Float4(
                get(0) as f32,
                get(1) as f32,
                get(2) as f32,
                get(3) as f32,
            ),
            Float2x2 => PbType::Float2x2([get(0) as f32, get(1) as f32, get(2) as f32, get(3) as f32]),
            Float3x3 => {
                let mut a = [0.0f32; 9];
                for (i, slot) in a.iter_mut().enumerate() {
                    *slot = get(i) as f32;
                }
                PbType::Float3x3(a)
            }
            Float4x4 => {
                let mut a = [0.0f32; 16];
                for (i, slot) in a.iter_mut().enumerate() {
                    *slot = get(i) as f32;
                }
                PbType::Float4x4(a)
            }
            Int => PbType::Int(get(0) as i16),
            Int2 => PbType::Int2(get(0) as i16, get(1) as i16),
            Int3 => PbType::Int3(get(0) as i16, get(1) as i16, get(2) as i16),
            Int4 => PbType::Int4(
                get(0) as i16,
                get(1) as i16,
                get(2) as i16,
                get(3) as i16,
            ),
            Str => {
                let s = match v {
                    Some(value) => self.value_to_string(value),
                    None => String::new(),
                };
                PbType::Str(s)
            }
            Bool => PbType::Bool(get(0) as i16),
            Bool2 => PbType::Bool2(get(0) as i16, get(1) as i16),
            Bool3 => PbType::Bool3(get(0) as i16, get(1) as i16, get(2) as i16),
            Bool4 => PbType::Bool4(
                get(0) as i16,
                get(1) as i16,
                get(2) as i16,
                get(3) as i16,
            ),
        }
    }

    // -----------------------------------------------------------------
    // constructors
    // -----------------------------------------------------------------

    /// Constructor dispatch for the Pixel Bender classes; returns `None`
    /// when `class` is not one of ours.
    pub fn pixelbender_construct(
        &mut self,
        class: &str,
        proto: ObjId,
        args: &[Value],
        offset: usize,
    ) -> Result<Option<Value>, Avm2Error> {
        match class {
            "ShaderData" => {
                self.frames.push(FrameInfo {
                    abc_id: 0,
                    method: 0,
                    class: None,
                    builtin: Some("flash.display::ShaderData()"),
                });
                let id = self.heap.allocate(ScriptObject {
                    prototype: Some(proto),
                    ..Default::default()
                });
                self.frames.push(FrameInfo {
                    abc_id: 0,
                    method: 0,
                    class: None,
                    builtin: Some("flash.display::ShaderData/_setByteCode()"),
                });
                let result = self.pixelbender_set_bytecode(id, args.first(), offset);
                self.frames.pop();
                self.frames.pop();
                result?;
                return Ok(Some(Value::Object(id)));
            }
            "Shader" => {
                self.frames.push(FrameInfo {
                    abc_id: 0,
                    method: 0,
                    class: None,
                    builtin: Some("flash.display::Shader()"),
                });
                let id = self.heap.allocate(ScriptObject {
                    prototype: Some(proto),
                    ..Default::default()
                });
                let bytecode = args.first().cloned().unwrap_or(Value::Null);
                let result = self.pixelbender_shader_set_bytecode(id, bytecode, offset);
                self.frames.pop();
                result?;
                return Ok(Some(Value::Object(id)));
            }
            "ShaderJob" => {
                let id = self.heap.allocate(ScriptObject {
                    prototype: Some(proto),
                    ..Default::default()
                });
                let shader = args.first().cloned().unwrap_or(Value::Null);
                let target = args.get(1).cloned().unwrap_or(Value::Null);
                let width = args.get(2).map(|v| v.as_number()).unwrap_or(0.0);
                let height = args.get(3).map(|v| v.as_number()).unwrap_or(0.0);
                self.heap.set_prop(id, Rc::from("shader"), shader);
                self.heap.set_prop(id, Rc::from("target"), target);
                self.heap.set_prop(id, Rc::from("width"), Value::Number(width));
                self.heap.set_prop(id, Rc::from("height"), Value::Number(height));
                return Ok(Some(Value::Object(id)));
            }
            "Sound" => {
                let id = self.heap.allocate(ScriptObject {
                    prototype: Some(proto),
                    ..Default::default()
                });
                self.init_sound_instance(id, &args);
                return Ok(Some(Value::Object(id)));
            }
            "ShaderParameter" | "ShaderInput" => {
                let id = self.heap.allocate(ScriptObject {
                    prototype: Some(proto),
                    ..Default::default()
                });
                return Ok(Some(Value::Object(id)));
            }
            "Socket" => {
                let id = self.heap.allocate(ScriptObject {
                    prototype: Some(proto),
                    ..Default::default()
                });
                self.heap.set_prop(id, Rc::from("connected"), Value::Bool(false));
                self.heap
                    .set_prop(id, Rc::from("endian"), Value::String(Rc::from("bigEndian")));
                self.heap
                    .set_prop(id, Rc::from("objectEncoding"), Value::Number(3.0));
                // `new Socket(host, port)` connects immediately.
                if args.first().is_some() {
                    self.socket_connect(id, args, offset)?;
                }
                return Ok(Some(Value::Object(id)));
            }
            "ShaderFilter" => {
                let id = self.heap.allocate(ScriptObject {
                    prototype: Some(proto),
                    ..Default::default()
                });
                let shader = args.first().cloned().unwrap_or(Value::Null);
                self.heap.set_prop(id, Rc::from("shader"), shader);
                return Ok(Some(Value::Object(id)));
            }
            _ => Ok(None),
        }
    }

    /// `Shader.byteCode = ...` setter: builds the `data` ShaderData.
    fn pixelbender_shader_set_bytecode(
        &mut self,
        id: ObjId,
        bytecode: Value,
        offset: usize,
    ) -> Result<(), Avm2Error> {
        self.frames.push(FrameInfo {
            abc_id: 0,
            method: 0,
            class: None,
            builtin: Some("flash.display::Shader/set byteCode()"),
        });
        self.frames.push(FrameInfo {
            abc_id: 0,
            method: 0,
            class: None,
            builtin: Some("flash.display::ShaderData()"),
        });
        let data = self.heap.allocate(ScriptObject::default());
        self.frames.push(FrameInfo {
            abc_id: 0,
            method: 0,
            class: None,
            builtin: Some("flash.display::ShaderData/_setByteCode()"),
        });
        let result = self.pixelbender_set_bytecode(data, Some(&bytecode), offset);
        self.frames.pop();
        self.frames.pop();
        self.frames.pop();
        result?;
        self.heap.set_prop(id, Rc::from("data"), Value::Object(data));
        self.heap.set_prop(id, Rc::from("byteCode"), bytecode);
        if let Some(o) = self.heap.get_mut(id) {
            o.non_enumerable.push(Rc::from("byteCode"));
        }
        Ok(())
    }

    // -----------------------------------------------------------------
    // ShaderJob execution
    // -----------------------------------------------------------------

    /// `ShaderJob.start(waitForCompletion)`.
    pub fn pixelbender_shader_job_start(
        &mut self,
        job: ObjId,
        offset: usize,
    ) -> Result<Value, Avm2Error> {
        let Some(Value::Object(shader_id)) = self.heap.lookup(job, "shader") else {
            return Ok(Value::Undefined);
        };
        let Some(Value::Object(data_id)) = self.heap.lookup(shader_id, "data") else {
            return Ok(Value::Undefined);
        };
        let bytes: Vec<u8> = self
            .heap
            .lookup(data_id, "__pbj")
            .and_then(|v| match v {
                Value::Object(id) => self
                    .heap
                    .get(id)
                    .and_then(|o| o.bytearray.as_ref())
                    .map(|b| b.bytes.clone()),
                _ => None,
            })
            .unwrap_or_default();
        let shader = match pbj::parse_shader(&bytes, true) {
            Ok(shader) => shader,
            Err(err) => {
                self.frames.push(FrameInfo {
                    abc_id: 0,
                    method: 0,
                    class: None,
                    builtin: Some("flash.display::ShaderData/_setByteCode()"),
                });
                let (class_name, code, message) = match err {
                    pbj::PbParseError::Truncated => (
                        "EOFError",
                        2030,
                        "Error #2030: End of file was encountered.".to_string(),
                    ),
                    _ => (
                        "ArgumentError",
                        2004,
                        "Error #2004: One of the parameters is invalid.".to_string(),
                    ),
                };
                let err_obj = self.new_error_obj(class_name, &message, code);
                self.frames.pop();
                return Err(Avm2Error::Threw {
                    value: err_obj,
                    offset,
                });
            }
        };
        // Gather parameter values and textures.
        let mut values: Vec<(String, PbType)> = Vec::new();
        let mut textures: Vec<Option<PbImage>> = Vec::new();
        for param in shader.params.iter() {
            match param {
                pbj::Param::Normal {
                    name,
                    qualifier,
                    param_type,
                    metadata,
                    ..
                } => {
                    if *qualifier == pbj::Qualifier::Output || name == pbj::OUT_COORD_NAME {
                        continue;
                    }
                    // Flash reads the value from the ShaderParameter object;
                    // when the property was replaced by any other value it
                    // falls back to the metadata default (corpus
                    // pixelbender_shaderdata_setter).
                    let raw = self
                        .heap
                        .lookup(data_id, name.as_str())
                        .and_then(|obj| match obj {
                            Value::Object(pid) if self.pixelbender_is_parameter(pid) => {
                                self.heap.lookup(pid, "value")
                            }
                            _ => None,
                        });
                    let value = match raw {
                        Some(v) => {
                            // Flash rejects non-numeric components with
                            // #2004 (corpus pixelbender_malformed_data);
                            // only the first `arity` entries are read.
                            let items = self.array_items_for_graphics_value(&v);
                            let ok = items
                                .iter()
                                .take(param_type.arity())
                                .all(|item| matches!(item, Value::Number(_)));
                            if !ok {
                                let err = self.new_error_obj(
                                    "ArgumentError",
                                    "Error #2004: One of the parameters is invalid.",
                                    2004,
                                );
                                return Err(Avm2Error::Threw {
                                    value: err,
                                    offset,
                                });
                            }
                            self.pixelbender_value_to_pb(*param_type, Some(&v))
                        }
                        None => pbvm::default_value(*param_type, metadata),
                    };
                    values.push((name.clone(), value));
                }
                pbj::Param::Texture {
                    index,
                    channels,
                    name,
                } => {
                    let input_obj = self
                        .heap
                        .lookup(data_id, name.as_str())
                        .and_then(|obj| match obj {
                            Value::Object(pid) => Some(pid),
                            _ => None,
                        });
                    let input = input_obj.and_then(|pid| match self.heap.lookup(pid, "input") {
                        Some(Value::Object(bid)) => Some(bid),
                        _ => None,
                    });
                    let w = input_obj
                        .and_then(|pid| self.heap.lookup(pid, "width"))
                        .map(|v| v.as_number().max(0.0) as u32)
                        .unwrap_or(0);
                    let h = input_obj
                        .and_then(|pid| self.heap.lookup(pid, "height"))
                        .map(|v| v.as_number().max(0.0) as u32)
                        .unwrap_or(0);
                    let image = match input {
                        Some(bid) => {
                            self.pixelbender_image_from_input(bid, *channels, w, h, name)?
                        }
                        None => None,
                    };
                    let _ = index;
                    textures.push(image);
                }
            }
        }
        // Target: BitmapData (ARGB pixels), ByteArray / Vector.<Number>
        // (raw float channels) or an unsupported object (#2004 — corpus
        // pixelbender_outputs).
        let Some(Value::Object(target_id)) = self.heap.lookup(job, "target") else {
            return Ok(Value::Undefined);
        };
        let out_channels = shader.output_channels();
        let is_bitmap = self
            .heap
            .get(target_id)
            .and_then(|o| o.bitmap_data.clone())
            .is_some();
        let is_bytes = self
            .heap
            .get(target_id)
            .map(|o| o.bytearray.is_some())
            .unwrap_or(false);
        let is_vector = self
            .heap
            .get(target_id)
            .map(|o| o.vector.is_some())
            .unwrap_or(false);
        if is_bitmap {
            if matches!(out_channels, Some(1) | Some(2)) {
                // Flash rejects 1/2-channel outputs for BitmapData targets.
                let err = self.new_error_obj(
                    "ArgumentError",
                    "Error #2162: The Shader output type is not compatible for this operation.",
                    2162,
                );
                return Err(Avm2Error::Threw {
                    value: err,
                    offset,
                });
            }
            let Some(mut nb) = self
                .heap
                .get(target_id)
                .and_then(|o| o.bitmap_data.clone())
            else {
                return Ok(Value::Undefined);
            };
            let (w, h) = (nb.width().unwrap_or(0), nb.height().unwrap_or(0));
            let values = pbvm::run_shader(&shader, &values, &textures, w, h);
            let nchan = out_channels.unwrap_or(4).max(4);
            for y in 0..h {
                for x in 0..w {
                    let base = (y as usize) * (w as usize) * nchan + (x as usize) * nchan;
                    let _ = nb.set_pixel32(x, y, pbvm::argb_of(&values, base));
                }
            }
            if let Some(o) = self.heap.get_mut(target_id) {
                o.bitmap_data = Some(nb);
            }
            return Ok(Value::Undefined);
        }
        if is_bytes || is_vector {
            let w = self
                .heap
                .lookup(job, "width")
                .map(|v| v.as_number())
                .unwrap_or(0.0)
                .max(0.0) as u32;
            let h = self
                .heap
                .lookup(job, "height")
                .map(|v| v.as_number())
                .unwrap_or(0.0)
                .max(0.0) as u32;
            let (w, h) = if w > 0 && h > 0 { (w, h) } else { (1, 1) };
            let values = pbvm::run_shader(&shader, &values, &textures, w, h);
            if is_bytes {
                let mut bytes = Vec::with_capacity(values.len() * 4);
                for v in values.iter() {
                    bytes.extend_from_slice(&v.to_le_bytes());
                }
                if let Some(obj) = self.heap.get_mut(target_id) {
                    if let Some(ba) = obj.bytearray.as_mut() {
                        ba.bytes = bytes;
                        ba.position = 0;
                    }
                }
            } else {
                let items: Vec<Value> = values
                    .iter()
                    .map(|&v| Value::Number(f64::from(v)))
                    .collect();
                self.vector_replace_storage(target_id, items);
            }
            return Ok(Value::Undefined);
        }
        // Unsupported target type.
        let err = self.new_error_obj(
            "ArgumentError",
            "Error #2004: One of the parameters is invalid.",
            2004,
        );
        Err(Avm2Error::Threw {
            value: err,
            offset,
        })
    }

    /// Replace a Vector.<Number>'s storage.
    fn vector_replace_storage(&mut self, id: ObjId, items: Vec<Value>) {
        let len = items.len();
        if let Some(obj) = self.heap.get_mut(id) {
            if let Some(v) = obj.vector.as_mut() {
                v.items = items;
                v.fixed = false;
            }
        }
        self.heap
            .set_prop(id, Rc::from("length"), Value::Number(len as f64));
    }

    /// `BitmapData.applyFilter` with a ShaderFilter: run the filter's
    /// Pixel Bender shader over the source bitmap and write the shader
    /// output into the destination (corpus pixelbender_ordered_dither).
    pub fn pixelbender_apply_shader_filter(
        &mut self,
        dest_id: ObjId,
        mut dest: crate::avm2_bitmapdata::BitmapData,
        src: &crate::avm2_bitmapdata::BitmapData,
        filter_id: ObjId,
        srect: &crate::avm2_bitmapdata::Rect,
        dpoint: &crate::avm2_bitmapdata::Point,
        offset: usize,
    ) -> Result<Value, Avm2Error> {
        let Some(Value::Object(shader_id)) = self.heap.lookup(filter_id, "shader") else {
            return Ok(Value::Undefined);
        };
        let Some(Value::Object(data_id)) = self.heap.lookup(shader_id, "data") else {
            return Ok(Value::Undefined);
        };
        let bytes: Vec<u8> = self
            .heap
            .lookup(data_id, "__pbj")
            .and_then(|v| match v {
                Value::Object(id) => self
                    .heap
                    .get(id)
                    .and_then(|o| o.bytearray.as_ref())
                    .map(|b| b.bytes.clone()),
                _ => None,
            })
            .unwrap_or_default();
        let Ok(shader) = pbj::parse_shader(&bytes, true) else {
            return Ok(Value::Undefined);
        };
        // Parameter values as in ShaderJob.start.
        let mut values: Vec<(String, PbType)> = Vec::new();
        let mut textures: Vec<Option<PbImage>> = Vec::new();
        for param in shader.params.iter() {
            match param {
                pbj::Param::Normal {
                    name,
                    qualifier,
                    param_type,
                    metadata,
                    ..
                } => {
                    if *qualifier == pbj::Qualifier::Output || name == pbj::OUT_COORD_NAME {
                        continue;
                    }
                    let raw = self
                        .heap
                        .lookup(data_id, name.as_str())
                        .and_then(|obj| match obj {
                            Value::Object(pid) if self.pixelbender_is_parameter(pid) => {
                                self.heap.lookup(pid, "value")
                            }
                            _ => None,
                        });
                    let value = match raw {
                        Some(v) => self.pixelbender_value_to_pb(*param_type, Some(&v)),
                        None => pbvm::default_value(*param_type, metadata),
                    };
                    values.push((name.clone(), value));
                }
                pbj::Param::Texture {
                    index,
                    channels,
                    name,
                } => {
                    // A ShaderFilter feeds the source bitmap to the texture
                    // inputs the shader leaves unset.
                    let input_obj = self
                        .heap
                        .lookup(data_id, name.as_str())
                        .and_then(|obj| match obj {
                            Value::Object(pid) => Some(pid),
                            _ => None,
                        });
                    let input = input_obj.and_then(|pid| match self.heap.lookup(pid, "input") {
                        Some(Value::Object(bid)) => Some(bid),
                        _ => None,
                    });
                    let _ = index;
                    let image = match input {
                        Some(bid) => {
                            let (w, h) = (
                                src.width().unwrap_or(0),
                                src.height().unwrap_or(0),
                            );
                            self.pixelbender_image_from_input(bid, *channels, w, h, name)?
                        }
                        None => {
                            let (w, h) = (
                                src.width().unwrap_or(0),
                                src.height().unwrap_or(0),
                            );
                            self.pixelbender_image_from_input_of(src.clone(), *channels, w, h)
                        }
                    };
                    textures.push(image);
                }
            }
        }
        let x0 = srect.x.max(0.0) as u32;
        let y0 = srect.y.max(0.0) as u32;
        let w = srect.width.max(0.0) as u32;
        let h = srect.height.max(0.0) as u32;
        let out = pbvm::run_shader(&shader, &values, &textures, w, h);
        let nchan = shader.output_channels().unwrap_or(4).max(4);
        let dx = dpoint.x as i64;
        let dy = dpoint.y as i64;
        for y in 0..h {
            for x in 0..w {
                let base = (y as usize) * (w as usize) * nchan + (x as usize) * nchan;
                let px = pbvm::argb_of(&out, base);
                let tx = x as i64 + dx - x0 as i64;
                let ty = y as i64 + dy - y0 as i64;
                if tx >= 0 && ty >= 0 {
                    let _ = dest.set_pixel32(tx as u32, ty as u32, px);
                }
            }
        }
        if let Some(o) = self.heap.get_mut(dest_id) {
            o.bitmap_data = Some(dest);
        }
        Ok(Value::Undefined)
    }

    /// Float RGBA image from an existing BitmapData (ShaderFilter source).
    /// Flash samples the *premultiplied* storage (corpus
    /// pixelbender_ordered_dither: half-alpha rows halve the sampled
    /// channel values), so read the raw premultiplied pixels.
    fn pixelbender_image_from_input_of(
        &mut self,
        nb: crate::avm2_bitmapdata::BitmapData,
        channels: u8,
        _w: u32,
        _h: u32,
    ) -> Option<PbImage> {
        let w = nb.width().ok()? as usize;
        let h = nb.height().ok()? as usize;
        let raw: Vec<u32> = nb.gpu_premultiplied_pixels()?.to_vec();
        let mut pixels = Vec::with_capacity(w * h);
        for argb in raw.into_iter().take(w * h) {
            let a = ((argb >> 24) & 0xFF) as f32 / 255.0;
            let r = ((argb >> 16) & 0xFF) as f32 / 255.0;
            let g = ((argb >> 8) & 0xFF) as f32 / 255.0;
            let b = (argb & 0xFF) as f32 / 255.0;
            pixels.push(match channels {
                1 => [r, 0.0, 0.0, 1.0],
                2 => [r, g, 0.0, 1.0],
                3 => [r, g, b, 1.0],
                _ => [r, g, b, a],
            });
        }
        pixels.resize(w * h, [0.0, 0.0, 0.0, 1.0]);
        Some(PbImage {
            width: w as u32,
            height: h as u32,
            pixels,
        })
    }

    /// Whether `id` is a ShaderParameter instance.
    fn pixelbender_is_parameter(&self, id: ObjId) -> bool {
        self.class_idx_for_instance(id)
            .map(|ci| &*self.classes[ci].name == "ShaderParameter")
            .unwrap_or(false)
    }

    /// Raw values of an Array/Vector/`value` expression without numeric
    /// coercion (used for the #2004 type check). `null`/`undefined` read
    /// as "no values" (all components default to 0).
    fn array_items_for_graphics_value(&self, v: &Value) -> Vec<Value> {
        match v {
            Value::Object(id) => {
                if let Some(items) = self
                    .heap
                    .get(*id)
                    .and_then(|o| o.vector.as_ref().map(|v| v.items.clone()))
                {
                    return items;
                }
                let n = self.array_length_of(*id);
                (0..n)
                    .map(|i| self.heap.lookup(*id, &i.to_string()).unwrap_or(Value::Undefined))
                    .collect()
            }
            Value::Null | Value::Undefined => Vec::new(),
            other => vec![other.clone()],
        }
    }

    /// Read a BitmapData into a float RGBA image.
    /// Read a texture input (BitmapData, Vector.<Number>, or ByteArray of
    /// floats) into a float RGBA image. A numeric source without enough
    /// data for `w x h x channels` raises ArgumentError #2165 (corpus
    /// pixelbender_input).
    fn pixelbender_image_from_input(
        &mut self,
        id: ObjId,
        channels: u8,
        w_hint: u32,
        h_hint: u32,
        name: &str,
    ) -> Result<Option<PbImage>, Avm2Error> {
        if let Some(nb) = self.heap.get(id).and_then(|o| o.bitmap_data.clone()) {
            let w = match nb.width() {
                Ok(w) => w as usize,
                Err(_) => return Ok(None),
            };
            let h = match nb.height() {
                Ok(h) => h as usize,
                Err(_) => return Ok(None),
            };
            let mut pixels = Vec::with_capacity(w * h);
            for y in 0..h {
                for x in 0..w {
                    let argb = nb.get_pixel32(x as u32, y as u32).unwrap_or(0);
                    let a = f64::from((argb >> 24) & 0xFF) / 255.0;
                    let r = f64::from((argb >> 16) & 0xFF) / 255.0;
                    let g = f64::from((argb >> 8) & 0xFF) / 255.0;
                    let b = f64::from(argb & 0xFF) / 255.0;
                    pixels.push(match channels {
                        1 => [r as f32, 0.0, 0.0, 1.0],
                        2 => [r as f32, g as f32, 0.0, 1.0],
                        3 => [r as f32, g as f32, b as f32, 1.0],
                        _ => [r as f32, g as f32, b as f32, a as f32],
                    });
                }
            }
            return Ok(Some(PbImage {
                width: w as u32,
                height: h as u32,
                pixels,
            }));
        }
        // Numeric source (Vector.<Number> / Array / ByteArray of floats).
        let mut scalars: Vec<f32> = Vec::new();
        if let Some(items) = self
            .heap
            .get(id)
            .and_then(|o| o.vector.as_ref().map(|v| v.items.clone()))
        {
            scalars.extend(items.iter().map(|v| v.as_number() as f32));
        } else if let Some(bytes) = self
            .heap
            .get(id)
            .and_then(|o| o.bytearray.as_ref().map(|b| b.bytes.clone()))
        {
            for chunk in bytes.chunks_exact(4) {
                scalars.push(f32::from_le_bytes([chunk[0], chunk[1], chunk[2], chunk[3]]));
            }
        } else {
            let n = self.array_length_of(id);
            for i in 0..n {
                let v = self.heap.lookup(id, &i.to_string()).unwrap_or(Value::Undefined);
                scalars.push(v.as_number() as f32);
            }
        }
        let ch = channels.max(1) as usize;
        let w = if w_hint > 0 { w_hint as usize } else { 1 };
        let h = if h_hint > 0 {
            h_hint as usize
        } else {
            (scalars.len() / ch / w.max(1)).max(1)
        };
        if scalars.len() < w * h * ch {
            // ArgumentError #2165 "The Shader input {name} does not have
            // enough data." (corpus pixelbender_input).
            let err = self.new_error_obj(
                "ArgumentError",
                &format!("Error #2165: The Shader input {name} does not have enough data."),
                2165,
            );
            return Err(Avm2Error::Threw {
                value: err,
                offset: 0,
            });
        }
        let mut pixels = Vec::with_capacity(w * h);
        for p in 0..w * h {
            let mut px = [0.0f32; 4];
            for c in 0..ch.min(4) {
                px[c] = scalars.get(p * ch + c).copied().unwrap_or(0.0);
            }
            if ch < 4 {
                px[3] = 1.0;
            }
            pixels.push(px);
        }
        Ok(Some(PbImage {
            width: w as u32,
            height: h as u32,
            pixels,
        }))
    }
}
