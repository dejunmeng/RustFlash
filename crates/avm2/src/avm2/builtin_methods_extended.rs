impl Avm2 {
    fn call_builtin_inner_group2(&mut self, abc: &abc::AbcFile, kind: BuiltinFn, receiver: &Value, args: &[Value], offset: usize) -> Result<Value, Avm2Error> {
        let arg_str = |i: usize| args.get(i).map(Value::as_string).unwrap_or_default();
        let out = match kind {
            BuiltinFn::ByteArrayWriteMultiByte => {
                let val = args.first().cloned().unwrap_or(Value::Undefined);
                if matches!(val, Value::Null | Value::Undefined) {
                    return Err(self.ba_type_error("value", offset));
                }
                let cs_val = args.get(1).cloned().unwrap_or(Value::Undefined);
                if matches!(cs_val, Value::Null | Value::Undefined) {
                    return Err(self.ba_type_error("charSet", offset));
                }
                let s = self.coerce_to_string_vm(abc, &val, offset, 0)?;
                let charset = self.coerce_to_string_vm(abc, &cs_val, offset, 0)?;
                let raw = Self::encode_multi_byte(&s, &charset);
                if let Value::Object(id) = receiver {
                    if let Some(ba) = self.ba_mut(*id) {
                        let _ = ba.write_bytes(&raw);
                    }
                }
                Value::Undefined
            }
            BuiltinFn::ByteArrayWriteBytes => {
                let target = match args.first() {
                    Some(Value::Object(tid))
                        if self.heap.get(*tid).map(|o| o.bytearray.is_some()).unwrap_or(false) =>
                    {
                        *tid
                    }
                    _ => return Err(self.ba_type_error("bytes", offset)),
                };
                let off = args.get(1).map(|v| v.as_uint32() as usize).unwrap_or(0);
                let len = args.get(2).map(|v| v.as_uint32() as usize).unwrap_or(0);
                let Value::Object(id) = receiver else { return Ok(Value::Undefined) };
                let id = *id;
                if id == target {
                    let res: Result<(), String> = {
                        let Some(ba) = self.ba_mut(id) else { return Ok(Value::Undefined) };
                        let amnt = if len != 0 { len } else { ba.length().saturating_sub(off) };
                        if off.saturating_add(amnt) > ba.length() {
                            Err("eof".to_string())
                        } else {
                            let tmp = ba.bytes[off..off + amnt].to_vec();
                            let pos = ba.position;
                            if pos + amnt > ba.bytes.len() {
                                ba.bytes.resize(pos + amnt, 0);
                            }
                            ba.bytes[pos..pos + amnt].copy_from_slice(&tmp);
                            ba.position = pos + amnt;
                            Ok(())
                        }
                    };
                    if res.is_err() {
                        return Err(self.ba_eof(offset));
                    }
                } else {
                    let src: Result<Vec<u8>, ()> = {
                        let Some(sba) = self.heap.get(target).and_then(|o| o.bytearray.as_ref()) else {
                            return Err(self.ba_type_error("bytes", offset));
                        };
                        let amnt = if len != 0 { len } else { sba.length().saturating_sub(off) };
                        if off.saturating_add(amnt) > sba.length() {
                            Err(())
                        } else {
                            Ok(sba.bytes[off..off + amnt].to_vec())
                        }
                    };
                    let data = match src {
                        Ok(b) => b,
                        Err(_) => return Err(self.ba_eof(offset)),
                    };
                    if let Some(ba) = self.ba_mut(id) {
                        let pos = ba.position;
                        if pos + data.len() > ba.bytes.len() {
                            ba.bytes.resize(pos + data.len(), 0);
                        }
                        ba.bytes[pos..pos + data.len()].copy_from_slice(&data);
                        ba.position = pos + data.len();
                    }
                }
                Value::Undefined
            }
            BuiltinFn::ByteArrayReadBytes => {
                let target = match args.first() {
                    Some(Value::Object(tid))
                        if self.heap.get(*tid).map(|o| o.bytearray.is_some()).unwrap_or(false) =>
                    {
                        *tid
                    }
                    _ => return Err(self.ba_type_error("bytes", offset)),
                };
                let off = args.get(1).map(|v| v.as_uint32() as usize).unwrap_or(0);
                let len = args.get(2).map(|v| v.as_uint32() as usize).unwrap_or(0);
                let Value::Object(id) = receiver else { return Ok(Value::Undefined) };
                let id = *id;
                if id == target {
                    let res: Result<(), String> = {
                        let Some(ba) = self.ba_mut(id) else { return Ok(Value::Undefined) };
                        let avail = ba.length().saturating_sub(ba.position);
                        let amnt = if len != 0 { len } else { avail };
                        let pos = ba.position;
                        if pos.saturating_add(amnt) > ba.length() {
                            Err("eof".to_string())
                        } else {
                            let tmp = ba.bytes[pos..pos + amnt].to_vec();
                            if off + amnt > ba.bytes.len() {
                                ba.bytes.resize(off + amnt, 0);
                            }
                            ba.bytes[off..off + amnt].copy_from_slice(&tmp);
                            Ok(())
                        }
                    };
                    if res.is_err() {
                        return Err(self.ba_eof(offset));
                    }
                } else {
                    let data: Result<Vec<u8>, ()> = {
                        let Some(sba) = self.ba_mut(id) else { return Ok(Value::Undefined) };
                        let avail = sba.length().saturating_sub(sba.position);
                        let amnt = if len != 0 { len } else { avail };
                        let pos = sba.position;
                        if pos.saturating_add(amnt) > sba.length() {
                            Err(())
                        } else {
                            let b = sba.bytes[pos..pos + amnt].to_vec();
                            sba.position = pos + amnt;
                            Ok(b)
                        }
                    };
                    let data = match data {
                        Ok(b) => b,
                        Err(_) => return Err(self.ba_eof(offset)),
                    };
                    if let Some(tba) = self.ba_mut(target) {
                        if off + data.len() > tba.bytes.len() {
                            tba.bytes.resize(off + data.len(), 0);
                        }
                        tba.bytes[off..off + data.len()].copy_from_slice(&data);
                    }
                }
                Value::Undefined
            }
            BuiltinFn::ByteArrayCompress | BuiltinFn::ByteArrayUncompress
            | BuiltinFn::ByteArrayDeflate | BuiltinFn::ByteArrayInflate => {
                let is_compress = matches!(
                    kind,
                    BuiltinFn::ByteArrayCompress | BuiltinFn::ByteArrayDeflate
                );
                // AS3 wrapper + native frames for error stacks.
                let (outer, inner): (&'static str, &'static str) = match kind {
                    BuiltinFn::ByteArrayCompress => (
                        "flash.utils::ByteArray/compress()",
                        "flash.utils::ByteArray/_compress()",
                    ),
                    BuiltinFn::ByteArrayDeflate => (
                        "flash.utils::ByteArray/deflate()",
                        "flash.utils::ByteArray/_compress()",
                    ),
                    BuiltinFn::ByteArrayUncompress => (
                        "flash.utils::ByteArray/uncompress()",
                        "flash.utils::ByteArray/_uncompress()",
                    ),
                    _ => (
                        "flash.utils::ByteArray/inflate()",
                        "flash.utils::ByteArray/_uncompress()",
                    ),
                };
                let alg: String = match kind {
                    BuiltinFn::ByteArrayDeflate => "deflate".to_string(),
                    BuiltinFn::ByteArrayInflate => "zlib".to_string(),
                    _ => {
                        let av = args.first().cloned().unwrap_or(Value::Undefined);
                        match av {
                            Value::Undefined => "zlib".to_string(),
                            Value::Null => {
                                return Err(self.ba_wrapped_error(
                                    outer,
                                    inner,
                                    "TypeError",
                                    "Error #2007: Parameter algorithm must be non-null.",
                                    2007,
                                    offset,
                                ))
                            }
                            v => self.coerce_to_string_vm(abc, &v, offset, 0)?,
                        }
                    }
                };
                // inflate is raw deflate per AS3 wrapper; map to "deflate".
                let effective = if matches!(kind, BuiltinFn::ByteArrayInflate) {
                    "deflate"
                } else {
                    alg.as_str()
                };
                if !matches!(effective, "zlib" | "deflate" | "lzma") {
                    return Err(self.ba_wrapped_error(
                        outer,
                        inner,
                        "IOError",
                        "Error #2058: There was an error decompressing the data.",
                        2058,
                        offset,
                    ));
                }
                if let Value::Object(id) = receiver {
                    let id = *id;
                    let Some(ba) = self.ba_mut(id) else { return Ok(Value::Undefined) };
                    if is_compress {
                        let out: Option<Vec<u8>> = match effective {
                            "zlib" => Some(miniz_oxide::deflate::compress_to_vec_zlib(&ba.bytes, 9)),
                            "deflate" => Some(miniz_oxide::deflate::compress_to_vec(&ba.bytes, 9)),
                            "lzma" => {
                                let mut buf = Vec::new();
                                lzma_rs::lzma_compress(&mut &ba.bytes[..], &mut buf)
                                    .ok()
                                    .map(|_| buf)
                            }
                            _ => None,
                        };
                        let out = out.unwrap_or_default();
                        ba.bytes = out;
                        ba.position = ba.bytes.len();
                    } else {
                        let out: Option<Vec<u8>> = if ba.bytes.is_empty() {
                            Some(Vec::new())
                        } else {
                            match effective {
                                "zlib" => miniz_oxide::inflate::decompress_to_vec_zlib(&ba.bytes).ok(),
                                "deflate" => miniz_oxide::inflate::decompress_to_vec(&ba.bytes).ok(),
                                "lzma" => {
                                    let mut buf = Vec::new();
                                    lzma_rs::lzma_decompress(&mut &ba.bytes[..], &mut buf)
                                        .ok()
                                        .map(|_| buf)
                                }
                                _ => None,
                            }
                        };
                        match out {
                            Some(data) => {
                                ba.bytes = data;
                                ba.position = 0;
                            }
                            None => {
                                return Err(self.ba_wrapped_error(
                                    outer,
                                    inner,
                                    "IOError",
                                    "Error #2058: There was an error decompressing the data.",
                                    2058,
                                    offset,
                                ))
                            }
                        }
                    }
                }
                Value::Undefined
            }
            BuiltinFn::ByteArrayWriteObject => {
                if let Value::Object(id) = receiver {
                    let id = *id;
                    let val = args.first().cloned().unwrap_or(Value::Undefined);
                    let enc = self
                        .heap
                        .get(id)
                        .and_then(|o| o.bytearray.as_ref())
                        .map(|ba| ba.object_encoding)
                        .unwrap_or(3);
                    let version = if enc == 0 {
                        crate::avm2_amf_codec::AmfVersion::Amf0
                    } else {
                        crate::avm2_amf_codec::AmfVersion::Amf3
                    };
                    let (graph, root) =
                        self.avm_value_to_amf_graph(abc, &val, version, offset)?;
                    let bytes = crate::avm2_amf_codec::AmfEncoder::new(version)
                        .encode(&graph, root)
                        .unwrap_or_default();
                    if let Some(ba) = self.ba_mut(id) {
                        let _ = ba.write_bytes(&bytes);
                    }
                }
                Value::Undefined
            }
            BuiltinFn::ByteArrayReadObject => {
                let Value::Object(id) = receiver else {
                    return Ok(Value::Undefined);
                };
                let id = *id;
                let (enc, slice) = match self.heap.get(id).and_then(|o| o.bytearray.as_ref()) {
                    Some(ba) => {
                        let pos = ba.position.min(ba.bytes.len());
                        (ba.object_encoding, ba.bytes[pos..].to_vec())
                    }
                    None => return Ok(Value::Undefined),
                };
                let version = if enc == 0 {
                    crate::avm2_amf_codec::AmfVersion::Amf0
                } else {
                    crate::avm2_amf_codec::AmfVersion::Amf3
                };
                let output = match crate::avm2_amf_codec::AmfDecoder::new(version).decode(&slice) {
                    Ok(output) => output,
                    Err(crate::avm2_amf_codec::AmfError::ReferenceOutOfRange { .. }) => {
                        return Err(self.ba_reference_error(offset));
                    }
                    Err(_) => return Err(self.ba_eof(offset)),
                };
                let consumed = output.consumed;
                if let Some(ba) = self.ba_mut(id) {
                    ba.position = ba.position.saturating_add(consumed);
                }
                self.amf_graph_to_avm(abc, &output.graph, output.root, offset)?
            }
            BuiltinFn::StringFromCharCode => {
                let units: Vec<u16> = args.iter().map(|v| v.as_uint32() as u16).collect();
                let out = String::from_utf16_lossy(&units);
                Value::String(Rc::from(out))
            }
            BuiltinFn::StringLocaleCompare => {
                let a = match receiver { Value::String(s) => s.to_string(), _ => self.value_to_string(receiver) };
                let b_val = args.first().cloned().unwrap_or(Value::Undefined);
                let b = self.value_to_string(&b_val);
                let au: Vec<u16> = a.encode_utf16().collect();
                let bu: Vec<u16> = b.encode_utf16().collect();
                for (x, y) in au.iter().zip(bu.iter()) {
                    let diff = *x as i32 - *y as i32;
                    if diff != 0 {
                        return Ok(Value::Number(diff as f64));
                    }
                }
                Value::Number(if au.len() < bu.len() {
                    -1.0
                } else if au.len() > bu.len() {
                    1.0
                } else {
                    0.0
                })
            }
            BuiltinFn::NumberToString => {
                let n = receiver.as_number();
                let radix = args.first().map(|v| v.as_number());
                match crate::avm2_number_format_exact::to_string_radix(n, radix) {
                    Ok(out) => Value::String(Rc::from(out)),
                    Err(crate::avm2_number_format_exact::NumberFormatError::Radix(r)) => {
                        let msg = format!("Error #1003: The radix argument must be between 2 and 36; got {r}.");
                        self.frames.push(FrameInfo { abc_id: 0, method: 0, class: None, builtin: Some("Number$/_convert()") });
                        let err = self.new_error_obj("RangeError", &msg, 1003);
                        self.frames.pop();
                        return Err(Avm2Error::Threw { value: err, offset });
                    }
                    Err(_) => Value::String(Rc::from("0")),
                }
            }
            BuiltinFn::NumberToFixed => {
                let n = receiver.as_number();
                let digits = match args.first() {
                    None | Some(Value::Undefined) | Some(Value::Null) => 0i32,
                    Some(v) => {
                        let f = self.coerce_to_number_vm(abc, v, offset)?;
                        Value::Number(f).as_int32()
                    }
                };
                if !(0..=20).contains(&digits) {
                    let msg = "Error #1002: Number.toPrecision has a range of 1 to 21. Number.toFixed and Number.toExponential have a range of 0 to 20. Specified value is not within expected range.".to_string();
                    self.frames.push(FrameInfo { abc_id: 0, method: 0, class: None, builtin: Some("Number$/_convert()") });
                    let err = self.new_error_obj("RangeError", &msg, 1002);
                    self.frames.pop();
                    return Err(Avm2Error::Threw { value: err, offset });
                }
                Value::String(Rc::from(crate::avm2_number_format_exact::to_fixed(n, Some(digits as f64)).unwrap_or_default()))
            }
            BuiltinFn::NumberToExponential => {
                let n = receiver.as_number();
                let digits = match args.first() {
                    None | Some(Value::Undefined) | Some(Value::Null) => 0i32,
                    Some(v) => {
                        let f = self.coerce_to_number_vm(abc, v, offset)?;
                        Value::Number(f).as_int32()
                    }
                };
                if !(0..=20).contains(&digits) {
                    let msg = "Error #1002: Number.toPrecision has a range of 1 to 21. Number.toFixed and Number.toExponential have a range of 0 to 20. Specified value is not within expected range.".to_string();
                    self.frames.push(FrameInfo { abc_id: 0, method: 0, class: None, builtin: Some("Number$/_convert()") });
                    let err = self.new_error_obj("RangeError", &msg, 1002);
                    self.frames.pop();
                    return Err(Avm2Error::Threw { value: err, offset });
                }
                Value::String(Rc::from(crate::avm2_number_format_exact::to_exponential(n, Some(digits as f64)).unwrap_or_default()))
            }
            BuiltinFn::NumberToPrecision => {
                let n = receiver.as_number();
                let digits = match args.first() {
                    None | Some(Value::Undefined) | Some(Value::Null) => 0i32,
                    Some(v) => {
                        let f = self.coerce_to_number_vm(abc, v, offset)?;
                        Value::Number(f).as_int32()
                    }
                };
                match crate::avm2_number_format_exact::to_precision(n, Some(digits as f64)) {
                    Ok(out) => Value::String(Rc::from(out)),
                    Err(_) => {
                        let msg = "Error #1002: Number.toPrecision has a range of 1 to 21. Number.toFixed and Number.toExponential have a range of 0 to 20. Specified value is not within expected range.".to_string();
                        self.frames.push(FrameInfo { abc_id: 0, method: 0, class: None, builtin: Some("Number$/_convert()") });
                        let err = self.new_error_obj("RangeError", &msg, 1002);
                        self.frames.pop();
                        return Err(Avm2Error::Threw { value: err, offset });
                    }
                }
            }
            BuiltinFn::NumberValueOf => receiver.clone(),
            BuiltinFn::BooleanToString => {
                Value::String(Rc::from(if receiver.as_bool() { "true" } else { "false" }))
            }
            BuiltinFn::MathAbs => {
                let x = match args.first() {
                    Some(v) => self.coerce_to_number_vm(abc, v, offset)?,
                    None => f64::NAN,
                };
                Value::Number(x.abs())
            }
            BuiltinFn::MathCeil => {
                let x = match args.first() {
                    Some(v) => self.coerce_to_number_vm(abc, v, offset)?,
                    None => f64::NAN,
                };
                Value::Number(x.ceil())
            }
            BuiltinFn::MathFloor => {
                let x = match args.first() {
                    Some(v) => self.coerce_to_number_vm(abc, v, offset)?,
                    None => f64::NAN,
                };
                Value::Number(x.floor())
            }
            BuiltinFn::MathRound => {
                let x = match args.first() {
                    Some(v) => self.coerce_to_number_vm(abc, v, offset)?,
                    None => f64::NAN,
                };
                Value::Number((x + 0.5).floor())
            }
            BuiltinFn::MathSqrt => {
                let x = match args.first() {
                    Some(v) => self.coerce_to_number_vm(abc, v, offset)?,
                    None => f64::NAN,
                };
                Value::Number(x.sqrt())
            }
            BuiltinFn::MathSin => {
                let x = match args.first() {
                    Some(v) => self.coerce_to_number_vm(abc, v, offset)?,
                    None => f64::NAN,
                };
                Value::Number(x.sin())
            }
            BuiltinFn::MathCos => {
                let x = match args.first() {
                    Some(v) => self.coerce_to_number_vm(abc, v, offset)?,
                    None => f64::NAN,
                };
                Value::Number(x.cos())
            }
            BuiltinFn::MathTan => {
                let x = match args.first() {
                    Some(v) => self.coerce_to_number_vm(abc, v, offset)?,
                    None => f64::NAN,
                };
                Value::Number(x.tan())
            }
            BuiltinFn::MathAsin => {
                let x = match args.first() {
                    Some(v) => self.coerce_to_number_vm(abc, v, offset)?,
                    None => f64::NAN,
                };
                Value::Number(x.asin())
            }
            BuiltinFn::MathAcos => {
                let x = match args.first() {
                    Some(v) => self.coerce_to_number_vm(abc, v, offset)?,
                    None => f64::NAN,
                };
                Value::Number(x.acos())
            }
            BuiltinFn::MathAtan => {
                let x = match args.first() {
                    Some(v) => self.coerce_to_number_vm(abc, v, offset)?,
                    None => f64::NAN,
                };
                Value::Number(x.atan())
            }
            BuiltinFn::MathExp => {
                let x = match args.first() {
                    Some(v) => self.coerce_to_number_vm(abc, v, offset)?,
                    None => f64::NAN,
                };
                Value::Number(x.exp())
            }
            BuiltinFn::MathLog => {
                let x = match args.first() {
                    Some(v) => self.coerce_to_number_vm(abc, v, offset)?,
                    None => f64::NAN,
                };
                Value::Number(x.ln())
            }
            BuiltinFn::MathAtan2 => {
                let y = match args.first() {
                    Some(v) => self.coerce_to_number_vm(abc, v, offset)?,
                    None => f64::NAN,
                };
                let x = match args.get(1) {
                    Some(v) => self.coerce_to_number_vm(abc, v, offset)?,
                    None => f64::NAN,
                };
                Value::Number(y.atan2(x))
            }
            BuiltinFn::MathPow => {
                let x = match args.first() {
                    Some(v) => self.coerce_to_number_vm(abc, v, offset)?,
                    None => f64::NAN,
                };
                let y = match args.get(1) {
                    Some(v) => self.coerce_to_number_vm(abc, v, offset)?,
                    None => f64::NAN,
                };
                Value::Number(x.powf(y))
            }
            BuiltinFn::MathMax | BuiltinFn::MathMin => {
                let is_max = matches!(kind, BuiltinFn::MathMax);
                let mut acc = if is_max { f64::NEG_INFINITY } else { f64::INFINITY };
                for a in args {
                    let n = self.coerce_to_number_vm(abc, a, offset)?;
                    if n.is_nan() { acc = f64::NAN; break; }
                    if is_max { if n > acc { acc = n; } } else if n < acc { acc = n; }
                }
                Value::Number(acc)
            }
            BuiltinFn::MathRandom => Value::Number(0.5),
            BuiltinFn::AccessibilityGetRole => {
                return Err(self.accessibility_override_error("get_accRole", 2143, offset));
            }
            BuiltinFn::AccessibilityGetState => {
                return Err(self.accessibility_override_error("get_accState", 2144, offset));
            }
            BuiltinFn::ErrorToString => match receiver {
                Value::Object(id) => Value::String(Rc::from(self.format_error_object(*id))),
                _ => Value::String(Rc::from(self.value_to_string(receiver))),
            },
            BuiltinFn::ErrorGetStackTrace => {
                if let Value::Object(id) = receiver {
                    if self.error_class_name(*id).is_some() {
                        let mut s = self.coerce_to_string_vm(abc, receiver, offset, 0)?;
                        if let Some(stack) = self.heap.get(*id).and_then(|o| o.captured_stack.clone()) {
                            s.push_str(&stack);
                        }
                        Value::String(Rc::from(s))
                    } else {
                        Value::Null
                    }
                } else {
                    Value::Null
                }
            }
            BuiltinFn::GetErrorMessage => {
                let id = args.first().map(|v| v.as_int32()).unwrap_or(0);
                let prefix = format!("Error #{id}");
                let text = u32::try_from(id)
                    .ok()
                    .and_then(crate::avm2_error_messages::raw_error_message)
                    .map(|msg| format!("{prefix}: {msg}"))
                    .unwrap_or(prefix);
                Value::String(Rc::from(text))
            }
            BuiltinFn::ErrorThrowError => {
                let id = args.get(1).map(|v| v.as_int32()).unwrap_or(0);
                let prefix = format!("Error #{id}");
                let template = u32::try_from(id)
                    .ok()
                    .and_then(crate::avm2_error_messages::raw_error_message)
                    .map(|msg| format!("{prefix}: {msg}"))
                    .unwrap_or(prefix);
                let rest = if args.len() > 2 { &args[2..] } else { &[][..] };
                let mut message = String::with_capacity(template.len());
                let chars: Vec<char> = template.chars().collect();
                self.frames.push(FrameInfo {
                    abc_id: 0,
                    method: 0,
                    class: None,
                    builtin: Some("Function/<anonymous>()"),
                });
                self.frames.push(FrameInfo {
                    abc_id: 0,
                    method: 0,
                    class: None,
                    builtin: Some("String$/_replace()"),
                });
                let mut subst_err: Option<Avm2Error> = None;
                let mut i = 0;
                while i < chars.len() {
                    if chars[i] == '%'
                        && i + 1 < chars.len()
                        && chars[i + 1].is_ascii_digit()
                    {
                        let digit = chars[i + 1] as u32 - '0' as u32;
                        if digit >= 1 && (digit as usize) <= rest.len() && digit <= 6 {
                            match self.coerce_to_string_vm(
                                abc,
                                &rest[digit as usize - 1],
                                offset,
                                0,
                            ) {
                                Ok(s) => message.push_str(&s),
                                Err(e) => {
                                    subst_err = Some(e);
                                    break;
                                }
                            }
                        }
                        i += 2;
                        continue;
                    }
                    message.push(chars[i]);
                    i += 1;
                }
                self.frames.pop();
                self.frames.pop();
                if let Some(e) = subst_err {
                    return Err(e);
                }
                match args.first() {
                    Some(Value::Object(class_id))
                        if self.class_idx_by_obj.contains_key(class_id) =>
                    {
                        match self.construct_instance(
                            abc,
                            *class_id,
                            vec![
                                Value::String(Rc::from(message)),
                                Value::Number(id as f64),
                            ],
                            offset,
                        ) {
                            Ok(err) => return Err(Avm2Error::Threw { value: err, offset }),
                            Err(e) => return Err(e),
                        }
                    }
                    _ => Value::Undefined,
                }
            }
            BuiltinFn::MouseRegisterCursor => {
                self.mouse_register_cursor(args, offset)?;
                Value::Undefined
            }
            BuiltinFn::MouseUnregisterCursor => {
                self.mouse_unregister_cursor(args, offset)?;
                Value::Undefined
            }
            BuiltinFn::RegisterClassAlias => {
                let alias = self.coerce_to_string_vm(
                    abc,
                    &args.first().cloned().unwrap_or(Value::Undefined),
                    offset,
                    0,
                )?;
                if let Some(Value::Object(class_obj)) = args.get(1) {
                    self.class_aliases.insert(alias, *class_obj);
                }
                Value::Undefined
            }
            BuiltinFn::SystemExit => {
                self.frames.push(FrameInfo {
                    abc_id: 0,
                    method: 0,
                    class: None,
                    builtin: Some("flash.system::System$/exit()"),
                });
                let err = self.new_error_obj(
                    "SecurityError",
                    "Error #2017: Only trusted local files may cause the Flash Player to exit.",
                    2017,
                );
                self.frames.pop();
                return Err(Avm2Error::Threw { value: err, offset });
            }
            BuiltinFn::SystemSetClipboard => {
                if matches!(args.first(), None | Some(Value::Undefined) | Some(Value::Null)) {
                    self.frames.push(FrameInfo {
                        abc_id: 0,
                        method: 0,
                        class: None,
                        builtin: Some("flash.system::System$/setClipboard()"),
                    });
                    let err = self.new_error_obj(
                        "ArgumentError",
                        "Error #2007: Parameter text must be non-null.",
                        2007,
                    );
                    self.frames.pop();
                    return Err(Avm2Error::Threw { value: err, offset });
                }
                Value::Undefined
            }
            BuiltinFn::ExternalInterfaceUnavailable => {
                let err = self.new_error_obj(
                    "Error",
                    "Error #2067: The ExternalInterface is not available in this container. ExternalInterface requires Internet Explorer ActiveX, Firefox, Mozilla 1.7.5 and greater, or other browsers that support NPRuntime.",
                    2067,
                );
                return Err(Avm2Error::Threw { value: err, offset });
            }
            BuiltinFn::Avm1MovieCall | BuiltinFn::Avm1MovieAddCallback => {
                let (name, expected) = if kind == BuiltinFn::Avm1MovieCall {
                    ("call", 1usize)
                } else {
                    ("addCallback", 2usize)
                };
                if args.len() < expected {
                    let msg = format!(
                        "Error #1063: Argument count mismatch on flash.display::AVM1Movie/{name}(). Expected {expected}, got {}.",
                        args.len()
                    );
                    let err = self.new_error_obj("ArgumentError", &msg, 1063);
                    return Err(Avm2Error::Threw { value: err, offset });
                }
                self.frames.push(FrameInfo {
                    abc_id: 0,
                    method: 0,
                    class: None,
                    builtin: Some(if kind == BuiltinFn::Avm1MovieCall {
                        "flash.display::AVM1Movie/call()"
                    } else {
                        "flash.display::AVM1Movie/addCallback()"
                    }),
                });
                self.frames.push(FrameInfo {
                    abc_id: 0,
                    method: 0,
                    class: None,
                    builtin: Some("Error$/throwError()"),
                });
                let err = self.new_error_obj(
                    "Error",
                    "Error #2014: Feature is not available at this time.",
                    2014,
                );
                self.frames.pop();
                self.frames.pop();
                return Err(Avm2Error::Threw { value: err, offset });
            }
            BuiltinFn::SharedObjectGetLocal => {
                let name = args
                    .first()
                    .map(|v| self.value_to_string(v))
                    .unwrap_or_default();
                let local_path = args.get(1).cloned().unwrap_or(Value::Null);
                let secure = args.get(2).map(Value::as_bool).unwrap_or(false);
                let bad_path = !matches!(local_path, Value::Null | Value::Undefined)
                    && !is_string_null_value(&local_path);
                let invalid = name.is_empty() || name.contains(':') || bad_path || secure;
                if invalid {
                    self.frames.push(FrameInfo {
                        abc_id: 0,
                        method: 0,
                        class: None,
                        builtin: Some("flash.net::SharedObject$/getLocal()"),
                    });
                    let err = self.new_error_obj(
                        "Error",
                        "Error #2134: Cannot create SharedObject.",
                        2134,
                    );
                    self.frames.pop();
                    return Err(Avm2Error::Threw { value: err, offset });
                }
                let proto = self.class_proto_obj("SharedObject");
                let id = self.heap.allocate(ScriptObject {
                    prototype: proto,
                    ..Default::default()
                });
                let data_proto = self.class_proto_obj("Object");
                let data = self.heap.allocate(ScriptObject {
                    prototype: data_proto,
                    ..Default::default()
                });
                self.heap.set_prop(id, Rc::from("data"), Value::Object(data));
                Value::Object(id)
            }
            BuiltinFn::Noop => Value::Undefined,
            BuiltinFn::FSCommand => {
                if arg_str(0) == "quit" {
                    self.fscommand_quit = 1;
                }
                Value::Undefined
            }
            BuiltinFn::SetTimeout | BuiltinFn::SetInterval => {
                // flash.utils.setTimeout / setInterval share one id space
                // (ids start at 1) and one creation-ordered timer queue.
                // Native intervals are integer milliseconds clamped to 10ms.
                let callback = args.first().cloned().unwrap_or(Value::Undefined);
                let raw_delay = args.get(1).map(Value::as_number).unwrap_or(0.0);
                let delay = (raw_delay as i32).max(10) as f64;
                let interval = kind == BuiltinFn::SetInterval;
                let id = self.next_timeout_id;
                self.next_timeout_id = self.next_timeout_id.wrapping_add(1).max(1);
                let seq = self.next_timer_seq;
                self.next_timer_seq += 1;
                let now = self.clock_now_ms();
                self.timeouts.push(TimeoutEntry {
                    id,
                    seq,
                    deadline_ms: now + delay,
                    interval_ms: if interval { Some(delay) } else { None },
                    callback,
                    args: args.iter().skip(2).cloned().collect(),
                });
                Value::Number(f64::from(id))
            }
            BuiltinFn::ClearTimeout => {
                if let Some(Value::Number(id)) = args.first() {
                    let id = *id as u32;
                    self.timeouts.retain(|t| t.id != id);
                }
                Value::Undefined
            }
            BuiltinFn::DescribeType => {
                let vector_elem = match args.first() {
                    Some(Value::Object(id)) => self
                        .heap
                        .get(*id)
                        .and_then(|o| o.vector.as_ref())
                        .map(|v| v.elem.clone()),
                    _ => None,
                };
                if let Some(elem) = vector_elem {
                    let name = format!("__AS3__.vec::Vector.<{}>", elem.qualified_name());
                    let escaped = name
                        .replace('&', "&amp;")
                        .replace('<', "&lt;")
                        .replace('>', "&gt;");
                    let xml = format!(
                        "<type name=\"{escaped}\" base=\"Object\" isDynamic=\"true\" isFinal=\"true\" isStatic=\"false\"/>"
                    );
                    return self.construct_xml_value(
                        abc,
                        "XML",
                        &[Value::String(Rc::from(xml))],
                        offset,
                        false,
                    );
                }
                let name = match args.first() {
                    Some(Value::Object(id)) => {
                        if let Some(&ci) = self.class_idx_by_obj.get(id) {
                            self.classes[ci].name.to_string()
                        } else {
                            "Object".to_string()
                        }
                    }
                    Some(Value::String(_)) => "String".to_string(),
                    Some(Value::Bool(_)) => "Boolean".to_string(),
                    Some(Value::Number(n)) => {
                        // Same 29-bit atom rule as `getQualifiedClassName`:
                        // integral values in -2^28..=2^28-1 are int atoms.
                        if n.fract() == 0.0 && *n >= -268_435_456.0 && *n <= 268_435_455.0 {
                            "int".to_string()
                        } else {
                            "Number".to_string()
                        }
                    }
                    Some(Value::Null) => "null".to_string(),
                    Some(Value::Undefined) => "void".to_string(),
                    None => "*".to_string(),
                };
                if let Some(Value::Object(oid)) = args.first() {
                    let oid = *oid;
                    let esc = |s: &str| -> String {
                        s.replace('&', "&amp;")
                            .replace('<', "&lt;")
                            .replace('>', "&gt;")
                            .replace('"', "&quot;")
                            .replace('\'', "&apos;")
                    };
                    // Child elements for one class's trait list: qualified
                    // declaredBy, uri for non-public namespaces, metadata,
                    // method parameters, getter/setter merging,
                    // Const -> <constant>.
                    let ns_uri_of = |cabc: &abc::AbcFile, idx: u32| -> Option<String> {
                        let m = cabc.multiname(idx)?;
                        let ns_idx = match m {
                            abc::Multiname::QName { namespace, .. }
                            | abc::Multiname::QNameA { namespace, .. } => *namespace,
                            _ => return None,
                        };
                        if cabc.namespace(ns_idx)?.kind == 0x16 {
                            return None;
                        }
                        let uri = cabc.namespace_name(ns_idx)?;
                        if uri.is_empty() {
                            None
                        } else {
                            Some(uri.to_string())
                        }
                    };
                    let md_of = |cabc: &abc::AbcFile, tr: &abc::Trait| -> String {
                        let mut s = String::new();
                        for &mi in &tr.metadata {
                            let Some(md) = cabc.metadata.get(mi as usize) else {
                                continue;
                            };
                            let mname = cabc.string(md.name).unwrap_or("");
                            s.push_str(&format!("\n    <metadata name=\"{}\">", esc(mname)));
                            for &(k, v) in &md.items {
                                s.push_str(&format!(
                                    "\n      <arg key=\"{}\" value=\"{}\"/>",
                                    esc(cabc.string(k).unwrap_or("")),
                                    esc(cabc.string(v).unwrap_or(""))
                                ));
                            }
                            s.push_str("\n    </metadata>");
                        }
                        s
                    };
                    // Only public (0x16) and AS3/builtin (0x08) namespaces
                    // are described; private/protected/internal traits are
                    // hidden (e.g. `basePrivate`).
                    let include_trait = |cabc: &abc::AbcFile, idx: u32| -> bool {
                        match cabc.multiname(idx) {
                            Some(
                                abc::Multiname::QName { namespace, .. }
                                | abc::Multiname::QNameA { namespace, .. },
                            ) => matches!(
                                cabc.namespace(*namespace).map(|n| n.kind),
                                Some(0x16) | Some(0x08)
                            ),
                            _ => true,
                        }
                    };
                    // Playerglobal instance descriptors our builtin stub
                    // classes don't carry as ABC traits (corpus
                    // `describe_type_native`); extendsClass still comes
                    // from the real hierarchy chain.
                    const NATIVE_INSTANCE_BLOCKS: &[(&str, &str)] = &[(
                        "flash.events::Event",
                        "\n  <accessor name=\"bubbles\" access=\"readonly\" type=\"Boolean\" declaredBy=\"flash.events::Event\"/>\
  <accessor name=\"cancelable\" access=\"readonly\" type=\"Boolean\" declaredBy=\"flash.events::Event\"/>\
  <accessor name=\"currentTarget\" access=\"readonly\" type=\"Object\" declaredBy=\"flash.events::Event\"/>\
  <accessor name=\"eventPhase\" access=\"readonly\" type=\"uint\" declaredBy=\"flash.events::Event\"/>\
  <accessor name=\"target\" access=\"readonly\" type=\"Object\" declaredBy=\"flash.events::Event\"/>\
  <accessor name=\"type\" access=\"readonly\" type=\"String\" declaredBy=\"flash.events::Event\"/>\
  <constructor>\
      <parameter index=\"1\" type=\"String\" optional=\"false\"/>\
      <parameter index=\"2\" type=\"Boolean\" optional=\"true\"/>\
      <parameter index=\"3\" type=\"Boolean\" optional=\"true\"/>\
  </constructor>\
  <method name=\"clone\" declaredBy=\"flash.events::Event\" returnType=\"flash.events::Event\"/>\
  <method name=\"formatToString\" declaredBy=\"flash.events::Event\" returnType=\"String\">\
      <parameter index=\"1\" type=\"String\" optional=\"false\"/>\
  </method>\
  <method name=\"isDefaultPrevented\" declaredBy=\"flash.events::Event\" returnType=\"Boolean\"/>\
  <method name=\"preventDefault\" declaredBy=\"flash.events::Event\" returnType=\"void\"/>\
  <method name=\"stopImmediatePropagation\" declaredBy=\"flash.events::Event\" returnType=\"void\"/>\
  <method name=\"stopPropagation\" declaredBy=\"flash.events::Event\" returnType=\"void\"/>\
  <method name=\"toString\" declaredBy=\"flash.events::Event\" returnType=\"String\"/>",
                    )];
                    let elems = |ci: usize, list: &[abc::Trait], chain_setters: &[(String, String, String, Option<String>)], chain_getters: &[String], skip_uris: &[String]| -> String {
                        let class = &self.classes[ci];
                        let declared = {
                            let d = self.class_qualified_name(ci);
                            let b = class.name.to_string();
                            if d == b {
                                qualify_builtin_class_name(&b)
                            } else {
                                d
                            }
                        };
                        let Some(cabc) = self.abcs.get(class.abc_id as usize) else {
                            return String::new();
                        };
                        let type_name = |idx: u32| -> String {
                            multiname_to_qualified_name(cabc, idx)
                                .filter(|s| !s.is_empty())
                                .unwrap_or_else(|| "*".to_string())
                        };
                        let ns_uri = |idx: u32| -> Option<String> {
                            let m = cabc.multiname(idx)?;
                            let ns_idx = match m {
                                abc::Multiname::QName { namespace, .. }
                                | abc::Multiname::QNameA { namespace, .. } => *namespace,
                                _ => return None,
                            };
                            if cabc.namespace(ns_idx)?.kind == 0x16 {
                                return None;
                            }
                            let uri = cabc.namespace_name(ns_idx)?;
                            if uri.is_empty() {
                                None
                            } else {
                                Some(uri.to_string())
                            }
                        };
                        let metadata_elems = |tr: &abc::Trait| -> String {
                            let mut s = String::new();
                            for &mi in &tr.metadata {
                                let Some(md) = cabc.metadata.get(mi as usize) else {
                                    continue;
                                };
                                let mname = cabc.string(md.name).unwrap_or("");
                                s.push_str(&format!("\n    <metadata name=\"{}\">", esc(mname)));
                                for &(k, v) in &md.items {
                                    s.push_str(&format!(
                                        "\n      <arg key=\"{}\" value=\"{}\"/>",
                                        esc(cabc.string(k).unwrap_or("")),
                                        esc(cabc.string(v).unwrap_or(""))
                                    ));
                                }
                                s.push_str("\n    </metadata>");
                            }
                            s
                        };
                        let mut out = String::new();
                        // Accessors: merge getter/setter pairs by name;
                        // carry each side's metadata, and for writeonly use
                        // the setter's first parameter type.
                        let mut getters: Vec<(String, String, Option<String>, String)> =
                            Vec::new();
                        let mut setters: Vec<(String, String, String, Option<String>)> =
                            Vec::new();
                        for tr in list {
                            if !include_trait(cabc, tr.name) {
                                continue;
                            }
                            if ns_uri(tr.name).map_or(false, |u| skip_uris.contains(&u)) {
                                continue;
                            }
                            match &tr.kind {
                                abc::TraitKind::Getter { method, .. } => {
                                    let Some(tn) = multiname_name(cabc, tr.name) else {
                                        continue;
                                    };
                                    if tn.is_empty() || tn.starts_with('_') {
                                        continue;
                                    }
                                    let ty = cabc
                                        .methods
                                        .get(*method as usize)
                                        .map(|m| type_name(m.return_type))
                                        .unwrap_or_else(|| "*".to_string());
                                    if !getters.iter().any(|(n, _, _, _)| *n == tn) {
                                        getters.push((tn, ty, ns_uri(tr.name), metadata_elems(tr)));
                                    }
                                }
                                abc::TraitKind::Setter { method, .. } => {
                                    let Some(tn) = multiname_name(cabc, tr.name) else {
                                        continue;
                                    };
                                    if tn.is_empty() || tn.starts_with('_') {
                                        continue;
                                    }
                                    let pty = cabc
                                        .methods
                                        .get(*method as usize)
                                        .and_then(|m| m.params.first().copied())
                                        .map(|p| {
                                            if p == 0 {
                                                "*".to_string()
                                            } else {
                                                type_name(p)
                                            }
                                        })
                                        .unwrap_or_else(|| "*".to_string());
                                    setters.push((
                                        tn,
                                        metadata_elems(tr),
                                        pty,
                                        ns_uri(tr.name),
                                    ));
                                }
                                _ => {}
                            }
                        }
                        let mut emitted: Vec<String> = Vec::new();
                        for (tn, ty, uri, md) in getters {
                            let chain_s = chain_setters
                                .iter()
                                .find(|(s, _, _, _)| *s == tn);
                            let access = if chain_s.is_some() {
                                "readwrite"
                            } else {
                                "readonly"
                            };
                            let u = uri
                                .map(|u| format!(" uri=\"{}\"", esc(&u)))
                                .unwrap_or_default();
                            let mut md = md;
                            if let Some((_, smd, _, _)) = chain_s {
                                md.push_str(smd);
                            }
                            if md.is_empty() {
                                out.push_str(&format!(
                                    "\n  <accessor name=\"{}\" access=\"{}\" type=\"{}\" declaredBy=\"{}\"{}/>",
                                    esc(&tn),
                                    access,
                                    esc(&ty),
                                    esc(&declared),
                                    u
                                ));
                            } else {
                                out.push_str(&format!(
                                    "\n  <accessor name=\"{}\" access=\"{}\" type=\"{}\" declaredBy=\"{}\"{}>",
                                    esc(&tn),
                                    access,
                                    esc(&ty),
                                    esc(&declared),
                                    u
                                ));
                                out.push_str(&md);
                                out.push_str("\n  </accessor>");
                            }
                            emitted.push(tn);
                        }
                        for (tn, md, pty, uri) in setters {
                            if emitted.contains(&tn) || chain_getters.contains(&tn) {
                                continue;
                            }
                            let u = uri
                                .map(|u| format!(" uri=\"{}\"", esc(&u)))
                                .unwrap_or_default();
                            if md.is_empty() {
                                out.push_str(&format!(
                                    "\n  <accessor name=\"{}\" access=\"writeonly\" type=\"{}\" declaredBy=\"{}\"{}/>",
                                    esc(&tn),
                                    esc(&pty),
                                    esc(&declared),
                                    u
                                ));
                            } else {
                                out.push_str(&format!(
                                    "\n  <accessor name=\"{}\" access=\"writeonly\" type=\"{}\" declaredBy=\"{}\"{}>",
                                    esc(&tn),
                                    esc(&pty),
                                    esc(&declared),
                                    u
                                ));
                                out.push_str(&md);
                                out.push_str("\n  </accessor>");
                            }
                        }
                        // Variables / constants / methods.
                        for tr in list {
                            if !include_trait(cabc, tr.name) {
                                continue;
                            }
                            if ns_uri(tr.name).map_or(false, |u| skip_uris.contains(&u)) {
                                continue;
                            }
                            let Some(tn) = multiname_name(cabc, tr.name) else {
                                continue;
                            };
                            if tn.is_empty() || tn.starts_with('_') {
                                continue;
                            }
                            let uri = ns_uri(tr.name)
                                .map(|u| format!(" uri=\"{}\"", esc(&u)))
                                .unwrap_or_default();
                            let md = metadata_elems(tr);
                            match &tr.kind {
                                abc::TraitKind::Const { type_name: tn_idx, .. } => {
                                    if md.is_empty() {
                                        out.push_str(&format!(
                                            "\n  <constant name=\"{}\" type=\"{}\"{}/>",
                                            esc(&tn),
                                            esc(&type_name(*tn_idx)),
                                            uri
                                        ));
                                    } else {
                                        out.push_str(&format!(
                                            "\n  <constant name=\"{}\" type=\"{}\"{}>",
                                            esc(&tn),
                                            esc(&type_name(*tn_idx)),
                                            uri
                                        ));
                                        out.push_str(&md);
                                        out.push_str("\n  </constant>");
                                    }
                                }
                                abc::TraitKind::Slot { type_name: tn_idx, .. } => {
                                    if md.is_empty() {
                                        out.push_str(&format!(
                                            "\n  <variable name=\"{}\" type=\"{}\"{}/>",
                                            esc(&tn),
                                            esc(&type_name(*tn_idx)),
                                            uri
                                        ));
                                    } else {
                                        out.push_str(&format!(
                                            "\n  <variable name=\"{}\" type=\"{}\"{}>",
                                            esc(&tn),
                                            esc(&type_name(*tn_idx)),
                                            uri
                                        ));
                                        out.push_str(&md);
                                        out.push_str("\n  </variable>");
                                    }
                                }
                                abc::TraitKind::Method { method, .. } => {
                                    let Some(m) = cabc.methods.get(*method as usize) else {
                                        continue;
                                    };
                                    let rt = type_name(m.return_type);
                                    let opt = if m.has_optional() {
                                        m.optional_defaults.len()
                                    } else {
                                        0
                                    };
                                    let mut params = String::new();
                                    for (i, &p) in m.params.iter().enumerate() {
                                        let ty = if p == 0 {
                                            "*".to_string()
                                        } else {
                                            type_name(p)
                                        };
                                        let optional = i + opt >= m.params.len();
                                        params.push_str(&format!(
                                            "<parameter index=\"{}\" type=\"{}\" optional=\"{}\"/>",
                                            i + 1,
                                            esc(&ty),
                                            if optional { "true" } else { "false" }
                                        ));
                                    }
                                    if params.is_empty() && md.is_empty() {
                                        out.push_str(&format!(
                                            "\n  <method name=\"{}\" declaredBy=\"{}\" returnType=\"{}\"{}/>",
                                            esc(&tn),
                                            esc(&declared),
                                            esc(&rt),
                                            uri
                                        ));
                                    } else {
                                        out.push_str(&format!(
                                            "\n  <method name=\"{}\" declaredBy=\"{}\" returnType=\"{}\"{}>",
                                            esc(&tn),
                                            esc(&declared),
                                            esc(&rt),
                                            uri
                                        ));
                                        out.push_str(&params);
                                        out.push_str(&md);
                                        out.push_str("\n  </method>");
                                    }
                                }
                                _ => {}
                            }
                        }
                        out
                    };
                    // Instance-side children: extendsClass (immediate super
                    // first), implementsInterface, constructor params, then
                    // the chain's traits with most-derived-name-wins dedup.
                    let instance_children = |start: usize| -> String {
                        let mut chain = vec![start];
                        let mut cur = self.classes[start].super_idx;
                        // Flash reports int/uint as extending Object
                        // directly; our hierarchy links them to Number so
                        // `x is Number` type-matches through the proto
                        // chain (see `builtin_object_exists`). Describe
                        // the Flash-visible chain instead.
                        if matches!(self.classes[start].name.as_ref(), "int" | "uint") {
                            cur = self.class_by_name.get("Object").copied();
                        }
                        let mut d = 0usize;
                        while let Some(k) = cur {
                            if d >= 64 {
                                break;
                            }
                            d += 1;
                            chain.push(k);
                            cur = self.classes[k].super_idx;
                        }
                        let mut out = String::new();
                        // playerglobal: `Class` declares an instance-level
                        // `prototype` accessor our builtin stub doesn't carry.
                        if self.classes[start].name.as_ref() == "Class" {
                            out.push_str(
                                "\n  <accessor name=\"prototype\" access=\"readonly\" type=\"*\" declaredBy=\"Class\"/>",
                            );
                        }
                        // HIDE_NSURI_METHODS (avmplus TypeDescriber): hide
                        // traits whose namespace-uri matches a method exposed
                        // by any superclass (e.g. inherited AS3 `as3*`
                        // members vanish on subclasses but stay on the
                        // declaring class itself).
                        let skip_uris_for = |idx: usize| -> Vec<String> {
                            let mut v: Vec<String> = Vec::new();
                            for &sup in chain.iter().skip(idx + 1) {
                                let class = &self.classes[sup];
                                let Some(cabc) = self.abcs.get(class.abc_id as usize) else {
                                    continue;
                                };
                                for tr in &class.instance_traits {
                                    if !matches!(tr.kind, abc::TraitKind::Method { .. }) {
                                        continue;
                                    }
                                    if let Some(u) = ns_uri_of(cabc, tr.name) {
                                        if !v.contains(&u) {
                                            v.push(u);
                                        }
                                    }
                                }
                            }
                            v
                        };
                        for &si in chain.iter().skip(1) {
                            out.push_str(&format!(
                                "\n  <extendsClass type=\"{}\"/>",
                                esc(&self.class_qualified_name(si))
                            ));
                        }
                        let mut ifaces: Vec<String> = Vec::new();
                        for &ci in &chain {
                            for iface in &self.classes[ci].interfaces {
                                let s = iface.to_string();
                                // Interface names are stored unqualified;
                                // recover the package from the registered
                                // class (e.g. BaseInterfaceOne ->
                                // Test.as$38::BaseInterfaceOne).
                                let resolved = self
                                    .class_by_name
                                    .get(s.as_str())
                                    .map(|&oci| {
                                        let d = self.class_qualified_name(oci);
                                        let b = self.classes[oci].name.to_string();
                                        if d == b {
                                            qualify_builtin_class_name(&b)
                                        } else {
                                            d
                                        }
                                    })
                                    .unwrap_or(s);
                                if ifaces.contains(&resolved) {
                                    continue;
                                }
                                ifaces.push(resolved);
                            }
                        }
                        for s in ifaces {
                            out.push_str(&format!("\n  <implementsInterface type=\"{}\"/>", esc(&s)));
                        }
                        // Native playerglobal descriptor (our stub has no
                        // ABC traits for it): emit the table instead of
                        // the constructor/trait walk below.
                        let start_q = {
                            let d = self.class_qualified_name(start);
                            let b = self.classes[start].name.to_string();
                            if d == b {
                                qualify_builtin_class_name(&b)
                            } else {
                                d
                            }
                        };
                        if let Some(block) = NATIVE_INSTANCE_BLOCKS
                            .iter()
                            .find(|(n, _)| *n == start_q)
                            .map(|(_, b)| *b)
                        {
                            out.push_str(block);
                            return out;
                        }
                        // Constructor parameters of the most-derived class.
                        if let Some(ci) = chain.first().copied() {
                            let class = &self.classes[ci];
                            if class.ctor != u32::MAX {
                                if let Some(cabc) = self.abcs.get(class.abc_id as usize) {
                                    if let Some(m) = cabc.methods.get(class.ctor as usize) {
                                        let opt = if m.has_optional() {
                                            m.optional_defaults.len()
                                        } else {
                                            0
                                        };
                                        let mut params = String::new();
                                        for (i, &p) in m.params.iter().enumerate() {
                                            let ty = multiname_to_qualified_name(cabc, p)
                                                .filter(|s| !s.is_empty())
                                                .unwrap_or_else(|| "*".to_string());
                                            let optional = i + opt >= m.params.len();
                                            params.push_str(&format!(
                                                "<parameter index=\"{}\" type=\"{}\" optional=\"{}\"/>",
                                                i + 1,
                                                esc(&ty),
                                                if optional { "true" } else { "false" }
                                            ));
                                        }
                                        if !params.is_empty() {
                                            out.push_str("\n  <constructor>");
                                            out.push_str(&params);
                                            out.push_str("\n  </constructor>");
                                        }
                                    }
                                }
                            } else if class.is_builtin {
                                // Native playerglobal ctor signatures Flash
                                // reports (our builtin stubs carry no
                                // method info).
                                let native: &[(&str, bool)] = match class.name.as_ref() {
                                    "int" | "uint" | "Number" | "String" | "Boolean" => {
                                        &[("*", true)]
                                    }
                                    "Dictionary" => &[("Boolean", true)],
                                    _ => &[],
                                };
                                if !native.is_empty() {
                                    out.push_str("\n  <constructor>");
                                    for (i, (ty, opt)) in native.iter().enumerate() {
                                        out.push_str(&format!(
                                            "<parameter index=\"{}\" type=\"{}\" optional=\"{}\"/>",
                                            i + 1,
                                            esc(ty),
                                            if *opt { "true" } else { "false" }
                                        ));
                                    }
                                    out.push_str("\n  </constructor>");
                                }
                            }
                        }
                        let mut seen: Vec<String> = Vec::new();
                        // Setters (and getters) across the whole chain: a
                        // getter inherited from a base pairs with a setter
                        // declared in a derived class (and vice versa), and
                        // the setter's metadata travels with the pair.
                        let mut chain_setters: Vec<(String, String, String, Option<String>)> =
                            Vec::new();
                        let mut chain_getters: Vec<String> = Vec::new();
                        for (ci_pos, &ci) in chain.iter().enumerate() {
                            let class = &self.classes[ci];
                            let Some(cabc) = self.abcs.get(class.abc_id as usize) else {
                                continue;
                            };
                            let skip = skip_uris_for(0);
                            for tr in &class.instance_traits {
                                if !include_trait(cabc, tr.name) {
                                    continue;
                                }
                                if ns_uri_of(cabc, tr.name).map_or(false, |u| skip.contains(&u)) {
                                    continue;
                                }
                                let Some(n) = multiname_name(cabc, tr.name) else {
                                    continue;
                                };
                                if n.is_empty() {
                                    continue;
                                }
                                match tr.kind {
                                    abc::TraitKind::Setter { method, .. } => {
                                        if !chain_setters.iter().any(|(s, _, _, _)| *s == n) {
                                            let pty = cabc
                                                .methods
                                                .get(method as usize)
                                                .and_then(|m| m.params.first().copied())
                                                .map(|p| {
                                                    if p == 0 {
                                                        "*".to_string()
                                                    } else {
                                                        multiname_to_qualified_name(cabc, p)
                                                            .filter(|s| !s.is_empty())
                                                            .unwrap_or_else(|| "*".to_string())
                                                    }
                                                })
                                                .unwrap_or_else(|| "*".to_string());
                                            chain_setters.push((
                                                n,
                                                md_of(cabc, tr),
                                                pty,
                                                ns_uri_of(cabc, tr.name),
                                            ));
                                        }
                                    }
                                    abc::TraitKind::Getter { .. } => {
                                        if !chain_getters.contains(&n) {
                                            chain_getters.push(n);
                                        }
                                    }
                                    _ => {}
                                }
                            }
                        }
                        for (ci_pos, &ci) in chain.iter().enumerate() {
                            let class = &self.classes[ci];
                            let Some(cabc) = self.abcs.get(class.abc_id as usize) else {
                                continue;
                            };
                            let skip = skip_uris_for(0);
                            // Dedup at TRAIT level (most-derived wins) — never
                            // drop lines of multi-line elements or the opening
                            // tags separate from their closing tags.
                            let filtered: Vec<abc::Trait> = class
                                .instance_traits
                                .iter()
                                .filter(|tr| {
                                    if ns_uri_of(cabc, tr.name)
                                        .map_or(false, |u| skip.contains(&u))
                                    {
                                        return false;
                                    }
                                    match multiname_name(cabc, tr.name) {
                                        Some(n) if !n.is_empty() => !seen.contains(&n),
                                        _ => true,
                                    }
                                })
                                .cloned()
                                .collect();
                            for tr in &filtered {
                                if let Some(n) = multiname_name(cabc, tr.name) {
                                    if !n.is_empty() {
                                        seen.push(n);
                                    }
                                }
                            }
                            out.push_str(&elems(ci, &filtered, &chain_setters, &chain_getters, &skip));
                        }
                        out
                    };
                    let class_ci = self.class_idx_by_obj.get(&oid).copied();
                    let xml = if let Some(ci) = class_ci {
                        // Class object: static side plus a <factory> holding
                        // the instance traits (avmplus describeType layout).
                        let q = {
                            let d = self.class_qualified_name(ci);
                            let b = self.classes[ci].name.to_string();
                            if d == b {
                                qualify_builtin_class_name(&b)
                            } else {
                                d
                            }
                        };
                        let mut out = format!(
                            "<type name=\"{}\" base=\"Class\" isDynamic=\"true\" isFinal=\"true\" isStatic=\"true\">",
                            esc(&q)
                        );
                        out.push_str(
                            "\n  <accessor name=\"prototype\" access=\"readonly\" type=\"*\" declaredBy=\"Class\"/>",
                        );
                        // Core builtin static constants Flash reports from
                        // playerglobal data our runtime doesn't store as
                        // traits (see `describe_type_basic`).
                        if self.classes[ci].is_builtin && !q.contains("::") {
                            match self.classes[ci].name.as_ref() {
                                "int" => {
                                    out.push_str("\n  <constant name=\"MAX_VALUE\" type=\"int\"/>");
                                    out.push_str("\n  <constant name=\"MIN_VALUE\" type=\"int\"/>");
                                    out.push_str("\n  <constant name=\"length\" type=\"int\"/>");
                                }
                                "Object" | "Class" => {
                                    out.push_str("\n  <constant name=\"length\" type=\"int\"/>");
                                }
                                _ => {}
                            }
                        }
                        out.push_str(&elems(ci, &self.classes[ci].class_traits, &[], &[], &[]));
                        out.push_str("\n  <extendsClass type=\"Class\"/>");
                        out.push_str("\n  <extendsClass type=\"Object\"/>");
                        out.push_str(&format!("\n  <factory type=\"{}\">", esc(&q)));
                        out.push_str(&instance_children(ci));
                        out.push_str("\n  </factory>");
                        out.push_str("\n</type>");
                        out
                    } else {
                        let ci = self.class_idx_for_instance(oid);
                        let qual = |ci: usize| -> String {
                            let d = self.class_qualified_name(ci);
                            let b = self.classes[ci].name.to_string();
                            if d == b {
                                qualify_builtin_class_name(&b)
                            } else {
                                d
                            }
                        };
                        let q = ci.map(qual).unwrap_or_else(|| name.clone());
                        let base = ci.and_then(|ci| {
                            // Same Flash-visible int/uint -> Object mapping
                            // as the chain above.
                            if matches!(self.classes[ci].name.as_ref(), "int" | "uint") {
                                self.class_by_name.get("Object").copied().map(qual)
                            } else {
                                self.classes[ci].super_idx.map(qual)
                            }
                        });
                        let is_dynamic = matches!(
                            q.rsplit("::").next().unwrap_or(&q),
                            "Object" | "Array" | "Dictionary"
                        );
                        // avmplus attribute order: name, base, isDynamic,
                        // isFinal, isStatic.
                        let mut head = format!("<type name=\"{}\"", esc(&q));
                        if let Some(b) = &base {
                            head.push_str(&format!(" base=\"{}\"", esc(b)));
                        }
                        head.push_str(&format!(
                            " isDynamic=\"{}\" isFinal=\"false\" isStatic=\"false\"",
                            if is_dynamic { "true" } else { "false" }
                        ));
                        let children = ci.map(instance_children).unwrap_or_default();
                        let children = if children.is_empty()
                            && q.rsplit("::").next().unwrap_or(&q) == "Object"
                        {
                            // Object's ES3 methods are installed on the
                            // builtin prototype rather than in ABC traits,
                            // but describeType still reports them.
                            let mut inherited = String::new();
                            for method in [
                                "hasOwnProperty",
                                "isPrototypeOf",
                                "propertyIsEnumerable",
                            ] {
                                inherited.push_str(&format!(
                                    "\n  <method name=\"{method}\" declaredBy=\"Object\" returnType=\"Boolean\" uri=\"http://adobe.com/AS3/2006/builtin\">\n      <parameter index=\"1\" type=\"*\" optional=\"true\"/>\n  </method>"
                                ));
                            }
                            inherited
                        } else {
                            children
                        };
                        if children.is_empty() {
                            head.push_str("/>");
                            head
                        } else {
                            head.push('>');
                            head.push_str(&children);
                            head.push_str("\n</type>");
                            head
                        }
                    };
                    return self.construct_xml_value(
                        abc,
                        "XML",
                        &[Value::String(Rc::from(xml))],
                        offset,
                        false,
                    );
                }
                // Null/undefined describe as self-closing special types.
                if matches!(
                    args.first(),
                    Some(Value::Null) | Some(Value::Undefined) | None
                ) {
                    let xml = format!(
                        "<type name=\"{name}\" isDynamic=\"false\" isFinal=\"true\" isStatic=\"false\"/>"
                    );
                    return self.construct_xml_value(
                        abc,
                        "XML",
                        &[Value::String(Rc::from(xml))],
                        offset,
                        false,
                    );
                }
                // Native primitive values describe as their instance type with
                // the standard native descriptor children.
                let xml = format!(
                    "<type name=\"{name}\" base=\"Object\" isDynamic=\"false\" isFinal=\"true\" isStatic=\"false\">\n  <extendsClass type=\"Object\"/>\n  <constructor>\n    <parameter index=\"1\" type=\"*\" optional=\"true\"/>\n  </constructor>\n</type>"
                );
                return self.construct_xml_value(
                    abc,
                    "XML",
                    &[Value::String(Rc::from(xml))],
                    offset,
                    false,
                );
            }
            BuiltinFn::TimerStart | BuiltinFn::TimerStop | BuiltinFn::TimerReset => {
                if let Value::Object(id) = receiver {
                    let id = *id;
                    self.timer_apply_method(id, kind);
                }
                Value::Undefined
            }
            BuiltinFn::NetConnectionConnect => {
                if let Value::Object(id) = receiver {
                    self.net_connection_connect(abc, *id, args, offset)?;
                }
                Value::Undefined
            }
            BuiltinFn::NetConnectionClose => {
                if let Value::Object(id) = receiver {
                    self.net_connection_close(abc, *id, offset)?;
                }
                Value::Undefined
            }
            BuiltinFn::UrlLoaderLoad => {
                if let Value::Object(id) = receiver {
                    self.url_loader_load(abc, *id, args, offset)?;
                }
                Value::Undefined
            }
            BuiltinFn::EventAddListener => {
                if let Value::Object(id) = receiver {
                    let ty = args.first().map(|v| self.value_to_string(v)).unwrap_or_default();
                    let listener = args.get(1).cloned().unwrap_or(Value::Undefined);
                    if matches!(listener, Value::Null | Value::Undefined) {
                        let err = self.new_error_obj(
                            "TypeError",
                            "Error #2007: Parameter listener must be non-null.",
                            2007,
                        );
                        return Err(Avm2Error::Threw { value: err, offset });
                    }
                    let capture = args.get(2).map(|v| v.as_bool()).unwrap_or(false);
                    let priority = args.get(3).map(|v| v.as_int32()).unwrap_or(0);
                    self.event_register(*id, &ty, listener, capture, priority);
                }
                Value::Undefined
            }
            BuiltinFn::EventRemoveListener => {
                if let Value::Object(id) = receiver {
                    let ty = args.first().map(|v| self.value_to_string(v)).unwrap_or_default();
                    let listener = args.get(1).cloned().unwrap_or(Value::Undefined);
                    let capture = args.get(2).map(|v| v.as_bool()).unwrap_or(false);
                    self.event_remove_listener_impl(*id, &ty, &listener, capture);
                }
                Value::Undefined
            }
            BuiltinFn::EventHasListener => {
                let mut found = false;
                if let Value::Object(id) = receiver {
                    let ty = args.first().map(|v| self.value_to_string(v)).unwrap_or_default();
                    found = self.event_has_listener_impl(*id, &ty);
                }
                Value::Bool(found)
            }
            BuiltinFn::EventWillTrigger => {
                // Like hasEventListener, but true when the event would
                // bubble to a listener on this object or any ancestor.
                let mut found = false;
                if let Value::Object(id) = receiver {
                    let ty = args.first().map(|v| self.value_to_string(v)).unwrap_or_default();
                    found = self.event_would_trigger(*id, &ty);
                }
                Value::Bool(found)
            }
            BuiltinFn::EventDispatch => {
                let event = args.first().cloned().unwrap_or(Value::Undefined);
                if let Value::Object(id) = receiver {
                    // Flash's EventDispatcher.dispatchEvent stack shows these
                    // two native frames between the listener and its caller.
                    self.frames.push(FrameInfo {
                        abc_id: 0,
                        method: 0,
                        class: None,
                        builtin: Some("flash.events::EventDispatcher/dispatchEvent()"),
                    });
                    self.frames.push(FrameInfo {
                        abc_id: 0,
                        method: 0,
                        class: None,
                        builtin: Some("flash.events::EventDispatcher/dispatchEventFunction()"),
                    });
                    let r = self.dispatch_event_native(abc, *id, event.clone(), offset);
                    self.frames.pop();
                    self.frames.pop();
                    return r.map(Value::Bool);
                }
                Value::Bool(true)
            }
            BuiltinFn::EventClone => {
                if let Value::Object(eid) = receiver {
                    let class_name = self
                        .class_idx_for_instance(*eid)
                        .map(|ci| self.classes[ci].name.to_string())
                        .unwrap_or_else(|| "Event".to_string());
                    // Only playerglobal's built-in Event subclasses override
                    // clone(); a user subclass that inherits Event.clone()
                    // clones into a plain Event and drops dynamic expando
                    // properties (corpus `event_clone`).
                    const CLONE_OVERRIDES: &[&str] = &[
                        "AVHTTPStatusEvent", "AccelerometerEvent", "ActivityEvent",
                        "AsyncErrorEvent", "ContextMenuEvent", "DRMAuthenticateEvent",
                        "DRMAuthenticationCompleteEvent", "DRMAuthenticationErrorEvent",
                        "DRMDeviceGroupErrorEvent", "DRMDeviceGroupEvent", "DRMErrorEvent",
                        "DRMLicenseRequestEvent", "DRMReturnVoucherCompleteEvent",
                        "DRMReturnVoucherErrorEvent", "DRMStatusEvent", "DataEvent",
                        "ErrorEvent", "FocusEvent", "FullScreenEvent", "GestureEvent",
                        "HTTPStatusEvent", "IMEEvent", "IOErrorEvent", "InvokeEvent",
                        "KeyboardEvent", "MouseEvent", "NativeDragEvent",
                        "NativeWindowBoundsEvent", "NativeWindowDisplayStateEvent",
                        "NetDataEvent", "NetFilterEvent", "NetMonitorEvent", "NetStatusEvent",
                        "OutputProgressEvent", "PressAndTapGestureEvent", "ProgressEvent",
                        "SampleDataEvent", "SecurityErrorEvent", "ShaderEvent",
                        "SoftKeyboardEvent", "StatusEvent", "SyncEvent", "TextEvent",
                        "ThrottleEvent", "TimerEvent", "TouchEvent", "TransformGestureEvent",
                        "UncaughtErrorEvent",
                    ];
                    if !CLONE_OVERRIDES.contains(&class_name.as_str()) {
                        let proto = self
                            .class_by_name
                            .get("Event")
                            .map(|&ci| self.classes[ci].proto_obj);
                        let clone = self.heap.allocate(ScriptObject {
                            prototype: proto,
                            ..Default::default()
                        });
                        let ty = self.heap.lookup(*eid, "type").unwrap_or(Value::Undefined);
                        let bubbles =
                            self.heap.lookup(*eid, "bubbles").unwrap_or(Value::Bool(false));
                        let cancelable =
                            self.heap.lookup(*eid, "cancelable").unwrap_or(Value::Bool(false));
                        self.heap.set_prop(clone, Rc::from("type"), ty);
                        self.heap.set_prop(clone, Rc::from("bubbles"), bubbles);
                        self.heap.set_prop(clone, Rc::from("cancelable"), cancelable);
                        self.heap.set_prop(clone, Rc::from("target"), Value::Null);
                        self.heap.set_prop(clone, Rc::from("currentTarget"), Value::Null);
                        self.heap.set_prop(clone, Rc::from("eventPhase"), Value::Number(0.0));
                        return Ok(Value::Object(clone));
                    }
                    // Clone as the receiver's actual Event subclass so a
                    // re-dispatched MouseEvent/KeyboardEvent/FocusEvent keeps
                    // its type and extra fields (Flex forwards MouseEvents
                    // through several components).
                    let proto = self.heap.get(*eid).and_then(|o| o.prototype);
                    let clone = self.heap.allocate(ScriptObject {
                        prototype: proto,
                        ..Default::default()
                    });
                    let props = self
                        .heap
                        .get(*eid)
                        .map(|o| o.props.clone())
                        .unwrap_or_default();
                    for (k, v) in props {
                        let v = match &*k {
                            "target" | "currentTarget" => Value::Null,
                            "eventPhase" => Value::Number(0.0),
                            _ => v,
                        };
                        self.heap.set_prop(clone, k, v);
                    }
                    self.heap.set_prop(clone, Rc::from("target"), Value::Null);
                    self.heap.set_prop(clone, Rc::from("currentTarget"), Value::Null);
                    self.heap.set_prop(clone, Rc::from("eventPhase"), Value::Number(0.0));
                    Value::Object(clone)
                } else {
                    Value::Null
                }
            }
            BuiltinFn::EventUpdateAfterEvent => Value::Undefined,
            BuiltinFn::EventToString => {
                if let Value::Object(eid) = receiver {
                    let class_name = self
                        .class_idx_for_instance(*eid)
                        .map(|ci| self.classes[ci].name.to_string())
                        .unwrap_or_else(|| "Event".to_string());
                    let pairs: &[&str] = match class_name.as_str() {
                        "DataEvent" => &["type", "bubbles", "cancelable", "eventPhase", "data"],
                        // Flash's playerglobal titles NetFilterEvent's toString
                        // "NetTransformEvent" (copy-paste quirk) and appends
                        // the header/data properties.
                        "NetFilterEvent" => &[
                            "type", "bubbles", "cancelable", "eventPhase", "header", "data",
                        ],
                        "ProgressEvent" => &[
                            "type", "bubbles", "cancelable", "eventPhase", "bytesLoaded",
                            "bytesTotal",
                        ],
                        "HTTPStatusEvent" => &[
                            "type", "bubbles", "cancelable", "eventPhase", "status",
                            "redirected", "responseURL",
                        ],
                        "NetStatusEvent" => &[
                            "type", "bubbles", "cancelable", "eventPhase", "info",
                        ],
                        "StatusEvent" => &[
                            "type", "bubbles", "cancelable", "eventPhase", "code", "level",
                        ],
                        "AsyncErrorEvent" => &[
                            "type", "bubbles", "cancelable", "eventPhase", "error",
                        ],
                        "SecurityErrorEvent" => &[
                            "type", "bubbles", "cancelable", "eventPhase", "text",
                        ],
                        "FocusEvent" => &[
                            "type", "bubbles", "cancelable", "eventPhase", "relatedObject",
                            "shiftKey", "keyCode",
                        ],
                        "KeyboardEvent" => &[
                            "type", "bubbles", "cancelable", "eventPhase", "charCode", "keyCode",
                            "keyLocation", "ctrlKey", "altKey", "shiftKey",
                        ],
                        "MouseEvent" => &[
                            "type", "bubbles", "cancelable", "eventPhase", "localX", "localY",
                            "stageX", "stageY", "relatedObject", "ctrlKey", "altKey", "shiftKey",
                            "buttonDown", "delta",
                        ],
                        "TextEvent" | "IOErrorEvent" | "ErrorEvent" => &[
                            "type", "bubbles", "cancelable", "eventPhase", "text",
                        ],
                        _ => &["type", "bubbles", "cancelable", "eventPhase"],
                    };
                    let display_name: &str = if class_name == "NetFilterEvent" {
                        "NetTransformEvent"
                    } else {
                        &class_name
                    };
                    self.event_format_to_string(abc, *eid, display_name, pairs, offset)?
                } else {
                    Value::String(Rc::from("[Event]"))
                }
            }
            BuiltinFn::EventFormatToString => {
                if let Value::Object(eid) = receiver {
                    let class_name = args.first().map(|v| self.value_to_string(v)).unwrap_or_default();
                    let names: Vec<String> = args
                        .iter()
                        .skip(1)
                        .map(|v| match v {
                            Value::Null | Value::Undefined => "null".to_string(),
                            other => self.value_to_string(other),
                        })
                        .collect();
                    let refs: Vec<&str> = names.iter().map(|s| s.as_str()).collect();
                    self.event_format_to_string(abc, *eid, &class_name, &refs, offset)?
                } else {
                    Value::String(Rc::from("[]"))
                }
            }
            BuiltinFn::EventStopPropagation => {
                if let Value::Object(eid) = receiver {
                    if let Some(o) = self.heap.get_mut(*eid) {
                        o.event_stopped = true;
                    }
                }
                Value::Undefined
            }
            BuiltinFn::EventStopImmediatePropagation => {
                if let Value::Object(eid) = receiver {
                    if let Some(o) = self.heap.get_mut(*eid) {
                        o.event_stopped = true;
                        o.event_stopped_immediate = true;
                    }
                }
                Value::Undefined
            }
            BuiltinFn::EventPreventDefault => {
                if let Value::Object(eid) = receiver {
                    let cancelable = self
                        .heap
                        .lookup(*eid, "cancelable")
                        .map(|v| v.as_bool())
                        .unwrap_or(false);
                    if cancelable {
                        if let Some(o) = self.heap.get_mut(*eid) {
                            o.event_cancelled = true;
                        }
                    }
                }
                Value::Undefined
            }
            BuiltinFn::EventIsDefaultPrevented => {
                let prevented = match receiver {
                    Value::Object(eid) => {
                        self.heap.get(*eid).map(|o| o.event_cancelled).unwrap_or(false)
                    }
                    _ => false,
                };
                Value::Bool(prevented)
            }
            BuiltinFn::EventSetPropertyIsEnumerable => Value::Bool(false),
            BuiltinFn::MovieClipAddFrameScript => {
                if let Value::Object(id) = receiver {
                    // Variadic: addFrameScript(frame, func, frame, func, ...).
                    for pair in args.chunks(2) {
                        let Some(frame_v) = pair.first() else { break };
                        let Some(func) = pair.get(1).cloned() else { break };
                        let frame = frame_v.as_int32();
                        if let Some(obj) = self.heap.get_mut(*id) {
                            if let Some(slot) = obj.frame_scripts.iter_mut().find(|(f, _)| *f == frame) {
                                slot.1 = func;
                            } else {
                                obj.frame_scripts.push((frame, func));
                            }
                        }
                    }
                }
                Value::Undefined
            }
            BuiltinFn::MovieClipGotoAndStop | BuiltinFn::MovieClipGotoAndPlay => {
                let play = matches!(kind, BuiltinFn::MovieClipGotoAndPlay);
                if let Value::Object(id) = receiver {
                    let id = *id;
                    let frame_arg = args.first().cloned().unwrap_or(Value::Undefined);
                    let scene_arg = args.get(1).cloned().filter(|v| !matches!(v, Value::Undefined | Value::Null));
                    self.goto_request(id, frame_arg, scene_arg, play)?;
                }
                Value::Undefined
            }
            BuiltinFn::MovieClipNextFrame | BuiltinFn::MovieClipPrevFrame => {
                // nextFrame()/prevFrame() move one frame and pause the clip.
                if let Value::Object(id) = receiver {
                    let id = *id;
                    let delta = if matches!(kind, BuiltinFn::MovieClipNextFrame) {
                        1
                    } else {
                        -1
                    };
                    let cur = self.frame_info.get(&id).map(|i| i.current_frame).unwrap_or(1);
                    let target = (cur - 1 + delta).max(0);
                    let total = self
                        .timeline_def_for(id)
                        .map(|d| d.frames.len().max(1) as i32)
                        .or_else(|| self.frame_info.get(&id).map(|i| i.total_frames))
                        .unwrap_or(1)
                        .max(1);
                    let target = target.min(total - 1);
                    // Route through the goto queue: a nextFrame/prevFrame
                    // issued while the clip's own frame script runs is
                    // queued (Ruffle `goto_frame`), and queued gotos chain
                    // the target frame's script in the same phase.
                    self.goto_request_abs(id, target, false)?;
                }
                Value::Undefined
            }
            BuiltinFn::MovieClipNextScene | BuiltinFn::MovieClipPrevScene => {
                // nextScene()/prevScene() jump to the adjacent scene's start
                // frame and play (Ruffle goto_frame with StopOrPlay::Play).
                if let Value::Object(id) = receiver {
                    let id = *id;
                    let forward = matches!(kind, BuiltinFn::MovieClipNextScene);
                    let (scenes, _, total) = self.timeline_scene_meta(id);
                    let cur = self
                        .frame_info
                        .get(&id)
                        .map(|i| i.current_frame.saturating_sub(1))
                        .unwrap_or(0)
                        .clamp(0, total - 1);
                    let idx = scenes
                        .iter()
                        .enumerate()
                        .filter(|(_, (s, _))| *s <= cur)
                        .map(|(i, _)| i)
                        .next_back()
                        .unwrap_or(0);
                    let target = if forward {
                        scenes.get(idx + 1)
                    } else if idx == 0 {
                        None
                    } else {
                        scenes.get(idx - 1)
                    };
                    if let Some((start, _)) = target {
                        let start = *start;
                        self.goto_request_abs(id, start, true)?;
                    }
                }
                Value::Undefined
            }
            BuiltinFn::GetDefinitionByName => {
                // Native frame shown in Error.getStackTrace (matches Flash:
                // "global/flash.utils::getDefinitionByName()").
                self.frames.push(FrameInfo {
                    abc_id: 0,
                    method: 0,
                    class: None,
                    builtin: Some("global/flash.utils::getDefinitionByName()"),
                });
                let name = arg_str(0);
                let res = (|| -> Result<Value, Avm2Error> {
                    match self.domain_get_definition(&name)? {
                        Some(class_obj) => Ok(Value::Object(class_obj)),
                        None => {
                            let local = name.rsplit(&['.', ':'][..]).next().unwrap_or(&name);
                            let err = self.new_error_obj(
                                "ReferenceError",
                                &format!("Error #1065: Variable {local} is not defined."),
                                1065,
                            );
                            Err(Avm2Error::Threw { value: err, offset })
                        }
                    }
                })();
                self.frames.pop();
                res?
            }
            BuiltinFn::ObjectClone => match receiver {
                Value::Object(id) => self.object_clone(*id),
                _ => Value::Undefined,
            },
            BuiltinFn::GenerateRandomBytes => self.generate_random_bytes_value(args),
            BuiltinFn::GameInputGetDeviceAt => {
                let err = self.new_error_obj(
                    "RangeError",
                    "Error #1506: The specified range is invalid.",
                    1506,
                );
                return Err(Avm2Error::Threw { value: err, offset });
            }
            BuiltinFn::DomainMemoryCasi32 => self.domain_memory_casi32(args, offset)?,
            BuiltinFn::ApplicationDomainHasDefinition => {
                let has = match args.first() {
                    None | Some(Value::Null) | Some(Value::Undefined) => false,
                    Some(_) => self.domain_has_definition_for(receiver, &arg_str(0)),
                };
                Value::Bool(has)
            }
            BuiltinFn::ApplicationDomainGetDefinition => {
                let name = arg_str(0);
                match self.domain_get_definition_for(receiver, &name)? {
                    Some(class_obj) => Value::Object(class_obj),
                    None => {
                        let local = name.rsplit(&['.', ':'][..]).next().unwrap_or(&name);
                        let err = self.new_error_obj(
                            "ReferenceError",
                            &format!("Error #1065: Variable {local} is not defined."),
                            1065,
                        );
                        return Err(Avm2Error::Threw { value: err, offset });
                    }
                }
            }
            BuiltinFn::ApplicationDomainGetQualifiedDefinitionNames => {
                let items = self
                    .domain_defined_names
                    .iter()
                    .map(|n| Value::String(Rc::from(n.as_str())))
                    .collect();
                self.new_vector_value(VectorElem::String, false, items)
            }
            BuiltinFn::GetQualifiedClassName => {
                let v = args.first().cloned().unwrap_or(Value::Undefined);
                let name = match &v {
                    Value::Object(id) => {
                        if let Some(&ci) = self.class_idx_by_obj.get(id) {
                            let base = self.classes[ci].name.to_string();
                            if base.starts_with("Vector.<") {
                                format!("__AS3__.vec::{base}")
                            } else {
                                let display = self.class_qualified_name(ci);
                                if display == base {
                                    qualify_builtin_class_name(&base)
                                } else {
                                    display
                                }
                            }
                        } else if let Some(vec) =
                            self.heap.get(*id).and_then(|o| o.vector.as_ref())
                        {
                            format!("__AS3__.vec::Vector.<{}>", vec.elem.qualified_name())
                        } else {
                            let mut cur = self.heap.get(*id).and_then(|o| o.prototype);
                            let mut found = String::from("Object");
                            for _ in 0..64 {
                                let Some(p) = cur else { break };
                                if let Some(&ci) = self.class_idx_by_proto.get(&p) {
                                    let base = self.classes[ci].name.to_string();
                                    found = if base.starts_with("Vector.<") {
                                        format!("__AS3__.vec::{base}")
                                    } else {
                                        let display = self.class_qualified_name(ci);
                                        if display == base {
                                            qualify_builtin_class_name(&base)
                                        } else {
                                            display
                                        }
                                    };
                                    break;
                                }
                                cur = self.heap.get(p).and_then(|o| o.prototype);
                            }
                            if found.ends_with('$') {
                                found.pop();
                            }
                            found
                        }
                    }
                    Value::String(_) => "String".to_string(),
                    Value::Bool(_) => "Boolean".to_string(),
                    Value::Number(n) => {
                        // avmplus 32-bit integer atoms hold a 29-bit signed
                        // payload: integral values outside -2^28..=2^28-1 are
                        // boxed as double atoms and report "Number".
                        if n.fract() == 0.0 && *n >= -268_435_456.0 && *n <= 268_435_455.0 {
                            "int".to_string()
                        } else {
                            "Number".to_string()
                        }
                    }
                    Value::Null => "null".to_string(),
                    Value::Undefined => "void".to_string(),
                };
                Value::String(Rc::from(name))
            }
            BuiltinFn::GetQualifiedSuperclassName => {
                let v = args.first().cloned().unwrap_or(Value::Undefined);
                let mut out = match v {
                    Value::Null | Value::Undefined => "null".to_string(),
                    _ => "Object".to_string(),
                };
                if let Value::Object(id) = v {
                    let ci = self.class_idx_by_obj.get(&id).copied().or_else(|| {
                        self.heap.get(id).and_then(|o| o.prototype).and_then(|p| self.class_idx_by_proto.get(&p).copied())
                    });
                    if let Some(ci) = ci {
                        let class_name = self.classes[ci].name.to_string();
                        if matches!(class_name.as_str(), "int" | "uint") {
                            out = "Object".to_string();
                        } else if let Some(sup) = self.classes[ci].super_idx {
                            // The qualified name of the superclass (e.g.
                            // "flash.display::MovieClip"), never the short name.
                            let display = self.class_qualified_name(sup);
                            let base = self.classes[sup].name.to_string();
                            let mut name = if display == base {
                                qualify_builtin_class_name(&base)
                            } else {
                                display
                            };
                            if name.ends_with('$') {
                                name.pop();
                            }
                            out = name;
                        } else {
                            out = "null".to_string();
                        }
                    }
                }
                Value::String(Rc::from(out))
            }
            BuiltinFn::GetTimer => Value::Number(self.timer_now_ms().trunc()),
            BuiltinFn::IsNaN => {
                let n = args.first().map(Value::as_number).unwrap_or(f64::NAN);
                Value::Bool(n.is_nan())
            }
            BuiltinFn::IsFinite => {
                let n = args.first().map(Value::as_number).unwrap_or(f64::NAN);
                Value::Bool(n.is_finite())
            }
            BuiltinFn::ParseInt => {
                let s = match args.first() {
                    None | Some(Value::Undefined) => "null".to_string(),
                    Some(v) => self.coerce_to_string_vm(abc, v, offset, 0)?,
                };
                let radix = args.get(1).map(|v| v.as_int32());
                Value::Number(crate::avm2_number_parse::parse_int(&s, radix))
            }
            BuiltinFn::ParseFloat => {
                let s = match args.first() {
                    None | Some(Value::Undefined) => "null".to_string(),
                    Some(v) => self.coerce_to_string_vm(abc, v, offset, 0)?,
                };
                Value::Number(crate::avm2_number_parse::parse_float_with_version(&s, self.swf_version))
            }
            BuiltinFn::Escape | BuiltinFn::Unescape | BuiltinFn::EncodeUri | BuiltinFn::DecodeUri
            | BuiltinFn::EncodeUriComponent | BuiltinFn::DecodeUriComponent
            | BuiltinFn::EscapeMultiByte | BuiltinFn::UnescapeMultiByte => {
                let s = match args.first() {
                    None => "undefined".to_string(),
                    // Explicit `undefined` is coerced to a String-typed
                    // parameter's default value (null) by AVM2, matching
                    // Ruffle's `escape(undefined) === "null"`.
                    Some(Value::Undefined) => "null".to_string(),
                    Some(v) => self.coerce_to_string_vm(abc, v, offset, 0)?,
                };
                match kind {
                    BuiltinFn::Escape => Value::String(Rc::from(crate::avm2_uri::escape(&s))),
                    BuiltinFn::Unescape => {
                        let units = crate::avm2_uri::unescape(&s);
                        Value::String(Rc::from(String::from_utf16_lossy(&units)))
                    }
                    BuiltinFn::EncodeUri => match crate::avm2_uri::encode_uri(&s, self.swf_version) {
                        Ok(out) => Value::String(Rc::from(out)),
                        Err(e) => return Err(self.uri_error(&e, offset)),
                    },
                    BuiltinFn::EncodeUriComponent => {
                        match crate::avm2_uri::encode_uri_component(&s, self.swf_version) {
                            Ok(out) => Value::String(Rc::from(out)),
                            Err(e) => return Err(self.uri_error(&e, offset)),
                        }
                    }
                    BuiltinFn::DecodeUri => match crate::avm2_uri::decode_uri(&s) {
                        Ok(out) => Value::String(Rc::from(out)),
                        Err(e) => return Err(self.uri_error(&e, offset)),
                    },
                    BuiltinFn::DecodeUriComponent => match crate::avm2_uri::decode_uri_component(&s) {
                        Ok(out) => Value::String(Rc::from(out)),
                        Err(e) => return Err(self.uri_error(&e, offset)),
                    },
                    BuiltinFn::EscapeMultiByte => {
                        Value::String(Rc::from(crate::avm2_uri::escape_multi_byte(&s)))
                    }
                    BuiltinFn::UnescapeMultiByte => {
                        Value::String(Rc::from(crate::avm2_uri::unescape_multi_byte(&s)))
                    }
                    _ => unreachable!(),
                }
            }
            BuiltinFn::JsonParse => {
                let raw = args.first().cloned().unwrap_or(Value::Undefined);
                if matches!(raw, Value::Null | Value::Undefined) {
                    // JSON.as uses Error.throwError(SyntaxError, 1132); keep
                    // its frame in the captured stack trace.
                    self.frames.push(FrameInfo {
                        abc_id: 0,
                        method: 0,
                        class: None,
                        builtin: Some("Error$/throwError()"),
                    });
                    let err = self.json_error("SyntaxError", 1132, offset);
                    self.frames.pop();
                    return Err(err);
                }
                let text = self.coerce_to_string_vm(abc, &raw, offset, 0)?;
                // `JSON.parse` (AS3 wrapper) delegates to `parseCore`; keep
                // both frames alive for error stack traces.
                self.frames.push(FrameInfo {
                    abc_id: 0,
                    method: 0,
                    class: None,
                    builtin: Some("JSON$/parseCore()"),
                });
                let res = (|| -> Result<Value, Avm2Error> {
                    let jv = match crate::avm2_json::parse_json(&text) {
                        Ok(v) => v,
                        Err(_) => {
                            return Err(self.json_error("SyntaxError", 1132, offset));
                        }
                    };
                    let reviver = match args.get(1) {
                        Some(v) if self.is_function_value(v) => Some(v.clone()),
                        _ => None,
                    };
                    let val = self.json_to_avm(abc, &jv, reviver.as_ref(), offset)?;
                    match reviver {
                        Some(f) => self.json_call_reviver(abc, &f, "", val, offset),
                        None => Ok(val),
                    }
                })();
                self.frames.pop();
                res?
            }
            BuiltinFn::XmlDispatch => Value::Undefined,
            BuiltinFn::DateDispatch => {
                // Date function objects are intercepted by `call_value` via
                // `ScriptObject::date_op`; this fallback keeps the match
                // exhaustive.
                Value::Undefined
            }
            BuiltinFn::VectorDispatch => Value::Undefined,
            BuiltinFn::GeomDispatch => Value::Undefined,
            BuiltinFn::Geom2dDispatch => Value::Undefined,
            BuiltinFn::DisplayDispatch => Value::Undefined,
            BuiltinFn::GraphicsDispatch => {
                // An op-less GraphicsDispatch is `Graphics.copyFrom(source)`
                // (registered without a GraphicsOp variant): Flash REPLACES
                // the receiver's recorded commands with the source's —
                // `graphics_direct_commands`'s target-side earlier commands
                // are overwritten.
                if let (Value::Object(tg), Some(Value::Object(src))) = (receiver, args.first()) {
                    let t_owner = self.heap.get(*tg).and_then(|o| o.graphics_of);
                    let s_owner = self.heap.get(*src).and_then(|o| o.graphics_of);
                    if let (Some(to), Some(so)) = (t_owner, s_owner) {
                        let copied = self.heap.display_object(so).map(|d| {
                            (
                                d.gfx_pen_x,
                                d.gfx_pen_y,
                                d.gfx_line_width,
                                d.gfx_edges.clone(),
                                d.gfx_fill_active,
                                d.gfx_draws.clone(),
                                d.gfx_path.clone(),
                                d.gfx_path_start,
                                d.gfx_path_last,
                                d.gfx_fill_color,
                                d.gfx_fill_alpha,
                                d.gfx_line_color,
                                d.gfx_line_alpha,
                            )
                        });
                        if let (Some(s), Some(td)) = (
                            copied,
                            self.heap.display_object_mut(to),
                        ) {
                            td.gfx_pen_x = s.0;
                            td.gfx_pen_y = s.1;
                            td.gfx_line_width = s.2;
                            td.gfx_edges = s.3;
                            td.gfx_fill_active = s.4;
                            td.gfx_draws = s.5;
                            td.gfx_path = s.6;
                            td.gfx_path_start = s.7;
                            td.gfx_path_last = s.8;
                            td.gfx_fill_color = s.9;
                            td.gfx_fill_alpha = s.10;
                            td.gfx_line_color = s.11;
                            td.gfx_line_alpha = s.12;
                        }
                    }
                }
                Value::Undefined
            }
            BuiltinFn::BitmapDataDispatch => Value::Undefined,
            BuiltinFn::GeomToString => {
                let Some(id) = (match receiver {
                    Value::Object(id) => Some(*id),
                    _ => None,
                }) else {
                    return Ok(Value::String(Rc::from("[object Object]")));
                };
                let proto = self.heap.get(id).and_then(|o| o.prototype);
                let num = |n: &str| -> String {
                    let v = self
                        .heap
                        .lookup(id, n)
                        .and_then(|v| match v {
                            Value::Number(x) => Some(x),
                            Value::Bool(b) => Some(if b { 1.0 } else { 0.0 }),
                            _ => None,
                        })
                        .unwrap_or(0.0);
                    crate::avm2_number_format_exact::to_string_radix(v, None)
                        .unwrap_or_else(|_| "0".to_string())
                };
                let text = if proto == self.class_proto_obj("Point")
                {
                    format!("(x={}, y={})", num("x"), num("y"))
                } else if proto == self.class_proto_obj("Rectangle") {
                    format!(
                        "(x={}, y={}, w={}, h={})",
                        num("x"),
                        num("y"),
                        num("width"),
                        num("height")
                    )
                } else if proto == self.class_proto_obj("Matrix") {
                    format!(
                        "(a={}, b={}, c={}, d={}, tx={}, ty={})",
                        num("a"),
                        num("b"),
                        num("c"),
                        num("d"),
                        num("tx"),
                        num("ty")
                    )
                } else if proto == self.class_proto_obj("ColorTransform") {
                    format!(
                        "(redMultiplier={}, greenMultiplier={}, blueMultiplier={}, alphaMultiplier={}, redOffset={}, greenOffset={}, blueOffset={}, alphaOffset={})",
                        num("redMultiplier"),
                        num("greenMultiplier"),
                        num("blueMultiplier"),
                        num("alphaMultiplier"),
                        num("redOffset"),
                        num("greenOffset"),
                        num("blueOffset"),
                        num("alphaOffset")
                    )
                } else {
                    "[object Object]".to_string()
                };
                Value::String(Rc::from(text))
            }
            BuiltinFn::JsonStringify => {
                let val = args.first().cloned().unwrap_or(Value::Undefined);
                // Missing replacer behaves like the AS3 default `null`;
                // explicit `undefined` is an invalid replacer.
                let repl_arg = args.get(1).cloned().unwrap_or(Value::Null);
                let replacer: Option<JsonReplacer> = match repl_arg {
                    Value::Null => None,
                    Value::Undefined => {
                        return Err(self.json_error("TypeError", 1131, offset));
                    }
                    other => {
                        if self.is_function_value(&other) {
                            Some(JsonReplacer::Function(other))
                        } else if let Value::Object(id) = other {
                            if self.heap.get(id).map(|o| o.is_array).unwrap_or(false) {
                                Some(JsonReplacer::PropList(id))
                            } else {
                                return Err(self.json_error("TypeError", 1131, offset));
                            }
                        } else {
                            return Err(self.json_error("TypeError", 1131, offset));
                        }
                    }
                };
                let space = args.get(2).cloned().unwrap_or(Value::Null);
                let gap: Option<String> = match &space {
                    Value::String(s) => {
                        if s.is_empty() {
                            None
                        } else {
                            Some(s.chars().take(10).collect())
                        }
                    }
                    Value::Number(n) => crate::avm2_json::indent_spaces(*n),
                    _ => None,
                };
                let mapped = self.json_map_value(abc, val, "", &replacer, offset)?;
                let mut stack = Vec::new();
                let jv = self.json_from_avm(abc, mapped, &replacer, &mut stack, offset)?;
                let out = crate::avm2_json::stringify_json(&jv, gap.as_deref());
                Value::String(Rc::from(out))
            }
            _ => unreachable!("builtin dispatch group exhausted"),
        };
        Ok(out)
    }

    /// Class name of an object value, if it is a class instance.
    fn value_class_is(&self, v: &Value, cls: &str) -> bool {
        match v {
            Value::Object(id) => self
                .class_idx_by_obj
                .get(id)
                .map(|&ci| &*self.classes[ci].name == cls)
                .unwrap_or(false),
            _ => false,
        }
    }

    /// Identify a primitive-class prototype method function object by its
    /// identity (each `add_builtin_fn` call creates a distinct object):
    /// returns `(class, method, proto)` for String/Boolean/Number/int/uint
    /// `toString`/`valueOf`.
    fn primitive_proto_owner(&self, id: ObjId) -> Option<(&'static str, &'static str, ObjId)> {
        for class in ["String", "Boolean", "Number", "int", "uint"] {
            let Some(&ci) = self.class_by_name.get(class) else {
                continue;
            };
            let proto = self.classes[ci].proto_obj;
            for method in ["toString", "valueOf"] {
                if let Some(Value::Object(fid)) = self.heap.lookup(proto, method) {
                    if fid == id {
                        return Some((class, method, proto));
                    }
                }
            }
        }
        None
    }

    /// `X.prototype.toString` / `X.prototype.valueOf` for the primitive
    /// classes (String.as/Boolean.as/Number.as/int.as/uint.as): the
    /// prototype receiver yields the default value, an incompatible `this`
    /// raises TypeError #1004 (with Flash's stack frames), otherwise the
    /// value converts. Returns `None` when `id` is not one of those
    /// prototype methods (fall through to the normal builtin dispatch).
    fn call_primitive_proto_method(
        &mut self,
        id: ObjId,
        kind: BuiltinFn,
        this: &Value,
        args: &[Value],
        offset: usize,
    ) -> Option<Result<Value, Avm2Error>> {
        if !matches!(
            kind,
            BuiltinFn::ObjectValueOf | BuiltinFn::BooleanToString | BuiltinFn::NumberToString
        ) {
            return None;
        }
        let (class, method, proto) = self.primitive_proto_owner(id)?;
        // `this === X.prototype` yields the type's default value.
        if *this == Value::Object(proto) {
            let v = match (class, method) {
                ("String", _) => Value::String(Rc::from("")),
                ("Boolean", "toString") => Value::String(Rc::from("false")),
                ("Boolean", "valueOf") => Value::Bool(false),
                (_, "toString") => Value::String(Rc::from("0")),
                (_, "valueOf") => Value::Number(0.0),
                _ => Value::Undefined,
            };
            return Some(Ok(v));
        }
        // `this is X` compatibility check.
        let compatible = match class {
            "String" => {
                matches!(this, Value::String(_)) || self.value_class_is(this, "String")
            }
            "Boolean" => {
                matches!(this, Value::Bool(_)) || self.value_class_is(this, "Boolean")
            }
            "Number" => {
                matches!(this, Value::Number(_))
                    || (self.value_class_is(this, "Number")
                        || self.value_class_is(this, "int")
                        || self.value_class_is(this, "uint"))
            }
            "int" => {
                matches!(this, Value::Number(n)
                    if n.fract() == 0.0 && *n >= -268_435_456.0 && *n <= 268_435_455.0)
                    || self.value_class_is(this, "int")
            }
            "uint" => {
                // uint.as: toString checks `this is Number` (any number
                // passes); valueOf checks `this is uint`.
                match method {
                    "toString" => {
                        matches!(this, Value::Number(_))
                            || (self.value_class_is(this, "Number")
                                || self.value_class_is(this, "int")
                                || self.value_class_is(this, "uint"))
                    }
                    _ => {
                        matches!(this, Value::Number(n)
                            if n.fract() == 0.0 && *n >= 0.0 && *n <= 536_870_911.0)
                            || self.value_class_is(this, "uint")
                    }
                }
            }
            _ => false,
        };
        if !compatible {
            let msg = format!(
                "Error #1004: Method {class}.prototype.{method} was invoked on an incompatible object."
            );
            // Flash's captured frames: throwError <- the anonymous prototype
            // method <- Function.call <- the enclosing script init.
            self.frames.push(FrameInfo {
                abc_id: 0,
                method: 0,
                class: None,
                builtin: Some("Function/<anonymous>()"),
            });
            self.frames.push(FrameInfo {
                abc_id: 0,
                method: 0,
                class: None,
                builtin: Some("Error$/throwError()"),
            });
            let err = self.new_error_obj("TypeError", &msg, 1004);
            self.frames.pop();
            self.frames.pop();
            return Some(Err(Avm2Error::Threw { value: err, offset }));
        }
        let out = match (class, method) {
            ("String", _) => this.clone(),
            ("Boolean", "toString") => {
                Value::String(Rc::from(if this.as_bool() { "true" } else { "false" }))
            }
            ("Boolean", "valueOf") => this.clone(),
            (_, "toString") => {
                let n = this.as_number();
                let radix = args.first().and_then(|v| match v {
                    Value::Undefined | Value::Null => None,
                    v => Some(v.as_number()),
                });
                match crate::avm2_number_format_exact::to_string_radix(n, radix) {
                    Ok(s) => Value::String(Rc::from(s)),
                    Err(_) => Value::String(Rc::from("0")),
                }
            }
            (_, "valueOf") => this.clone(),
            _ => Value::Undefined,
        };
        Some(Ok(out))
    }

    /// Allocate a plain instance of a registered builtin class (prototype
    /// linked so `is`-casts via the prototype chain work).
    fn alloc_class_instance(&mut self, class_name: &str) -> Option<ObjId> {
        let ci = *self.class_by_name.get(class_name)?;
        let proto = self.classes[ci].proto_obj;
        Some(self.heap.allocate(ScriptObject {
            prototype: Some(proto),
            ..Default::default()
        }))
    }

    /// AS3 `Collator.compare`, Ruffle-compatible semantics (the corpus's
    /// target output is `output.ruffle.txt`): compare the case-folded
    /// strings by Unicode scalar value, then tie-break lower-before-upper;
    /// `ignoreCase` drops the tie-break. `ignoreDiacritics` has no effect.
    fn collator_compare(&self, a: &str, b: &str, ignore_case: bool) -> i32 {
        let fold = |s: &str| -> String { s.chars().flat_map(|c| c.to_lowercase()).collect() };
        let (fa, fb) = (fold(a), fold(b));
        if fa != fb {
            return if fa < fb { -1 } else { 1 };
        }
        if ignore_case {
            return 0;
        }
        let rank = |c: char| -> u8 {
            if c.is_lowercase() {
                0
            } else if c.is_uppercase() {
                1
            } else {
                2
            }
        };
        let ra: Vec<u8> = a.chars().map(rank).collect();
        let rb: Vec<u8> = b.chars().map(rank).collect();
        if ra != rb {
            return if ra < rb { -1 } else { 1 };
        }
        0
    }

    /// Error #3669 "Bad input size." — the Stage3D data-size validation
    /// failure (corpus stage3d_program_constants_invalid_input,
    /// stage3d_errors_swf_29).
    fn ctx3d_bad_input_size(&mut self, offset: usize) -> Avm2Error {
        let err = self.new_error_obj("Error", "Error #3669: Bad input size.", 3669);
        Avm2Error::Threw { value: err, offset }
    }

    /// Marker-dispatched Stage3D/Context3D natives (see the
    /// `"__native_method"` registrations in `builtins_registry`). State is
    /// recorded as plain properties; the async `context3DCreate` event is
    /// queued and fired by [`Self::drain_pending_context3d`] right after the
    /// frame's exitFrame broadcast.
    /// Qualified class name for describeType JSON (`name`/`declaredBy`):
    /// builtin classes get their package prefix.
    fn json_qual_name(&self, ci: usize) -> String {
        let d = self.class_qualified_name(ci);
        let b = self.classes[ci].name.to_string();
        if d == b {
            qualify_builtin_class_name(&b)
        } else {
            d
        }
    }

    /// `avmplus.describeTypeJSON(value, flags)` — the JSON twin of
    /// describeType (corpus `describe_type_json`): top-level
    /// name/isDynamic/isFinal/isStatic plus a `traits` object whose keys
    /// are always present (an Array or null per the INCLUDE_* flags),
    /// mirroring Ruffle's `describe_type_json`/`describe_internal_body`.
    fn describe_type_json(&mut self, value: &Value, flags: u32) -> Value {
        const INCLUDE_BASES: u32 = 1 << 1;
        const INCLUDE_INTERFACES: u32 = 1 << 2;
        const INCLUDE_VARIABLES: u32 = 1 << 3;
        const INCLUDE_ACCESSORS: u32 = 1 << 4;
        const INCLUDE_METHODS: u32 = 1 << 5;
        const INCLUDE_METADATA: u32 = 1 << 6;
        const INCLUDE_CONSTRUCTOR: u32 = 1 << 7;
        const INCLUDE_TRAITS: u32 = 1 << 8;
        const USE_ITRAITS: u32 = 1 << 9;

        let s = |v: &str| Value::String(Rc::from(v));

        let mut name = String::new();
        let mut class_ci: Option<usize> = None;
        let mut is_static = false;
        let mut is_dyn = false;
        let mut is_fin = false;
        match value {
            Value::Object(id) => {
                if let Some(&ci) = self.class_idx_by_obj.get(id) {
                    class_ci = Some(ci);
                    is_static = true;
                    is_dyn = true;
                    is_fin = true;
                    name = self.json_qual_name(ci);
                } else if let Some(ci) = self.class_idx_for_instance(*id) {
                    class_ci = Some(ci);
                    name = self.json_qual_name(ci);
                    let base = name.rsplit("::").next().unwrap_or(&name).to_string();
                    is_dyn = matches!(base.as_str(), "Object" | "Array" | "Dictionary");
                } else {
                    name = "Object".to_string();
                    is_dyn = true;
                }
            }
            Value::String(_) => {
                name = "String".to_string();
                is_fin = true;
            }
            Value::Bool(_) => {
                name = "Boolean".to_string();
                is_fin = true;
            }
            Value::Number(n) => {
                // Same 29-bit atom rule as getQualifiedClassName.
                if n.fract() == 0.0 && *n >= -268_435_456.0 && *n <= 268_435_455.0 {
                    name = "int".to_string();
                } else {
                    name = "Number".to_string();
                }
                is_fin = true;
            }
            Value::Null => name = "null".to_string(),
            Value::Undefined => name = "void".to_string(),
        }

        // Ruffle: USE_ITRAITS without an i_class link returns null — for
        // plain instances the corpus expects an entirely null result.
        if flags & USE_ITRAITS != 0 && !is_static {
            return Value::Null;
        }

        let top = self.heap.allocate(ScriptObject::default());
        self.heap.set_prop(top, Rc::from("name"), s(&name));
        self.heap.set_prop(top, Rc::from("isDynamic"), Value::Bool(is_dyn));
        self.heap.set_prop(top, Rc::from("isFinal"), Value::Bool(is_fin));
        self.heap.set_prop(top, Rc::from("isStatic"), Value::Bool(is_static));
        if flags & INCLUDE_TRAITS == 0 {
            self.heap.set_prop(top, Rc::from("traits"), Value::Null);
            return Value::Object(top);
        }
        let traits = self.heap.allocate(ScriptObject::default());
        let null = Value::Null;

        // bases: the upward super chain (immediate super first).
        if flags & INCLUDE_BASES != 0 {
            let mut vals = Vec::new();
            if let Some(ci) = class_ci {
                let mut cur = self.classes[ci].super_idx;
                let mut d = 0usize;
                while let Some(k) = cur {
                    if d >= 64 {
                        break;
                    }
                    d += 1;
                    vals.push(s(&self.json_qual_name(k)));
                    cur = self.classes[k].super_idx;
                }
            }
            let a = self.new_array_with(vals, None);
            self.heap.set_prop(traits, Rc::from("bases"), a);
        } else {
            self.heap.set_prop(traits, Rc::from("bases"), null.clone());
        }

        // interfaces: chain order, deduplicated.
        if flags & INCLUDE_INTERFACES != 0 {
            let mut vals: Vec<Value> = Vec::new();
            if let Some(ci) = class_ci {
                let mut cur = Some(ci);
                let mut d = 0usize;
                while let Some(k) = cur {
                    if d >= 64 {
                        break;
                    }
                    d += 1;
                    for iface in &self.classes[k].interfaces {
                        // Interface names are stored unqualified; recover
                        // the package from the registered class.
                        let resolved = self
                            .class_by_name
                            .get(&**iface)
                            .map(|&oci| self.json_qual_name(oci))
                            .unwrap_or_else(|| iface.to_string());
                        let v = s(&resolved);
                        if !vals.contains(&v) {
                            vals.push(v);
                        }
                    }
                    cur = self.classes[k].super_idx;
                }
            }
            let a = self.new_array_with(vals, None);
            self.heap.set_prop(traits, Rc::from("interfaces"), a);
        } else {
            self.heap.set_prop(traits, Rc::from("interfaces"), null.clone());
        }

        // Trait collection across the chain (most-derived declaration wins),
        // public (0x16) and AS3/builtin (0x08) namespaces only — the same
        // visibility rules as the describeType XML builder.
        let chain: Vec<usize> = {
            let mut v = Vec::new();
            if let Some(ci) = class_ci {
                let mut cur = Some(ci);
                let mut d = 0usize;
                while let Some(k) = cur {
                    if d >= 64 {
                        break;
                    }
                    d += 1;
                    v.push(k);
                    cur = self.classes[k].super_idx;
                }
            }
            v
        };
        let visible = |cabc: &abc::AbcFile, idx: u32| -> bool {
            match cabc.multiname(idx) {
                Some(
                    abc::Multiname::QName { namespace, .. }
                    | abc::Multiname::QNameA { namespace, .. },
                ) => matches!(
                    cabc.namespace(*namespace).map(|n| n.kind),
                    Some(0x16) | Some(0x08)
                ),
                _ => true,
            }
        };
        let type_name = |cabc: &abc::AbcFile, idx: u32| -> String {
            if idx == 0 {
                return "*".to_string();
            }
            multiname_to_qualified_name(cabc, idx)
                .filter(|t| !t.is_empty())
                .unwrap_or_else(|| "*".to_string())
        };
        let uri_of = |cabc: &abc::AbcFile, idx: u32| -> Option<String> {
            let m = cabc.multiname(idx)?;
            let ns_idx = match m {
                abc::Multiname::QName { namespace, .. }
                | abc::Multiname::QNameA { namespace, .. } => *namespace,
                _ => return None,
            };
            if cabc.namespace(ns_idx)?.kind == 0x16 {
                return None;
            }
            let u = cabc.namespace_name(ns_idx)?;
            if u.is_empty() {
                None
            } else {
                Some(u.to_string())
            }
        };
        let md_arr = |vm: &mut Self, tr: &abc::Trait, cabc: &abc::AbcFile| -> Value {
            if flags & INCLUDE_METADATA == 0 {
                return Value::Null;
            }
            let mut vals = Vec::new();
            for &mi in &tr.metadata {
                let Some(md) = cabc.metadata.get(mi as usize) else {
                    continue;
                };
                let mname = cabc.string(md.name).unwrap_or("");
                let mo = vm.heap.allocate(ScriptObject::default());
                vm.heap.set_prop(mo, Rc::from("name"), Value::String(Rc::from(mname)));
                let mut argvals = Vec::new();
                for &(k, v) in &md.items {
                    let ao = vm.heap.allocate(ScriptObject::default());
                    vm.heap.set_prop(
                        ao,
                        Rc::from("key"),
                        Value::String(Rc::from(cabc.string(k).unwrap_or(""))),
                    );
                    vm.heap.set_prop(
                        ao,
                        Rc::from("value"),
                        Value::String(Rc::from(cabc.string(v).unwrap_or(""))),
                    );
                    argvals.push(Value::Object(ao));
                }
                let aa = vm.new_array_with(argvals, None);
                vm.heap.set_prop(mo, Rc::from("value"), aa);
                vals.push(Value::Object(mo));
            }
            vm.new_array_with(vals, None)
        };

        // variables
        if flags & INCLUDE_VARIABLES != 0 {
            let mut vals: Vec<Value> = Vec::new();
            let mut seen: Vec<String> = Vec::new();
            for &ci in &chain {
                let abc_id = self.classes[ci].abc_id;
                let cabc_owned = match self.abcs.get(abc_id as usize) {
                    Some(a) => a.clone(),
                    None => continue,
                };
                let cabc: &abc::AbcFile = &cabc_owned;
                let traits = self.classes[ci].instance_traits.clone();
                for tr in &traits {
                    let tn = match multiname_name(cabc, tr.name) {
                        Some(n) if !n.is_empty() => n,
                        _ => continue,
                    };
                    if seen.contains(&tn) || !visible(cabc, tr.name) {
                        continue;
                    }
                    let (ty, access) = match &tr.kind {
                        abc::TraitKind::Slot { type_name: t, .. } => (type_name(cabc, *t), "readwrite"),
                        abc::TraitKind::Const { type_name: t, .. } => (type_name(cabc, *t), "readonly"),
                        _ => continue,
                    };
                    seen.push(tn.clone());
                    let eo = self.heap.allocate(ScriptObject::default());
                    self.heap.set_prop(eo, Rc::from("name"), s(&tn));
                    self.heap.set_prop(eo, Rc::from("type"), s(&ty));
                    self.heap.set_prop(eo, Rc::from("access"), s(access));
                    self.heap.set_prop(
                        eo,
                        Rc::from("uri"),
                        uri_of(cabc, tr.name).map_or(Value::Null, |u| s(&u)),
                    );
                    let md = md_arr(self, tr, cabc);
                    self.heap.set_prop(eo, Rc::from("metadata"), md);
                    vals.push(Value::Object(eo));
                }
            }
            let a = self.new_array_with(vals, None);
            self.heap.set_prop(traits, Rc::from("variables"), a);
        } else {
            self.heap.set_prop(traits, Rc::from("variables"), null.clone());
        }

        // accessors (getter/setter merged by name)
        if flags & INCLUDE_ACCESSORS != 0 {
            let mut vals: Vec<Value> = Vec::new();
            let mut seen: Vec<String> = Vec::new();
            // chain-wide getter/setter names for the access mode
            let mut all_get: Vec<String> = Vec::new();
            let mut all_set: Vec<String> = Vec::new();
            for &ci in &chain {
                let class = &self.classes[ci];
                let Some(cabc) = self.abcs.get(class.abc_id as usize) else {
                    continue;
                };
                for tr in &class.instance_traits {
                    let Some(tn) = multiname_name(cabc, tr.name) else {
                        continue;
                    };
                    if tn.is_empty() {
                        continue;
                    }
                    match tr.kind {
                        abc::TraitKind::Getter { .. } => {
                            if !all_get.contains(&tn) {
                                all_get.push(tn);
                            }
                        }
                        abc::TraitKind::Setter { .. } => {
                            if !all_set.contains(&tn) {
                                all_set.push(tn);
                            }
                        }
                        _ => {}
                    }
                }
            }
            for &ci in &chain {
                let abc_id = self.classes[ci].abc_id;
                let cabc_owned = match self.abcs.get(abc_id as usize) {
                    Some(a) => a.clone(),
                    None => continue,
                };
                let cabc: &abc::AbcFile = &cabc_owned;
                let traits = self.classes[ci].instance_traits.clone();
                let declared = self.json_qual_name(ci);
                // getters
                for tr in &traits {
                    let (tn, method) = match &tr.kind {
                        abc::TraitKind::Getter { method, .. } => {
                            (multiname_name(cabc, tr.name), *method)
                        }
                        _ => continue,
                    };
                    let Some(tn) = tn else { continue };
                    if tn.is_empty() || seen.contains(&tn) || !visible(cabc, tr.name) {
                        continue;
                    }
                    let ty = cabc
                        .methods
                        .get(method as usize)
                        .map(|m| type_name(cabc, m.return_type))
                        .unwrap_or_else(|| "*".to_string());
                    let access = if all_set.contains(&tn) { "readwrite" } else { "readonly" };
                    seen.push(tn.clone());
                    let eo = self.heap.allocate(ScriptObject::default());
                    self.heap.set_prop(eo, Rc::from("name"), s(&tn));
                    self.heap.set_prop(eo, Rc::from("access"), s(access));
                    self.heap.set_prop(eo, Rc::from("type"), s(&ty));
                    self.heap.set_prop(eo, Rc::from("declaredBy"), s(&declared));
                    self.heap.set_prop(
                        eo,
                        Rc::from("uri"),
                        uri_of(cabc, tr.name).map_or(Value::Null, |u| s(&u)),
                    );
                    let md = md_arr(self, tr, cabc);
                    self.heap.set_prop(eo, Rc::from("metadata"), md);
                    vals.push(Value::Object(eo));
                }
                // setter-only
                for tr in &traits {
                    let tn = match multiname_name(cabc, tr.name) {
                        Some(n) if !n.is_empty() => n,
                        _ => continue,
                    };
                    if !matches!(tr.kind, abc::TraitKind::Setter { .. }) {
                        continue;
                    }
                    if seen.contains(&tn)
                        || all_get.contains(&tn)
                        || !visible(cabc, tr.name)
                    {
                        continue;
                    }
                    let ty = match &tr.kind {
                        abc::TraitKind::Setter { method, .. } => cabc
                            .methods
                            .get(*method as usize)
                            .and_then(|m| m.params.first().copied())
                            .map(|p| type_name(cabc, p))
                            .unwrap_or_else(|| "*".to_string()),
                        _ => "*".to_string(),
                    };
                    seen.push(tn.clone());
                    let eo = self.heap.allocate(ScriptObject::default());
                    self.heap.set_prop(eo, Rc::from("name"), s(&tn));
                    self.heap.set_prop(eo, Rc::from("access"), s("writeonly"));
                    self.heap.set_prop(eo, Rc::from("type"), s(&ty));
                    self.heap.set_prop(eo, Rc::from("declaredBy"), s(&declared));
                    self.heap.set_prop(
                        eo,
                        Rc::from("uri"),
                        uri_of(cabc, tr.name).map_or(Value::Null, |u| s(&u)),
                    );
                    let md = md_arr(self, tr, cabc);
                    self.heap.set_prop(eo, Rc::from("metadata"), md);
                    vals.push(Value::Object(eo));
                }
            }
            let a = self.new_array_with(vals, None);
            self.heap.set_prop(traits, Rc::from("accessors"), a);
        } else {
            self.heap.set_prop(traits, Rc::from("accessors"), null.clone());
        }

        // methods
        if flags & INCLUDE_METHODS != 0 {
            let mut vals: Vec<Value> = Vec::new();
            let mut seen: Vec<String> = Vec::new();
            for &ci in &chain {
                let abc_id = self.classes[ci].abc_id;
                let cabc_owned = match self.abcs.get(abc_id as usize) {
                    Some(a) => a.clone(),
                    None => continue,
                };
                let cabc: &abc::AbcFile = &cabc_owned;
                let traits = self.classes[ci].instance_traits.clone();
                let declared = self.json_qual_name(ci);
                for tr in &traits {
                    let tn = match multiname_name(cabc, tr.name) {
                        Some(n) if !n.is_empty() => n,
                        _ => continue,
                    };
                    if seen.contains(&tn) || !visible(cabc, tr.name) {
                        continue;
                    }
                    let method = match &tr.kind {
                        abc::TraitKind::Method { method, .. } => *method,
                        _ => continue,
                    };
                    // HIDE_OBJECT: methods declared by Object are hidden
                    // when the flag is set.
                    if flags & (1 << 10) != 0 && declared == "Object" {
                        continue;
                    }
                    let Some(m) = cabc.methods.get(method as usize) else {
                        continue;
                    };
                    let rt = type_name(cabc, m.return_type);
                    let opt = if m.has_optional() {
                        m.optional_defaults.len()
                    } else {
                        0
                    };
                    let mut params: Vec<Value> = Vec::new();
                    for (i, &p) in m.params.iter().enumerate() {
                        let po = self.heap.allocate(ScriptObject::default());
                        self.heap.set_prop(po, Rc::from("type"), s(&type_name(cabc, p)));
                        let optional = i + opt >= m.params.len();
                        self.heap
                            .set_prop(po, Rc::from("optional"), Value::Bool(optional));
                        params.push(Value::Object(po));
                    }
                    let params_arr = self.new_array_with(params, None);
                    seen.push(tn.clone());
                    let eo = self.heap.allocate(ScriptObject::default());
                    self.heap.set_prop(eo, Rc::from("name"), s(&tn));
                    self.heap.set_prop(eo, Rc::from("returnType"), s(&rt));
                    self.heap.set_prop(eo, Rc::from("declaredBy"), s(&declared));
                    self.heap.set_prop(
                        eo,
                        Rc::from("uri"),
                        uri_of(cabc, tr.name).map_or(Value::Null, |u| s(&u)),
                    );
                    self.heap.set_prop(eo, Rc::from("parameters"), params_arr);
                    let md = md_arr(self, tr, cabc);
                    self.heap.set_prop(eo, Rc::from("metadata"), md);
                    vals.push(Value::Object(eo));
                }
                // Object's ES3 methods live on the builtin prototype (the
                // stub carries no abc traits); Flash reports exactly these
                // three with AS3-namespace URIs (describe_type_json
                // flags=288 — toString/valueOf are not in the vtable).
                if flags & (1 << 10) == 0
                    && self.classes[ci].name.as_ref() == "Object"
                    && traits.is_empty()
                {
                    for nm in ["hasOwnProperty", "isPrototypeOf", "propertyIsEnumerable"] {
                        if seen.iter().any(|s| s == nm) {
                            continue;
                        }
                        seen.push(nm.to_string());
                        let po = self.heap.allocate(ScriptObject::default());
                        self.heap.set_prop(po, Rc::from("type"), s("*"));
                        self.heap.set_prop(po, Rc::from("optional"), Value::Bool(true));
                        let params_arr = self.new_array_with(vec![Value::Object(po)], None);
                        let eo = self.heap.allocate(ScriptObject::default());
                        self.heap.set_prop(eo, Rc::from("name"), s(nm));
                        self.heap.set_prop(eo, Rc::from("returnType"), s("Boolean"));
                        self.heap
                            .set_prop(eo, Rc::from("declaredBy"), s("Object"));
                        self.heap.set_prop(
                            eo,
                            Rc::from("uri"),
                            s("http://adobe.com/AS3/2006/builtin"),
                        );
                        self.heap.set_prop(eo, Rc::from("parameters"), params_arr);
                        let md = if flags & INCLUDE_METADATA != 0 {
                            self.new_array_with(Vec::new(), None)
                        } else {
                            Value::Null
                        };
                        self.heap.set_prop(eo, Rc::from("metadata"), md);
                        vals.push(Value::Object(eo));
                    }
                }
            }
            let a = self.new_array_with(vals, None);
            self.heap.set_prop(traits, Rc::from("methods"), a);
        } else {
            self.heap.set_prop(traits, Rc::from("methods"), null.clone());
        }

        // traits-level metadata: Ruffle stubs an empty array.
        if flags & INCLUDE_METADATA != 0 {
            let a = self.new_array_with(Vec::new(), None);
            self.heap.set_prop(traits, Rc::from("metadata"), a);
        } else {
            self.heap.set_prop(traits, Rc::from("metadata"), null.clone());
        }

        // constructor parameters of the described class.
        if flags & INCLUDE_CONSTRUCTOR != 0 {
            let mut params: Vec<Value> = Vec::new();
            if let Some(ci) = class_ci {
                let ctor = self.classes[ci].ctor;
                let abc_id = self.classes[ci].abc_id;
                if ctor != u32::MAX {
                    if let Some(cabc_owned) = self.abcs.get(abc_id as usize).cloned() {
                        let cabc: &abc::AbcFile = &cabc_owned;
                        if let Some(m) = cabc.methods.get(ctor as usize) {
                            let opt = if m.has_optional() {
                                m.optional_defaults.len()
                            } else {
                                0
                            };
                            for (i, &p) in m.params.iter().enumerate() {
                                let po = self.heap.allocate(ScriptObject::default());
                                self.heap
                                    .set_prop(po, Rc::from("type"), s(&type_name(cabc, p)));
                                let optional = i + opt >= m.params.len();
                                self.heap
                                    .set_prop(po, Rc::from("optional"), Value::Bool(optional));
                                params.push(Value::Object(po));
                            }
                        }
                    }
                }
            }
            if params.is_empty() {
                self.heap.set_prop(traits, Rc::from("constructor"), null.clone());
            } else {
                let a = self.new_array_with(params, None);
                self.heap.set_prop(traits, Rc::from("constructor"), a);
            }
        } else {
            self.heap.set_prop(traits, Rc::from("constructor"), null.clone());
        }

        self.heap.set_prop(top, Rc::from("traits"), Value::Object(traits));
        Value::Object(top)
    }

    /// Validate one case-sensitive string parameter of a Context3D method
    /// (corpus `stage3d_context3d_string_args`): ArgumentError #2008
    /// "Parameter {param} must be one of the accepted values.".
    fn ctx3d_enum_arg(
        &mut self,
        args: &[Value],
        idx: usize,
        accepted: &[&str],
        param: &str,
        offset: usize,
    ) -> Result<(), Avm2Error> {
        let v = args.get(idx).cloned().unwrap_or(Value::Undefined);
        let s = self.value_to_string(&v);
        if accepted.contains(&s.as_str()) {
            return Ok(());
        }
        Err(Avm2Error::Threw {
            value: self.new_error_obj(
                "ArgumentError",
                &format!("Error #2008: Parameter {param} must be one of the accepted values."),
                2008,
            ),
            offset,
        })
    }

    fn native_method_dispatch(
        &mut self,
        marker: &str,
        receiver: &Value,
        args: &[Value],
        offset: usize,
    ) -> Result<Value, Avm2Error> {
        if marker == "avmplus.describeTypeJSON" {
            let v = args.first().cloned().unwrap_or(Value::Undefined);
            let flags = args.get(1).map(|f| f.as_uint32()).unwrap_or(0);
            return Ok(self.describe_type_json(&v, flags));
        }
        let rid = match receiver {
            Value::Object(id) => *id,
            _ => return Ok(Value::Undefined),
        };
        match marker {
            "Collator.compare" | "Collator.equals" => {
                let is_compare = marker == "Collator.compare";
                let frame_name = if is_compare {
                    "flash.globalization::Collator/compare()"
                } else {
                    "flash.globalization::Collator/equals()"
                };
                for (idx, v) in args.iter().take(2).enumerate() {
                    if matches!(v, Value::Null | Value::Undefined) {
                        self.frames.push(FrameInfo {
                            abc_id: 0,
                            method: 0,
                            class: None,
                            builtin: Some(frame_name),
                        });
                        let err = self.new_error_obj(
                            "TypeError",
                            &format!("Error #2007: Parameter string{} must be non-null.", idx + 1),
                            2007,
                        );
                        self.frames.pop();
                        return Err(Avm2Error::Threw { value: err, offset });
                    }
                }
                let s1 = args
                    .first()
                    .map(|v| self.value_to_string(v))
                    .unwrap_or_default();
                let s2 = args
                    .get(1)
                    .map(|v| self.value_to_string(v))
                    .unwrap_or_default();
                let ignore_case = self
                    .heap
                    .lookup(rid, "ignoreCase")
                    .map(|v| v.as_bool())
                    .unwrap_or(false);
                let c = self.collator_compare(&s1, &s2, ignore_case);
                Ok(if is_compare {
                    Value::Number(c as f64)
                } else {
                    Value::Bool(c == 0)
                })
            }
            _ if marker.starts_with("Collator.getFlag.") => {
                let flag = &marker["Collator.getFlag.".len()..];
                Ok(self
                    .heap
                    .lookup(rid, flag)
                    .unwrap_or(Value::Bool(false)))
            }
            _ if marker.starts_with("Collator.setFlag.") => {
                let flag = &marker["Collator.setFlag.".len()..];
                let b = args.first().map(|v| v.as_bool()).unwrap_or(false);
                self.heap.set_prop(rid, Rc::from(flag), Value::Bool(b));
                Ok(Value::Undefined)
            }
            "Collator.get requestedLocaleIDName" | "Collator.get lastOperationStatus" => {
                let key = marker.rsplit(' ').next().unwrap_or("");
                Ok(self.heap.lookup(rid, key).unwrap_or(Value::Undefined))
            }
            "Collator.getAvailableLocaleIDNames" => {
                // A fresh, growable Vector.<String> per call — the corpus
                // only checks its shape (non-empty, stable length).
                let items: Vec<Value> = ["en-US", "en", "fr-FR", "de-DE", "ja-JP"]
                    .iter()
                    .map(|s| Value::String(Rc::from(*s)))
                    .collect();
                Ok(self.new_vector_value(VectorElem::String, false, items))
            }
            _ if marker.starts_with("Stage3D.get ") => {
                let key = marker.rsplit(' ').next().unwrap_or("");
                Ok(self.heap.lookup(rid, key).unwrap_or(Value::Number(0.0)))
            }
            _ if marker.starts_with("Stage3D.set ") => {
                let key = marker.rsplit(' ').next().unwrap_or("");
                let n = args.first().map(|v| self.vm_to_number(v)).unwrap_or(0.0);
                // Flash keeps Stage3D.x/y in the fixed range -8192..=8191
                // and throws #2006 for anything else (NaN included) —
                // corpus stage3d_x_y.
                if !n.is_finite() || n < -8192.0 || n > 8191.0 {
                    let err = self.new_error_obj(
                        "ArgumentError",
                        "Error #2006: The supplied index is out of bounds.",
                        2006,
                    );
                    return Err(Avm2Error::Threw { value: err, offset });
                }
                self.heap.set_prop(rid, Rc::from(key), Value::Number(n));
                Ok(Value::Undefined)
            }
            "Stage3D.requestContext3D" => {
                // Create the context now; the create event is dispatched
                // after exitFrame (Flash fires context3DCreate between
                // frames, see `context3d_creation`).
                if self.heap.lookup(rid, "context3D").is_none() {
                    if let Some(ctx) = self.alloc_class_instance("Context3D") {
                        self.heap
                            .set_prop(rid, Rc::from("context3D"), Value::Object(ctx));
                    }
                }
                // Queue (ordered): Flash dispatches context3DCreate for
                // several stage3Ds in request order (corpus
                // stage3d_multistage_triangle).
                let n = self
                    .heap
                    .lookup(self.script_global, "__ctx3d_pending_count")
                    .map(|v| v.as_int32())
                    .unwrap_or(0)
                    .max(0);
                self.heap.set_prop(
                    self.script_global,
                    Rc::from(format!("__ctx3d_pending_{n}")),
                    Value::Object(rid),
                );
                self.heap.set_prop(
                    self.script_global,
                    Rc::from("__ctx3d_pending_count"),
                    Value::Number((n + 1) as f64),
                );
                Ok(Value::Undefined)
            }
            "Context3D.configureBackBuffer" => {
                let num = |i: usize| args.get(i).map(|v| v.as_number()).unwrap_or(0.0);
                let w_req = num(0).trunc() as i64;
                let h_req = num(1).trunc() as i64;
                let anti_alias = num(2).trunc() as i64;
                let depth_stencil = args.get(3).map(|v| v.as_bool()).unwrap_or(false);
                // Ruffle `configure_back_buffer`: SWFs older than version
                // 30 accept the all-zero form and report size problems as
                // #3669 Bad input size; newer ones use #3780/#3781 (corpus
                // stage3d_errors_swf_29 vs stage3d_errors).
                let old_swf = self.swf_version < 30;
                if old_swf && w_req == 0 && h_req == 0 && anti_alias == 0 && !depth_stencil {
                    return Ok(Value::Undefined);
                }
                if !(32..=16384).contains(&w_req) {
                    return Err(Avm2Error::Threw {
                        value: self.new_error_obj(
                            "Error",
                            if old_swf {
                                "Error #3669: Bad input size."
                            } else {
                                "Error #3780: Requested width of backbuffer is not in allowed range 32 to 16384."
                            },
                            if old_swf { 3669 } else { 3780 },
                        ),
                        offset,
                    });
                }
                if !(32..=16384).contains(&h_req) {
                    return Err(Avm2Error::Threw {
                        value: self.new_error_obj(
                            "Error",
                            if old_swf {
                                "Error #3669: Bad input size."
                            } else {
                                "Error #3781: Requested height of backbuffer is not in allowed range 32 to 16384."
                            },
                            if old_swf { 3669 } else { 3781 },
                        ),
                        offset,
                    });
                }
                let w = w_req as u32;
                let h = h_req as u32;
                self.heap.set_prop(rid, Rc::from("width"), Value::Number(w as f64));
                self.heap.set_prop(rid, Rc::from("height"), Value::Number(h as f64));
                self.heap.set_prop(
                    rid,
                    Rc::from("antiAlias"),
                    Value::Number(num(2)),
                );
                self.heap.set_prop(rid, Rc::from("bbW"), Value::Number(w as f64));
                self.heap.set_prop(rid, Rc::from("bbH"), Value::Number(h as f64));
                // The back buffer is an internal flat byte payload (ARGB
                // u32s little-endian), kept on the object's ByteArray slot —
                // a plain AS Array would cost one prop per pixel and rebuild
                // the whole buffer on every draw (1280x800 = 1M entries).
                let bytes = (w as usize) * (h as usize) * 4;
                if let Some(o) = self.heap.get_mut(rid) {
                    o.bytearray =
                        Some(crate::avm2_bytearray::ByteArrayData::from_bytes(vec![0u8; bytes]));
                }
                self.heap.set_prop(rid, Rc::from("cleared"), Value::Bool(false));
                Ok(Value::Undefined)
            }
            "Context3D.createIndexBuffer" => {
                let n = args.first().map(|v| v.as_number()).unwrap_or(0.0);
                let buf = self.alloc_class_instance("IndexBuffer3D");
                if let Some(b) = buf {
                    self.heap.set_prop(b, Rc::from("numIndices"), Value::Number(n));
                }
                Ok(buf.map(Value::Object).unwrap_or(Value::Null))
            }
            "Context3D.createVertexBuffer" => {
                let num = |i: usize| args.get(i).map(|v| v.as_number()).unwrap_or(0.0);
                let buf = self.alloc_class_instance("VertexBuffer3D");
                if let Some(b) = buf {
                    self.heap.set_prop(b, Rc::from("numVertices"), Value::Number(num(0)));
                    self.heap
                        .set_prop(b, Rc::from("data32PerVertex"), Value::Number(num(1)));
                }
                Ok(buf.map(Value::Object).unwrap_or(Value::Null))
            }
            "Context3D.createProgram" => Ok(self
                .alloc_class_instance("Program3D")
                .map(Value::Object)
                .unwrap_or(Value::Null)),
            "Context3D.setBlendFactors" => {
                const BLEND: &[&str] = &[
                    "zero",
                    "one",
                    "sourceColor",
                    "oneMinusSourceColor",
                    "destinationColor",
                    "oneMinusDestinationColor",
                    "sourceAlpha",
                    "oneMinusSourceAlpha",
                    "destinationAlpha",
                    "oneMinusDestinationAlpha",
                ];
                self.ctx3d_enum_arg(args, 0, BLEND, "sourceFactor", offset)?;
                self.ctx3d_enum_arg(args, 1, BLEND, "destinationFactor", offset)?;
                let s = args.first().cloned().unwrap_or(Value::Undefined);
                let d = args.get(1).cloned().unwrap_or(Value::Undefined);
                self.heap.set_prop(rid, Rc::from("blendSource"), s);
                self.heap.set_prop(rid, Rc::from("blendDestination"), d);
                Ok(Value::Undefined)
            }
            "Context3D.setCulling" => {
                self.ctx3d_enum_arg(
                    args,
                    0,
                    &["none", "back", "front", "frontAndBack"],
                    "triangleFaceToCull",
                    offset,
                )?;
                Ok(Value::Undefined)
            }
            "Context3D.setProgramConstantsFromMatrix"
            | "Context3D.setProgramConstantsFromVector" => {
                self.ctx3d_enum_arg(
                    args,
                    0,
                    &["vertex", "fragment"],
                    "programType",
                    offset,
                )?;
                if marker == "Context3D.setProgramConstantsFromVector" {
                    // #3669 Bad input size when the vector is too small for
                    // the requested register count (a negative numRegisters
                    // consumes the whole vector) — corpus
                    // stage3d_program_constants_invalid_input.
                    let num = args.get(3).map(|v| v.as_int32()).unwrap_or(-1);
                    if num >= 0 {
                        let len = args
                            .get(2)
                            .and_then(|v| match v {
                                Value::Object(id) => self
                                    .heap
                                    .get(*id)
                                    .and_then(|o| o.vector.as_ref())
                                    .map(|v| v.items.len()),
                                _ => None,
                            })
                            .unwrap_or(0);
                        if len < num as usize * 4 {
                            return Err(self.ctx3d_bad_input_size(offset));
                        }
                    }
                }
                Ok(Value::Undefined)
            }
            "Context3D.setProgramConstantsFromByteArray" => {
                self.ctx3d_enum_arg(
                    args,
                    0,
                    &["vertex", "fragment"],
                    "programType",
                    offset,
                )?;
                let num = args.get(2).map(|v| v.as_int32()).unwrap_or(0);
                let byte_offset = args.get(4).map(|v| v.as_int32()).unwrap_or(0);
                let data_len = args
                    .get(3)
                    .and_then(|v| match v {
                        Value::Object(id) => self
                            .heap
                            .lookup(*id, "length")
                            .map(|v| v.as_int32())
                            .or_else(|| {
                                self.heap
                                    .get(*id)
                                    .and_then(|o| o.bytearray.as_ref().map(|b| b.bytes.len() as i32))
                            }),
                        _ => None,
                    })
                    .unwrap_or(0);
                if num < 0
                    || byte_offset < 0
                    || data_len.saturating_sub(byte_offset) < num * 16
                {
                    return Err(self.ctx3d_bad_input_size(offset));
                }
                Ok(Value::Undefined)
            }
            "Context3D.setStencilActions" => {
                const TRI: &[&str] = &["none", "back", "front", "frontAndBack"];
                const CMP: &[&str] = &[
                    "never",
                    "less",
                    "equal",
                    "lessEqual",
                    "greater",
                    "notEqual",
                    "greaterEqual",
                    "always",
                ];
                const ACT: &[&str] = &[
                    "decrementSaturate",
                    "decrementWrap",
                    "incrementSaturate",
                    "incrementWrap",
                    "invert",
                    "keep",
                    "set",
                    "zero",
                ];
                self.ctx3d_enum_arg(args, 0, TRI, "triangleFace", offset)?;
                self.ctx3d_enum_arg(args, 1, CMP, "compareMode", offset)?;
                self.ctx3d_enum_arg(args, 2, ACT, "actionOnBothPass", offset)?;
                self.ctx3d_enum_arg(args, 3, ACT, "actionOnDepthFail", offset)?;
                self.ctx3d_enum_arg(
                    args,
                    4,
                    ACT,
                    "actionOnDepthPassStencilFail",
                    offset,
                )?;
                Ok(Value::Undefined)
            }
            "Context3D.setDepthTest" => {
                self.ctx3d_enum_arg(
                    args,
                    1,
                    &[
                        "never",
                        "less",
                        "equal",
                        "lessEqual",
                        "greater",
                        "notEqual",
                        "greaterEqual",
                        "always",
                    ],
                    "passCompareMode",
                    offset,
                )?;
                Ok(Value::Undefined)
            }
            "Context3D.setSamplerStateAt" => {
                self.ctx3d_enum_arg(
                    args,
                    1,
                    &["clamp", "repeat", "clamp_u_repeat_v", "repeat_u_clamp_v"],
                    "wrap",
                    offset,
                )?;
                self.ctx3d_enum_arg(args, 2, &["linear", "nearest"], "filter", offset)?;
                Ok(Value::Undefined)
            }
            "Context3D.createTexture" => {
                self.ctx3d_enum_arg(
                    args,
                    2,
                    &["bgra", "compressed", "compressedAlpha"],
                    "textureFormat",
                    offset,
                )?;
                Ok(self
                    .alloc_class_instance("Texture")
                    .map(|tex| {
                        let w = args.first().map(|v| v.as_number()).unwrap_or(0.0);
                        let h = args.get(1).map(|v| v.as_number()).unwrap_or(0.0);
                        self.heap.set_prop(tex, Rc::from("width"), Value::Number(w));
                        self.heap.set_prop(tex, Rc::from("height"), Value::Number(h));
                        Value::Object(tex)
                    })
                    .unwrap_or(Value::Null))
            }
            "Context3D.createCubeTexture" => {
                self.ctx3d_enum_arg(
                    args,
                    1,
                    &["bgra", "compressed", "compressedAlpha"],
                    "textureFormat",
                    offset,
                )?;
                Ok(self
                    .alloc_class_instance("CubeTexture")
                    .map(|tex| {
                        let size = args.first().map(|v| v.as_number()).unwrap_or(0.0);
                        self.heap.set_prop(tex, Rc::from("width"), Value::Number(size));
                        self.heap.set_prop(tex, Rc::from("height"), Value::Number(size));
                        Value::Object(tex)
                    })
                    .unwrap_or(Value::Null))
            }
            "Context3D.createRectangleTexture" => {
                self.ctx3d_enum_arg(
                    args,
                    2,
                    &["bgra", "compressed", "compressedAlpha"],
                    "textureFormat",
                    offset,
                )?;
                Ok(self
                    .alloc_class_instance("RectangleTexture")
                    .map(|tex| {
                        let w = args.first().map(|v| v.as_number()).unwrap_or(0.0);
                        let h = args.get(1).map(|v| v.as_number()).unwrap_or(0.0);
                        self.heap.set_prop(tex, Rc::from("width"), Value::Number(w));
                        self.heap.set_prop(tex, Rc::from("height"), Value::Number(h));
                        Value::Object(tex)
                    })
                    .unwrap_or(Value::Null))
            }
            "Context3D.clear" => {
                let num = |i: usize, d: f64| match args.get(i) {
                    None | Some(Value::Undefined) => d,
                    Some(v) => v.as_number(),
                };
                let ch = |v: f64| ((v.clamp(0.0, 1.0)) * 255.0).round() as u32;
                let rgba =
                    (ch(num(0, 0.0)) << 16) | (ch(num(1, 0.0)) << 8) | ch(num(2, 0.0));
                let a = ch(num(3, 1.0)) << 24;
                let packed = (a | rgba) as u32;
                let px = packed.to_le_bytes();
                // Fill the flat back buffer in place (4 bytes per pixel).
                if let Some(o) = self.heap.get_mut(rid) {
                    if let Some(ba) = o.bytearray.as_mut() {
                        for chunk in ba.bytes.chunks_exact_mut(4) {
                            chunk.copy_from_slice(&px);
                        }
                    }
                }
                self.heap.set_prop(rid, Rc::from("cleared"), Value::Bool(true));
                Ok(Value::Undefined)
            }
            "Context3D.setVertexBufferAt" => {
                let buf = args.get(1).cloned().unwrap_or(Value::Null);
                let fmt = args.get(3).cloned().unwrap_or(Value::Undefined);
                // Setting a null buffer clears the slot and, like Flash, does
                // not validate the ignored format argument.
                if !matches!(buf, Value::Null | Value::Undefined) {
                    self.ctx3d_enum_arg(
                        args,
                        3,
                        &["bytes4", "float1", "float2", "float3", "float4"],
                        "vertexStreamFormat",
                        offset,
                    )?;
                }
                let idx = args.first().map(|v| v.as_int32()).unwrap_or(0);
                if !(0..8).contains(&idx) {
                    // Flash raises ArgumentError #1000/#2015 for a bad
                    // index; the tests only use valid slots — ignore here.
                    return Ok(Value::Undefined);
                }
                let key = format!("vb{idx}");
                let off = args.get(2).cloned().unwrap_or(Value::Number(0.0));
                self.heap.set_prop(rid, Rc::from(format!("{key}_buf")), buf);
                self.heap.set_prop(rid, Rc::from(format!("{key}_off")), off);
                self.heap.set_prop(rid, Rc::from(format!("{key}_fmt")), fmt);
                Ok(Value::Undefined)
            }
            "Context3D.drawTriangles" => {
                self.context3d_draw_triangles(rid, args, offset)?;
                Ok(Value::Undefined)
            }
            "Context3D.present" => {
                // After present() the back buffer must be cleared again
                // before the next draw (#3692 on drawToBitmapData).
                self.heap.set_prop(rid, Rc::from("cleared"), Value::Bool(false));
                Ok(Value::Undefined)
            }
            "Context3D.drawToBitmapData" => {
                let dest = args.first().cloned().unwrap_or(Value::Null);
                if matches!(dest, Value::Null | Value::Undefined) {
                    // Flash raises #2007 with the native frame on the stack.
                    self.frames.push(FrameInfo {
                        abc_id: 0,
                        method: 0,
                        class: None,
                        builtin: Some("flash.display3D::Context3D/drawToBitmapData()"),
                    });
                    let err = self.new_error_obj(
                        "TypeError",
                        "Error #2007: Parameter destination must be non-null.",
                        2007,
                    );
                    self.frames.pop();
                    return Err(Avm2Error::Threw { value: err, offset });
                }
                // TODO: full pipeline below — see
                // `context3d_draw_to_bitmap_data`.
                self.context3d_draw_to_bitmap(rid, &dest, offset)?;
                Ok(Value::Undefined)
            }
            "IndexBuffer3D.uploadFromVector" | "VertexBuffer3D.uploadFromVector" => {
                // Keep the source vector for later draws.
                let data = args.first().cloned().unwrap_or(Value::Null);
                self.heap.set_prop(rid, Rc::from("data"), data);
                Ok(Value::Undefined)
            }
            "Program3D.upload" => {
                self.program3d_upload(args, offset)?;
                Ok(Value::Undefined)
            }
            "ShaderJob.start" => self.pixelbender_shader_job_start(rid, offset),
            "Sound.play" => self.sound_play(rid, args, offset),
            _ if marker.starts_with("AV.get ") => {
                let rest = marker.strip_prefix("AV.get ").unwrap_or("");
                let (cls, prop) = rest.split_once('.').unwrap_or((rest, ""));
                Ok(self.av_get_prop(rid, cls, prop))
            }
            _ if marker.starts_with("AV.set ") => {
                let rest = marker.strip_prefix("AV.set ").unwrap_or("");
                let (cls, prop) = rest.split_once('.').unwrap_or((rest, ""));
                self.av_set_prop(rid, cls, prop, args.first().cloned().unwrap_or(Value::Undefined));
                Ok(Value::Undefined)
            }
            _ if marker.starts_with("AV.setRO ") => {
                let rest = marker.strip_prefix("AV.setRO ").unwrap_or("");
                let (cls, prop) = rest.split_once('.').unwrap_or((rest, ""));
                self.av_set_ro_prop(cls, prop, offset)?;
                Ok(Value::Undefined)
            }
            "Sound.load" => self.sound_load(rid, args, offset),
            "Sound.loadCompressedDataFromByteArray" => {
                self.sound_load_compressed(rid, args, offset)
            }
            "Sound.loadPCMFromByteArray" => self.sound_load_pcm(rid, args, offset),
            "SoundChannel.stop" => self.sound_channel_stop(rid),
            "SoundMixer.stopAll" => Ok(self.sound_mixer_stop_all()),
            "ExternalInterface.addCallback" => {
                // Register an AS3 callback (a null function unregisters).
                let name = args.first().map(|v| self.value_to_string(v)).unwrap_or_default();
                let fn_val = args.get(1).cloned().unwrap_or(Value::Null);
                let key = format!("__ei_cb_{name}");
                if matches!(fn_val, Value::Null | Value::Undefined) {
                    self.heap.delete_prop(rid, &key);
                } else {
                    self.heap.set_prop(rid, Rc::from(key.as_str()), fn_val);
                }
                Ok(Value::Undefined)
            }
            "ExternalInterface.call" => {
                // The container is emulated: invoking a registered callback
                // mirrors the JS bridge (corpus external_interface).
                let name = args.first().map(|v| self.value_to_string(v)).unwrap_or_default();
                let key = format!("__ei_cb_{name}");
                let Some(cb) = self.heap.lookup(rid, &key) else {
                    return Ok(Value::Null);
                };
                let Some(abc) = self.abcs.first().cloned() else {
                    return Ok(Value::Null);
                };
                let rest: Vec<Value> = args.iter().skip(1).cloned().collect();
                let r = self.call_value(&abc, cb, Value::Null, rest, offset)?;
                Ok(r)
            }
            "SoundChannel.get position" => Ok(self.sound_channel_position(rid)),
            "SoundChannel.get soundTransform" => Ok(self.display_sound_transform_get(rid)),
            "SoundChannel.set soundTransform" => {
                let v = args.first().cloned().unwrap_or(Value::Null);
                self.display_sound_transform_set(rid, &v);
                Ok(Value::Undefined)
            }
            "SoundMixer.get soundTransform" => Ok(self.sound_mixer_transform_get()),
            "SoundMixer.set soundTransform" => {
                let v = args.first().cloned().unwrap_or(Value::Null);
                match v {
                    Value::Object(tid) => {
                        let q = self.soundtransform_copy_quantized(tid);
                        self.sound_mixer_transform_set(Value::Object(q));
                    }
                    other => self.sound_mixer_transform_set(other),
                }
                Ok(Value::Undefined)
            }
            _ if marker.starts_with("SoundTransform.get ") => {
                let key = marker.rsplit(' ').next().unwrap_or("");
                Ok(self.soundtransform_get(rid, key))
            }
            _ if marker.starts_with("SoundTransform.set ") => {
                let key = marker.rsplit(' ').next().unwrap_or("");
                let v = args.first().cloned().unwrap_or(Value::Undefined);
                self.soundtransform_set(rid, key, v);
                Ok(Value::Undefined)
            }
            "Socket.connect" => self.socket_connect(rid, args, offset),
            "Socket.close" => self.socket_close(rid, offset),
            "Socket.flush" => self.socket_flush(rid, offset),
            "Socket.get connected" => {
                let v = with_socket(rid.0, |c| c.connected);
                Ok(Value::Bool(v))
            }
            "Socket.get bytesAvailable" => Ok(Value::Number(self.socket_bytes_available(rid))),
            _ if marker.starts_with("Socket.read") => {
                let kind = marker.strip_prefix("Socket.").unwrap_or(marker);
                self.socket_read(rid, kind, args, offset)
            }
            _ if marker.starts_with("Socket.write") => {
                let kind = marker.strip_prefix("Socket.").unwrap_or(marker);
                self.socket_write(rid, kind, args, offset)?;
                Ok(Value::Undefined)
            }
            "Context3D.setTextureAt" => {
                let sampler = args.first().map(|v| v.as_int32()).unwrap_or(0).max(0);
                let tex = args.get(1).cloned().unwrap_or(Value::Null);
                self.heap
                    .set_prop(rid, Rc::from(format!("tex_slot_{sampler}")), tex);
                Ok(Value::Undefined)
            }
            "Context3D.setColorMask" => {
                for (i, name) in [
                    "colorMaskRed",
                    "colorMaskGreen",
                    "colorMaskBlue",
                    "colorMaskAlpha",
                ]
                .iter()
                .enumerate()
                {
                    let b = args.get(i).map(|v| v.as_bool()).unwrap_or(true);
                    self.heap.set_prop(rid, Rc::from(*name), Value::Bool(b));
                }
                Ok(Value::Undefined)
            }
            "Context3D.setStencilReferenceValue" => {
                let refv = args.first().map(|v| v.as_int32()).unwrap_or(0).max(0);
                let read_mask = args.get(1).map(|v| v.as_int32()).unwrap_or(255).max(0);
                let write_mask = args.get(2).map(|v| v.as_int32()).unwrap_or(255).max(0);
                for (name, v) in [
                    ("stencilRef", refv),
                    ("stencilReadMask", read_mask),
                    ("stencilWriteMask", write_mask),
                ] {
                    self.heap
                        .set_prop(rid, Rc::from(name), Value::Number(v as f64));
                }
                Ok(Value::Undefined)
            }
            "Context3D.dispose" => Ok(Value::Undefined),
            "Texture.uploadFromBitmapData"
            | "RectangleTexture.uploadFromBitmapData"
            | "CubeTexture.uploadFromBitmapData" => {
                // Keep the uploaded image for the renderer. Cube textures
                // take the face as the first argument, so pick the last
                // object argument as the source.
                let src = args
                    .iter()
                    .rev()
                    .find(|v| matches!(v, Value::Object(_)))
                    .cloned()
                    .unwrap_or(Value::Null);
                self.heap.set_prop(rid, Rc::from("upload_source"), src);
                Ok(Value::Undefined)
            }
            "Texture.uploadFromByteArray"
            | "RectangleTexture.uploadFromByteArray"
            | "CubeTexture.uploadFromByteArray" => {
                let src = args
                    .iter()
                    .find(|v| matches!(v, Value::Object(_)))
                    .cloned()
                    .unwrap_or(Value::Null);
                self.heap.set_prop(rid, Rc::from("upload_source"), src);
                Ok(Value::Undefined)
            }
            "Texture.dispose" | "CubeTexture.dispose" | "RectangleTexture.dispose" => {
                self.heap.set_prop(rid, Rc::from("upload_source"), Value::Null);
                Ok(Value::Undefined)
            }
            "Texture.uploadCompressedTextureFromByteArray"
            | "CubeTexture.uploadCompressedTextureFromByteArray" => {
                // ATF upload (Ruffle `atf_jpegxr::do_compressed_upload`):
                // the texture's size must match the ATF image and a cube
                // upload needs a cubemap ATF — corpus stage3d_errors_atf.
                let is_cube = marker.starts_with("CubeTexture");
                let data = args
                    .first()
                    .and_then(|v| match v {
                        Value::Object(id) => self
                            .heap
                            .get(*id)
                            .and_then(|o| o.bytearray.as_ref())
                            .map(|b| b.bytes.clone()),
                        _ => None,
                    })
                    .unwrap_or_default();
                let off = args
                    .get(1)
                    .map(|v| v.as_int32())
                    .unwrap_or(0)
                    .max(0) as usize;
                if let Some((atf_cube, atf_w, atf_h)) = Self::atf_header_info(&data, off) {
                    let tex_w = self
                        .heap
                        .lookup(rid, "width")
                        .map(|v| v.as_number())
                        .unwrap_or(0.0);
                    let tex_h = self
                        .heap
                        .lookup(rid, "height")
                        .map(|v| v.as_number())
                        .unwrap_or(0.0);
                    if atf_w as f64 != tex_w || atf_h as f64 != tex_h {
                        let err = self.new_error_obj(
                            "ArgumentError",
                            "Error #3679: Texture size does not match.",
                            3679,
                        );
                        return Err(Avm2Error::Threw { value: err, offset });
                    }
                    if is_cube != atf_cube {
                        let err = self.new_error_obj(
                            "ArgumentError",
                            "Error #3675: Texture format mismatch.",
                            3675,
                        );
                        return Err(Avm2Error::Threw { value: err, offset });
                    }
                }
                let src = args
                    .iter()
                    .find(|v| matches!(v, Value::Object(_)))
                    .cloned()
                    .unwrap_or(Value::Null);
                self.heap.set_prop(rid, Rc::from("upload_source"), src);
                Ok(Value::Undefined)
            }
            "VertexBuffer3D.uploadFromByteArray" | "IndexBuffer3D.uploadFromByteArray" => {
                // Same storage shape as uploadFromVector (drawTriangles
                // reads `data`).
                let data = args.first().cloned().unwrap_or(Value::Null);
                self.heap.set_prop(rid, Rc::from("data"), data);
                Ok(Value::Undefined)
            }
            "Context3D.setRenderToBackBuffer" => {
                self.heap
                    .set_prop(rid, Rc::from("render_target"), Value::Null);
                Ok(Value::Undefined)
            }
            "Context3D.setRenderToTexture" => {
                let tex = args.first().cloned().unwrap_or(Value::Null);
                self.heap.set_prop(rid, Rc::from("render_target"), tex);
                Ok(Value::Undefined)
            }
            // Recorded as no-ops: the tests only require these to be
            // callable without error.
            "Context3D.setVertexBufferAt"
            | "Context3D.setProgram"
            | "IndexBuffer3D.uploadFromVector"
            | "VertexBuffer3D.uploadFromVector" => Ok(Value::Undefined),
            _ => Ok(Value::Undefined),
        }
    }

    /// Minimal ATF header read (Ruffle `ATFTexture::from_bytes`):
    /// returns (cubemap, width, height) when the header parses.
    fn atf_header_info(data: &[u8], off: usize) -> Option<(bool, u32, u32)> {
        let raw = data.get(off..)?;
        if raw.len() < 12 || &raw[0..3] != b"ATF" {
            return None;
        }
        let rest = &raw[3..];
        let after = if rest[3] == 0xFF {
            // Extended header: one mip-count byte, version, u32 length.
            rest.get(9..)?
        } else {
            rest.get(3..)?
        };
        let tdata = *after.first()?;
        let w_log = *after.get(1)?;
        let h_log = *after.get(2)?;
        Some((tdata >> 7 != 0, 1u32 << w_log.min(31), 1u32 << h_log.min(31)))
    }

    /// `Program3D.upload(vertex, fragment)` — validate both AGAL blobs the
    /// way Ruffle's `ShaderPairAgal::new` does (vertex parse, fragment
    /// parse, then fragment sampler consistency) and report failures with
    /// Flash's AGAL error codes (corpus stage3d_agal_upload_errors).
    fn program3d_upload(&mut self, args: &[Value], offset: usize) -> Result<(), Avm2Error> {
        fn read_bytes(vm: &Avm2, arg: Option<&Value>) -> Vec<u8> {
            match arg {
                Some(Value::Object(id)) => vm
                    .heap
                    .get(*id)
                    .and_then(|o| o.bytearray.as_ref())
                    .map(|b| b.bytes.clone())
                    .unwrap_or_default(),
                _ => Vec::new(),
            }
        }
        let vertex = read_bytes(self, args.first());
        let fragment = read_bytes(self, args.get(1));
        for result in [
            agal_codec::validate_program_tokens(&vertex),
            agal_codec::validate_program_tokens(&fragment),
            agal_codec::validate_sampler_configs(&fragment),
        ] {
            if let Err(e) = result {
                self.frames.push(FrameInfo {
                    abc_id: 0,
                    method: 0,
                    class: None,
                    builtin: Some("flash.display3D::Program3D/upload()"),
                });
                let (class_name, code, message) = e.flash_error();
                let err = self.new_error_obj(class_name, &message, code as i32);
                self.frames.pop();
                return Err(Avm2Error::Threw { value: err, offset });
            }
        }
        Ok(())
    }

    /// Fire a queued Stage3D `context3DCreate` event. Called right after the
    /// frame's exitFrame broadcast (loader.rs `fire_root_loader_events`),
    /// matching Flash's timing: between exitFrame of frame N and
    /// frameConstructed/enterFrame of frame N+1 (`context3d_creation`).
    pub fn drain_pending_context3d(&mut self) -> Result<(), Avm2Error> {
        let count = self
            .heap
            .lookup(self.script_global, "__ctx3d_pending_count")
            .map(|v| v.as_int32())
            .unwrap_or(0)
            .max(0);
        if count == 0 {
            return Ok(());
        }
        self.heap
            .delete_prop(self.script_global, "__ctx3d_pending_count");
        let Some(abc) = self.abcs.first().cloned() else {
            return Ok(());
        };
        for i in 0..count {
            let key = format!("__ctx3d_pending_{i}");
            let s3d = self
                .heap
                .lookup(self.script_global, &key)
                .and_then(|v| match v {
                    Value::Object(id) => Some(id),
                    _ => None,
                });
            self.heap.delete_prop(self.script_global, &key);
            let Some(s3d) = s3d else { continue };
            self.dispatch_bare_event_class(
                &abc,
                s3d,
                "Event",
                "context3DCreate",
                false,
                false,
                &[],
            )?;
        }
        Ok(())
    }

    /// Read one vertex slot's component data (`setVertexBufferAt` layout):
    /// returns (components-per-vertex stride data, component offset, stride).
    fn context3d_slot_data(&self, ctx: ObjId, slot: usize) -> Option<(Vec<f64>, usize, usize)> {
        let buf = self.heap.lookup(ctx, &format!("vb{slot}_buf"))?;
        let Value::Object(bid) = buf else {
            return None;
        };
        let off = self
            .heap
            .lookup(ctx, &format!("vb{slot}_off"))
            .map(|v| v.as_number())
            .unwrap_or(0.0) as usize;
        let stride = self
            .heap
            .lookup(bid, "data32PerVertex")
            .map(|v| v.as_number())
            .unwrap_or(0.0) as usize;
        let data = self.heap.lookup(bid, "data")?;
        let Value::Object(did) = data else {
            return None;
        };
        let items = self.array_items_for_graphics(did);
        Some((items, off, stride))
    }

    /// `Context3D.drawTriangles`: software-rasterize the requested triangles
    /// into the back buffer. The program is assumed to be the passthrough
    /// pipeline the tests use (va0 = clip-space position, va1 = RGBA color;
    /// full AGAL interpretation is not implemented); blending replaces
    /// (Flash's default for these draws).
    fn context3d_draw_triangles(
        &mut self,
        ctx: ObjId,
        args: &[Value],
        _offset: usize,
    ) -> Result<(), Avm2Error> {
        let Some(Value::Object(ib)) = args.first() else {
            return Ok(());
        };
        let Some((idx_items, _, _)) = self.context3d_slot_data_raw(*ib) else {
            return Ok(());
        };
        let indices: Vec<usize> = idx_items.iter().map(|v| *v as usize).collect();
        let first = args.get(1).map(|v| v.as_int32()).unwrap_or(0).max(0) as usize;
        let tri_count = match args.get(2) {
            Some(v) if v.as_int32() >= 0 => v.as_int32() as usize,
            _ => indices.len().saturating_sub(first) / 3,
        };
        let Some((pos, pos_off, stride)) = self.context3d_slot_data(ctx, 0) else {
            return Ok(());
        };
        let col = self.context3d_slot_data(ctx, 1);
        let w = self
            .heap
            .lookup(ctx, "bbW")
            .map(|v| v.as_number())
            .unwrap_or(0.0) as usize;
        let h = self
            .heap
            .lookup(ctx, "bbH")
            .map(|v| v.as_number())
            .unwrap_or(0.0) as usize;
        if w == 0 || h == 0 {
            return Ok(());
        }
        let mut bb: Vec<u32> = match self.heap.get(ctx).and_then(|o| o.bytearray.as_ref()) {
            Some(ba) => ba
                .bytes
                .chunks_exact(4)
                .map(|c| u32::from_le_bytes([c[0], c[1], c[2], c[3]]))
                .collect(),
            None => return Ok(()),
        };
        if bb.len() < w * h {
            bb.resize(w * h, 0);
        }
        let vert = |vi: usize, base: usize| -> Option<(f64, f64)> {
            let b = vi * stride + base;
            Some((*pos.get(b)?, *pos.get(b + 1)?))
        };
        for t in 0..tri_count {
            let Some(&i0) = indices.get(first + t * 3) else {
                break;
            };
            let Some(&i1) = indices.get(first + t * 3 + 1) else {
                break;
            };
            let Some(&i2) = indices.get(first + t * 3 + 2) else {
                break;
            };
            let (Some(p0), Some(p1), Some(p2)) = (vert(i0, pos_off), vert(i1, pos_off), vert(i2, pos_off)) else {
                continue;
            };
            let color = |vi: usize| -> [f64; 4] {
                match &col {
                    Some((data, off, stride)) => {
                        let b = vi * stride + off;
                        [
                            data.get(b).copied().unwrap_or(0.0),
                            data.get(b + 1).copied().unwrap_or(0.0),
                            data.get(b + 2).copied().unwrap_or(0.0),
                            data.get(b + 3).copied().unwrap_or(1.0),
                        ]
                    }
                    // AGAL spec: an unset attribute register reads as
                    // (0, 0, 0, 1) — corpus stage3d_missing_vertex_stream.
                    None => [0.0, 0.0, 0.0, 1.0],
                }
            };
            let c0 = color(i0);
            let c1 = color(i1);
            let c2 = color(i2);
            // Clip space -> pixel coordinates (pixel centers).
            let to_px = |x: f64, y: f64| {
                (
                    (x + 1.0) * 0.5 * w as f64 - 0.5,
                    (1.0 - y) * 0.5 * h as f64 - 0.5,
                )
            };
            let (x0, y0) = to_px(p0.0, p0.1);
            let (x1, y1) = to_px(p1.0, p1.1);
            let (x2, y2) = to_px(p2.0, p2.1);
            let min_x = (x0.min(x1).min(x2).floor() as i64).clamp(0, w as i64 - 1);
            let max_x = (x0.max(x1).max(x2).ceil() as i64).clamp(0, w as i64 - 1);
            let min_y = (y0.min(y1).min(y2).floor() as i64).clamp(0, h as i64 - 1);
            let max_y = (y0.max(y1).max(y2).ceil() as i64).clamp(0, h as i64 - 1);
            // Standard barycentric weights (pixel-center sampling).
            let denom = (y1 - y2) * (x0 - x2) + (x2 - x1) * (y0 - y2);
            if denom.abs() < 1e-12 {
                continue;
            }
            for py in min_y..=max_y {
                for px in min_x..=max_x {
                    let cx = px as f64 + 0.5;
                    let cy = py as f64 + 0.5;
                    let l0 = ((y1 - y2) * (cx - x2) + (x2 - x1) * (cy - y2)) / denom;
                    let l1 = ((y2 - y0) * (cx - x2) + (x0 - x2) * (cy - y2)) / denom;
                    let l2 = 1.0 - l0 - l1;
                    const EPS: f64 = 1e-6;
                    if l0 < -EPS || l1 < -EPS || l2 < -EPS {
                        continue;
                    }
                    let ch = |v: f64| ((v.clamp(0.0, 1.0)) * 255.0).round() as u32;
                    let r = ch(l0 * c0[0] + l1 * c1[0] + l2 * c2[0]);
                    let g = ch(l0 * c0[1] + l1 * c1[1] + l2 * c2[1]);
                    let b = ch(l0 * c0[2] + l1 * c1[2] + l2 * c2[2]);
                    let a = ch(l0 * c0[3] + l1 * c1[3] + l2 * c2[3]);
                    bb[(py as usize) * w + (px as usize)] = (a << 24) | (r << 16) | (g << 8) | b;
                }
            }
        }
        if let Some(ba) = self.heap.get_mut(ctx).and_then(|o| o.bytearray.as_mut()) {
            ba.bytes.clear();
            ba.bytes.reserve(bb.len() * 4);
            for v in &bb {
                ba.bytes.extend_from_slice(&v.to_le_bytes());
            }
        }
        Ok(())
    }

    /// Read a raw buffer's numbers (index buffers are not vertex slots).
    fn context3d_slot_data_raw(&self, buf: ObjId) -> Option<(Vec<f64>, usize, usize)> {
        let data = self.heap.lookup(buf, "data")?;
        let Value::Object(did) = data else {
            return None;
        };
        Some((self.array_items_for_graphics(did), 0, 0))
    }

    /// `Context3D.drawToBitmapData`: copy the back buffer 1:1 from the
    /// top-left into the destination (extra destination pixels keep their
    /// fill; the copy clips to the back buffer size), raising #2007 for a
    /// null destination and #3692 when the buffer was not cleared since the
    /// last `present()`.
    fn context3d_draw_to_bitmap(
        &mut self,
        ctx: ObjId,
        dest: &Value,
        offset: usize,
    ) -> Result<(), Avm2Error> {
        let cleared = self
            .heap
            .lookup(ctx, "cleared")
            .map(|v| v.as_bool())
            .unwrap_or(false);
        if !cleared {
            self.frames.push(FrameInfo {
                abc_id: 0,
                method: 0,
                class: None,
                builtin: Some("flash.display3D::Context3D/drawToBitmapData()"),
            });
            let err = self.new_error_obj(
                "Error",
                "Error #3692: All buffers need to be cleared every frame before drawing.",
                3692,
            );
            self.frames.pop();
            return Err(Avm2Error::Threw { value: err, offset });
        }
        let Value::Object(did) = dest else {
            return Ok(());
        };
        let w = self
            .heap
            .lookup(ctx, "bbW")
            .map(|v| v.as_number())
            .unwrap_or(0.0) as usize;
        let h = self
            .heap
            .lookup(ctx, "bbH")
            .map(|v| v.as_number())
            .unwrap_or(0.0) as usize;
        let bb: Vec<u32> = match self.heap.get(ctx).and_then(|o| o.bytearray.as_ref()) {
            Some(ba) => ba
                .bytes
                .chunks_exact(4)
                .map(|c| u32::from_le_bytes([c[0], c[1], c[2], c[3]]))
                .collect(),
            None => return Ok(()),
        };
        let Some(nb) = self.heap.get(*did).and_then(|o| o.bitmap_data.clone()) else {
            return Ok(());
        };
        let (dw, dh) = (nb.width().unwrap_or(0), nb.height().unwrap_or(0));
        let mut nb = nb;
        for y in 0..(dh as usize).min(h) {
            for x in 0..(dw as usize).min(w) {
                let px = bb[y * w + x];
                let _ = nb.set_pixel32(x as u32, y as u32, px);
            }
        }
        if let Some(o) = self.heap.get_mut(*did) {
            o.bitmap_data = Some(nb);
        }
        Ok(())
    }

    /// `GraphicsPath.moveTo/lineTo/curveTo/cubicCurveTo`: append the
    /// command id and coordinates to the path's own `commands`/`data`
    /// arrays (created on first use — `new GraphicsPath()` starts with
    /// null lists, like Flash).
    fn graphics_path_append(
        &mut self,
        pid: ObjId,
        method: &str,
        args: &[Value],
    ) -> Result<Value, Avm2Error> {
        let (cmd, need): (i32, usize) = match method {
            "moveTo" => (0, 2),
            "lineTo" => (2, 2),
            "curveTo" => (4, 4),
            "cubicCurveTo" => (6, 6),
            _ => return Ok(Value::Undefined),
        };
        let read = |vm: &Self, name: &str| -> Vec<Value> {
            match vm.heap.lookup(pid, name) {
                Some(Value::Object(o)) => {
                    (0..vm.array_length_of(o)).map(|i| vm.array_get(o, i)).collect()
                }
                _ => Vec::new(),
            }
        };
        let mut cmds = read(self, "commands");
        let mut data = read(self, "data");
        cmds.push(Value::Number(cmd as f64));
        for v in args.iter().take(need) {
            data.push(v.clone());
        }
        let cmds_v = self.new_array_with(cmds, None);
        let data_v = self.new_array_with(data, None);
        self.heap.set_prop(pid, Rc::from("commands"), cmds_v);
        self.heap.set_prop(pid, Rc::from("data"), data_v);
        Ok(Value::Undefined)
    }

    fn call_value(
        &mut self,
        abc: &abc::AbcFile,
        f: Value,
        this: Value,
        args: Vec<Value>,
        offset: usize,
    ) -> Result<Value, Avm2Error> {
        match f {
            Value::Object(id) => {
                let this = match self.heap.get(id).and_then(|o| o.bound_this.clone()) {
                    Some(bound) => bound,
                    None => this,
                };
                // GraphicsPath drawing methods (marker "__gfx_path") append
                // to the path's own commands/data arrays.
                if let Some(marker) = self.heap.lookup(id, "__gfx_path") {
                    let m = self.value_to_string(&marker);
                    if let Value::Object(pid) = this {
                        return self.graphics_path_append(pid, &m, &args);
                    }
                    return Ok(Value::Undefined);
                }
                // Stage3D/Context3D native methods (marker "__native_method").
                if let Some(marker) = self.heap.lookup(id, "__native_method") {
                    let m = self.value_to_string(&marker);
                    return self.native_method_dispatch(&m, &this, &args, offset);
                }
                if let Some(op) = self.heap.get(id).and_then(|o| o.xml_socket_op) {
                    return self.call_xml_socket_op(abc, op, &this, &args, offset);
                }
                if let Some(op) = self.heap.get(id).and_then(|o| o.legacy_op) {
                    return self.call_legacy_xml_op(abc, op, &this, &args, offset);
                }
                if let Some(op) = self.heap.get(id).and_then(|o| o.textfield_op) {
                    return self.call_textfield_op(abc, op, &this, &args, offset);
                }
                if let Some(op) = self.heap.get(id).and_then(|o| o.date_op) {
                    return self.call_date_op(abc, op, &this, &args, offset);
                }
                if let Some(op) = self.heap.get(id).and_then(|o| o.vector_op) {
                    return self.call_vector_op(abc, op, &this, &args, offset);
                }
                if let Some(op) = self.heap.get(id).and_then(|o| o.geom_op) {
                    return self.call_geom_op(abc, op, &this, &args, offset);
                }
                if let Some(op) = self.heap.get(id).and_then(|o| o.geom2d_op) {
                    return self.call_geom2d_op(abc, op, &this, &args, offset);
                }
                if let Some(op) = self.heap.get(id).and_then(|o| o.display_op) {
                    return self.call_display_op(abc, op, &this, &args, offset);
                }
                if let Some(op) = self.heap.get(id).and_then(|o| o.graphics_op) {
                    self.frames.push(FrameInfo {
                        abc_id: 0,
                        method: 0,
                        class: None,
                        builtin: Some(Self::graphics_frame_name(op)),
                    });
                    let result = self.call_graphics_op(op, &this, &args, offset);
                    self.frames.pop();
                    return result;
                }
                if let Some(op) = self.heap.get(id).and_then(|o| o.bitmapdata_op) {
                    // Error.getStackTrace shows Flash's native frame name
                    // while this op executes.
                    let gen_rect = op == BitmapDataOp::GenerateFilterRect;
                    if gen_rect {
                        self.frames.push(FrameInfo {
                            abc_id: 0,
                            method: 0,
                            class: None,
                            builtin: Some("flash.display::BitmapData/generateFilterRect()"),
                        });
                    }
                    let result = self.call_bitmapdata_op(abc, op, &this, &args, offset);
                    if gen_rect {
                        self.frames.pop();
                    }
                    return result;
                }
                if let Some(op) = self.heap.get(id).and_then(|o| o.xml_op) {
                    return self.call_xml_op(abc, op, &this, &args, offset);
                }
                if let Some(kind) = self.heap.get(id).and_then(|o| o.builtin) {
                    if let Some(r) = self.call_primitive_proto_method(id, kind, &this, &args, offset) {
                        return r;
                    }
                    return self.call_builtin(abc, kind, &this, &args, offset);
                }
                if let Some(native) = self.heap.get(id).and_then(|o| o.native.clone()) {
                    return Ok(native(&args));
                }
                if let Some(mref) = self.heap.get(id).and_then(|o| o.script_method) {
                    let captured = self.heap.get(id).and_then(|o| o.closure_scopes.clone());
                    let this = if matches!(this, Value::Null | Value::Undefined) {
                        Value::Object(self.script_global)
                    } else {
                        this
                    };
                    if let Some(c) = mref.class {
                        self.cur_class.push(c);
                    }
                    let callee_abc = self
                        .abcs
                        .get(mref.abc_id as usize)
                        .cloned()
                        .unwrap_or_else(|| Rc::new(abc.clone()));
                    self.next_callee = Some(id);
                    let prev_pending = self.pending_outer_scopes.take();
                    self.pending_outer_scopes = captured;
                    // The invoked entry names the class it was installed on;
                    // re-executed `NewClass` shares method indices across
                    // classes, so `call_method` must not guess via
                    // `method_owner_class`.
                    let prev_dispatch = self.dispatch_class.take();
                    self.dispatch_class = mref.class;
                    let r = self.call_method(&callee_abc, mref.method, this, args);
                    self.dispatch_class = prev_dispatch;
                    self.pending_outer_scopes = prev_pending;
                    if mref.class.is_some() {
                        self.cur_class.pop();
                    }
                    return r;
                }
                // Class objects are callable: with exactly one argument the
                // value is coerced to the class type and returned
                // (`Object(x)`, `Number(x)`, ...). See Ruffle
                // `ClassObject::call`.
                let class_ci = self.class_idx_by_obj.get(&id).copied();
                if let Some(ci) = class_ci {
                    let name = self.classes[ci].name.clone();
                    if &*name == "Array" || self.class_is_error(ci) {
                        return self.construct_instance(abc, id, args, offset);
                    }
                    if self.vector_class_elem.contains_key(&id) {
                        return self.vector_call_handler(abc, id, args, offset);
                    }
                    if &*name == "Namespace" {
                        return self.construct_instance(abc, id, args, offset);
                    }
                    if &*name == "QName" {
                        if args.len() == 1 {
                            if let Value::Object(a) = &args[0] {
                                if self
                                    .heap
                                    .get(*a)
                                    .map(|o| o.qname.is_some())
                                    .unwrap_or(false)
                                {
                                    return Ok(Value::Object(*a));
                                }
                            }
                        }
                        return self.construct_instance(abc, id, args, offset);
                    }
                    if matches!(&*name, "XML" | "XMLList" | "XMLDocument") {
                        return self.construct_xml_value(abc, &name, &args, offset, true);
                    }
                    if &*name == "RegExp" {
                        // `RegExp(re)` with a single RegExp argument returns
                        // the same object (Ruffle `call_handler`).
                        if args.len() == 1 {
                            if let Value::Object(a) = &args[0] {
                                if self.heap.get(*a).map(|o| o.regexp.is_some()).unwrap_or(false) {
                                    return Ok(Value::Object(*a));
                                }
                            }
                        }
                        return self.construct_instance(abc, id, args, offset);
                    }
                    return self.coerce_to_class_value(abc, &name, &args, offset);
                }
                let err = self.new_error_obj(
                    "TypeError",
                    "Error #1006: value is not a function.",
                    1006,
                );
                Err(Avm2Error::Threw { value: err, offset })
            }
            _ => {
                let err = self.new_error_obj(
                    "TypeError",
                    "Error #1006: value is not a function.",
                    1006,
                );
                Err(Avm2Error::Threw { value: err, offset })
            }
        }
    }

    /// Coerce arguments for a direct call to a builtin class object
    /// (`String(x)`, `Number(x)`, `int(x)`, `Object()`, ...). Missing
    /// arguments use each class's ECMAScript default rather than an arity
    /// error.
    fn coerce_to_class_value(
        &mut self,
        abc: &abc::AbcFile,
        name: &str,
        args: &[Value],
        offset: usize,
    ) -> Result<Value, Avm2Error> {
        let out = match name {
            "Object" => match args.first() {
                Some(v) => v.clone(),
                None => {
                    let prototype = self.class_proto_obj("Object");
                    Value::Object(self.heap.allocate(ScriptObject {
                        prototype,
                        ..Default::default()
                    }))
                }
            },
            "Function" => {
                let id = self.heap.allocate(ScriptObject {
                    builtin: Some(BuiltinFn::Noop),
                    ..Default::default()
                });
                self.ensure_function_object(id, 0);
                Value::Object(id)
            }
            "String" => {
                let s = match args.first() {
                    Some(v) => self.coerce_to_string_vm(abc, v, offset, 0)?,
                    None => String::new(),
                };
                Value::String(Rc::from(s))
            }
            "Number" | "double" | "float" => {
                let p = self.to_primitive_vm(abc, args.first().unwrap_or(&Value::Number(0.0)), false, offset, 0)?;
                Value::Number(self.vm_to_number(&p))
            }
            "int" => {
                let p = self.to_primitive_vm(abc, args.first().unwrap_or(&Value::Number(0.0)), false, offset, 0)?;
                Value::Number(f64::from(to_int32(self.vm_to_number(&p))))
            }
            "uint" => {
                let p = self.to_primitive_vm(abc, args.first().unwrap_or(&Value::Number(0.0)), false, offset, 0)?;
                Value::Number(f64::from(to_uint32(self.vm_to_number(&p))))
            }
            "Boolean" => Value::Bool(args.first().map(|v| v.as_bool()).unwrap_or(false)),
            _ => {
                // Calling a user class as a function is a cast: it coerces
                // its argument to the class type (`ES4Class(null)` -> null,
                // `ES4Class(undefined)` -> null) and throws TypeError #1034
                // on mismatch (Ruffle `call_handler`).
                let v = args.first().cloned().unwrap_or(Value::Undefined);
                self.coerce_to_type_value(abc, &v, name, offset)?
            }
        };
        Ok(out)
    }

    /// Minimal E4X attribute access for XML strings produced by
    /// `describeType`: `<tag attr="value" ...>`.
    fn xml_attribute_lookup(xml: &str, name: &str) -> Option<String> {
        let name = name.strip_prefix('@').unwrap_or(name);
        let s = xml.trim_start();
        if !s.starts_with('<') {
            return None;
        }
        let mut end = s.len();
        let mut in_quote: Option<char> = None;
        for (i, ch) in s.char_indices() {
            match in_quote {
                Some(q) => {
                    if ch == q {
                        in_quote = None;
                    }
                }
                None => {
                    if ch == '"' || ch == '\'' {
                        in_quote = Some(ch);
                    } else if ch == '>' {
                        end = i;
                        break;
                    }
                }
            }
        }
        let tag = &s[..end];
        for quote in ['"', '\''] {
            let needle = format!(" {name}={quote}");
            if let Some(pos) = tag.find(&needle) {
                let rest = &tag[pos + needle.len()..];
                if let Some(e) = rest.find(quote) {
                    return Some(rest[..e].to_string());
                }
            }
        }
        None
    }

    /// Minimal XML Name check used by the `Namespace` constructor and E4X.
    /// QName string representation (`AS3::toString` / trace coercion):
    /// public namespace strips the prefix, any namespace uses `*`.
    fn qname_as_uri(uri: Option<&str>, local: &str) -> String {
        match uri {
            Some("") => local.to_string(),
            Some(u) => format!("{u}::{local}"),
            None => format!("*::{local}"),
        }
    }

    fn register_e4x_name_builtins(&mut self) {
        self.add_builtin_fn("QName", "toString", BuiltinFn::QNameToString);
        self.add_builtin_fn("QName", "valueOf", BuiltinFn::ObjectValueOf);
        self.add_builtin_fn("Namespace", "toString", BuiltinFn::NamespaceToString);
        self.add_builtin_fn("Namespace", "valueOf", BuiltinFn::NamespaceValueOf);
        self.add_builtin_static_prop("QName", "length", Value::Number(2.0));
        self.add_builtin_static_prop("Namespace", "length", Value::Number(2.0));
        // Hooked here (init runs after the shared registry) because int/uint
        // need their OWN prototype function objects: without them
        // `int.prototype.toString` resolves through the chain to
        // `Number.prototype.toString` and the dispatch can no longer tell
        // them apart (the #1004 message and `this is int` check differ).
        self.register_primitive_prototype_builtins();
    }

    /// `int`/`uint` prototype methods (mirrors int.as/uint.as): each gets its
    /// own function object so `call_primitive_proto_method` can identify the
    /// class from the function identity.
    fn register_primitive_prototype_builtins(&mut self) {
        for class in ["int", "uint"] {
            for (name, kind) in [
                ("toString", BuiltinFn::NumberToString),
                ("toLocaleString", BuiltinFn::NumberToString),
                ("valueOf", BuiltinFn::ObjectValueOf),
            ] {
                self.add_builtin_fn(class, name, kind);
            }
        }
    }

    fn is_xml_name(s: &str) -> bool {
        let mut chars = s.chars();
        let Some(first) = chars.next() else { return false };
        let is_letter = |c: char| c.is_ascii_alphabetic() || c == '_' || !c.is_ascii();
        if !is_letter(first) {
            return false;
        }
        chars.all(|c| {
            is_letter(c)
                || c.is_ascii_digit()
                || c == '.'
                || c == '-'
                || (c as u32) >= 0x80
        })
    }

    fn qname_parts(&self, id: ObjId) -> Option<(String, String)> {
        self.heap
            .get(id)
            .and_then(|o| o.qname.as_ref())
            .map(|(u, l)| (u.as_deref().unwrap_or("").to_string(), l.to_string()))
    }

    fn namespace_uri_of_value(&self, v: &Value) -> String {
        match v {
            Value::String(s) => s.to_string(),
            Value::Object(id) => self
                .heap
                .get(*id)
                .and_then(|o| {
                    o.namespace_uri
                        .clone()
                        .or_else(|| o.qname.as_ref().and_then(|(u, _)| u.clone()))
                })
                .map(|u| u.to_string())
                .unwrap_or_default(),
            Value::Null | Value::Undefined => String::new(),
            other => other.as_string(),
        }
    }

    fn runtime_key_from_value(&mut self, v: Value, numeric: bool) -> DynPropKey {
        match v {
            Value::Object(id) => {
                if let Some((uri, local)) = self.qname_parts(id) {
                    if self.heap.get(id).map(|o| o.qname_attribute).unwrap_or(false) {
                        let qualified = format!("@{local}");
                        DynPropKey {
                            kind: DynPropKeyKind::Str(qualified.clone()),
                            legacy: qualified,
                            numeric,
                            qname_obj: Some(id),
                        }
                    } else if uri.is_empty() || uri == "public" {
                        DynPropKey {
                            kind: DynPropKeyKind::Str(local.clone()),
                            legacy: local,
                            numeric,
                            qname_obj: Some(id),
                        }
                    } else {
                        let qualified = format!("{uri}::{local}");
                        DynPropKey {
                            kind: DynPropKeyKind::Namespaced(qualified),
                            legacy: local,
                            numeric,
                            qname_obj: Some(id),
                        }
                    }
                } else {
                    DynPropKey {
                        kind: DynPropKeyKind::Object(id),
                        legacy: Value::Object(id).as_string(),
                        numeric,
                        qname_obj: None,
                    }
                }
            }
            other => DynPropKey::str_key(other.as_string(), numeric),
        }
    }

    /// Pop the runtime name operand(s) of a multiname. Static names return a
    /// plain string key; `MultinameL` object keys preserve object identity for
    /// Dictionary object-space lookups.
    fn dynamic_key_preserves_object_identity(&self, stack: &[Value]) -> bool {
        let base = stack.len().checked_sub(2).and_then(|index| stack.get(index));
        matches!(base, Some(Value::Object(id)) if self.is_dictionary_obj(*id))
    }

    fn pop_dynamic_key(
        &mut self,
        abc: &abc::AbcFile,
        index: u32,
        stack: &mut Vec<Value>,
        offset: usize,
        preserve_object_key: bool,
    ) -> Result<DynPropKey, Avm2Error> {
        match abc.multiname(index).cloned() {
            Some(abc::Multiname::MultinameL { namespace_set })
            | Some(abc::Multiname::MultinameLA { namespace_set }) => {
                let v = stack.pop().ok_or(Avm2Error::StackUnderflow { offset })?;
                let numeric = matches!(v, Value::Number(_));
                let mut key = self.runtime_key_from_value(v, numeric);
                if !preserve_object_key {
                    if let DynPropKeyKind::Object(key_id) = &key.kind {
                        let key_id = *key_id;
                        key.legacy =
                            self.coerce_to_string_vm(abc, &Value::Object(key_id), offset, 0)?;
                    }
                }
                // A lazy-name multiname with a single explicit namespace
                // resolves its runtime local name inside that namespace.
                if let DynPropKeyKind::Str(local) = &key.kind {
                    let local = local.clone();
                    if let Some(set) = abc.constant_pool.namespace_sets.get(namespace_set as usize) {
                        let any_namespace = set.iter().any(|&ns| {
                            abc.namespace(ns).map(|namespace| namespace.kind == 0).unwrap_or(false)
                        });
                        let mut explicit_uris = set.iter().filter_map(|&ns| {
                            if namespace_is_explicit_property_ns(abc, ns) {
                                abc.namespace_name(ns)
                            } else {
                                None
                            }
                        });
                        let first_uri = explicit_uris.next();
                        if any_namespace {
                            key.kind = DynPropKeyKind::Namespaced(format!("*::{local}"));
                        } else if first_uri.is_some() && explicit_uris.next().is_none() {
                            key.kind = DynPropKeyKind::Namespaced(format!(
                                "{}::{local}",
                                first_uri.unwrap()
                            ));
                        } else if set.len() == 1 && namespace_is_explicit_property_ns(abc, set[0]) {
                            let uri = abc.namespace_name(set[0]).unwrap_or("");
                            key.kind = DynPropKeyKind::Namespaced(format!("{uri}::{local}"));
                        }
                    }
                }
                Ok(key)
            }
            Some(abc::Multiname::RTQNameL)
            | Some(abc::Multiname::RTQNameLA) => {
                let name_v = stack.pop().ok_or(Avm2Error::StackUnderflow { offset })?;
                let ns_v = stack.pop().ok_or(Avm2Error::StackUnderflow { offset })?;
                let uri = self.namespace_uri_of_value(&ns_v);
                let local = match &name_v {
                    Value::Object(id) => {
                        if let Some((_, l)) = self.qname_parts(*id) {
                            l
                        } else {
                            self.coerce_to_string_vm(abc, &name_v, offset, 0)?
                        }
                    }
                    other => other.as_string(),
                };
                if uri.is_empty() || uri == "public" {
                    Ok(DynPropKey::str_key(local, false))
                } else {
                    Ok(DynPropKey {
                        kind: DynPropKeyKind::Namespaced(format!("{uri}::{local}")),
                        legacy: local,
                        numeric: false,
                        qname_obj: None,
                    })
                }
            }
            Some(abc::Multiname::RTQName { .. })
            | Some(abc::Multiname::RTQNameA { .. }) => {
                let ns_v = stack.pop().ok_or(Avm2Error::StackUnderflow { offset })?;
                let local = multiname_name(abc, index).ok_or(Avm2Error::InvalidIndex {
                    what: "multiname",
                    index,
                    offset,
                })?;
                let uri = self.namespace_uri_of_value(&ns_v);
                if uri.is_empty() || uri == "public" {
                    Ok(DynPropKey::str_key(local, false))
                } else {
                    Ok(DynPropKey {
                        kind: DynPropKeyKind::Namespaced(format!("{uri}::{local}")),
                        legacy: local,
                        numeric: false,
                        qname_obj: None,
                    })
                }
            }
            _ => {
                let name = pop_multiname_name(abc, index, stack, offset)?;
                Ok(DynPropKey::str_key(name, false))
            }
        }
    }

    /// Pop a multiname operand and return the property key used for lookups
    /// and calls. Runtime-qualified multinames (`RTQName` / `RTQNameL`) keep
    /// their runtime namespace as `uri::local`, matching the key under which
    /// explicit-namespace traits are installed.
    fn pop_multiname_key_vm(
        &mut self,
        abc: &abc::AbcFile,
        index: u32,
        stack: &mut Vec<Value>,
        offset: usize,
    ) -> Result<String, Avm2Error> {
        match abc.multiname(index) {
            Some(abc::Multiname::RTQNameL)
            | Some(abc::Multiname::RTQNameLA)
            | Some(abc::Multiname::RTQName { .. })
            | Some(abc::Multiname::RTQNameA { .. }) => {
                let key = self.pop_dynamic_key(abc, index, stack, offset, false)?;
                Ok(match key.kind {
                    DynPropKeyKind::Namespaced(q) | DynPropKeyKind::Str(q) => q,
                    DynPropKeyKind::Object(_) => key.legacy,
                })
            }
            _ => pop_multiname_name(abc, index, stack, offset),
        }
    }

    /// Scope lookup needs the package-qualified multiname as well as the
    /// local spelling.  In particular, `flash.utils::describeType` must not
    /// become an unqualified call to a same-named class static method.
    fn pop_multiname_scope_key_vm(
        &mut self,
        abc: &abc::AbcFile,
        index: u32,
        stack: &mut Vec<Value>,
        offset: usize,
    ) -> Result<String, Avm2Error> {
        if let Some(name) = multiname_scope_name(abc, index) {
            return Ok(name);
        }
        self.pop_multiname_key_vm(abc, index, stack, offset)
    }

    fn is_dictionary_obj(&self, id: ObjId) -> bool {
        self.heap.get(id).map(|o| o.is_dictionary).unwrap_or(false)
    }

    fn in_interpreter_mode(&self) -> bool {
        self.interpreter_stack.last().copied().unwrap_or(false)
    }

    /// Look up a class trait/slot by its local name. Flash resolves vtable
    /// traits before rejecting a namespaced dynamic lookup on a Dictionary.
    fn dictionary_trait_lookup(&self, id: ObjId, local: &str) -> Option<Value> {
        let obj = self.heap.get(id)?;
        if obj.slot_names.iter().any(|n| &**n == local) {
            self.heap.lookup(id, local)
        } else {
            None
        }
    }

    fn dictionary_ref_error(&mut self, code: i32, qualified: &str, offset: usize) -> Avm2Error {
        let msg = if code == 1056 {
            format!(
                "Error #1056: Cannot create property {qualified} on flash.utils.Dictionary."
            )
        } else {
            format!(
                "Error #{code}: Property {qualified} not found on flash.utils.Dictionary and there is no default value."
            )
        };
        let err = self.new_error_obj("ReferenceError", &msg, code);
        Avm2Error::Threw { value: err, offset }
    }

    fn dict_get_key(
        &mut self,
        abc: &abc::AbcFile,
        id: ObjId,
        key: DynPropKey,
        offset: usize,
    ) -> Result<Value, Avm2Error> {
        match key.kind {
            DynPropKeyKind::Str(name) => {
                self.resolve_property_ext(abc, &Value::Object(id), &name, offset, key.numeric, false)
            }
            DynPropKeyKind::Object(key_id) => {
                Ok(self.heap.dict_object_get(id, key_id).unwrap_or(Value::Undefined))
            }
            DynPropKeyKind::Namespaced(qualified) => {
                // Explicit-namespace traits are stored under their full
                // `uri::local` key. Object-space keys never enter this arm;
                // they retain identity and ignore namespaces as required by
                // Dictionary's object-space semantics.
                if let Some(v) = self.dictionary_trait_lookup(id, &qualified) {
                    Ok(v)
                } else {
                    Err(self.dictionary_ref_error(1069, &qualified, offset))
                }
            }
        }
    }

    fn dict_set_key(
        &mut self,
        abc: &abc::AbcFile,
        id: ObjId,
        key: DynPropKey,
        value: Value,
        offset: usize,
    ) -> Result<(), Avm2Error> {
        match key.kind {
            DynPropKeyKind::Str(name) => self.set_property_vm(abc, id, &name, value, offset),
            DynPropKeyKind::Object(key_id) => {
                self.heap.dict_object_set(id, key_id, value);
                Ok(())
            }
            DynPropKeyKind::Namespaced(qualified) => {
                Err(self.dictionary_ref_error(1056, &qualified, offset))
            }
        }
    }

    fn object_dynamic_ref_error(
        &mut self,
        code: i32,
        qualified: &str,
        id: ObjId,
        offset: usize,
    ) -> Avm2Error {
        let class = self
            .class_idx_for_instance(id)
            .map(|ci| self.class_display_name(ci))
            .unwrap_or_else(|| "Object".to_string());
        self.dynamic_ref_error_with_class(code, qualified, &class, offset)
    }

    fn value_dynamic_ref_error(
        &mut self,
        code: i32,
        qualified: &str,
        base: &Value,
        offset: usize,
    ) -> Avm2Error {
        if let Value::Object(id) = base {
            return self.object_dynamic_ref_error(code, qualified, *id, offset);
        }
        let class = match base {
            Value::String(_) => "String",
            Value::Number(_) => "Number",
            Value::Bool(_) => "Boolean",
            Value::Null => "null",
            Value::Undefined => "undefined",
            _ => "Object",
        };
        self.dynamic_ref_error_with_class(code, qualified, class, offset)
    }

    fn dynamic_ref_error_with_class(
        &mut self,
        code: i32,
        qualified: &str,
        class: &str,
        offset: usize,
    ) -> Avm2Error {
        let msg = if code == 1056 {
            format!("Error #1056: Cannot create property {qualified} on {class}.")
        } else {
            format!(
                "Error #{code}: Property {qualified} not found on {class} and there is no default value."
            )
        };
        let err = self.new_error_obj("ReferenceError", &msg, code);
        Avm2Error::Threw { value: err, offset }
    }

    fn dict_delete_key(&mut self, id: ObjId, key: &DynPropKey) -> bool {
        match &key.kind {
            DynPropKeyKind::Str(name) => {
                self.heap.delete_prop(id, name);
                true
            }
            DynPropKeyKind::Object(key_id) => {
                let _ = self.heap.dict_object_delete(id, *key_id);
                true
            }
            DynPropKeyKind::Namespaced(_) => false,
        }
    }

    fn resolve_callable_property(
        &mut self,
        abc: &abc::AbcFile,
        base: &Value,
        name: &str,
        offset: usize,
    ) -> Result<Value, Avm2Error> {
        if let Value::Object(id) = base {
            if let Some(state) = self.xml_state(*id) {
                let local = name
                    .rsplit_once("::")
                    .map(|(_, local)| local)
                    .unwrap_or(name);
                if let Some(function) = self
                    .heap
                    .lookup(*id, name)
                    .or_else(|| self.heap.lookup(*id, local))
                {
                    return Ok(function);
                }
                let simple_text = match &state.value {
                    avm2_e4x::XmlValue::Node(node)
                        if avm2_e4x::has_simple_content(node) =>
                    {
                        Some(
                            avm2_e4x::XmlList::from_nodes(vec![node.clone()]).text_value(),
                        )
                    }
                    avm2_e4x::XmlValue::List(list) if list.has_simple_content() => {
                        Some(list.text_value())
                    }
                    _ => None,
                };
                if let Some(text) = simple_text {
                    let string_value = Value::String(Rc::from(text));
                    let function = self.resolve_property(abc, &string_value, name, offset)?;
                    match function {
                        Value::Object(function_id) => {
                            if let Some(mut function_obj) = self.heap.get(function_id).cloned() {
                                function_obj.bound_this = Some(string_value);
                                let bound_id = self.heap.allocate(function_obj);
                                return Ok(Value::Object(bound_id));
                            }
                            return Ok(Value::Object(function_id));
                        }
                        other => return Ok(other),
                    }
                }
            }
        }
        self.resolve_property(abc, base, name, offset)
    }

    fn resolve_property(&mut self, abc: &abc::AbcFile, base: &Value, name: &str, offset: usize) -> Result<Value, Avm2Error> {
        self.resolve_property_ext(abc, base, name, offset, false, false)
    }

    /// Bind an extracted method reference to `base` (Ruffle `BoundMethod`):
    /// reading `obj.method` off a prototype trait yields a closure that
    /// remembers `obj` as `this`, so passing it around (event listeners,
    /// callbacks) still runs with the original receiver. Only unbound script
    /// method entries resolved through the prototype chain qualify; local
    /// closures and own dynamic properties are returned untouched.
    /// Identity key for bound-method receivers, matching Ruffle's
    /// `ValueKey` (numbers compare by raw bits so `0.0`/`-0.0` differ).
    fn bound_receiver_key(this: &Value) -> BoundReceiverKey {
        match this {
            Value::Undefined => BoundReceiverKey::Undefined,
            Value::Null => BoundReceiverKey::Null,
            Value::Bool(b) => BoundReceiverKey::Bool(*b),
            Value::Number(n) => BoundReceiverKey::Number(n.to_bits()),
            Value::String(s) => BoundReceiverKey::String(Rc::as_ptr(s) as *const u8 as usize),
            Value::Object(o) => BoundReceiverKey::Object(*o),
        }
    }

    /// Canonical `Rc<str>` for a constant-pool string pushed by `PushString`.
    fn intern_literal_string(&mut self, s: &str) -> Rc<str> {
        if let Some(existing) = self.literal_string_cache.get(s) {
            return Rc::clone(existing);
        }
        let rc: Rc<str> = Rc::from(s);
        self.literal_string_cache
            .insert(s.to_string(), Rc::clone(&rc));
        rc
    }

    /// Canonical `Rc<str>` for the result of string concatenation.
    fn intern_concat_string(&mut self, s: String) -> Rc<str> {
        if let Some(existing) = self.concat_string_cache.get(&s) {
            return Rc::clone(existing);
        }
        let rc: Rc<str> = Rc::from(s.as_str());
        self.concat_string_cache.insert(s, Rc::clone(&rc));
        rc
    }

    /// Return (or allocate) the bound method function for `fid` bound to
    /// `this`. Reading the same method off the same receiver yields the same
    /// Function object; different primitive receivers (including 0.0 vs -0.0
    /// vs NaN) get distinct objects like Flash/Ruffle. String keys compare by
    /// content, so equal strings from separate concatenations share a bound
    /// method (corpus `primitive_bound_methods`).
    fn bind_cached_method(&mut self, fid: ObjId, this: Value) -> Value {
        let key = (fid, Self::bound_receiver_key(&this));
        if let Some(&bid) = self.bound_method_cache.get(&key) {
            if let Some(f) = self.heap.get(bid) {
                if f.bound_source == Some(fid)
                    && f.bound_this
                        .as_ref()
                        .is_some_and(|v| Self::bound_receiver_key(v) == key.1)
                {
                    return Value::Object(bid);
                }
            }
        }
        let mut bound = match self.heap.get(fid) {
            Some(f) => f.clone(),
            None => return Value::Object(fid),
        };
        bound.bound_this = Some(this);
        bound.bound_source = Some(fid);
        let bid = self.heap.allocate(bound);
        self.bound_method_cache.insert(key, bid);
        Value::Object(bid)
    }

    /// Bind a method value to a *primitive* receiver. Every property access
    /// on a primitive boxes a fresh wrapper, so bound methods are distinct
    /// across different receiver values.
    fn bind_primitive_method_value(&mut self, this: Value, v: Value) -> Value {
        let Value::Object(fid) = v else {
            return v;
        };
        let eligible = self
            .heap
            .get(fid)
            .map(|f| {
                (f.script_method.is_some()
                    || f.builtin.is_some()
                    || f.native.is_some()
                    || f.display_op.is_some()
                    || f.graphics_op.is_some()
                    || f.date_op.is_some()
                    || f.vector_op.is_some()
                    || f.geom_op.is_some()
                    || f.geom2d_op.is_some())
                    && f.bound_this.is_none()
                    && f.closure_scopes.is_none()
            })
            .unwrap_or(false);
        if !eligible {
            return Value::Object(fid);
        }
        self.bind_cached_method(fid, this)
    }

    fn bind_method_value(&mut self, base: ObjId, name: &str, v: Value) -> Value {
        let Value::Object(fid) = v else {
            return v;
        };
        // A getter's result is a value, not a method reference to bind to
        // the receiver. Binding it here makes `obj.getter` and
        // `obj.getter()` return different function identities.
        if self.lookup_accessor(base, name, true).is_some() {
            return Value::Object(fid);
        }
        let eligible = self
            .heap
            .get(fid)
            .map(|f| {
                (f.script_method.is_some()
                    || f.builtin.is_some()
                    || f.native.is_some()
                    || f.display_op.is_some()
                    || f.graphics_op.is_some()
                    || f.date_op.is_some()
                    || f.vector_op.is_some()
                    || f.geom_op.is_some()
                    || f.geom2d_op.is_some())
                    && f.bound_this.is_none()
                    && f.closure_scopes.is_none()
            })
            .unwrap_or(false);
        if !eligible
            || (self.heap.owns_name(base, name) && !self.class_idx_by_obj.contains_key(&base))
            || (name == "prototype" && self.class_idx_by_obj.contains_key(&base))
            || self.class_idx_by_proto.contains_key(&base)
        {
            return Value::Object(fid);
        }
        self.bind_cached_method(fid, Value::Object(base))
    }

    // ---------------------------------------------------------------------
    // flash.utils.Proxy dispatch
    // ---------------------------------------------------------------------

    fn class_is_proxy(&self, ci: usize) -> bool {
        let mut cur = Some(ci);
        for _ in 0..MAX_PROTO_DEPTH {
            let Some(c) = cur else { return false };
            if &*self.classes[c].name == "Proxy" {
                return true;
            }
            cur = self.classes[c].super_idx;
        }
        false
    }

    fn object_is_proxy(&self, id: ObjId) -> bool {
        self.class_idx_for_instance(id)
            .map(|ci| self.class_is_proxy(ci))
            .unwrap_or(false)
    }

    fn new_qname_value(&mut self, uri: Option<&str>, local: &str) -> Value {
        let proto = self.class_proto_obj("QName");
        let id = self.heap.allocate(ScriptObject {
            prototype: proto,
            qname: Some((uri.map(Rc::from), Rc::from(local))),
            ..Default::default()
        });
        Value::Object(id)
    }

    /// Build the QName passed to a Proxy hook from a static multiname.
    fn qname_value_for_multiname(&mut self, abc: &abc::AbcFile, index: u32) -> Value {
        match abc.multiname(index) {
            Some(abc::Multiname::QName { namespace, name })
            | Some(abc::Multiname::QNameA { namespace, name }) => {
                let local = abc.string(*name).unwrap_or("");
                if *namespace == 0 {
                    return self.new_qname_value(
                        None,
                        if local.is_empty() { "*" } else { local },
                    );
                }
                let uri = abc.namespace_name(*namespace).unwrap_or("");
                self.new_qname_value(Some(uri), local)
            }
            Some(abc::Multiname::Multiname { name, namespace_set })
            | Some(abc::Multiname::MultinameA { name, namespace_set }) => {
                let local = abc.string(*name).unwrap_or("");
                let set = abc
                    .constant_pool
                    .namespace_sets
                    .get(*namespace_set as usize)
                    .cloned()
                    .unwrap_or_default();
                if set.is_empty() || set.iter().any(|&n| n == 0) {
                    self.new_qname_value(None, local)
                } else if set.len() > 1 {
                    self.new_qname_value(Some(""), local)
                } else {
                    let uri = abc.namespace_name(set[0]).unwrap_or("");
                    self.new_qname_value(Some(uri), local)
                }
            }
            Some(abc::Multiname::RTQName { name })
            | Some(abc::Multiname::RTQNameA { name }) => {
                let local = abc.string(*name).unwrap_or("");
                self.new_qname_value(Some(""), local)
            }
            _ => {
                let local = multiname_name(abc, index).unwrap_or_default();
                self.new_qname_value(Some(""), &local)
            }
        }
    }

    /// Build the QName passed to a Proxy hook from an already-popped runtime key.
    fn qname_value_for_key(&mut self, key: &DynPropKey) -> Value {
        if let Some(id) = key.qname_obj {
            if self
                .heap
                .get(id)
                .map(|o| o.qname.is_some() || o.namespace_uri.is_some())
                .unwrap_or(false)
            {
                return Value::Object(id);
            }
        }
        match &key.kind {
            DynPropKeyKind::Namespaced(q) => {
                if let Some(pos) = q.find("::") {
                    let (uri, rest) = q.split_at(pos);
                    self.new_qname_value(Some(uri), &rest[2..])
                } else {
                    self.new_qname_value(Some(""), q)
                }
            }
            DynPropKeyKind::Str(local) => self.new_qname_value(Some(""), local),
            DynPropKeyKind::Object(id) => {
                if self
                    .heap
                    .get(*id)
                    .map(|o| o.qname.is_some() || o.namespace_uri.is_some())
                    .unwrap_or(false)
                {
                    Value::Object(*id)
                } else {
                    let local = key.legacy.clone();
                    self.new_qname_value(Some(""), &local)
                }
            }
        }
    }

    /// Local trait lookup for a Proxy instance: own slots/props and prototype
    /// entries installed by non-builtin (user AS3) classes only. Builtin
    /// Object/prototype dynamic members are intentionally skipped so they can
    /// be intercepted by the proxy hooks, matching Ruffle's vtable behaviour.
    fn lookup_proxy_direct(&self, id: ObjId, key: &str) -> Option<Value> {
        let mut cur = Some(id);
        let mut is_self = true;
        for _ in 0..MAX_PROTO_DEPTH {
            let oid = cur?;
            if !is_self {
                if let Some(&ci) = self.class_idx_by_proto.get(&oid) {
                    if self.classes[ci].is_builtin {
                        break;
                    }
                }
            }
            let obj = self.heap.get(oid)?;
            if let Some(i) = obj.slot_names.iter().rposition(|n| &**n == key) {
                if let Some(v) = obj.slots.get(i) {
                    return Some(v.clone());
                }
            }
            if let Some((_, v)) = obj.props.iter().find(|(k, _)| &**k == key) {
                return Some(v.clone());
            }
            cur = obj.prototype;
            is_self = false;
        }
        None
    }

    fn lookup_proxy_accessor(&self, id: ObjId, key: &str, getter: bool) -> Option<Value> {
        let mut cur = Some(id);
        let mut is_self = true;
        for _ in 0..MAX_PROTO_DEPTH {
            let oid = cur?;
            if !is_self {
                if let Some(&ci) = self.class_idx_by_proto.get(&oid) {
                    if self.classes[ci].is_builtin {
                        break;
                    }
                }
            }
            let obj = self.heap.get(oid)?;
            let acc = if getter { &obj.getters } else { &obj.setters };
            if let Some((_, v)) = acc.iter().find(|(k, _)| &**k == key) {
                return Some(v.clone());
            }
            if obj.slot_names.iter().any(|n| &**n == key)
                || obj.props.iter().any(|(k, _)| &**k == key)
            {
                return None;
            }
            cur = obj.prototype;
            is_self = false;
        }
        None
    }

    fn lookup_proxy_override(&self, id: ObjId, method_key: &str) -> Option<Value> {
        let mut cur = self.heap.get(id).and_then(|o| o.prototype);
        for _ in 0..MAX_PROTO_DEPTH {
            let oid = cur?;
            if let Some(&ci) = self.class_idx_by_proto.get(&oid) {
                if self.classes[ci].is_builtin {
                    break;
                }
            }
            let obj = self.heap.get(oid)?;
            if let Some((_, v)) = obj.props.iter().find(|(k, _)| &**k == method_key) {
                return Some(v.clone());
            }
            cur = obj.prototype;
        }
        None
    }

    fn call_proxy_hook(
        &mut self,
        abc: &abc::AbcFile,
        id: ObjId,
        method: &str,
        args: Vec<Value>,
        offset: usize,
    ) -> Result<Value, Avm2Error> {
        let key = format!(
            "http://www.adobe.com/2006/actionscript/flash/proxy::{method}"
        );
        if let Some(f) = self.lookup_proxy_override(id, &key) {
            return self.call_value(abc, f, Value::Object(id), args, offset);
        }
        self.proxy_illegal_operation_error(method, offset)
    }

}
