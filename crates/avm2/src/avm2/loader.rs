impl Avm2 {
    fn loader_parameters_value(&mut self, url: &str) -> Value {
        let params = self.heap.allocate(ScriptObject {
            prototype: self.class_proto_obj("Object"),
            ..Default::default()
        });
        if let Some((_, query)) = url.split_once('?') {
            for pair in query.split('&') {
                let (key, value) = pair.split_once('=').unwrap_or((pair, ""));
                if !key.is_empty() {
                    self.heap.set_prop(
                        params,
                        Rc::from(key),
                        Value::String(Rc::from(value)),
                    );
                }
            }
        }
        Value::Object(params)
    }

    /// Reset the observable LoaderInfo fields when a new load starts. The
    /// host completes the request on a later update, so ActionScript can
    /// inspect this intermediate state immediately after load/loadBytes.
    fn reset_loader_info_for_load(&mut self, info: ObjId) {
        let empty_bytes = self.new_bytearray_value(Vec::new());
        let params = self.loader_parameters_value("");
        for (name, value) in [
            ("bytes", empty_bytes),
            ("bytesLoaded", Value::Number(0.0)),
            ("bytesTotal", Value::Number(0.0)),
            ("url", Value::Null),
            ("parameters", params),
            ("contentType", Value::Null),
        ] {
            self.heap.set_prop(info, Rc::from(name), value);
        }
    }

    pub fn set_contents_scale_factor(&mut self, factor: f64) {
        self.stage_contents_scale_factor = if factor > 0.0 && factor.is_finite() {
            factor
        } else {
            1.0
        };
    }

    pub fn set_root_loader_url(&mut self, url: String) {
        self.root_loader_url = url.clone();
        self.current_movie_url = url;
    }

    /// Remote HTTP content executes in the remote security sandbox.  Set this
    /// before any loaded constructor or eager script can observe it.
    pub fn set_remote_sandbox_for_url(&mut self, url: &str) {
        if !url.starts_with("http://") && !url.starts_with("https://") {
            return;
        }
        if let Some(&ci) = self.class_by_name.get("Security") {
            let class_obj = self.classes[ci].class_obj;
            self.heap.set_prop(
                class_obj,
                Rc::from("sandboxType"),
                Value::String(Rc::from("remote")),
            );
        }
    }

    pub(crate) fn current_movie_url(&self) -> &str {
        &self.current_movie_url
    }

    pub fn replace_current_movie_url(&mut self, url: String) -> String {
        std::mem::replace(&mut self.current_movie_url, url)
    }

    /// Create the LoaderInfo object exposed by the main document root. This
    /// must happen before the document constructor runs, since constructors
    /// commonly inspect `this.loaderInfo.url` immediately.
    fn init_root_loader_info(&mut self, instance: ObjId) {
        let proto = self
            .class_by_name
            .get("LoaderInfo")
            .map(|&ci| self.classes[ci].proto_obj);
        let domain = self.current_application_domain();
        let info = self.heap.allocate(ScriptObject {
            prototype: proto,
            ..Default::default()
        });
        let url = Value::String(Rc::from(self.root_loader_url.as_str()));
        let total = self.root_loader_bytes.as_ref().map(|b| b.len()).unwrap_or(0);
        let bytes_value = match self.root_loader_bytes.clone() {
            Some(bytes) => {
                let value = self.new_bytearray_value(loader_info_uncompressed_bytes(&bytes));
                if let Value::Object(ba_id) = &value {
                    if let Some(ba) = self.heap.get_mut(*ba_id).and_then(|o| o.bytearray.as_mut()) {
                        ba.position = 0;
                    }
                }
                value
            }
            None => Value::Null,
        };
        let shared_events = self.heap.allocate(ScriptObject {
            prototype: self.class_proto_obj("EventDispatcher"),
            ..Default::default()
        });
        let props = [
            ("content", Value::Object(instance)),
            ("loader", Value::Null),
            ("bytes", bytes_value),
            ("bytesLoaded", Value::Number(total as f64)),
            ("bytesTotal", Value::Number(total as f64)),
            ("url", url.clone()),
            ("loaderURL", url),
            ("contentType", Value::String(Rc::from("application/x-shockwave-flash"))),
            ("isURLInaccessible", Value::Bool(false)),
            ("sharedEvents", Value::Object(shared_events)),
            ("actionScriptVersion", Value::Number(3.0)),
            ("frameRate", Value::Number(self.stage_frame_rate)),
            ("swfVersion", Value::Number(self.swf_version as f64)),
            ("width", Value::Number(self.stage_w)),
            ("height", Value::Number(self.stage_h)),
            ("childAllowsParent", Value::Bool(true)),
            ("parentAllowsChild", Value::Bool(true)),
            ("sameDomain", Value::Bool(true)),
        ];
        for (name, value) in props {
            self.heap.set_prop(info, Rc::from(name), value);
        }
        if let Some(domain) = domain {
            self.heap.set_prop(
                info,
                Rc::from("applicationDomain"),
                Value::Object(domain),
            );
        }
        let params = self.loader_parameters_value("");
        self.heap.set_prop(info, Rc::from("parameters"), params);
        self.heap
            .set_prop(instance, Rc::from("loaderInfo"), Value::Object(info));
        if let Some(stage) = self.stage_obj {
            // Stage.loaderInfo is a distinct facade. In particular, root
            // init/complete events must not be delivered to stage listeners,
            // and Stage exposes a null contentType for the root SWF.
            let stage_info = self.heap.allocate(ScriptObject {
                prototype: proto,
                ..Default::default()
            });
            if let Some(properties) = self.heap.get(info).map(|object| object.props.clone()) {
                for (name, value) in properties {
                    self.heap.set_prop(stage_info, name, value);
                }
            }
            self.heap
                .set_prop(stage_info, Rc::from("contentType"), Value::Null);
            self.heap
                .set_prop(stage, Rc::from("loaderInfo"), Value::Object(stage_info));
        }
        self.root_loader_info = Some(info);
    }

    /// Supply the raw SWF bytes for the main document's LoaderInfo.
    pub fn set_root_loader_bytes(&mut self, bytes: Vec<u8>) {
        let file_attributes = crate::swf::parse_swf(&bytes).ok().and_then(|swf| {
            swf.tags.iter().find_map(|tag| match tag {
                crate::swf::Tag::FileAttributes { flags } => Some(*flags),
                _ => None,
            })
        });
        self.root_loader_bytes = Some(bytes);
        if let Some(flags) = file_attributes {
            let sandbox = if flags & 1 != 0 {
                "localWithNetwork"
            } else {
                "localWithFile"
            };
            if let Some(&ci) = self.class_by_name.get("Security") {
                let class_obj = self.classes[ci].class_obj;
                self.heap.set_prop(
                    class_obj,
                    Rc::from("sandboxType"),
                    Value::String(Rc::from(sandbox)),
                );
            }
        }
        self.ensure_loader_compat_builtins();
    }

    /// Playerglobal stubs needed by Flex resources but absent from the
    /// minimal builtin table. Keep this compatibility initialization at the
    /// loader boundary so the scripts see the same global class objects.
    fn ensure_loader_compat_builtins(&mut self) {
        if !self.class_by_name.contains_key("DisplacementMapFilterMode") {
            let class_obj = self.define_builtin("DisplacementMapFilterMode", Some("Object"));
            self.heap.set_prop(
                self.global_scope,
                Rc::from("DisplacementMapFilterMode"),
                Value::Object(class_obj),
            );
            for (name, value) in [
                ("WRAP", "wrap"),
                ("CLAMP", "clamp"),
                ("IGNORE", "ignore"),
                ("COLOR", "color"),
            ] {
                self.add_builtin_static_prop(
                    "DisplacementMapFilterMode",
                    name,
                    Value::String(Rc::from(value)),
                );
            }
        }
    }

    /// Fire the main document LoaderInfo's init, final progress and complete
    /// events once frame 1 (including exitFrame) has finished.
    pub fn fire_root_loader_events(&mut self) -> Result<(), Avm2Error> {
        // Queued Stage3D `context3DCreate` events fire here: this hook runs
        // right after the frame's exitFrame broadcast — exactly Flash's
        // timing (between exitFrame of frame N and enterFrame of frame N+1).
        // Drain before the idempotence guard so a requestContext3D issued on
        // a later frame still dispatches.
        self.drain_pending_context3d()?;
        // Poll flash.net.Socket streams and fire Connect/SocketData/Close.
        self.socket_tick()?;
        if self.root_loader_events_fired {
            return Ok(());
        }
        let Some(info) = self.root_loader_info else {
            return Ok(());
        };
        self.root_loader_events_fired = true;
        let total = self.root_loader_bytes.as_ref().map(|b| b.len()).unwrap_or(0) as f64;
        let Some(abc) = self.abcs.first().cloned() else {
            return Ok(());
        };
        self.dispatch_bare_event_class(
            &abc, info, "Event", "init", false, false, &[],
        )?;
        self.dispatch_bare_event_class(
            &abc,
            info,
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
            &abc, info, "Event", "complete", false, false, &[],
        )?;
        Ok(())
    }

    /// Emit the open/progress sequence for a local loader request. The byte
    /// array is intentionally empty for the first two events, matching
    /// Flash's observable loading state.
    pub fn begin_loader_request(&mut self, req: &LoaderRequest) -> Result<(), Avm2Error> {
        self.reset_loader_info_for_load(req.info);
        self.heap.set_prop(
            req.info,
            Rc::from("applicationDomain"),
            Value::Object(req.domain),
        );
        let bytes = req.bytes.clone().unwrap_or_default();
        let total = if req.bytes_total == 0 && !bytes.is_empty() {
            bytes.len()
        } else {
            req.bytes_total
        };
        let Some(abc) = self.abcs.first().cloned() else {
            return Ok(());
        };
        if !req.url.is_empty() {
            self.dispatch_bare_event_class(
                &abc,
                req.info,
                "Event",
                "open",
                false,
                false,
                &[],
            )?;
        }
        self.heap.set_prop(
            req.info,
            Rc::from("bytesTotal"),
            Value::Number(total as f64),
        );
        self.dispatch_bare_event_class(
            &abc,
            req.info,
            "ProgressEvent",
            "progress",
            false,
            false,
            &[
                ("bytesLoaded", Value::Number(0.0)),
                ("bytesTotal", Value::Number(total as f64)),
            ],
        )?;
        let params = self.loader_parameters_value(&req.url);
        self.heap.set_prop(req.info, Rc::from("parameters"), params);
        let info_bytes = if !req.init_event
            && !bytes.starts_with(&crate::avm2_png_codec::PNG_SIGNATURE)
            && !bytes.starts_with(&[0xFF, 0xD8])
            && !crate::avm2_jpegxr::is_jpegxr(&bytes)
        {
            Vec::new()
        } else {
            bytes
        };
        let loaded_bytes = self.new_bytearray_value(info_bytes);
        if let Value::Object(ba_id) = &loaded_bytes {
            if let Some(ba) = self.heap.get_mut(*ba_id).and_then(|o| o.bytearray.as_mut()) {
                ba.position = 0;
            }
        }
        self.heap.set_prop(req.info, Rc::from("bytes"), loaded_bytes);
        self.heap.set_prop(
            req.info,
            Rc::from("bytesLoaded"),
            Value::Number(total as f64),
        );
        self.dispatch_bare_event_class(
            &abc,
            req.info,
            "ProgressEvent",
            "progress",
            false,
            false,
            &[
                ("bytesLoaded", Value::Number(total as f64)),
                ("bytesTotal", Value::Number(total as f64)),
            ],
        )?;
        Ok(())
    }

    /// Whether an AVM2 exception carries the given Flash error ID.
    pub fn is_error_with_id(&self, error: &Avm2Error, expected: i32) -> bool {
        match error {
            Avm2Error::Threw {
                value: Value::Object(id),
                ..
            } => matches!(
                self.heap.lookup(*id, "errorID"),
                Some(Value::Number(code)) if code as i32 == expected
            ),
            _ => false,
        }
    }

    /// Report an exception thrown while constructing a loaded document root.
    /// Loader init/complete events are suppressed for this failed root, but
    /// the uncaught error is still visible in the player trace.
    pub fn report_loader_root_error(&mut self, error: &Avm2Error) {
        if let Some(text) = self.format_uncaught_error(error) {
            self.trace_buf.borrow_mut().push(text);
        }
    }

    /// Finish a URL load whose bytes are not a supported SWF or image.
    pub fn complete_loader_unknown(&mut self, req: &LoaderRequest) -> Result<(), Avm2Error> {
        let total = req.bytes_total;
        let empty = self.new_bytearray_value(Vec::new());
        self.heap.set_prop(req.info, Rc::from("bytes"), empty);
        self.heap.set_prop(
            req.info,
            Rc::from("bytesLoaded"),
            Value::Number(total as f64),
        );
        self.heap.set_prop(
            req.info,
            Rc::from("bytesTotal"),
            Value::Number(total as f64),
        );
        let Some(abc) = self.abcs.first().cloned() else {
            return Ok(());
        };
        let content_url = resolve_loader_url(&req.loader_url, &req.url);
        self.dispatch_bare_event_class(
            &abc,
            req.info,
            "IOErrorEvent",
            "ioError",
            false,
            false,
            &[(
                "text",
                Value::String(Rc::from(format!(
                    "Error #2124: Loaded file is an unknown type. URL: {content_url}"
                ))),
            )],
        )
        .map(|_| ())
    }

    /// Instantiate the default MovieClip root for a loaded SWF that has ABC
    /// scripts but no SymbolClass document-class entry. The ABC initializers
    /// have already run; unlike a main SWF, this root is attached by
    /// `complete_loader` rather than replaced on the player's Stage.
    pub fn instantiate_loaded_root_without_document_class(
        &mut self,
        abc_in: &abc::AbcFile,
        loader_info: ObjId,
        timeline: &[TimelineChildSpec],
    ) -> Result<Option<ObjId>, Avm2Error> {
        let Some(ci) = self.class_by_name.get("MovieClip").copied() else {
            return Ok(None);
        };
        let class_obj = self.classes[ci].class_obj;
        let previous_child = std::mem::replace(&mut self.pending_child_root, true);
        let previous_info = self.pending_loader_info.replace(loader_info);
        let result = (|| {
            let Value::Object(id) = self.construct_instance(abc_in, class_obj, Vec::new(), 0)?
            else {
                return Ok(None);
            };
            if let Some(d) = self.heap.display_object_mut(id) {
                d.instantiated_by_timeline = true;
                if d.name.is_none() {
                    d.name = Some(Rc::from("root1"));
                }
            }
            let mut newly = Vec::new();
            self.sync_timeline_children(id, timeline, &mut newly, TimelineSyncPhase::All)?;
            self.prune_timeline_objs(timeline);
            self.last_loaded_root = Some(id);
            Ok(Some(id))
        })();
        self.pending_child_root = previous_child;
        self.pending_loader_info = previous_info;
        result
    }

    fn loader_unload(
        &mut self,
        abc: &abc::AbcFile,
        loader: ObjId,
        info: ObjId,
        offset: usize,
    ) -> Result<(), Avm2Error> {
        let content = match self.heap.lookup(loader, "content") {
            Some(Value::Object(content)) => content,
            _ => return Ok(()),
        };
        self.dispatch_bare_event_class(
            abc, info, "Event", "unload", false, false, &[],
        )?;
        self.display_remove_child_with_events(abc, content, offset)?;
        self.heap.set_prop(loader, Rc::from("content"), Value::Null);
        self.heap.set_prop(info, Rc::from("content"), Value::Null);
        self.heap.set_prop(info, Rc::from("applicationDomain"), Value::Null);
        self.heap.set_prop(info, Rc::from("bytesLoaded"), Value::Number(0.0));
        self.heap.set_prop(info, Rc::from("bytesTotal"), Value::Number(0.0));
        let empty = self.new_bytearray_value(Vec::new());
        self.heap.set_prop(info, Rc::from("bytes"), empty);
        self.heap.set_prop(info, Rc::from("url"), Value::Null);
        Ok(())
    }
}

struct LoaderInfoLimitedWriter {
    bytes: Vec<u8>,
    cap: usize,
}

impl std::io::Write for LoaderInfoLimitedWriter {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        if self.bytes.len().saturating_add(buf.len()) > self.cap {
            return Err(std::io::Error::new(
                std::io::ErrorKind::WriteZero,
                "LoaderInfo decompression output limit exceeded",
            ));
        }
        self.bytes.extend_from_slice(buf);
        Ok(buf.len())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

/// Return the byte representation exposed by LoaderInfo.bytes. The source
/// file length is kept separately for bytesTotal/bytesLoaded; compressed
/// SWFs are inflated here just as they are for loaded child requests.
fn loader_info_uncompressed_bytes(data: &[u8]) -> Vec<u8> {
    if data.starts_with(b"FWS") || data.len() < 8 {
        return data.to_vec();
    }
    let declared_length = u32::from_le_bytes(data[4..8].try_into().unwrap());
    let body = if data.starts_with(b"CWS") {
        match miniz_oxide::inflate::decompress_to_vec_zlib(&data[8..]) {
            Ok(body) => body,
            Err(_) => return data.to_vec(),
        }
    } else if data.starts_with(b"ZWS") {
        if data.len() < 17 {
            return data.to_vec();
        }
        let cap = (declared_length as usize)
            .saturating_sub(8)
            .max(128 << 20)
            .min(256 << 20);
        let mut limited = LoaderInfoLimitedWriter {
            bytes: Vec::new(),
            cap,
        };
        if lzma_rs::lzma_decompress_with_options(
            &mut std::io::BufReader::new(std::io::Cursor::new(&data[12..])),
            &mut limited,
            &lzma_rs::decompress::Options {
                unpacked_size: lzma_rs::decompress::UnpackedSize::UseProvided(None),
                allow_incomplete: true,
                memlimit: None,
            },
        )
        .is_err()
        {
            return data.to_vec();
        }
        limited.bytes
    } else {
        return data.to_vec();
    };
    let mut out = Vec::with_capacity(8 + body.len());
    out.extend_from_slice(b"FWS");
    out.push(data[3]);
    out.extend_from_slice(&declared_length.to_le_bytes());
    out.extend_from_slice(&body);
    out
}

/// Resolve the public URL of loaded content. Flash gives each loadBytes
/// movie a synthetic child URL of the form `loaderURL/[[DYNAMIC]]/1`.
pub fn resolve_loader_content_url(req: &LoaderRequest) -> String {
    if req.from_bytes {
        format!("{}/[[DYNAMIC]]/1", req.loader_url)
    } else {
        resolve_loader_url(&req.loader_url, &req.url)
    }
}

/// Resolve a URL-based request against the SWF that initiated it.
pub fn resolve_loader_url(base: &str, request: &str) -> String {
    if request.is_empty() {
        return "file:///".to_string();
    }
    if request.starts_with("file:") || request.contains("://") {
        return request.to_string();
    }
    if request.starts_with('/') {
        return format!("file://{request}");
    }
    let base_dir = base.rsplit_once('/').map(|(dir, _)| dir).unwrap_or("file://");
    format!("{base_dir}/{request}")
}

/// Map a local/file URL back to the corpus's on-disk SWF directory. Plain
/// absolute paths retain their normal filesystem meaning.
pub fn loader_local_path(base_dir: &Option<String>, url: &str) -> std::path::PathBuf {
    // The corpus's HTTP backend is represented by a `localhost` directory
    // beside the root SWF.  Keep this as a URL mapping, not a fixture-specific
    // special case, so remote Loader requests use the same bytes as Flash's
    // test server.
    if let Some(rest) = url
        .strip_prefix("http://localhost:8000/")
        .or_else(|| url.strip_prefix("https://localhost:8000/"))
    {
        let relative = rest.trim_start_matches('/');
        return match base_dir {
            Some(dir) => std::path::Path::new(dir).join("localhost").join(relative),
            None => std::path::PathBuf::from("localhost").join(relative),
        };
    }
    if let Some(file_url) = url.strip_prefix("file://") {
        let relative = file_url.trim_start_matches('/');
        let relative = if relative.is_empty() { "test.swf" } else { relative };
        return match base_dir {
            Some(dir) => std::path::Path::new(dir).join(relative),
            None => std::path::PathBuf::from(relative),
        };
    }
    let path = std::path::PathBuf::from(url);
    if path.is_absolute() {
        return path;
    }
    match base_dir {
        Some(dir) => std::path::Path::new(dir).join(path),
        None => path,
    }
}
