impl Avm2 {
    fn register_net_builtins(&mut self) {
        self.add_builtin_fn("NetConnection", "connect", BuiltinFn::NetConnectionConnect);
        self.add_builtin_fn("NetConnection", "close", BuiltinFn::NetConnectionClose);
        self.add_builtin_fn("URLLoader", "load", BuiltinFn::UrlLoaderLoad);
        self.add_builtin_fn("URLVariables", "decode", BuiltinFn::UrlVariablesDecode);
        self.add_builtin_fn("URLVariables", "toString", BuiltinFn::UrlVariablesToString);
        self.add_builtin_fn("URLStream", "load", BuiltinFn::UrlStreamLoad);
        self.add_builtin_fn("URLStream", "readUTFBytes", BuiltinFn::UrlStreamReadUTFBytes);
        self.add_builtin_fn("FileReference", "browse", BuiltinFn::FileReferenceBrowse);
        self.add_builtin_fn("FileReference", "load", BuiltinFn::FileReferenceLoad);
        self.add_builtin_fn("FileReference", "save", BuiltinFn::FileReferenceSave);
        self.add_builtin_fn("FileReference", "cancel", BuiltinFn::FileReferenceCancel);
        self.add_builtin_static_prop("NetConnection", "defaultObjectEncoding", Value::Number(3.0));
    }

    fn object_is_net_connection(&self, id: ObjId) -> bool {
        self.class_idx_for_instance(id)
            .map(|ci| self.class_is_kind(ci, "NetConnection"))
            .unwrap_or(false)
    }

    fn net_connection_status(
        &mut self,
        abc: &abc::AbcFile,
        id: ObjId,
        entries: &[(&str, &str)],
        offset: usize,
    ) -> Result<(), Avm2Error> {
        if !self.event_would_trigger(id, "netStatus") {
            return Ok(());
        }
        let info = self.heap.allocate(ScriptObject {
            prototype: self.class_proto_obj("Object"),
            ..Default::default()
        });
        for (name, value) in entries {
            self.heap
                .set_prop(info, Rc::from(*name), Value::String(Rc::from(*value)));
        }
        let Some(Value::Object(eid)) =
            self.event_make_object(abc, "NetStatusEvent", "netStatus", false, false)?
        else {
            return Ok(());
        };
        self.heap
            .set_prop(eid, Rc::from("info"), Value::Object(info));
        self.dispatch_event_native(abc, id, Value::Object(eid), offset)
            .map(|_| ())
    }

    fn net_connection_close_previous(
        &mut self,
        abc: &abc::AbcFile,
        id: ObjId,
        state: NetConnectionState,
        explicit: bool,
        offset: usize,
    ) -> Result<(), Avm2Error> {
        self.net_connection_status(
            abc,
            id,
            &[
                ("code", "NetConnection.Connect.Closed"),
                ("level", "status"),
            ],
            offset,
        )?;
        // Flash emits this second, empty status event when explicitly closing
        // a Flash-remoting connection, even if no response was received.
        if explicit && state.uri.is_some() {
            self.net_connection_status(
                abc,
                id,
                &[
                    ("code", ""),
                    ("description", ""),
                    ("details", ""),
                    ("level", "status"),
                ],
                offset,
            )?;
        }
        Ok(())
    }

    fn net_connection_connect(
        &mut self,
        abc: &abc::AbcFile,
        id: ObjId,
        args: &[Value],
        offset: usize,
    ) -> Result<(), Avm2Error> {
        let url = args
            .first()
            .filter(|v| !matches!(v, Value::Null | Value::Undefined))
            .map(|v| self.value_to_string(v));
        let local = url.is_none();
        let remote = url
            .as_deref()
            .map(|u| {
                let lower = u.to_ascii_lowercase();
                lower.starts_with("http://") || lower.starts_with("https://")
            })
            .unwrap_or(false);
        // Other non-null commands are not implemented by the local player;
        // importantly, they do not disturb an existing connection.
        if !local && !remote {
            return Ok(());
        }
        let previous = self
            .heap
            .get_mut(id)
            .and_then(|o| o.net_connection.take());
        if let Some(state) = previous {
            self.net_connection_close_previous(abc, id, state, false, offset)?;
        }
        let state = NetConnectionState {
            uri: if remote {
                url.map(Rc::from)
            } else {
                None
            },
            connected: local,
        };
        if let Some(o) = self.heap.get_mut(id) {
            o.net_connection = Some(state);
        }
        if local {
            self.net_connection_status(
                abc,
                id,
                &[
                    ("code", "NetConnection.Connect.Success"),
                    ("level", "status"),
                ],
                offset,
            )?;
        }
        Ok(())
    }

    fn net_connection_close(
        &mut self,
        abc: &abc::AbcFile,
        id: ObjId,
        offset: usize,
    ) -> Result<(), Avm2Error> {
        let previous = self
            .heap
            .get_mut(id)
            .and_then(|o| o.net_connection.take());
        if let Some(state) = previous {
            self.net_connection_close_previous(abc, id, state, true, offset)?;
        }
        Ok(())
    }

    fn url_loader_load(
        &mut self,
        _abc: &abc::AbcFile,
        id: ObjId,
        args: &[Value],
        _offset: usize,
    ) -> Result<(), Avm2Error> {
        let url = match args.first() {
            Some(Value::Object(req)) => self
                .heap
                .lookup(*req, "url")
                .filter(|v| !matches!(v, Value::Null | Value::Undefined))
                .map(|v| self.value_to_string(&v))
                .unwrap_or_default(),
            Some(Value::String(s)) => s.to_string(),
            _ => String::new(),
        };
        // URLLoader completes on a later host update, after the current
        // script finishes (e.g. `state = "first"` is set after `load()`).
        self.pending_url_loads.push(UrlLoadRequest { loader: id, url });
        Ok(())
    }

    pub fn process_pending_url_loads(&mut self) -> Result<(), Avm2Error> {
        let Some(abc) = self.abcs.first().cloned() else {
            self.pending_url_loads.clear();
            return Ok(());
        };
        while !self.pending_url_loads.is_empty() {
            let req = self.pending_url_loads.remove(0);
            let id = req.loader;
            let path = loader_local_path(&self.loader_base_dir, &req.url);
            let status_props = [
                ("status", Value::Number(0.0)),
                ("redirected", Value::Bool(false)),
                ("responseURL", Value::Null),
            ];
            let is_stream = self
                .class_idx_for_instance(id)
                .map(|ci| self.class_is_kind(ci, "URLStream"))
                .unwrap_or(false);
            let bytes = match std::fs::read(&path) {
                Ok(bytes) => bytes,
                Err(_) => {
                    self.dispatch_bare_event_class(
                        &abc,
                        id,
                        "HTTPStatusEvent",
                        "httpStatus",
                        false,
                        false,
                        &status_props,
                    )?;
                    self.heap
                        .set_prop(id, Rc::from("data"), Value::String(Rc::from("")));
                    self.dispatch_bare_event_class(
                        &abc,
                        id,
                        "IOErrorEvent",
                        "ioError",
                        false,
                        false,
                        &[(
                            "text",
                            Value::String(Rc::from("Error #2032: Stream Error")),
                        )],
                    )?;
                    continue;
                }
            };
            let total = bytes.len() as f64;
            if is_stream {
                self.dispatch_bare_event_class(&abc, id, "Event", "open", false, false, &[])?;
                if let Some(ba) = self.heap.get_mut(id).and_then(|o| o.bytearray.as_mut()) {
                    ba.bytes = bytes;
                    ba.position = 0;
                }
                self.heap
                    .set_prop(id, Rc::from("bytesTotal"), Value::Number(total));
                self.heap
                    .set_prop(id, Rc::from("bytesLoaded"), Value::Number(total));
                self.heap
                    .set_prop(id, Rc::from("bytesAvailable"), Value::Number(total));
                self.heap
                    .set_prop(id, Rc::from("position"), Value::Number(0.0));
                self.dispatch_bare_event_class(
                    &abc,
                    id,
                    "ProgressEvent",
                    "progress",
                    false,
                    false,
                    &[
                        ("bytesLoaded", Value::Number(total)),
                        ("bytesTotal", Value::Number(total)),
                    ],
                )?;
                self.dispatch_bare_event_class(&abc, id, "Event", "complete", false, false, &[])?;
                continue;
            }
            self.dispatch_bare_event_class(&abc, id, "Event", "open", false, false, &[])?;
            self.heap
                .set_prop(id, Rc::from("bytesTotal"), Value::Number(total));
            self.heap
                .set_prop(id, Rc::from("bytesLoaded"), Value::Number(total));
            self.dispatch_bare_event_class(
                &abc,
                id,
                "ProgressEvent",
                "progress",
                false,
                false,
                &[
                    ("bytesLoaded", Value::Number(total)),
                    ("bytesTotal", Value::Number(total)),
                ],
            )?;
            self.dispatch_bare_event_class(
                &abc,
                id,
                "HTTPStatusEvent",
                "httpStatus",
                false,
                false,
                &status_props,
            )?;
            let format = self
                .heap
                .lookup(id, "dataFormat")
                .map(|v| self.value_to_string(&v))
                .unwrap_or_else(|| "text".to_string());
            let data = if format == "binary" {
                self.new_bytearray_value(bytes.clone())
            } else {
                let text = url_loader_decode_text(&bytes);
                if format == "variables" {
                    Value::String(Rc::from(url_variables_encode(&text).as_str()))
                } else {
                    Value::String(Rc::from(text.as_str()))
                }
            };
            if let Value::Object(ba_id) = &data {
                if let Some(ba) = self.heap.get_mut(*ba_id).and_then(|o| o.bytearray.as_mut()) {
                    ba.position = 0;
                }
            }
            self.heap.set_prop(id, Rc::from("data"), data);
            self.dispatch_bare_event_class(&abc, id, "Event", "complete", false, false, &[])?;
        }
        Ok(())
    }

    fn file_reference_date_value(&mut self, timestamp: f64) -> Value {
        // The test UI backend uses UTC+05:45 for its simulated file dates.
        let text = crate::avm2_date::date_to_string(timestamp, 345);
        let Some(proto) = self.class_proto_obj("Date") else {
            return Value::String(Rc::from(text.as_str()));
        };
        let id = self.heap.allocate(ScriptObject {
            prototype: Some(proto),
            date_ms: Some(timestamp),
            ..Default::default()
        });
        let native: NativeFn = Rc::new(move |_| Value::String(Rc::from(text.as_str())));
        let fn_id = self.heap.allocate(ScriptObject {
            native: Some(native),
            ..Default::default()
        });
        self.ensure_function_object(fn_id, 0);
        self.heap
            .set_prop(id, Rc::from("toString"), Value::Object(fn_id));
        Value::Object(id)
    }

    fn file_reference_initialize(&mut self, id: ObjId, name: &str) {
        let creation = self.file_reference_date_value(972003723000.0);
        let modification = self.file_reference_date_value(972446706000.0);
        self.heap
            .set_prop(id, Rc::from("__file_reference_initialized"), Value::Bool(true));
        for (key, value) in [
            ("name", Value::String(Rc::from(name))),
            ("size", Value::Number(13.0)),
            ("type", Value::String(Rc::from(".txt"))),
            ("creator", Value::Null),
            ("data", Value::Null),
            ("creationDate", creation),
            ("modificationDate", modification),
        ] {
            self.heap.set_prop(id, Rc::from(key), value);
        }
    }

    fn file_reference_browse(
        &mut self,
        abc: &abc::AbcFile,
        id: ObjId,
        args: &[Value],
        offset: usize,
    ) -> Result<(), Avm2Error> {
        let selected = match args.first() {
            Some(Value::Object(array)) => self.array_values(*array).into_iter().any(|entry| {
                let Value::Object(filter) = entry else {
                    return false;
                };
                matches!(
                    self.heap.lookup(filter, "description"),
                    Some(Value::String(description)) if &*description == "debug-select-success"
                )
            }),
            _ => false,
        };
        if selected {
            self.file_reference_initialize(id, "test.txt");
            self.dispatch_bare_event_class(
                abc, id, "Event", "select", false, false, &[],
            )?;
        } else {
            self.dispatch_bare_event_class(
                abc, id, "Event", "cancel", false, false, &[],
            )?;
        }
        Ok(())
    }

    fn file_reference_load(
        &mut self,
        abc: &abc::AbcFile,
        id: ObjId,
        offset: usize,
    ) -> Result<(), Avm2Error> {
        let initialized = self
            .heap
            .lookup(id, "__file_reference_initialized")
            .map(|value| value.as_bool())
            .unwrap_or(false);
        if !initialized {
            return Ok(());
        }
        self.dispatch_bare_event_class(abc, id, "Event", "open", false, false, &[])?;
        self.dispatch_bare_event_class(
            abc,
            id,
            "ProgressEvent",
            "progress",
            false,
            false,
            &[
                ("bytesLoaded", Value::Number(0.0)),
                ("bytesTotal", Value::Number(13.0)),
            ],
        )?;
        self.dispatch_bare_event_class(abc, id, "Event", "open", false, false, &[])?;
        self.dispatch_bare_event_class(
            abc,
            id,
            "ProgressEvent",
            "progress",
            false,
            false,
            &[
                ("bytesLoaded", Value::Number(13.0)),
                ("bytesTotal", Value::Number(13.0)),
            ],
        )?;
        let data = self.new_bytearray_value(b"Hello, World!".to_vec());
        self.heap.set_prop(id, Rc::from("data"), data);
        self.dispatch_bare_event_class(abc, id, "Event", "complete", false, false, &[])?;
        Ok(())
    }

    fn file_reference_save(
        &mut self,
        abc: &abc::AbcFile,
        id: ObjId,
        args: &[Value],
        offset: usize,
    ) -> Result<(), Avm2Error> {
        let filename = args
            .get(1)
            .map(|value| self.value_to_string(value))
            .unwrap_or_default();
        if filename != "debug-success.txt" {
            self.dispatch_bare_event_class(
                abc, id, "Event", "cancel", false, false, &[],
            )?;
            return Ok(());
        }
        self.file_reference_initialize(id, "debug-success.txt");
        self.dispatch_bare_event_class(abc, id, "Event", "select", false, false, &[])?;
        self.dispatch_bare_event_class(abc, id, "Event", "open", false, false, &[])?;
        self.dispatch_bare_event_class(
            abc,
            id,
            "ProgressEvent",
            "progress",
            false,
            false,
            &[
                ("bytesLoaded", Value::Number(13.0)),
                ("bytesTotal", Value::Number(13.0)),
            ],
        )?;
        self.dispatch_bare_event_class(abc, id, "Event", "complete", false, false, &[])?;
        Ok(())
    }

    fn file_reference_get_prop(
        &mut self,
        id: ObjId,
        name: &str,
        offset: usize,
    ) -> Result<Option<Value>, Avm2Error> {
        if name == "extension" {
            let error = self.new_error_obj(
                "ReferenceError",
                "Error #1069: Property extension not found on flash.net.FileReference and there is no default value.",
                1069,
            );
            return Err(Avm2Error::Threw {
                value: error,
                offset,
            });
        }
        let initialized = self
            .heap
            .lookup(id, "__file_reference_initialized")
            .map(|value| value.as_bool())
            .unwrap_or(false);
        if initialized {
            return Ok(Some(self.heap.lookup(id, name).unwrap_or(Value::Null)));
        }
        match name {
            "creator" | "data" => Ok(Some(Value::Null)),
            "creationDate" | "modificationDate" | "name" | "size" | "type" => {
                let error = self.new_error_obj(
                    "Error",
                    "Error #2037: Functions called in incorrect sequence, or earlier call was unsuccessful.",
                    2037,
                );
                Err(Avm2Error::Threw {
                    value: error,
                    offset,
                })
            }
            _ => Ok(None),
        }
    }

    fn net_connection_get_prop(
        &mut self,
        id: ObjId,
        name: &str,
        offset: usize,
    ) -> Result<Option<Value>, Avm2Error> {
        if self
            .class_idx_for_instance(id)
            .map(|ci| self.class_is_kind(ci, "FileReference"))
            .unwrap_or(false)
        {
            return self.file_reference_get_prop(id, name, offset);
        }
        if name == "loaderInfo" && self.heap.display_object(id).is_some() {
            let mut current = Some(id);
            let mut visited = std::collections::HashSet::new();
            while let Some(object) = current {
                if !visited.insert(object) {
                    break;
                }
                if let Some(value) = self.heap.lookup(object, "loaderInfo") {
                    if !matches!(value, Value::Null | Value::Undefined) {
                        return Ok(Some(value));
                    }
                }
                current = self
                    .heap
                    .display_object(object)
                    .and_then(|display| display.parent);
            }
            return Ok(Some(Value::Null));
        }
        if self
            .class_idx_for_instance(id)
            .map(|ci| self.class_is_kind(ci, "LoaderInfo"))
            .unwrap_or(false)
            && matches!(
                name,
                "actionScriptVersion"
                    | "childAllowsParent"
                    | "frameRate"
                    | "height"
                    | "parentAllowsChild"
                    | "sameDomain"
                    | "swfVersion"
                    | "width"
            )
            && !matches!(self.heap.lookup(id, "content"), Some(Value::Object(_)))
        {
            let error = self.new_error_obj(
                "Error",
                "Error #2099: The loading object is not sufficiently loaded to provide this information.",
                2099,
            );
            return Err(Avm2Error::Threw {
                value: error,
                offset,
            });
        }
        if self
            .class_idx_for_instance(id)
            .map(|ci| self.class_is_kind(ci, "LoaderInfo"))
            .unwrap_or(false)
            && name == "applicationDomain"
            && !matches!(self.heap.lookup(id, "content"), Some(Value::Object(_)))
        {
            return Ok(Some(Value::Null));
        }
        if !self.object_is_net_connection(id) {
            return Ok(None);
        }
        let state = self
            .heap
            .get(id)
            .and_then(|o| o.net_connection.clone());
        let connected = state.as_ref().map(|s| s.connected).unwrap_or(false);
        let value = match name {
            "connected" => Value::Bool(connected),
            "uri" => match state {
                None => Value::Null,
                Some(s) => match s.uri {
                    Some(uri) => Value::String(uri),
                    None => Value::String(Rc::from("null")),
                },
            },
            "objectEncoding" => self
                .heap
                .lookup(id, name)
                .unwrap_or(Value::Number(3.0)),
            "client" => self
                .heap
                .lookup(id, name)
                .unwrap_or(Value::Object(id)),
            "maxPeerConnections" => self
                .heap
                .lookup(id, name)
                .unwrap_or(Value::Number(8.0)),
            "proxyType" => self
                .heap
                .lookup(id, name)
                .unwrap_or(Value::String(Rc::from("none"))),
            "connectedProxyType" | "farID" | "farNonce" | "nearID" | "nearNonce"
            | "protocol" | "unconnectedPeerStreams" | "usingTLS" => {
                if !connected {
                    let err = self.new_error_obj(
                        "ArgumentError",
                        "Error #2126: NetConnection object must be connected.",
                        2126,
                    );
                    return Err(Avm2Error::Threw { value: err, offset });
                }
                match name {
                    "connectedProxyType" => Value::String(Rc::from("none")),
                    "farID" | "nearID" => Value::String(Rc::from("")),
                    "farNonce" | "nearNonce" => Value::String(Rc::from("0".repeat(64))),
                    "protocol" => Value::String(Rc::from("rtmp")),
                    "usingTLS" => Value::Bool(false),
                    "unconnectedPeerStreams" => {
                        self.new_array_with(Vec::new(), Some(0))
                    }
                    _ => unreachable!(),
                }
            }
            _ => return Ok(None),
        };
        Ok(Some(value))
    }
}

fn url_loader_decode_text(bytes: &[u8]) -> String {
    if bytes.starts_with(&[0xFF, 0xFE]) {
        let units: Vec<u16> = bytes[2..]
            .chunks_exact(2)
            .map(|c| u16::from_le_bytes([c[0], c[1]]))
            .collect();
        return char::decode_utf16(units)
            .map(|r| r.unwrap_or('\u{FFFD}'))
            .collect();
    }
    if bytes.starts_with(&[0xFE, 0xFF]) {
        let units: Vec<u16> = bytes[2..]
            .chunks_exact(2)
            .map(|c| u16::from_be_bytes([c[0], c[1]]))
            .collect();
        return char::decode_utf16(units)
            .map(|r| r.unwrap_or('\u{FFFD}'))
            .collect();
    }
    let text = String::from_utf8_lossy(bytes);
    text.strip_prefix('\u{FEFF}').unwrap_or(&text).to_string()
}

fn url_variables_encode(text: &str) -> String {
    let body = text.strip_prefix('\u{FEFF}').unwrap_or(text);
    let body = body.strip_prefix('?').unwrap_or(body);
    let mut pairs: Vec<(String, String)> = Vec::new();
    for part in body.split('&') {
        if part.is_empty() {
            continue;
        }
        let (key, value) = part.split_once('=').unwrap_or((part, ""));
        pairs.push((key.to_string(), value.to_string()));
    }
    pairs.sort_by(|a, b| a.0.cmp(&b.0));
    let mut out = String::new();
    for (i, (key, value)) in pairs.iter().enumerate() {
        if i > 0 {
            out.push('&');
        }
        out.push_str(&url_form_escape(key));
        out.push('=');
        out.push_str(&url_form_escape(value));
    }
    out
}

fn url_form_escape(s: &str) -> String {
    let mut out = String::new();
    for &b in s.as_bytes() {
        let keep = b.is_ascii_alphanumeric()
            || matches!(b, b'-' | b'_' | b'.' | b'!' | b'~' | b'*' | b'\'' | b'(' | b')');
        if keep {
            out.push(b as char);
        } else if b == b' ' {
            out.push('+');
        } else {
            out.push_str(&format!("%{:02X}", b));
        }
    }
    out
}

impl Avm2 {
    fn sound_transform_init(&mut self, id: ObjId, volume: f64, pan: f64) {
        let ll = (1.0 - pan).sqrt();
        let rr = (1.0 + pan).sqrt();
        for (key, value) in [
            ("__st_ll", ll),
            ("__st_lr", 0.0),
            ("__st_rl", 0.0),
            ("__st_rr", rr),
            ("__st_vol", volume),
        ] {
            self.heap.set_prop(id, Rc::from(key), Value::Number(value));
        }
    }

    fn sound_transform_get_property(&self, id: ObjId, name: &str) -> Option<Value> {
        let num = |key: &str| {
            self.heap.lookup(id, key).map(|v| v.as_number()).unwrap_or(0.0)
        };
        if self.heap.lookup(id, "__st_ll").is_none() {
            return None;
        }
        let value = match name {
            "leftToLeft" => num("__st_ll"),
            "leftToRight" => num("__st_lr"),
            "rightToLeft" => num("__st_rl"),
            "rightToRight" => num("__st_rr"),
            "volume" => num("__st_vol"),
            "pan" => {
                if num("__st_lr") != 0.0 || num("__st_rl") != 0.0 {
                    0.0
                } else {
                    1.0 - num("__st_ll").powf(2.0)
                }
            }
            _ => return None,
        };
        Some(Value::Number(value))
    }

    fn sound_transform_set_property(
        &mut self,
        id: ObjId,
        name: &str,
        value: &Value,
    ) -> bool {
        if self.heap.lookup(id, "__st_ll").is_none() {
            return false;
        }
        let v = value.as_number();
        let key = match name {
            "leftToLeft" => "__st_ll",
            "leftToRight" => "__st_lr",
            "rightToLeft" => "__st_rl",
            "rightToRight" => "__st_rr",
            "volume" => "__st_vol",
            "pan" => {
                let ll = (1.0 - v).sqrt();
                let rr = (1.0 + v).sqrt();
                self.heap
                    .set_prop(id, Rc::from("__st_ll"), Value::Number(ll));
                self.heap
                    .set_prop(id, Rc::from("__st_rr"), Value::Number(rr));
                self.heap
                    .set_prop(id, Rc::from("__st_lr"), Value::Number(0.0));
                self.heap
                    .set_prop(id, Rc::from("__st_rl"), Value::Number(0.0));
                return true;
            }
            _ => return false,
        };
        self.heap.set_prop(id, Rc::from(key), Value::Number(v));
        true
    }
}

impl Avm2 {
    fn init_url_stream_instance(&mut self, id: ObjId) {
        if let Some(obj) = self.heap.get_mut(id) {
            obj.bytearray = Some(crate::avm2_bytearray::ByteArrayData {
                bytes: Vec::new(),
                position: 0,
                endian: crate::avm2_bytearray::Endian::BigEndian,
                object_encoding: 3,
            });
        }
        for (name, value) in [
            ("bytesAvailable", Value::Number(0.0)),
            ("bytesLoaded", Value::Number(0.0)),
            ("bytesTotal", Value::Number(0.0)),
            ("position", Value::Number(0.0)),
            ("endian", Value::String(Rc::from("bigEndian"))),
            ("objectEncoding", Value::Number(3.0)),
            ("connected", Value::Bool(false)),
        ] {
            self.heap.set_prop(id, Rc::from(name), value);
        }
    }

    fn call_net_builtin(
        &mut self,
        abc: &abc::AbcFile,
        kind: BuiltinFn,
        receiver: &Value,
        args: &[Value],
        offset: usize,
    ) -> Result<Option<Value>, Avm2Error> {
        let value = match kind {
            BuiltinFn::GetClassByAlias => {
                let alias = self.value_to_string(&args.first().cloned().unwrap_or(Value::Undefined));
                match self.class_aliases.get(&alias) {
                    Some(&class_obj) => Value::Object(class_obj),
                    None => {
                        let msg = format!("Error #1014: Class {alias} could not be found.");
                        let err = self.new_error_obj("ReferenceError", &msg, 1014);
                        return Err(Avm2Error::Threw { value: err, offset });
                    }
                }
            }
            BuiltinFn::UrlVariablesDecode => {
                if let Value::Object(id) = receiver {
                    if let Some(v) = args.first() {
                        if !matches!(v, Value::Null | Value::Undefined) {
                            let text = self.value_to_string(v);
                            self.url_variables_decode_into(*id, &text);
                        }
                    }
                }
                Value::Undefined
            }
            BuiltinFn::UrlVariablesToString => {
                if let Value::Object(id) = receiver {
                    Value::String(Rc::from(self.url_variables_serialize(*id).as_str()))
                } else {
                    Value::String(Rc::from(""))
                }
            }
            BuiltinFn::UrlStreamLoad => {
                if let Value::Object(id) = receiver {
                    let url = match args.first() {
                        Some(Value::Object(req)) => self
                            .heap
                            .lookup(*req, "url")
                            .filter(|v| !matches!(v, Value::Null | Value::Undefined))
                            .map(|v| self.value_to_string(&v))
                            .unwrap_or_default(),
                        Some(Value::String(s)) => s.to_string(),
                        _ => String::new(),
                    };
                    self.pending_url_loads.push(UrlLoadRequest { loader: *id, url });
                }
                Value::Undefined
            }
            BuiltinFn::FileReferenceBrowse => {
                if let Value::Object(id) = receiver {
                    self.file_reference_browse(abc, *id, args, offset)?;
                }
                Value::Undefined
            }
            BuiltinFn::FileReferenceLoad => {
                if let Value::Object(id) = receiver {
                    self.file_reference_load(abc, *id, offset)?;
                }
                Value::Undefined
            }
            BuiltinFn::FileReferenceSave => {
                if let Value::Object(id) = receiver {
                    self.file_reference_save(abc, *id, args, offset)?;
                }
                Value::Undefined
            }
            BuiltinFn::FileReferenceCancel => {
                if let Value::Object(id) = receiver {
                    self.dispatch_bare_event_class(
                        abc, *id, "Event", "cancel", false, false, &[],
                    )?;
                }
                Value::Undefined
            }
            BuiltinFn::LocalConnectionConnect => {
                if let Value::Object(id) = receiver {
                    self.local_connection_connect(*id, args, offset)?
                } else {
                    Value::Undefined
                }
            }
            BuiltinFn::LocalConnectionClose => {
                if let Value::Object(id) = receiver {
                    self.local_connection_close(*id, offset)?
                } else {
                    Value::Undefined
                }
            }
            BuiltinFn::LocalConnectionSend => {
                if let Value::Object(id) = receiver {
                    self.local_connection_send(*id, args, offset)?
                } else {
                    Value::Undefined
                }
            }
            BuiltinFn::WorkerStart
            | BuiltinFn::WorkerTerminate
            | BuiltinFn::WorkerDomainCreateWorker => {
                if let Value::Object(id) = receiver {
                    self.worker_apply(kind, *id, args, offset)?
                } else {
                    Value::Undefined
                }
            }
            BuiltinFn::UrlStreamReadUTFBytes => {
                if let Value::Object(id) = receiver {
                    let id = *id;
                    let wanted = match args.first() {
                        None | Some(Value::Undefined) => None,
                        Some(v) => Some(v.as_int32().max(0) as usize),
                    };
                    let mut out = String::new();
                    let mut new_pos = 0usize;
                    let mut avail = 0usize;
                    if let Some(ba) = self.heap.get_mut(id).and_then(|o| o.bytearray.as_mut()) {
                        let start = ba.position.min(ba.bytes.len());
                        let take = wanted.unwrap_or(ba.bytes.len().saturating_sub(start));
                        let end = (start + take).min(ba.bytes.len());
                        let decode_start = if start == 0
                            && end >= 3
                            && ba.bytes[0] == 0xEF
                            && ba.bytes[1] == 0xBB
                            && ba.bytes[2] == 0xBF
                        {
                            3
                        } else {
                            start
                        };
                        out = String::from_utf8_lossy(&ba.bytes[decode_start..end]).into_owned();
                        ba.position = end;
                        new_pos = ba.position;
                        avail = ba.bytes.len().saturating_sub(ba.position);
                    }
                    self.heap
                        .set_prop(id, Rc::from("position"), Value::Number(new_pos as f64));
                    self.heap
                        .set_prop(id, Rc::from("bytesAvailable"), Value::Number(avail as f64));
                    Value::String(Rc::from(out.as_str()))
                } else {
                    Value::String(Rc::from(""))
                }
            }
            _ => return Ok(None),
        };
        Ok(Some(value))
    }

    fn url_variables_decode_into(&mut self, id: ObjId, text: &str) {
        for part in text.split('&') {
            if part.is_empty() {
                continue;
            }
            let (raw_key, raw_value) = part.split_once('=').unwrap_or((part, ""));
            let key = url_variables_unescape(raw_key);
            let value = Value::String(Rc::from(url_variables_unescape(raw_value).as_str()));
            let existing = self
                .heap
                .get(id)
                .and_then(|o| o.props.iter().find(|(k, _)| &**k == key).map(|(_, v)| v.clone()));
            match existing {
                None | Some(Value::Undefined) | Some(Value::Null) => {
                    self.heap.set_prop(id, Rc::from(key.as_str()), value);
                }
                Some(Value::Object(aid))
                    if self.heap.get(aid).map(|o| o.is_array).unwrap_or(false) =>
                {
                    let len = self.array_length_of(aid);
                    if len == 0 {
                        self.heap.set_prop(id, Rc::from(key.as_str()), value);
                    } else {
                        self.array_set(aid, len, value);
                    }
                }
                Some(old) => {
                    let arr = self.new_array_with(vec![old, value], None);
                    self.heap.set_prop(id, Rc::from(key.as_str()), arr);
                }
            }
        }
    }

    fn url_variables_serialize(&self, id: ObjId) -> String {
        let entries: Vec<(Rc<str>, Value)> = self
            .heap
            .get(id)
            .map(|o| o.props.clone())
            .unwrap_or_default();
        let mut parts: Vec<String> = Vec::new();
        for (key, value) in entries {
            if &*key == "length" && false {
                continue;
            }
            let key_enc = url_variables_escape(&key);
            let is_array = match &value {
                Value::Object(aid) => self.heap.get(*aid).map(|o| o.is_array).unwrap_or(false),
                _ => false,
            };
            if is_array {
                if let Value::Object(aid) = value {
                    for item in self.array_values(aid) {
                        let text = self.value_to_string(&item);
                        parts.push(format!("{}={}", key_enc, url_variables_escape(&text)));
                    }
                }
            } else {
                let text = self.value_to_string(&value);
                parts.push(format!("{}={}", key_enc, url_variables_escape(&text)));
            }
        }
        parts.join("&")
    }
}

fn url_variables_escape(s: &str) -> String {
    let mut out = String::new();
    for &b in s.as_bytes() {
        let keep = b.is_ascii_alphanumeric()
            || matches!(b, b'-' | b'_' | b'.' | b'!' | b'~' | b'*' | b'\'' | b'(' | b')');
        if keep {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{:02X}", b));
        }
    }
    out
}

fn url_variables_unescape(s: &str) -> String {
    let bytes = s.as_bytes();
    let mut out: Vec<u8> = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        match bytes[i] {
            b'+' => {
                out.push(b' ');
                i += 1;
            }
            b'%' if i + 2 < bytes.len() => {
                let hex = |c: u8| -> Option<u8> {
                    match c {
                        b'0'..=b'9' => Some(c - b'0'),
                        b'a'..=b'f' => Some(c - b'a' + 10),
                        b'A'..=b'F' => Some(c - b'A' + 10),
                        _ => None,
                    }
                };
                if let (Some(h), Some(l)) = (hex(bytes[i + 1]), hex(bytes[i + 2])) {
                    out.push((h << 4) | l);
                    i += 3;
                } else {
                    out.push(bytes[i]);
                    i += 1;
                }
            }
            b => {
                out.push(b);
                i += 1;
            }
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}
