impl Avm2 {
    fn xml_socket_state(&self, id: ObjId) -> Option<XmlSocketState> {
        self.heap.get(id).and_then(|obj| obj.xml_socket.clone())
    }

    fn init_xml_socket_instance(&mut self, id: ObjId) {
        if let Some(obj) = self.heap.get_mut(id) {
            obj.xml_socket = Some(XmlSocketState {
                timeout: 20_000,
                connected: false,
            });
        }
    }

    fn xml_socket_get_property(&self, id: ObjId, name: &str) -> Option<Value> {
        let state = self.xml_socket_state(id)?;
        match name {
            "timeout" => Some(Value::Number(state.timeout as f64)),
            "connected" => Some(Value::Bool(state.connected)),
            _ => None,
        }
    }

    fn xml_socket_set_property(
        &mut self,
        id: ObjId,
        name: &str,
        value: &Value,
    ) -> bool {
        if !self.xml_socket_state(id).is_some() {
            return false;
        }
        match name {
            "timeout" => {
                let timeout = value.as_uint32().max(250);
                if let Some(obj) = self.heap.get_mut(id) {
                    if let Some(state) = obj.xml_socket.as_mut() {
                        state.timeout = timeout;
                    }
                }
                true
            }
            "connected" => true,
            _ => false,
        }
    }

    fn xml_socket_error(&mut self, offset: usize) -> Avm2Error {
        let error = self.new_error_obj(
            "IOError",
            "Error #2002: Operation attempted on invalid socket.",
            2002,
        );
        Avm2Error::Threw {
            value: error,
            offset,
        }
    }

    fn xml_socket_dispatch(
        &mut self,
        abc: &abc::AbcFile,
        id: ObjId,
        class_name: &str,
        event_type: &str,
        data: Option<String>,
        offset: usize,
    ) -> Result<(), Avm2Error> {
        let Some(event) = self.event_make_object(abc, class_name, event_type, false, false)? else {
            return Ok(());
        };
        if let (Value::Object(event_id), Some(data)) = (&event, data) {
            self.heap.set_prop(
                *event_id,
                Rc::from("data"),
                Value::String(Rc::from(data)),
            );
        }
        self.dispatch_event_native(abc, id, event, offset)?;
        Ok(())
    }

    fn call_xml_socket_op(
        &mut self,
        abc: &abc::AbcFile,
        op: XmlSocketOp,
        this: &Value,
        args: &[Value],
        offset: usize,
    ) -> Result<Value, Avm2Error> {
        let Value::Object(id) = this else {
            return Ok(Value::Undefined);
        };
        let Some(state) = self.xml_socket_state(*id) else {
            return Ok(Value::Undefined);
        };
        match op {
            XmlSocketOp::Close => {
                if !state.connected {
                    return Err(self.xml_socket_error(offset));
                }
                if let Some(obj) = self.heap.get_mut(*id) {
                    if let Some(state) = obj.xml_socket.as_mut() {
                        state.connected = false;
                    }
                }
                self.xml_socket_dispatch(abc, *id, "Event", "close", None, offset)?;
            }
            XmlSocketOp::Connect => {
                if let Some(obj) = self.heap.get_mut(*id) {
                    if let Some(state) = obj.xml_socket.as_mut() {
                        state.connected = true;
                    }
                }
                self.xml_socket_dispatch(abc, *id, "Event", "connect", None, offset)?;
                if let Some(obj) = self.heap.get_mut(*id) {
                    if let Some(state) = obj.xml_socket.as_mut() {
                        state.connected = false;
                    }
                }
                self.xml_socket_dispatch(abc, *id, "Event", "close", None, offset)?;
            }
            XmlSocketOp::Send => {
                if !state.connected {
                    return Err(self.xml_socket_error(offset));
                }
                let object = args.first().cloned().unwrap_or(Value::Undefined);
                let text = if let Value::Object(object_id) = &object {
                    if let Some(xml) = self.xml_state(*object_id) {
                        match xml.value {
                            avm2_e4x::XmlValue::Node(node) => {
                                avm2_e4x::node_to_xml_string_indent(
                                    &node,
                                    self.xml_settings.pretty_printing,
                                    self.xml_settings.pretty_indent,
                                )
                            }
                            avm2_e4x::XmlValue::List(list) => list.to_xml_string_indent(
                                self.xml_settings.pretty_printing,
                                self.xml_settings.pretty_indent,
                            ),
                            _ => self.value_to_string(&object),
                        }
                    } else {
                        self.value_to_string(&object)
                    }
                } else {
                    self.value_to_string(&object)
                };
                self.xml_socket_dispatch(
                    abc,
                    *id,
                    "DataEvent",
                    "data",
                    Some(text),
                    offset,
                )?;
            }
        }
        Ok(Value::Undefined)
    }

    fn add_xml_socket_method(&mut self, name: &str, op: XmlSocketOp) {
        let Some(prototype) = self.class_proto_obj("XMLSocket") else {
            return;
        };
        let id = self.heap.allocate(ScriptObject {
            builtin: Some(BuiltinFn::XmlSocketDispatch),
            xml_socket_op: Some(op),
            ..Default::default()
        });
        self.ensure_function_object(id, 0);
        if let Some(obj) = self.heap.get_mut(prototype) {
            obj.non_enumerable.push(Rc::from(name));
        }
        self.heap
            .set_prop(prototype, Rc::from(name), Value::Object(id));
    }

    fn register_xml_socket_builtins(&mut self) {
        self.add_xml_socket_method("close", XmlSocketOp::Close);
        self.add_xml_socket_method("connect", XmlSocketOp::Connect);
        self.add_xml_socket_method("send", XmlSocketOp::Send);
    }
}
