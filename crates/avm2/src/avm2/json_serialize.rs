impl Avm2 {
    /// Serialize an already-mapped AVM value to JSON (Ruffle
    /// `AvmSerializer::serialize_value`).
    fn json_from_avm(
        &mut self,
        abc: &abc::AbcFile,
        value: Value,
        replacer: &Option<JsonReplacer>,
        stack: &mut Vec<ObjId>,
        offset: usize,
    ) -> Result<crate::avm2_json::JsonValue, Avm2Error> {
        use crate::avm2_json::JsonValue;
        Ok(match value {
            Value::Null | Value::Undefined => JsonValue::Null,
            Value::Bool(b) => JsonValue::Bool(b),
            Value::Number(n) => {
                if n.is_finite() {
                    JsonValue::Number(n)
                } else {
                    JsonValue::Null
                }
            }
            Value::String(s) => JsonValue::String(s.to_string()),
            Value::Object(id) => {
                if self.is_function_obj_id(id) {
                    return Ok(JsonValue::Null);
                }
                if stack.contains(&id) {
                    return Err(self.json_error("TypeError", 1129, offset));
                }
                stack.push(id);
                let is_array = self.heap.get(id).map(|o| o.is_array).unwrap_or(false);
                let result = if is_array {
                    let len = self.array_length_of(id);
                    let mut items = Vec::with_capacity(len);
                    for i in 0..len {
                        let raw = self.array_get(id, i);
                        let mapped =
                            self.json_map_value(abc, raw, &i.to_string(), replacer, offset)?;
                        items.push(self.json_from_avm(abc, mapped, replacer, stack, offset)?);
                    }
                    JsonValue::Array(items)
                } else if let Some(JsonReplacer::PropList(arr)) = replacer {
                    let len = self.array_length_of(*arr);
                    let mut entries: Vec<(String, JsonValue)> = Vec::new();
                    for i in 0..len {
                        let key_val = self.array_get(*arr, i);
                        let key = self.coerce_to_string_vm(abc, &key_val, offset, 0)?;
                        let raw = self.resolve_property(
                            abc,
                            &Value::Object(id),
                            &key,
                            offset,
                        )?;
                        let mapped =
                            self.json_map_value(abc, raw, &key, replacer, offset)?;
                        if matches!(mapped, Value::Undefined) || self.is_function_value(&mapped) {
                            continue;
                        }
                        let jv = self.json_from_avm(abc, mapped, replacer, stack, offset)?;
                        json_object_insert(&mut entries, key, jv);
                    }
                    JsonValue::Object(entries)
                } else {
                    let enumerated = self.json_object_members(abc, id, offset)?;
                    let mut entries: Vec<(String, JsonValue)> = Vec::new();
                    for (key, raw) in enumerated {
                        let mapped =
                            self.json_map_value(abc, raw, &key, replacer, offset)?;
                        if matches!(mapped, Value::Undefined) || self.is_function_value(&mapped) {
                            continue;
                        }
                        let jv = self.json_from_avm(abc, mapped, replacer, stack, offset)?;
                        json_object_insert(&mut entries, key, jv);
                    }
                    JsonValue::Object(entries)
                };
                stack.pop();
                result
            }
        })
    }
}
