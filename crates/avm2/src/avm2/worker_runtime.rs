impl Avm2 {
    fn register_worker_builtins(&mut self) {
        let Some(&worker_ci) = self.class_by_name.get("Worker") else {
            return;
        };
        let Some(&domain_ci) = self.class_by_name.get("WorkerDomain") else {
            return;
        };
        let worker_class = self.classes[worker_ci].class_obj;
        let domain_class = self.classes[domain_ci].class_obj;

        self.add_builtin_fn("Worker", "start", BuiltinFn::WorkerStart);
        self.add_builtin_fn("Worker", "terminate", BuiltinFn::WorkerTerminate);
        self.add_builtin_fn(
            "WorkerDomain",
            "createWorker",
            BuiltinFn::WorkerDomainCreateWorker,
        );

        if self.heap.lookup(worker_class, "current").is_some() {
            return;
        }
        let worker_proto = self.classes[worker_ci].proto_obj;
        let domain_proto = self.classes[domain_ci].proto_obj;
        let primordial = self.heap.allocate(ScriptObject {
            prototype: Some(worker_proto),
            ..Default::default()
        });
        for (name, value) in [
            ("isPrimordial", Value::Bool(true)),
            ("state", Value::String(Rc::from("running"))),
            ("__worker_started", Value::Bool(true)),
        ] {
            self.heap.set_prop(primordial, Rc::from(name), value);
        }
        let domain = self.heap.allocate(ScriptObject {
            prototype: Some(domain_proto),
            ..Default::default()
        });
        self.heap
            .set_prop(worker_class, Rc::from("current"), Value::Object(primordial));
        self.heap
            .set_prop(domain_class, Rc::from("current"), Value::Object(domain));
    }

    fn worker_error(&mut self, class: &str, message: &str, id: i32, offset: usize) -> Avm2Error {
        Avm2Error::Threw {
            value: self.new_error_obj(class, message, id),
            offset,
        }
    }

    fn worker_apply(
        &mut self,
        kind: BuiltinFn,
        receiver: ObjId,
        args: &[Value],
        offset: usize,
    ) -> Result<Value, Avm2Error> {
        match kind {
            BuiltinFn::WorkerDomainCreateWorker => {
                if matches!(args.first(), None | Some(Value::Null | Value::Undefined)) {
                    return Err(self.worker_error(
                        "TypeError",
                        "Error #2007: Parameter swf must be non-null.",
                        2007,
                        offset,
                    ));
                }
                let Some(&ci) = self.class_by_name.get("Worker") else {
                    return Ok(Value::Null);
                };
                let id = self.heap.allocate(ScriptObject {
                    prototype: Some(self.classes[ci].proto_obj),
                    ..Default::default()
                });
                for (name, value) in [
                    ("isPrimordial", Value::Bool(false)),
                    ("state", Value::String(Rc::from("new"))),
                    ("__worker_started", Value::Bool(false)),
                ] {
                    self.heap.set_prop(id, Rc::from(name), value);
                }
                Ok(Value::Object(id))
            }
            BuiltinFn::WorkerStart => {
                let primordial = self
                    .heap
                    .lookup(receiver, "isPrimordial")
                    .map(|v| v.as_bool())
                    .unwrap_or(false);
                let started = self
                    .heap
                    .lookup(receiver, "__worker_started")
                    .map(|v| v.as_bool())
                    .unwrap_or(false);
                if primordial || started {
                    return Err(self.worker_error(
                        "IllegalOperationError",
                        "Error #1511: Worker is already started.",
                        1511,
                        offset,
                    ));
                }
                self.heap.set_prop(
                    receiver,
                    Rc::from("__worker_started"),
                    Value::Bool(true),
                );
                // The state changes when the queued notification is drained,
                // not synchronously inside start().
                self.pending_worker_events.push((receiver, "running"));
                Ok(Value::Undefined)
            }
            BuiltinFn::WorkerTerminate => {
                let primordial = self
                    .heap
                    .lookup(receiver, "isPrimordial")
                    .map(|v| v.as_bool())
                    .unwrap_or(false);
                if primordial {
                    return Err(self.worker_error(
                        "IllegalOperationError",
                        "Error #3732: Worker.terminate is only available for background workers.",
                        3732,
                        offset,
                    ));
                }
                let started = self
                    .heap
                    .lookup(receiver, "__worker_started")
                    .map(|v| v.as_bool())
                    .unwrap_or(false);
                let state = self
                    .heap
                    .lookup(receiver, "state")
                    .map(|v| v.as_string())
                    .unwrap_or_default();
                if !started || state == "terminated" {
                    return Ok(Value::Bool(false));
                }
                self.heap.set_prop(
                    receiver,
                    Rc::from("state"),
                    Value::String(Rc::from("terminated")),
                );
                self.pending_worker_events
                    .push((receiver, "terminated"));
                Ok(Value::Bool(true))
            }
            _ => Ok(Value::Undefined),
        }
    }

    /// Drain workerState notifications after the current script/frame pass.
    /// A stale running notification is suppressed if terminate() won the race.
    pub fn process_worker_events(&mut self) -> Result<(), Avm2Error> {
        let Some(abc) = self.abcs.first().cloned() else {
            self.pending_worker_events.clear();
            return Ok(());
        };
        for _ in 0..1024 {
            let Some((id, state)) = self.pending_worker_events.first().copied() else {
                return Ok(());
            };
            self.pending_worker_events.remove(0);
            let current_before = self
                .heap
                .lookup(id, "state")
                .map(|v| v.as_string())
                .unwrap_or_default();
            if state == "running" && current_before == "terminated" {
                continue;
            }
            if state == "running" && current_before == "new" {
                self.heap.set_prop(
                    id,
                    Rc::from("state"),
                    Value::String(Rc::from("running")),
                );
            }
            let current = self
                .heap
                .lookup(id, "state")
                .map(|v| v.as_string())
                .unwrap_or_default();
            if current != state {
                continue;
            }
            self.dispatch_bare_event_class(
                &abc, id, "Event", "workerState", false, false, &[],
            )?;
        }
        Ok(())
    }
}
