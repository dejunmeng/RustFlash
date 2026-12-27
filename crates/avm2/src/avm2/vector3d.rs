impl Avm2 {
    fn new_vector3d_value(&mut self, v: [f64; 4]) -> Value {
        let proto = self.class_proto_obj("Vector3D");
        let id = self.heap.allocate(ScriptObject {
            prototype: proto,
            vector3d: Some(v),
            ..Default::default()
        });
        Value::Object(id)
    }
}
