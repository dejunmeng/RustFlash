impl Avm2 {
    fn register_local_connection_builtins(&mut self) {
        if let Some(&ci) = self.class_by_name.get("LocalConnection") {
            let class_obj = self.classes[ci].class_obj;
            self.heap
                .set_prop(class_obj, Rc::from("isSupported"), Value::Bool(true));
        }
        self.add_builtin_fn(
            "LocalConnection",
            "connect",
            BuiltinFn::LocalConnectionConnect,
        );
        self.add_builtin_fn("LocalConnection", "close", BuiltinFn::LocalConnectionClose);
        self.add_builtin_fn("LocalConnection", "send", BuiltinFn::LocalConnectionSend);
        self.add_builtin_fn("LocalConnection", "allowDomain", BuiltinFn::Noop);
        self.add_builtin_fn(
            "LocalConnection",
            "allowInsecureDomain",
            BuiltinFn::Noop,
        );
    }

    fn local_connection_error(
        &mut self,
        class: &str,
        message: &str,
        id: i32,
        offset: usize,
    ) -> Avm2Error {
        Avm2Error::Threw {
            value: self.new_error_obj(class, message, id),
            offset,
        }
    }

    fn local_connection_connect(
        &mut self,
        id: ObjId,
        args: &[Value],
        offset: usize,
    ) -> Result<Value, Avm2Error> {
        let Some(arg) = args.first() else {
            return Err(self.local_connection_error(
                "TypeError",
                "Error #2007: Parameter connectionName must be non-null.",
                2007,
                offset,
            ));
        };
        if matches!(arg, &Value::Null | &Value::Undefined) || is_string_null_value(arg) {
            return Err(self.local_connection_error(
                "TypeError",
                "Error #2007: Parameter connectionName must be non-null.",
                2007,
                offset,
            ));
        }
        let name = self.value_to_string(arg);
        if name.is_empty() {
            return Err(self.local_connection_error(
                "ArgumentError",
                "Error #2085: Parameter connectionName must be non-empty string.",
                2085,
                offset,
            ));
        }
        if name.contains(':') {
            return Err(self.local_connection_error(
                "ArgumentError",
                "Error #2004: One of the parameters is invalid.",
                2004,
                offset,
            ));
        }
        let connected = self
            .heap
            .lookup(id, "__local_connection_channel")
            .map(|v| v.as_string())
            .unwrap_or_default();
        if !connected.is_empty() {
            return Err(self.local_connection_error(
                "ArgumentError",
                "Error #2082: Connect failed because the object is already connected.",
                2082,
                offset,
            ));
        }
        let key = name.to_lowercase();
        if self.local_connections.contains_key(&key) {
            return Err(self.local_connection_error(
                "ArgumentError",
                "Error #2082: Connect failed because the object is already connected.",
                2082,
                offset,
            ));
        }
        self.heap.set_prop(
            id,
            Rc::from("__local_connection_channel"),
            Value::String(Rc::from(key.as_str())),
        );
        self.local_connections.insert(key, id);
        Ok(Value::Undefined)
    }

    fn local_connection_close(&mut self, id: ObjId, offset: usize) -> Result<Value, Avm2Error> {
        let key = self
            .heap
            .lookup(id, "__local_connection_channel")
            .map(|v| v.as_string())
            .unwrap_or_default();
        if key.is_empty() {
            return Err(self.local_connection_error(
                "ArgumentError",
                "Error #2083: Close failed because the object is not connected.",
                2083,
                offset,
            ));
        }
        if self.local_connections.get(&key) == Some(&id) {
            self.local_connections.remove(&key);
        }
        self.heap.delete_prop(id, "__local_connection_channel");
        Ok(Value::Undefined)
    }

    fn local_connection_send(
        &mut self,
        id: ObjId,
        args: &[Value],
        offset: usize,
    ) -> Result<Value, Avm2Error> {
        let connection = args.first().ok_or_else(|| {
            self.local_connection_error(
                "TypeError",
                "Error #2007: Parameter connectionName must be non-null.",
                2007,
                offset,
            )
        })?;
        if matches!(connection, &Value::Null | &Value::Undefined)
            || is_string_null_value(connection)
        {
            return Err(self.local_connection_error(
                "TypeError",
                "Error #2007: Parameter connectionName must be non-null.",
                2007,
                offset,
            ));
        }
        let method = args.get(1).ok_or_else(|| {
            self.local_connection_error(
                "TypeError",
                "Error #2007: Parameter methodName must be non-null.",
                2007,
                offset,
            )
        })?;
        if matches!(method, &Value::Null | &Value::Undefined)
            || is_string_null_value(method)
        {
            return Err(self.local_connection_error(
                "TypeError",
                "Error #2007: Parameter methodName must be non-null.",
                2007,
                offset,
            ));
        }
        let connection = self.value_to_string(connection);
        let method = self.value_to_string(method);
        if connection.is_empty() {
            return Err(self.local_connection_error(
                "ArgumentError",
                "Error #2085: Parameter connectionName must be non-empty string.",
                2085,
                offset,
            ));
        }
        if method.is_empty() {
            return Err(self.local_connection_error(
                "ArgumentError",
                "Error #2085: Parameter methodName must be non-empty string.",
                2085,
                offset,
            ));
        }
        if [
            "send",
            "connect",
            "close",
            "allowDomain",
            "allowInsecureDomain",
            "domain",
        ]
        .contains(&method.as_str())
        {
            return Err(self.local_connection_error(
                "ArgumentError",
                "Error #2004: One of the parameters is invalid.",
                2004,
                offset,
            ));
        }
        let mut channel = connection.to_lowercase();
        if let Some(rest) = channel.strip_prefix("localhost:") {
            if rest.starts_with('_') {
                // A prefixed underscore name is not a valid remote alias.
                channel = format!("invalid:{channel}");
            } else {
                channel = rest.to_string();
            }
        }
        let deliver = self.local_connections.contains_key(&channel);
        self.pending_local_connection_events.push(LocalConnectionEvent {
            sender: id,
            channel,
            method,
            args: args.iter().skip(2).cloned().collect(),
            deliver,
        });
        Ok(Value::Undefined)
    }

    fn local_connection_missing_method(&mut self, target: ObjId, method: &str) -> Value {
        let class = self
            .class_idx_for_instance(target)
            .map(|ci| self.classes[ci].name.to_string())
            .unwrap_or_else(|| "LocalConnection".to_string());
        let class = if class == "LocalConnection" {
            "flash.net.LocalConnection".to_string()
        } else {
            class.replace("::", ".")
        };
        let message = format!(
            "Error #1069: Property {method} not found on {class} and there is no default value."
        );
        self.new_error_obj("ReferenceError", &message, 1069)
    }

    /// Deliver queued LocalConnection messages at the end of a frame. Channel
    /// lookup is intentionally deferred so connect/close calls later in the
    /// same frame have Flash's end-of-frame semantics.
    pub fn process_local_connection_events(&mut self) -> Result<(), Avm2Error> {
        let Some(abc) = self.abcs.first().cloned() else {
            self.pending_local_connection_events.clear();
            return Ok(());
        };
        let events = std::mem::take(&mut self.pending_local_connection_events);
        for event in events {
            let receiver = if event.deliver {
                self.local_connections.get(&event.channel).copied()
            } else {
                None
            };
            let Some(receiver) = receiver else {
                self.dispatch_bare_event_class(
                    &abc,
                    event.sender,
                    "StatusEvent",
                    "status",
                    false,
                    false,
                    &[
                        ("code", Value::Null),
                        ("level", Value::String(Rc::from("error"))),
                    ],
                )?;
                continue;
            };
            self.dispatch_bare_event_class(
                &abc,
                event.sender,
                "StatusEvent",
                "status",
                false,
                false,
                &[
                    ("code", Value::Null),
                    ("level", Value::String(Rc::from("status"))),
                ],
            )?;
            let target = match self.heap.lookup(receiver, "client") {
                Some(Value::Object(client)) => client,
                _ => receiver,
            };
            let Some(method) = self.heap.lookup(target, &event.method) else {
                let error = self.local_connection_missing_method(target, &event.method);
                self.dispatch_bare_event_class(
                    &abc,
                    receiver,
                    "AsyncErrorEvent",
                    "asyncError",
                    false,
                    false,
                    &[("error", error)],
                )?;
                continue;
            };
            if let Err(error) = self.call_value(
                &abc,
                method,
                Value::Object(target),
                event.args,
                0,
            ) {
                let Avm2Error::Threw { value, .. } = error else {
                    return Err(error);
                };
                self.dispatch_bare_event_class(
                    &abc,
                    receiver,
                    "AsyncErrorEvent",
                    "asyncError",
                    false,
                    false,
                    &[("error", value)],
                )?;
            }
        }
        Ok(())
    }
}
