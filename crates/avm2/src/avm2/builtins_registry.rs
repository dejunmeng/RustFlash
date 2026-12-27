impl Avm2 {
    /// Create a runtime with one global scope object exposing a native
    /// `trace` function.
    pub fn new() -> Self {
        let mut heap = Heap::default();
        let trace_buf: Rc<RefCell<Vec<String>>> = Rc::new(RefCell::new(Vec::new()));
        let global_scope = heap.allocate(ScriptObject::default());
        let script_global = heap.allocate(ScriptObject::default());

        let trace_obj = ScriptObject {
            builtin: Some(BuiltinFn::Trace),
            ..Default::default()
        };
        let trace_id = heap.allocate(trace_obj);
        heap.set_prop(global_scope, Rc::from("trace"), Value::Object(trace_id));
        let mut vm = Self {
            heap,
            global_scope,
            script_global,
            trace_buf,
            classes: Vec::new(),
            created: HashMap::new(),
            run_epoch: 0,
            class_idx_by_obj: HashMap::new(),
            class_idx_by_proto: HashMap::new(),
            class_by_name: HashMap::new(),
            class_aliases: HashMap::new(),
            application_domains: HashMap::new(),
            abc_domains: HashMap::new(),
            active_application_domain: None,
            scopes: Vec::new(),
            scope_static: Vec::new(),
            dispatch_class: None,
            pending_coerce: None,
            cur_class: Vec::new(),
            call_depth: 0,
            abcs: Vec::new(),
            decoded_bodies: HashMap::new(),
            abc_ptrs: HashMap::new(),
            offset_stack: Vec::new(),
            class_script: HashMap::new(),
            script_initialized: HashMap::new(),
            callee_stack: Vec::new(),
            next_callee: None,
            frames: Vec::new(),
            last_throw: None,
            scope_frames: Vec::new(),
            pending_outer_scopes: None,
            swf_version: 11,
            font_metrics: HashMap::new(),
            xml_settings: avm2_e4x::XmlSettings::flash_defaults(),
            default_xml_namespace: String::new(),
            legacy_wrappers: HashMap::new(),
            legacy_children: HashMap::new(),
            legacy_attributes: HashMap::new(),
            legacy_child_owner: HashMap::new(),
            legacy_links: HashMap::new(),
            xml_notifications: HashMap::new(),
            vector_class_elem: HashMap::new(),
            method_slot_base: HashMap::new(),
            next_script_slot: 1,
            slot_types: HashMap::new(),
            method_class_cache: HashMap::new(),
            interpreter_stack: Vec::new(),
            root_obj: None,
            domain_defined_names: Vec::new(),
            pending_eager_scripts: Vec::new(),
            frame_eager_scripts: Vec::new(),
            frame_symbol_classes: Vec::new(),
            frame_abcs: Vec::new(),
            processed_eager_frames: Vec::new(),
            bound_method_cache: HashMap::new(),
            literal_string_cache: HashMap::new(),
            concat_string_cache: HashMap::new(),
            stage_obj: None,
            stage_w: 0.0,
            stage_h: 0.0,
            stage_scale_mode: 0,
            stage_contents_scale_factor: 1.0,
            stage_invalidated: false,
            persp_state: HashMap::new(),
            persp_display: HashMap::new(),
            persp_link: HashMap::new(),
            mouse_x: 0.0,
            mouse_y: 0.0,
            mouse_target: None,
            mouse_down_target: None,
            mouse_down_button: 0,
            mouse_down_click_index: None,
            text_selection_anchor: None,
            drag_object: None,
            focus_target: None,
            ime_pending_text: None,
            keys_down: std::collections::HashSet::new(),
            key_ctrl: false,
            key_alt: false,
            key_shift: false,
            mouse_registered_cursors: std::collections::HashSet::new(),
            mouse_forced_cursor: None,
            mouse_current_custom_cursor: None,
            mouse_ui_cursor: "Arrow".to_string(),
            instance_counter: 1,
            timeline_objs: HashMap::new(),
            timeline_children_of: HashMap::new(),
            timeline_so_of: HashMap::new(),
            timeline_char_of: HashMap::new(),
            timeline_depth_lists: HashMap::new(),
            timeline_removed_uids: std::collections::HashSet::new(),
            timeline_uid_of: HashMap::new(),
            root_on_stage: HashMap::new(),
            timeline_cmds: Vec::new(),
            placement_filters: HashMap::new(),
            pending_filter_updates: Vec::new(),
            pending_root_timeline: None,
            pending_child_root: false,
            pending_loader_info: None,
            pending_reattach_frames: Vec::new(),
            last_loaded_root: None,
            loader_base_dir: None,
            root_loader_url: "file:///test.swf".to_string(),
            root_loader_bytes: None,
            root_loader_info: None,
            root_loader_events_fired: false,
            current_movie_url: "file:///test.swf".to_string(),
            loader_info_by_loader: HashMap::new(),
            domain_memory: HashMap::new(),
            default_domain_memory: HashMap::new(),
            pending_loaders: Vec::new(),
            pending_url_loads: Vec::new(),
            pending_worker_events: Vec::new(),
            local_connections: HashMap::new(),
            pending_local_connection_events: Vec::new(),
            timer_states: Vec::new(),
            timeouts: Vec::new(),
            next_timeout_id: 1,
            next_timer_seq: 0,
            clock_ms: 0.0,
            gettimer_calls: 0,
            stage_quality: "high".to_string(),
            stage_frame_rate: 24.0,
            stage_color: 0xFFFF_FFFF,
            stage_stage_focus_rect: true,
            stage_display_state: "normal".to_string(),
            stage_color_correction: "default".to_string(),
            stage_stage3ds: None,
            frame_info: HashMap::new(),
            broadcast_list: HashMap::new(),
            defer_added_events: false,
            deferred_added: Vec::new(),
            root_total_frames: 1,
            root_scenes: Vec::new(),
            root_labels: Vec::new(),
            root_timeline_def: None,
            vm_timeline_owned: std::collections::HashSet::new(),
            executing_frame_script: None,
            queued_gotos: Vec::new(),
            pending_goto_syncs: Vec::new(),
            script_gate: std::collections::HashMap::new(),
            timeline_place_mat: std::collections::HashMap::new(),
            pending_ctor_bookkeeping: None,
            prev_frame_info: HashMap::new(),
            skip_next_enter_frame: std::collections::HashSet::new(),
            in_enter_frame_broadcast: false,
            skip_debt: false,
            bitmap_assets: HashMap::new(),
            bitmapdata_early_invalid: std::collections::HashSet::new(),
            embedded_bytearrays: HashMap::new(),
            symbol_timelines: HashMap::new(),
            class_symbol_ids: HashMap::new(),
            obj_timelines: HashMap::new(),
            next_vm_so_id: 1 << 30,
            pending_symbol_timeline: None,
            pending_playing: HashMap::new(),
            pending_child_placement: None,
            deferred_timeline_children: HashMap::new(),
            pending_timeline_parent_fields: Vec::new(),
            defer_timeline_parent_fields: false,
            hold_timeline_ctors: false,
            pending_preview_parents: std::collections::HashSet::new(),
            fscommand_quit: 0,
            constructing_timeline_child: 0,
            deferred_timeline_ctors: Vec::new(),
            deferred_added_events: Vec::new(),
            deferred_added_seq: 0,
        };
        vm.register_builtins();
        vm.ensure_function_object(trace_id, 0);
        if let Some(obj_proto) = vm.class_proto_obj("Object") {
            if let Some(o) = vm.heap.get_mut(global_scope) {
                o.prototype = Some(obj_proto);
            }
        }
        let script_object_proto = vm.class_proto_obj("Object");
        if let Some(o) = vm.heap.get_mut(script_global) {
            // A script global is an instance of the undocumented `global`
            // class and inherits Object.prototype, not the playerglobal
            // scope object. Global functions remain reachable through the
            // scope chain rather than through `this`.
            o.prototype = script_object_proto;
        }
        vm
    }

    /// Register the minimal builtin class table (a playerglobal stub): real
    /// [`RuntimeClass`] entries so user classes can extend them, prototype
    /// chains link, and `Construct`/`ConstructProp`/`type_matches` treat them
    /// as classes. Their ctor/cinit indices point at method bodies that can
    /// never exist, so no bytecode ever runs for a builtin. Each class object
    /// is bound on the global scope under its (local) name.
    fn register_builtins(&mut self) {
        // Core playerglobal classes.
        const CORE: [(&str, Option<&str>); 10] = [
            ("Object", None),
            ("Class", Some("Object")),
            ("Function", Some("Object")),
            ("String", Some("Object")),
            ("Number", Some("Object")),
            ("int", Some("Number")),
            ("uint", Some("Number")),
            ("Boolean", Some("Object")),
            ("Array", Some("Object")),
            ("Namespace", Some("Object")),
        ];
        // flash.*/display stubs hit while loading the MDI sample: minimal
        // prototype chains (the real AS3 display hierarchy) so user classes
        // can extend them and getlex/findpropstrict resolve; no natives yet.
        const STUBS: [(&str, Option<&str>); 168] = [
            ("EventDispatcher", Some("Object")),
            ("Event", Some("Object")),
            ("DataEvent", Some("Event")),
            ("ProgressEvent", Some("Event")),
            ("MouseEvent", Some("Event")),
            ("ContextMenuEvent", Some("Event")),
            ("EnterFrameEvent", Some("Event")),
            ("TimerEvent", Some("Event")),
            ("IOErrorEvent", Some("Event")),
            ("FocusEvent", Some("Event")),
            ("KeyboardEvent", Some("Event")),
            ("TextEvent", Some("Event")),
            ("DisplayObject", Some("EventDispatcher")),
            ("InteractiveObject", Some("DisplayObject")),
            ("DisplayObjectContainer", Some("InteractiveObject")),
            ("Stage", Some("DisplayObjectContainer")),
            ("Sprite", Some("DisplayObjectContainer")),
            ("MovieClip", Some("Sprite")),
            ("SimpleButton", Some("InteractiveObject")),
            ("Shape", Some("DisplayObject")),
            ("MorphShape", Some("Shape")),
            ("TextField", Some("InteractiveObject")),
            ("Bitmap", Some("DisplayObject")),
            ("Loader", Some("DisplayObjectContainer")),
            ("LoaderInfo", Some("EventDispatcher")),
            ("Video", Some("DisplayObject")),
            ("Dictionary", Some("Object")),
            ("QName", Some("Object")),
            ("ApplicationDomain", Some("Object")),
            ("Rectangle", Some("Object")),
            ("Point", Some("Object")),
            ("Matrix", Some("Object")),
            ("Matrix3D", Some("Object")),
            ("Vector3D", Some("Object")),
            ("Orientation3D", Some("Object")),
            ("TextFormat", Some("Object")),
            ("TextRun", Some("Object")),
            ("TextLineMetrics", Some("Object")),
            ("TextElement", Some("ContentElement")),
            ("TextBlock", Some("Object")),
            ("Font", Some("Object")),
            ("FontDescription", Some("Object")),
            ("StyleSheet", Some("EventDispatcher")),
            ("ByteArray", Some("Object")),
            ("BitmapData", Some("Object")),
            ("XML", Some("Object")),
            ("XMLList", Some("Object")),
            ("XMLDocument", Some("Object")),
            ("RegExp", Some("Object")),
            ("Vector", Some("Object")),
            ("Proxy", Some("Object")),
            ("Math", Some("Object")),
            ("Security", Some("Object")),
            ("URLRequest", Some("Object")),
            ("URLLoader", Some("EventDispatcher")),
            ("URLVariables", Some("Object")),
            ("URLStream", Some("EventDispatcher")),
            ("Sound", Some("EventDispatcher")),
            ("SoundChannel", Some("EventDispatcher")),
            ("SoundTransform", Some("Object")),
            ("NetConnection", Some("EventDispatcher")),
            ("Responder", Some("Object")),
            ("NetStream", Some("EventDispatcher")),
            ("Socket", Some("EventDispatcher")),
            ("XMLSocket", Some("EventDispatcher")),
            ("FileReference", Some("EventDispatcher")),
            ("SharedObject", Some("EventDispatcher")),
            ("Timer", Some("EventDispatcher")),
            // Geometry / filters / shaders / text engine / networking /
            // system helper classes commonly imported by AVM2 corpus tests
            // and Flex code. Stubbed as plain classes until real behavior is
            // needed.
            ("ColorTransform", Some("Object")),
            ("Transform", Some("Object")),
            ("Graphics", Some("Object")),
            ("BitmapFilter", Some("Object")),
            ("BlurFilter", Some("BitmapFilter")),
            ("ColorMatrixFilter", Some("BitmapFilter")),
            ("DropShadowFilter", Some("BitmapFilter")),
            ("GlowFilter", Some("BitmapFilter")),
            ("BevelFilter", Some("BitmapFilter")),
            ("GradientBevelFilter", Some("BitmapFilter")),
            ("GradientGlowFilter", Some("BitmapFilter")),
            ("ShaderFilter", Some("BitmapFilter")),
            ("ConvolutionFilter", Some("BitmapFilter")),
            ("DisplacementMapFilter", Some("BitmapFilter")),
            ("PNGEncoderOptions", Some("Object")),
            ("JPEGEncoderOptions", Some("Object")),
            ("JPEGXREncoderOptions", Some("Object")),
            ("PrintJobOptions", Some("Object")),
            ("Shader", Some("Object")),
            ("ShaderJob", Some("Object")),
            ("ShaderData", Some("Object")),
            ("ShaderInput", Some("Object")),
            ("ShaderParameter", Some("Object")),
            ("ElementFormat", Some("Object")),
            ("ContentElement", Some("Object")),
            ("GroupElement", Some("ContentElement")),
            ("TextLine", Some("DisplayObjectContainer")),
            ("TextJustifier", Some("Object")),
            ("TabStop", Some("Object")),
            ("LoaderContext", Some("Object")),
            ("PerspectiveProjection", Some("Object")),
            ("FrameLabel", Some("Object")),
            ("Scene", Some("Object")),
            ("Date", Some("Object")),
            ("JSON", Some("Object")),
            ("XMLNode", Some("Object")),
            ("XMLNodeType", Some("Object")),
            ("FileFilter", Some("Object")),
            ("Endian", Some("Object")),
            ("CompressionAlgorithm", Some("Object")),
            ("ObjectEncoding", Some("Object")),
            ("FileMode", Some("Object")),
            ("StageScaleMode", Some("Object")),
            ("StageAlign", Some("Object")),
            ("StageDisplayState", Some("Object")),
            ("StageQuality", Some("Object")),
            ("StringTools", Some("Object")),
            ("FontLookup", Some("Object")),
            ("CFFHinting", Some("Object")),
            ("FontPosture", Some("Object")),
            ("RenderingMode", Some("Object")),
            ("LigatureLevel", Some("Object")),
            ("GraphicElement", Some("ContentElement")),
            ("FontType", Some("Object")),
            ("TextFieldAutoSize", Some("Object")),
            ("TextFieldType", Some("Object")),
            ("TextFormatAlign", Some("Object")),
            ("TextLineValidity", Some("Object")),
            ("TextRotation", Some("Object")),
            ("AntiAliasType", Some("Object")),
            ("GridFitType", Some("Object")),
            ("LineScaleMode", Some("Object")),
            ("CapsStyle", Some("Object")),
            ("JointStyle", Some("Object")),
            ("BlendMode", Some("Object")),
            ("PixelSnapping", Some("Object")),
            ("SpreadMethod", Some("Object")),
            ("InterpolationMethod", Some("Object")),
            ("GradientType", Some("Object")),
            ("ShaderPrecision", Some("Object")),
            ("BitmapFilterQuality", Some("Object")),
            ("BitmapDataChannel", Some("Object")),
            ("BitmapEncodingColorSpace", Some("Object")),
            ("BitmapPixelFormat", Some("Object")),
            ("Collator", Some("Object")),
            ("NumberFormatter", Some("Object")),
            ("DateTimeFormatter", Some("Object")),
            ("LocaleID", Some("Object")),
            ("DateTimeStyle", Some("Object")),
            ("FontStyle", Some("Object")),
            ("FontWeight", Some("Object")),
            ("Capabilities", Some("Object")),
            ("Security", Some("Object")),
            ("System", Some("Object")),
            ("ContextMenu", Some("EventDispatcher")),
            ("ContextMenuItem", Some("EventDispatcher")),
            ("ContextMenuBuiltInItems", Some("Object")),
            ("ContextMenuClipboardItems", Some("Object")),
            ("Keyboard", Some("Object")),
            ("Mouse", Some("Object")),
            ("MouseCursor", Some("Object")),
            ("MouseCursorData", Some("Object")),
            ("SoundMixer", Some("Object")),
            ("SoundLoaderContext", Some("Object")),
            ("StageVideo", Some("Object")),
            ("TextFormat", Some("Object")),
            ("TextRenderer", Some("Object")),
            ("TouchscreenType", Some("Object")),
            ("FocusDirection", Some("Object")),
            ("EventPhase", Some("Object")),
        ];
        // Additional playerglobal classes used by the abstract-class and
        // package-import tests. They are metadata stubs until their native
        // behavior is implemented; construction rules are handled below.
        const EXTRA_STUBS: &[(&str, Option<&str>)] = &[
            ("JPEGLoaderContext", Some("LoaderContext")),
            ("LocalConnection", Some("EventDispatcher")),
            ("Accessibility", Some("Object")),
            ("AccessibilityImplementation", Some("Object")),
            ("AccessibilityProperties", Some("Object")),
            ("AVM1Movie", Some("DisplayObject")),
            ("Capabilities", Some("Object")),
            ("Context3D", Some("EventDispatcher")),
            ("Context3DBlendFactor", Some("Object")),
            ("Context3DCompareMode", Some("Object")),
            ("Context3DClearMask", Some("Object")),
            ("Context3DProfile", Some("Object")),
            ("Context3DProgramType", Some("Object")),
            ("Context3DRenderMode", Some("Object")),
            ("Context3DTextureFormat", Some("Object")),
            ("Context3DTextureFilter", Some("Object")),
            ("Context3DStencilAction", Some("Object")),
            ("Context3DTextureMipmap", Some("Object")),
            ("Context3DTriangleFace", Some("Object")),
            ("Context3DWrapMode", Some("Object")),
            ("Context3DMipFilter", Some("Object")),
            ("Context3DVertexBufferFormat", Some("Object")),
            ("CubeTexture", Some("Object")),
            ("DRMManager", Some("Object")),
            ("DRMPlaybackTimeWindow", Some("Object")),
            ("DRMVoucher", Some("Object")),
            ("ExternalInterface", Some("Object")),
            ("GameInputControl", Some("Object")),
            ("IME", Some("Object")),
            ("IndexBuffer3D", Some("Object")),
            ("MessageChannel", Some("Object")),
            ("Multitouch", Some("Object")),
            ("Program3D", Some("Object")),
            ("RectangleTexture", Some("Object")),
            ("SecurityDomain", Some("Object")),
            ("Stage3D", Some("EventDispatcher")),
            ("StaticText", Some("DisplayObject")),
            ("TextLineMirrorRegion", Some("Object")),
            ("TextSnapshot", Some("Object")),
            ("Texture", Some("Object")),
            ("Utils3D", Some("Object")),
            ("VertexBuffer3D", Some("Object")),
            ("Worker", Some("EventDispatcher")),
            ("WorkerDomain", Some("Object")),
            ("URLLoaderDataFormat", Some("Object")),
            ("GraphicsPathCommand", Some("Object")),
            ("GraphicsPathWinding", Some("Object")),
            ("GraphicsPath", Some("Object")),
            ("GraphicsStroke", Some("Object")),
            ("GraphicsSolidFill", Some("Object")),
            ("GraphicsGradientFill", Some("Object")),
            ("GraphicsEndFill", Some("Object")),
            ("GraphicsBitmapFill", Some("Object")),
            ("GraphicsTrianglePath", Some("Object")),
            ("GraphicsShaderFill", Some("Object")),
            ("IGraphicsData", Some("Object")),
            ("IGraphicsFill", Some("Object")),
            ("IGraphicsPath", Some("Object")),
            ("IGraphicsStroke", Some("Object")),
            ("IEventDispatcher", Some("Object")),
            ("IBitmapDrawable", Some("Object")),
            ("IDataInput", Some("Object")),
            ("IDataOutput", Some("Object")),
            ("IExternalizable", Some("Object")),
            ("FrameLabel", Some("EventDispatcher")),
            ("CurrencyParseResult", Some("Object")),
            ("GameInput", Some("EventDispatcher")),
            ("Trace", Some("Object")),
            ("EastAsianJustifier", Some("Object")),
            ("Scene", Some("Object")),
            ("SpaceJustifier", Some("TextJustifier")),
            ("NetStatusEvent", Some("Event")),
            ("StatusEvent", Some("Event")),
            ("NetStreamPlayOptions", Some("Object")),
            ("PropertyChangeEvent", Some("Event")),
            ("NetFilterEvent", Some("Event")),
            ("ErrorEvent", Some("Event")),
            ("FullScreenEvent", Some("Event")),
            ("ActivityEvent", Some("Event")),
            ("AsyncErrorEvent", Some("Event")),
            ("SecurityErrorEvent", Some("Event")),
            ("HTTPStatusEvent", Some("Event")),
            ("DNSErrorEvent", Some("Event")),
            // Flash Text Engine (flash.text.engine) enum classes — values
            // registered as static string constants below.
            ("TabAlignment", Some("Object")),
            ("Collator", Some("Object")),
            ("CollatorMode", Some("Object")),
            ("LocaleID", Some("Object")),
            ("BreakOpportunity", Some("Object")),
            ("DigitCase", Some("Object")),
            ("DigitWidth", Some("Object")),
            ("Kerning", Some("Object")),
            ("TextBaseline", Some("Object")),
            ("TypographicCase", Some("Object")),
        ];
        // ECMAScript/AVM error hierarchy (playerglobal stubs). Needed by
        // Flex initialization and catch blocks; messages/toString are added
        // separately when errors are constructed.
        const ERRORS: [(&str, Option<&str>); 20] = [
            ("Error", Some("Object")),
            ("ArgumentError", Some("Error")),
            ("TypeError", Some("Error")),
            ("RangeError", Some("Error")),
            ("ReferenceError", Some("Error")),
            ("SyntaxError", Some("Error")),
            ("URIError", Some("Error")),
            ("EvalError", Some("Error")),
            ("SecurityError", Some("Error")),
            ("VerifyError", Some("Error")),
            ("DefinitionError", Some("Error")),
            ("UninitializedError", Some("Error")),
            ("IOError", Some("Error")),
            ("EOFError", Some("IOError")),
            ("MemoryError", Some("Error")),
            ("StackOverflowError", Some("Error")),
            ("IllegalOperationError", Some("Error")),
            ("ScriptTimeoutError", Some("Error")),
            ("InvalidSWFError", Some("Error")),
            ("DRMManagerError", Some("Error")),
        ];
        for (name, super_name) in CORE
            .into_iter()
            .chain(STUBS.into_iter())
            .chain(EXTRA_STUBS.iter().copied())
            .chain(ERRORS.into_iter())
        {
            let class_obj = self.define_builtin(name, super_name);
            if self.heap.lookup(self.global_scope, name).is_none() {
                self.heap.set_prop(self.global_scope, Rc::from(name), Value::Object(class_obj));
            }
        }
        // `Function.prototype` is itself a callable function object. Its own
        // [[Prototype]] is `Object.prototype`, and its `call`/`apply`/
        // `toString` own properties are installed below.
        if let Some(&ci) = self.class_by_name.get("Function") {
            let fp = self.classes[ci].proto_obj;
            let obj_proto = self.class_proto_obj("Object");
            let prot = self.heap.allocate(ScriptObject {
                prototype: obj_proto,
                ..Default::default()
            });
            if let Some(o) = self.heap.get_mut(fp) {
                o.builtin = Some(BuiltinFn::Noop);
                o.is_function_obj = true;
                o.es3_prototype = Some(prot);
            }
            self.heap.set_prop(fp, Rc::from("length"), Value::Number(0.0));
        }
        // AS3 top-level playerglobal functions bound on the global object
        // (namespaces ignored, so `flash.utils.getDefinitionByName` and the
        // unqualified `getDefinitionByName` both find these).
        const GLOBAL_FNS: [(&str, BuiltinFn); 26] = [
            ("getDefinitionByName", BuiltinFn::GetDefinitionByName),
            ("getQualifiedClassName", BuiltinFn::GetQualifiedClassName),
            ("getQualifiedSuperclassName", BuiltinFn::GetQualifiedSuperclassName),
            ("getTimer", BuiltinFn::GetTimer),
            ("isNaN", BuiltinFn::IsNaN),
            ("isFinite", BuiltinFn::IsFinite),
            ("parseInt", BuiltinFn::ParseInt),
            ("parseFloat", BuiltinFn::ParseFloat),
            ("escape", BuiltinFn::Escape),
            ("unescape", BuiltinFn::Unescape),
            ("encodeURI", BuiltinFn::EncodeUri),
            ("decodeURI", BuiltinFn::DecodeUri),
            ("encodeURIComponent", BuiltinFn::EncodeUriComponent),
            ("decodeURIComponent", BuiltinFn::DecodeUriComponent),
            ("escapeMultiByte", BuiltinFn::EscapeMultiByte),
            ("unescapeMultiByte", BuiltinFn::UnescapeMultiByte),
            ("setTimeout", BuiltinFn::SetTimeout),
            ("setInterval", BuiltinFn::SetInterval),
            ("clearTimeout", BuiltinFn::ClearTimeout),
            ("clearInterval", BuiltinFn::ClearTimeout),
            ("registerClassAlias", BuiltinFn::RegisterClassAlias),
            ("getClassByAlias", BuiltinFn::GetClassByAlias),
            ("describeType", BuiltinFn::DescribeType),
            ("isXMLName", BuiltinFn::Noop),
            ("fscommand", BuiltinFn::FSCommand),
            ("casi32", BuiltinFn::DomainMemoryCasi32),
        ];
        for (name, kind) in GLOBAL_FNS {
            if self.heap.lookup(self.global_scope, name).is_none() {
                let id = self.heap.allocate(ScriptObject { builtin: Some(kind), ..Default::default() });
                self.ensure_function_object(id, 0);
                self.heap.set_prop(self.global_scope, Rc::from(name), Value::Object(id));
            }
        }
        // avmplus.describeTypeJSON — the JSON twin of describeType
        // (corpus `describe_type_json`); marker-dispatched like the
        // Stage3D/Context3D natives (no BuiltinFn variant available).
        if self.heap.lookup(self.global_scope, "describeTypeJSON").is_none() {
            let id = self.heap.allocate(ScriptObject {
                is_function_obj: true,
                ..Default::default()
            });
            self.ensure_function_object(id, 0);
            if let Some(o) = self.heap.get_mut(id) {
                o.non_enumerable.push(Rc::from("describeTypeJSON"));
            }
            self.heap.set_prop(
                id,
                Rc::from("__native_method"),
                Value::String(Rc::from("avmplus.describeTypeJSON")),
            );
            self.heap.set_prop(
                self.global_scope,
                Rc::from("describeTypeJSON"),
                Value::Object(id),
            );
        }
        // ApplicationDomain.currentDomain + domain definition lookup methods
        // (used by Flex ResourceBundle to resolve generated resource classes).
        if let Some(&ci) = self.class_by_name.get("ApplicationDomain") {
            let class_obj = self.classes[ci].class_obj;
            let proto_obj = self.classes[ci].proto_obj;
            let domain = self.heap.allocate(ScriptObject {
                prototype: Some(proto_obj),
                ..Default::default()
            });
            // Keep the original script global as the main domain's global.
            // Child domains get their own objects prototyped from it, which
            // preserves the existing single-SWF API and unit-test behavior.
            self.application_domains.insert(
                domain,
                ApplicationDomainState {
                    global: Some(self.script_global),
                    ..Default::default()
                },
            );
            self.active_application_domain = Some(domain);
            self.heap
                .set_prop(class_obj, Rc::from("currentDomain"), Value::Object(domain));
            for (name, kind) in [
                ("hasDefinition", BuiltinFn::ApplicationDomainHasDefinition),
                ("getDefinition", BuiltinFn::ApplicationDomainGetDefinition),
                (
                    "getQualifiedDefinitionNames",
                    BuiltinFn::ApplicationDomainGetQualifiedDefinitionNames,
                ),
            ] {
                let f = self
                    .heap
                    .allocate(ScriptObject { builtin: Some(kind), ..Default::default() });
                self.ensure_function_object(f, 0);
                self.heap.set_prop(proto_obj, Rc::from(name), Value::Object(f));
            }
        }
        if let Some(&ci) = self.class_by_name.get("SecurityDomain") {
            let class_obj = self.classes[ci].class_obj;
            let proto_obj = self.classes[ci].proto_obj;
            let domain = self.heap.allocate(ScriptObject {
                prototype: Some(proto_obj),
                ..Default::default()
            });
            self.heap
                .set_prop(class_obj, Rc::from("currentDomain"), Value::Object(domain));
        }
        // Minimal playerglobal method/property stubs on the display/event
        // class chain so constructors and frame scripts can run (addFrameScript,
        // addChild, stage, graphics, event listener calls, ...).
        let noop: NativeFn = Rc::new(|_| Value::Undefined);
        let ret_arg0: NativeFn = Rc::new(|args| args.first().cloned().unwrap_or(Value::Undefined));
        let ret_false: NativeFn = Rc::new(|_| Value::Bool(false));
        let ret_zero: NativeFn = Rc::new(|_| Value::Number(0.0));
        let ret_null: NativeFn = Rc::new(|_| Value::Null);
        for (class, method) in [
            ("EventDispatcher", "addEventListener"),
            ("EventDispatcher", "removeEventListener"),
            ("EventDispatcher", "willTrigger"),
            ("DisplayObjectContainer", "removeChildAt"),
            ("DisplayObjectContainer", "setChildIndex"),
            ("DisplayObjectContainer", "swapChildren"),
            ("DisplayObjectContainer", "swapChildrenAt"),
            ("MovieClip", "stop"),
            ("MovieClip", "play"),
            ("Sprite", "startDrag"),
            ("Sprite", "stopDrag"),
            ("DisplayObject", "localToGlobal"),
            ("DisplayObject", "local3DToGlobal"),
            ("DisplayObject", "globalToLocal"),
            ("InteractiveObject", "requestSoftKeyboard"),
            ("TextField", "appendText"),
            ("TextField", "getImageReference"),
            ("TextField", "setTextFormat"),
            ("FileReference", "browse"),
            ("FileReference", "upload"),
            ("FileReference", "download"),
            ("FileReference", "save"),
            ("FileReference", "cancel"),
        ] {
            self.add_builtin_method(class, method, Rc::clone(&noop));
        }
        self.add_builtin_fn("TextField", "setSelection", BuiltinFn::TextFieldSetSelection);
        for (class, name, kind) in [
            ("TextBlock", "createTextLine", BuiltinFn::FteCreateTextLine),
            ("TextBlock", "recreateTextLine", BuiltinFn::FteRecreateTextLine),
            ("TextBlock", "releaseLines", BuiltinFn::FteReleaseLines),
            ("GroupElement", "getElementAt", BuiltinFn::FteGetElementAt),
            ("GroupElement", "setElements", BuiltinFn::FteSetElements),
            ("GroupElement", "replaceElements", BuiltinFn::FteReplaceElements),
            ("GroupElement", "splitTextElement", BuiltinFn::FteSplitTextElement),
            ("TextLine", "getAtomIndexAtCharIndex", BuiltinFn::FteGetAtomIndexAtCharIndex),
        ] {
            self.add_builtin_fn(class, name, kind);
        }
        for (name, kind) in [
            ("setStyle", BuiltinFn::StyleSheetSetStyle),
            ("getStyle", BuiltinFn::StyleSheetGetStyle),
            ("clear", BuiltinFn::StyleSheetClear),
            ("parseCSS", BuiltinFn::StyleSheetParseCss),
            ("transform", BuiltinFn::StyleSheetTransform),
        ] {
            self.add_builtin_fn("StyleSheet", name, kind);
        }
        self.add_builtin_fn("AVM1Movie", "call", BuiltinFn::Avm1MovieCall);
        self.add_builtin_fn("AVM1Movie", "addCallback", BuiltinFn::Avm1MovieAddCallback);
        for (method, f) in [
            ("accDoDefaultAction", Rc::clone(&noop)),
            ("accSelect", Rc::clone(&noop)),
            ("accLocation", Rc::clone(&ret_null)),
            ("get_accDefaultAction", Rc::clone(&ret_null)),
            ("get_accFocus", Rc::clone(&ret_zero)),
            ("get_accName", Rc::clone(&ret_null)),
            ("get_accSelection", Rc::clone(&ret_null)),
            ("get_accValue", Rc::clone(&ret_null)),
            ("getChildIDArray", Rc::clone(&ret_null)),
            ("isLabeledBy", Rc::clone(&ret_false)),
        ] {
            self.add_builtin_method("AccessibilityImplementation", method, f);
        }
        self.add_builtin_fn(
            "AccessibilityImplementation",
            "get_accRole",
            BuiltinFn::AccessibilityGetRole,
        );
        self.add_builtin_fn(
            "AccessibilityImplementation",
            "get_accState",
            BuiltinFn::AccessibilityGetState,
        );
        // MovieClip.addFrameScript needs VM access (to store the callable on
        // the receiver), so it is a BuiltinFn rather than a plain native.
        if let Some(&ci) = self.class_by_name.get("MovieClip") {
            let proto = self.classes[ci].proto_obj;
            let f = self.heap.allocate(ScriptObject {
                builtin: Some(BuiltinFn::MovieClipAddFrameScript),
                ..Default::default()
            });
            self.ensure_function_object(f, 0);
            if let Some(obj) = self.heap.get_mut(proto) {
                obj.non_enumerable.push(Rc::from("addFrameScript"));
            }
            self.heap.set_prop(proto, Rc::from("addFrameScript"), Value::Object(f));
            for (name, kind) in [
                ("gotoAndStop", BuiltinFn::MovieClipGotoAndStop),
                ("gotoAndPlay", BuiltinFn::MovieClipGotoAndPlay),
                ("nextFrame", BuiltinFn::MovieClipNextFrame),
                ("prevFrame", BuiltinFn::MovieClipPrevFrame),
                ("nextScene", BuiltinFn::MovieClipNextScene),
                ("prevScene", BuiltinFn::MovieClipPrevScene),
            ] {
                let f = self.heap.allocate(ScriptObject {
                    builtin: Some(kind),
                    ..Default::default()
                });
                self.ensure_function_object(f, 0);
                if let Some(obj) = self.heap.get_mut(proto) {
                    obj.non_enumerable.push(Rc::from(name));
                }
                self.heap.set_prop(proto, Rc::from(name), Value::Object(f));
            }
        }
        // Global ECMAScript constants expected by scripts.
        self.heap.set_prop(self.global_scope, Rc::from("undefined"), Value::Undefined);
        self.heap.set_prop(self.global_scope, Rc::from("NaN"), Value::Number(f64::NAN));
        self.heap.set_prop(self.global_scope, Rc::from("Infinity"), Value::Number(f64::INFINITY));
        self.add_builtin_static_prop("Accessibility", "active", Value::Bool(false));
        self.add_builtin_prop("AccessibilityImplementation", "errno", Value::Number(0.0));
        self.add_builtin_prop("AccessibilityImplementation", "stub", Value::Bool(false));
        self.add_builtin_static_prop(
            "ApplicationDomain",
            "MIN_DOMAIN_MEMORY_LENGTH",
            Value::Number(1024.0),
        );

        // ECMAScript core methods on Object / Function / Array / String /
        // Number / Boolean prototypes. These need VM access (receiver-aware
        // builtins) so they use BuiltinFn instead of the plain NativeFn table.
        for (name, kind) in [
            ("toString", BuiltinFn::ObjectToString),
            ("toLocaleString", BuiltinFn::ObjectToString),
            ("valueOf", BuiltinFn::ObjectValueOf),
            ("hasOwnProperty", BuiltinFn::ObjectHasOwnProperty),
            ("isPrototypeOf", BuiltinFn::ObjectIsPrototypeOf),
            ("propertyIsEnumerable", BuiltinFn::ObjectPropertyIsEnumerable),
            ("setPropertyIsEnumerable", BuiltinFn::ObjectSetPropertyIsEnumerable),
        ] {
            self.add_builtin_fn("Object", name, kind);
        }
        for (name, kind) in [
            ("call", BuiltinFn::FunctionCall),
            ("apply", BuiltinFn::FunctionApply),
            ("toString", BuiltinFn::FunctionToString),
            ("toLocaleString", BuiltinFn::FunctionToString),
        ] {
            self.add_builtin_fn("Function", name, kind);
        }
        self.add_builtin_fn("Function", "valueOf", BuiltinFn::ObjectValueOf);
        for (name, kind) in [
            ("push", BuiltinFn::ArrayPush),
            ("pop", BuiltinFn::ArrayPop),
            ("shift", BuiltinFn::ArrayShift),
            ("unshift", BuiltinFn::ArrayUnshift),
            ("concat", BuiltinFn::ArrayConcat),
            ("join", BuiltinFn::ArrayJoin),
            ("indexOf", BuiltinFn::ArrayIndexOf),
            ("lastIndexOf", BuiltinFn::ArrayLastIndexOf),
            ("removeAt", BuiltinFn::ArrayRemoveAt),
            ("slice", BuiltinFn::ArraySlice),
            ("reverse", BuiltinFn::ArrayReverse),
            ("splice", BuiltinFn::ArraySplice),
            ("sort", BuiltinFn::ArraySort),
            ("sortOn", BuiltinFn::ArraySortOn),
            ("map", BuiltinFn::ArrayMap),
            ("filter", BuiltinFn::ArrayFilter),
            ("every", BuiltinFn::ArrayEvery),
            ("some", BuiltinFn::ArraySome),
            ("forEach", BuiltinFn::ArrayForEach),
            ("toString", BuiltinFn::ArrayJoin),
            ("toLocaleString", BuiltinFn::ArrayToLocaleString),
            ("valueOf", BuiltinFn::ObjectValueOf),
        ] {
            self.add_builtin_fn("Array", name, kind);
        }
        for (name, kind) in [
            ("charAt", BuiltinFn::StringCharAt),
            ("charCodeAt", BuiltinFn::StringCharCodeAt),
            ("concat", BuiltinFn::StringConcat),
            ("indexOf", BuiltinFn::StringIndexOf),
            ("lastIndexOf", BuiltinFn::StringLastIndexOf),
            ("slice", BuiltinFn::StringSlice),
            ("substr", BuiltinFn::StringSubstr),
            ("substring", BuiltinFn::StringSubstring),
            ("toLowerCase", BuiltinFn::StringToLowerCase),
            ("toLocaleLowerCase", BuiltinFn::StringToLowerCase),
            ("toUpperCase", BuiltinFn::StringToUpperCase),
            ("toLocaleUpperCase", BuiltinFn::StringToUpperCase),
            ("split", BuiltinFn::StringSplit),
            ("match", BuiltinFn::StringMatch),
            ("replace", BuiltinFn::StringReplace),
            ("search", BuiltinFn::StringSearch),
            ("localeCompare", BuiltinFn::StringLocaleCompare),
            ("toString", BuiltinFn::ObjectValueOf),
            ("valueOf", BuiltinFn::ObjectValueOf),
        ] {
            self.add_builtin_fn("String", name, kind);
        }
        self.add_builtin_static_fn("String", "fromCharCode", BuiltinFn::StringFromCharCode);
        for (name, kind) in [
            ("exec", BuiltinFn::RegExpExec),
            ("test", BuiltinFn::RegExpTest),
            ("toString", BuiltinFn::RegExpToString),
            ("toLocaleString", BuiltinFn::RegExpToString),
        ] {
            self.add_builtin_fn("RegExp", name, kind);
        }
        for (name, kind) in [
            ("clear", BuiltinFn::ByteArrayClear),
            ("toString", BuiltinFn::ByteArrayToString),
            ("readBoolean", BuiltinFn::ByteArrayReadBoolean),
            ("readByte", BuiltinFn::ByteArrayReadByte),
            ("readUnsignedByte", BuiltinFn::ByteArrayReadUnsignedByte),
            ("readShort", BuiltinFn::ByteArrayReadShort),
            ("readUnsignedShort", BuiltinFn::ByteArrayReadUnsignedShort),
            ("readInt", BuiltinFn::ByteArrayReadInt),
            ("readUnsignedInt", BuiltinFn::ByteArrayReadUnsignedInt),
            ("readFloat", BuiltinFn::ByteArrayReadFloat),
            ("readDouble", BuiltinFn::ByteArrayReadDouble),
            ("readUTFBytes", BuiltinFn::ByteArrayReadUTFBytes),
            ("readUTF", BuiltinFn::ByteArrayReadUTF),
            ("readMultiByte", BuiltinFn::ByteArrayReadMultiByte),
            ("readBytes", BuiltinFn::ByteArrayReadBytes),
            ("readObject", BuiltinFn::ByteArrayReadObject),
            ("writeBoolean", BuiltinFn::ByteArrayWriteBoolean),
            ("writeByte", BuiltinFn::ByteArrayWriteByte),
            ("writeUnsignedByte", BuiltinFn::ByteArrayWriteUnsignedByte),
            ("writeShort", BuiltinFn::ByteArrayWriteShort),
            ("writeUnsignedShort", BuiltinFn::ByteArrayWriteUnsignedShort),
            ("writeInt", BuiltinFn::ByteArrayWriteInt),
            ("writeUnsignedInt", BuiltinFn::ByteArrayWriteUnsignedInt),
            ("writeFloat", BuiltinFn::ByteArrayWriteFloat),
            ("writeDouble", BuiltinFn::ByteArrayWriteDouble),
            ("writeUTF", BuiltinFn::ByteArrayWriteUTF),
            ("writeUTFBytes", BuiltinFn::ByteArrayWriteUTFBytes),
            ("writeMultiByte", BuiltinFn::ByteArrayWriteMultiByte),
            ("writeBytes", BuiltinFn::ByteArrayWriteBytes),
            ("writeObject", BuiltinFn::ByteArrayWriteObject),
            ("compress", BuiltinFn::ByteArrayCompress),
            ("uncompress", BuiltinFn::ByteArrayUncompress),
            ("deflate", BuiltinFn::ByteArrayDeflate),
            ("inflate", BuiltinFn::ByteArrayInflate),
        ] {
            self.add_builtin_fn("ByteArray", name, kind);
        }
        for (name, op) in [
                ("getPixel", BitmapDataOp::GetPixel),
                ("getPixel32", BitmapDataOp::GetPixel32),
                ("setPixel", BitmapDataOp::SetPixel),
                ("setPixel32", BitmapDataOp::SetPixel32),
                ("fillRect", BitmapDataOp::FillRect),
                ("scroll", BitmapDataOp::Scroll),
                ("clone", BitmapDataOp::Clone),
                ("dispose", BitmapDataOp::Dispose),
                ("lock", BitmapDataOp::Lock),
                ("unlock", BitmapDataOp::Unlock),
                ("getPixels", BitmapDataOp::GetPixels),
                ("setPixels", BitmapDataOp::SetPixels),
                ("getVector", BitmapDataOp::GetVector),
                ("setVector", BitmapDataOp::SetVector),
                ("copyPixels", BitmapDataOp::CopyPixels),
                ("copyChannel", BitmapDataOp::CopyChannel),
                ("colorTransform", BitmapDataOp::ColorTransform),
                ("compare", BitmapDataOp::Compare),
                ("hitTest", BitmapDataOp::HitTest),
                ("floodFill", BitmapDataOp::FloodFill),
                ("threshold", BitmapDataOp::Threshold),
                ("merge", BitmapDataOp::Merge),
                ("paletteMap", BitmapDataOp::PaletteMap),
                ("noise", BitmapDataOp::Noise),
                ("perlinNoise", BitmapDataOp::PerlinNoise),
                ("draw", BitmapDataOp::Draw),
                ("drawWithQuality", BitmapDataOp::DrawWithQuality),
                ("applyFilter", BitmapDataOp::ApplyFilter),
                ("generateFilterRect", BitmapDataOp::GenerateFilterRect),
                ("histogram", BitmapDataOp::Histogram),
                ("copyPixelsToByteArray", BitmapDataOp::CopyPixelsToByteArray),
                ("getColorBoundsRect", BitmapDataOp::GetColorBoundsRect),
                ("encode", BitmapDataOp::Encode),
                ("pixelDissolve", BitmapDataOp::PixelDissolve),
            ] {
                self.add_bitmapdata_fn(name, op);
            }
        for (name, kind) in [
            ("toString", BuiltinFn::NumberToString),
            ("toLocaleString", BuiltinFn::NumberToString),
            ("toFixed", BuiltinFn::NumberToFixed),
            ("toExponential", BuiltinFn::NumberToExponential),
            ("toPrecision", BuiltinFn::NumberToPrecision),
            ("valueOf", BuiltinFn::ObjectValueOf),
        ] {
            self.add_builtin_fn("Number", name, kind);
        }
        self.add_builtin_fn("Boolean", "toString", BuiltinFn::BooleanToString);
        self.add_builtin_fn("Boolean", "valueOf", BuiltinFn::ObjectValueOf);
        for (name, kind) in [
            ("abs", BuiltinFn::MathAbs),
            ("ceil", BuiltinFn::MathCeil),
            ("floor", BuiltinFn::MathFloor),
            ("round", BuiltinFn::MathRound),
            ("max", BuiltinFn::MathMax),
            ("min", BuiltinFn::MathMin),
            ("pow", BuiltinFn::MathPow),
            ("sqrt", BuiltinFn::MathSqrt),
            ("sin", BuiltinFn::MathSin),
            ("cos", BuiltinFn::MathCos),
            ("tan", BuiltinFn::MathTan),
            ("asin", BuiltinFn::MathAsin),
            ("acos", BuiltinFn::MathAcos),
            ("atan", BuiltinFn::MathAtan),
            ("atan2", BuiltinFn::MathAtan2),
            ("exp", BuiltinFn::MathExp),
            ("log", BuiltinFn::MathLog),
            ("random", BuiltinFn::MathRandom),
        ] {
            self.add_builtin_static_fn("Math", name, kind);
        }
        for (name, v) in [
            ("MAX_VALUE", f64::MAX),
            ("MIN_VALUE", f64::MIN_POSITIVE),
            ("NaN", f64::NAN),
            ("NEGATIVE_INFINITY", f64::NEG_INFINITY),
            ("POSITIVE_INFINITY", f64::INFINITY),
        ] {
            self.add_builtin_static_prop("Number", name, Value::Number(v));
        }
        for (name, v) in [
            ("CASEINSENSITIVE", 1.0),
            ("DESCENDING", 2.0),
            ("UNIQUESORT", 4.0),
            ("RETURNINDEXEDARRAY", 8.0),
            ("NUMERIC", 16.0),
        ] {
            self.add_builtin_static_prop("Array", name, Value::Number(v));
        }
        self.add_builtin_static_prop("Math", "PI", Value::Number(std::f64::consts::PI));
        self.add_builtin_static_prop("Math", "E", Value::Number(std::f64::consts::E));
        self.add_builtin_static_prop("Math", "LN10", Value::Number(std::f64::consts::LN_10));
        self.add_builtin_static_prop("Math", "LN2", Value::Number(std::f64::consts::LN_2));
        self.add_builtin_static_prop("Math", "LOG10E", Value::Number(std::f64::consts::LOG10_E));
        self.add_builtin_static_prop("Math", "LOG2E", Value::Number(std::f64::consts::LOG2_E));
        self.add_builtin_static_prop("Math", "SQRT1_2", Value::Number(std::f64::consts::FRAC_1_SQRT_2));
        self.add_builtin_static_prop("Math", "SQRT2", Value::Number(std::f64::consts::SQRT_2));
        self.add_builtin_static_fn("JSON", "parse", BuiltinFn::JsonParse);
        self.add_builtin_static_fn("JSON", "stringify", BuiltinFn::JsonStringify);
        // flash.display3D playerglobal constants (corpus
        // context3d_clear_mask / stage3d_blend / context3d_creation).
        {
            let s = |v: &str| Value::String(Rc::from(v));
            for (cls, name, v) in [
                ("Context3DClearMask", "COLOR", Value::Number(1.0)),
                ("Context3DClearMask", "DEPTH", Value::Number(2.0)),
                ("Context3DClearMask", "STENCIL", Value::Number(4.0)),
                ("Context3DClearMask", "ALL", Value::Number(7.0)),
                ("Context3DBlendFactor", "ZERO", s("zero")),
                ("Context3DBlendFactor", "ONE", s("one")),
                ("Context3DBlendFactor", "SOURCE_COLOR", s("sourceColor")),
                (
                    "Context3DBlendFactor",
                    "ONE_MINUS_SOURCE_COLOR",
                    s("oneMinusSourceColor"),
                ),
                (
                    "Context3DBlendFactor",
                    "DESTINATION_COLOR",
                    s("destinationColor"),
                ),
                (
                    "Context3DBlendFactor",
                    "ONE_MINUS_DESTINATION_COLOR",
                    s("oneMinusDestinationColor"),
                ),
                ("Context3DBlendFactor", "SOURCE_ALPHA", s("sourceAlpha")),
                (
                    "Context3DBlendFactor",
                    "ONE_MINUS_SOURCE_ALPHA",
                    s("oneMinusSourceAlpha"),
                ),
                (
                    "Context3DBlendFactor",
                    "DESTINATION_ALPHA",
                    s("destinationAlpha"),
                ),
                (
                    "Context3DBlendFactor",
                    "ONE_MINUS_DESTINATION_ALPHA",
                    s("oneMinusDestinationAlpha"),
                ),
                ("Context3DProgramType", "VERTEX", s("vertex")),
                ("Context3DProgramType", "FRAGMENT", s("fragment")),
                ("Context3DTriangleFace", "NONE", s("none")),
                ("Context3DTriangleFace", "BACK", s("back")),
                ("Context3DTriangleFace", "FRONT", s("front")),
                ("Context3DTriangleFace", "FRONT_AND_BACK", s("frontAndBack")),
                ("Context3DTextureFilter", "NEAREST", s("nearest")),
                ("Context3DTextureFilter", "LINEAR", s("linear")),
                (
                    "Context3DTextureFilter",
                    "ANISOTROPIC2X",
                    s("anisotropic2x"),
                ),
                (
                    "Context3DTextureFilter",
                    "ANISOTROPIC4X",
                    s("anisotropic4x"),
                ),
                (
                    "Context3DTextureFilter",
                    "ANISOTROPIC8X",
                    s("anisotropic8x"),
                ),
                (
                    "Context3DTextureFilter",
                    "ANISOTROPIC16X",
                    s("anisotropic16x"),
                ),
                ("Context3DWrapMode", "CLAMP", s("clamp")),
                ("Context3DWrapMode", "REPEAT", s("repeat")),
                (
                    "Context3DWrapMode",
                    "CLAMP_U_REPEAT_V",
                    s("clamp_u_repeat_v"),
                ),
                (
                    "Context3DWrapMode",
                    "REPEAT_U_CLAMP_V",
                    s("repeat_u_clamp_v"),
                ),
                ("Context3DMipFilter", "MIPNONE", s("mipnone")),
                ("Context3DMipFilter", "MIPNEAREST", s("mipnearest")),
                ("Context3DMipFilter", "MIPLINEAR", s("miplinear")),
                (
                    "Context3DStencilAction",
                    "DECREMENT_SATURATE",
                    s("decrementSaturate"),
                ),
                (
                    "Context3DStencilAction",
                    "DECREMENT_WRAP",
                    s("decrementWrap"),
                ),
                (
                    "Context3DStencilAction",
                    "INCREMENT_SATURATE",
                    s("incrementSaturate"),
                ),
                (
                    "Context3DStencilAction",
                    "INCREMENT_WRAP",
                    s("incrementWrap"),
                ),
                ("Context3DStencilAction", "INVERT", s("invert")),
                ("Context3DStencilAction", "KEEP", s("keep")),
                ("Context3DStencilAction", "SET", s("set")),
                ("Context3DStencilAction", "ZERO", s("zero")),
                ("Context3DRenderMode", "AUTO", s("auto")),
                ("Context3DRenderMode", "SOFTWARE", s("software")),
                ("Context3DVertexBufferFormat", "BYTES_4", s("bytes4")),
                ("Context3DVertexBufferFormat", "FLOAT_1", s("float1")),
                ("Context3DVertexBufferFormat", "FLOAT_2", s("float2")),
                ("Context3DVertexBufferFormat", "FLOAT_3", s("float3")),
                ("Context3DVertexBufferFormat", "FLOAT_4", s("float4")),
                ("Context3DCompareMode", "ALWAYS", s("always")),
                ("Context3DCompareMode", "EQUAL", s("equal")),
                ("Context3DCompareMode", "GREATER", s("greater")),
                ("Context3DCompareMode", "GREATER_EQUAL", s("greaterEqual")),
                ("Context3DCompareMode", "LESS", s("less")),
                ("Context3DCompareMode", "LESS_EQUAL", s("lessEqual")),
                ("Context3DCompareMode", "NEVER", s("never")),
                ("Context3DCompareMode", "NOT_EQUAL", s("notEqual")),
                ("Context3DProfile", "BASELINE", s("baseline")),
                (
                    "Context3DProfile",
                    "BASELINE_CONSTRAINED",
                    s("baselineConstrained"),
                ),
                (
                    "Context3DProfile",
                    "BASELINE_EXTENDED",
                    s("baselineExtended"),
                ),
                ("Context3DProfile", "STANDARD", s("standard")),
                (
                    "Context3DProfile",
                    "STANDARD_CONSTRAINED",
                    s("standardConstrained"),
                ),
                (
                    "Context3DProfile",
                    "STANDARD_EXTENDED",
                    s("standardExtended"),
                ),
                ("Context3DTextureFormat", "BGRA", s("bgra")),
                ("Context3DTextureFormat", "BGRA_PACKED", s("bgraPacked4444")),
                ("Context3DTextureFormat", "BGR_PACKED", s("bgrPacked565")),
                ("Context3DTextureFormat", "COMPRESSED", s("compressed")),
                (
                    "Context3DTextureFormat",
                    "COMPRESSED_ALPHA",
                    s("compressedAlpha"),
                ),
                (
                    "Context3DTextureFormat",
                    "RGBA_HALF_FLOAT",
                    s("rgbaHalfFloat"),
                ),
            ] {
                self.add_builtin_static_prop(cls, name, v);
            }
        }
        // Flash Text Engine (flash.text.engine) enum constants — all
        // strings (tabstop_properties / FTE validation).
        {
            let s = |v: &str| Value::String(Rc::from(v));
            for (cls, name, v) in [
                ("TabAlignment", "CENTER", s("center")),
                ("TabAlignment", "DECIMAL", s("decimal")),
                ("TabAlignment", "END", s("end")),
                ("TabAlignment", "START", s("start")),
                ("BreakOpportunity", "ALL", s("all")),
                ("BreakOpportunity", "ANY", s("any")),
                ("BreakOpportunity", "AUTO", s("auto")),
                ("BreakOpportunity", "NONE", s("none")),
                ("DigitCase", "DEFAULT", s("default")),
                ("DigitCase", "LINING", s("lining")),
                ("DigitCase", "OLD_STYLE", s("oldStyle")),
                ("DigitWidth", "DEFAULT", s("default")),
                ("DigitWidth", "PROPORTIONAL", s("proportional")),
                ("DigitWidth", "TABULAR", s("tabular")),
                ("Kerning", "AUTO", s("auto")),
                ("Kerning", "OFF", s("off")),
                ("Kerning", "ON", s("on")),
                ("TextBaseline", "ASCENT", s("ascent")),
                ("TextBaseline", "DESCENT", s("descent")),
                (
                    "TextBaseline",
                    "IDEOGRAPHIC_BOTTOM",
                    s("ideographicBottom"),
                ),
                (
                    "TextBaseline",
                    "IDEOGRAPHIC_CENTER",
                    s("ideographicCenter"),
                ),
                ("TextBaseline", "IDEOGRAPHIC_TOP", s("ideographicTop")),
                ("TextBaseline", "ROMAN", s("roman")),
                (
                    "TextBaseline",
                    "USE_DOMINANT_BASELINE",
                    s("useDominantBaseline"),
                ),
                ("TypographicCase", "CAPS", s("caps")),
                (
                    "TypographicCase",
                    "CAPS_AND_SMALL_CAPS",
                    s("capsAndSmallCaps"),
                ),
                ("TypographicCase", "DEFAULT", s("default")),
                ("TypographicCase", "LOWERCASE", s("lowercase")),
                ("TypographicCase", "SMALL_CAPS", s("smallCaps")),
                ("TypographicCase", "TITLE", s("title")),
                ("TypographicCase", "UPPERCASE", s("uppercase")),
            ] {
                self.add_builtin_static_prop(cls, name, v);
            }
        }
        // flash.globalization.CollatorMode (collator_* corpus).
        {
            let s = |v: &str| Value::String(Rc::from(v));
            self.add_builtin_static_prop("CollatorMode", "SORTING", s("sorting"));
            self.add_builtin_static_prop("CollatorMode", "MATCHING", s("matching"));
            self.add_builtin_static_prop("LocaleID", "DEFAULT", s("i-default"));
        }
        // flash.text.engine::ContentElement statics (content_element_basic).
        self.add_builtin_static_prop(
            "ContentElement",
            "GRAPHIC_ELEMENT",
            Value::Number(65007.0),
        );
        self.register_date_builtins();
        self.register_vector_builtins();
        self.register_geom_builtins();
        self.register_geom2d_builtins();
        self.register_e4x_name_builtins();
        self.register_xml_builtins();
        self.register_textfield_builtins();
        // Common playerglobal enum/string constants (static class members).
        for (class, pairs) in [
            ("Endian", &[("BIG_ENDIAN", "bigEndian"), ("LITTLE_ENDIAN", "littleEndian")][..]),
            ("StageScaleMode", &[("EXACT_FIT", "exactFit"), ("NO_BORDER", "noBorder"), ("NO_SCALE", "noScale"), ("SHOW_ALL", "showAll")][..]),
            ("StageAlign", &[("TOP", "T"), ("BOTTOM", "B"), ("LEFT", "L"), ("RIGHT", "R"), ("TOP_LEFT", "TL"), ("TOP_RIGHT", "TR"), ("BOTTOM_LEFT", "BL"), ("BOTTOM_RIGHT", "BR")][..]),
            ("StageDisplayState", &[("FULL_SCREEN", "fullScreen"), ("NORMAL", "normal"), ("FULL_SCREEN_INTERACTIVE", "fullScreenInteractive")][..]),
            ("StageQuality", &[("LOW", "low"), ("MEDIUM", "medium"), ("HIGH", "high"), ("BEST", "best"), ("BEST_AVAILABLE", "best"), ("HIGH_8X8", "high"), ("HIGH_8X8_LINEAR", "high"), ("HIGH_16X16", "high"), ("HIGH_16X16_LINEAR", "high"), ("MEDIUM_8X8", "medium"), ("MEDIUM_8X8_LINEAR", "medium"), ("MEDIUM_16X16", "medium"), ("MEDIUM_16X16_LINEAR", "medium")][..]),
            ("LineScaleMode", &[("NORMAL", "normal"), ("HORIZONTAL", "horizontal"), ("VERTICAL", "vertical"), ("NONE", "none")][..]),
            ("CapsStyle", &[("ROUND", "round"), ("NONE", "none"), ("SQUARE", "square")][..]),
            ("JointStyle", &[("ROUND", "round"), ("BEVEL", "bevel"), ("MITER", "miter")][..]),
            ("InterpolationMethod", &[("RGB", "rgb"), ("LINEAR_RGB", "linearRGB")][..]),
            ("SpreadMethod", &[("PAD", "pad"), ("REFLECT", "reflect"), ("REPEAT", "repeat")][..]),
            ("GradientType", &[("LINEAR", "linear"), ("RADIAL", "radial")][..]),
            ("BlendMode", &[("NORMAL", "normal"), ("ADD", "add"), ("ALPHA", "alpha"), ("DARKEN", "darken"), ("DIFFERENCE", "difference"), ("ERASE", "erase"), ("HARDLIGHT", "hardlight"), ("INVERT", "invert"), ("LAYER", "layer"), ("LIGHTEN", "lighten"), ("MULTIPLY", "multiply"), ("OVERLAY", "overlay"), ("SCREEN", "screen"), ("SHADER", "shader"), ("SUBTRACT", "subtract")][..]),
            ("FontStyle", &[("REGULAR", "regular"), ("ITALIC", "italic"), ("BOLD", "bold"), ("BOLD_ITALIC", "boldItalic")][..]),
            ("FontWeight", &[("NORMAL", "normal"), ("BOLD", "bold")][..]),
            ("FontLookup", &[("DEVICE", "device"), ("EMBEDDED_CFF", "embeddedCFF")][..]),
            ("CFFHinting", &[("HORIZONTAL_STEM", "horizontalStem"), ("NONE", "none")][..]),
            ("FontPosture", &[("ITALIC", "italic"), ("NORMAL", "normal")][..]),
            ("RenderingMode", &[("CFF", "cff"), ("NORMAL", "normal")][..]),
            ("LigatureLevel", &[("COMMON", "common"), ("EXOTIC", "exotic"), ("MINIMUM", "minimum"), ("NONE", "none"), ("UNCOMMON", "uncommon")][..]),
            ("TextLineValidity", &[("INVALID", "invalid"), ("POSSIBLY_INVALID", "possiblyInvalid"), ("STATIC", "static"), ("VALID", "valid")][..]),
            ("TextRotation", &[("AUTO", "auto"), ("ROTATE_0", "rotate0"), ("ROTATE_90", "rotate90"), ("ROTATE_180", "rotate180"), ("ROTATE_270", "rotate270")][..]),
            ("TextFieldType", &[("DYNAMIC", "dynamic"), ("INPUT", "input")][..]),
            ("TextFieldAutoSize", &[("NONE", "none"), ("LEFT", "left"), ("RIGHT", "right"), ("CENTER", "center")][..]),
            ("TextFormatAlign", &[("LEFT", "left"), ("CENTER", "center"), ("RIGHT", "right"), ("JUSTIFY", "justify"), ("START", "start"), ("END", "end")][..]),
            ("AntiAliasType", &[("NORMAL", "normal"), ("ADVANCED", "advanced")][..]),
            ("GridFitType", &[("NONE", "none"), ("PIXEL", "pixel"), ("SUBPIXEL", "subpixel")][..]),
            ("PixelSnapping", &[("AUTO", "auto"), ("ALWAYS", "always"), ("NEVER", "never")][..]),
            ("FileMode", &[("READ", "read"), ("WRITE", "write"), ("APPEND", "append"), ("UPDATE", "update")][..]),
            ("ShaderPrecision", &[("FULL", "full"), ("FAST", "fast")][..]),
            ("Security", &[("sandboxType", "application")][..]),
            ("CompressionAlgorithm", &[("ZLIB", "zlib"), ("DEFLATE", "deflate"), ("LZMA", "lzma")][..]),
        ] {
            for (name, val) in pairs {
                self.add_builtin_static_prop(class, name, Value::String(Rc::from(*val)));
            }
        }
        for (class, pairs) in [
            ("ObjectEncoding", &[("AMF0", 0), ("AMF1", 1), ("AMF3", 3), ("DEFAULT", 3)][..]),
            ("BitmapFilterQuality", &[("LOW", 1), ("MEDIUM", 2), ("HIGH", 3)][..]),
        ] {
            for (name, val) in pairs {
                self.add_builtin_static_prop(class, name, Value::Number(*val as f64));
            }
        }
        self.add_builtin_static_prop("ByteArray", "defaultObjectEncoding", Value::Number(3.0));
        for (name, v) in [
            ("screenResolutionX", 1536.0),
            ("screenResolutionY", 864.0),
            ("pixelAspectRatio", 1.0),
            ("screenDPI", 72.0),
        ] {
            self.add_builtin_static_prop("Capabilities", name, Value::Number(v));
        }
        self.add_builtin_static_prop("SoundMixer", "bufferTime", Value::Number(5.0));
        for method in ["allowDomain", "allowInsecureDomain", "loadPolicyFile", "showSettings", "gc", "pause", "resume"] {
            let class = if method == "gc" || method == "pause" || method == "resume" { "System" } else { "Security" };
            self.add_builtin_static_fn(class, method, BuiltinFn::Noop);
        }
        self.add_builtin_static_fn("System", "exit", BuiltinFn::SystemExit);
        self.add_builtin_static_fn("System", "setClipboard", BuiltinFn::SystemSetClipboard);
        // ExternalInterface.call/addCallback dispatch through markers
        // (the container is emulated: `call` invokes the registered AS3
        // callback — corpus external_interface).
        self.add_builtin_static_prop("ExternalInterface", "objectID", Value::Null);
        self.add_builtin_static_prop("ExternalInterface", "available", Value::Bool(true));
        self.add_builtin_static_fn("SharedObject", "getLocal", BuiltinFn::SharedObjectGetLocal);
        // Error hierarchy: prototype.name/message plus toString and static
        // getErrorMessage.
        self.add_builtin_fn("Error", "toString", BuiltinFn::ErrorToString);
        self.add_builtin_fn("Error", "getStackTrace", BuiltinFn::ErrorGetStackTrace);
        self.add_builtin_static_fn("Error", "getErrorMessage", BuiltinFn::GetErrorMessage);
        self.add_builtin_static_fn("Error", "throwError", BuiltinFn::ErrorThrowError);
        for (name, _) in ERRORS {
            if name == "DRMManagerError" {
                continue;
            }
            if let Some(&ci) = self.class_by_name.get(name) {
                let proto = self.classes[ci].proto_obj;
                self.heap.set_prop(proto, Rc::from("name"), Value::String(Rc::from(name)));
                if name == "Error" {
                    self.heap.set_prop(proto, Rc::from("message"), Value::String(Rc::from("Error")));
                }
            }
        }
        // Flash's playerglobal DRMManagerError prototype is not linked to
        // Error.prototype (so name/message are absent and Object.prototype's
        // toString reports it as a plain object), yet its toString property is
        // the very same function object as Error.prototype.toString.
        if let Some(&ci) = self.class_by_name.get("DRMManagerError") {
            let proto = self.classes[ci].proto_obj;
            if let Some(o) = self.heap.get_mut(proto) {
                o.prototype = None;
            }
            if let Some(ts) = self.lookup_class_proto("Error", "toString") {
                self.heap.set_prop(proto, Rc::from("toString"), ts);
            }
        }
        for class in ["FontDescription", "ElementFormat", "EastAsianJustifier", "SpaceJustifier"] {
            self.add_builtin_fn(class, "clone", BuiltinFn::ObjectClone);
        }
        for (name, kind) in [
            ("addEventListener", BuiltinFn::EventAddListener),
            ("removeEventListener", BuiltinFn::EventRemoveListener),
            ("dispatchEvent", BuiltinFn::EventDispatch),
            ("hasEventListener", BuiltinFn::EventHasListener),
            ("willTrigger", BuiltinFn::EventWillTrigger),
        ] {
            self.add_builtin_fn("EventDispatcher", name, kind);
        }
        for (name, kind) in [
            ("start", BuiltinFn::TimerStart),
            ("stop", BuiltinFn::TimerStop),
            ("reset", BuiltinFn::TimerReset),
        ] {
            self.add_builtin_fn("Timer", name, kind);
        }
        for (name, kind) in [
            ("clone", BuiltinFn::EventClone),
            ("toString", BuiltinFn::EventToString),
            ("formatToString", BuiltinFn::EventFormatToString),
            ("stopPropagation", BuiltinFn::EventStopPropagation),
            ("stopImmediatePropagation", BuiltinFn::EventStopImmediatePropagation),
            ("preventDefault", BuiltinFn::EventPreventDefault),
            ("isDefaultPrevented", BuiltinFn::EventIsDefaultPrevented),
        ] {
            self.add_builtin_fn("Event", name, kind);
        }
        self.add_builtin_fn("MouseEvent", "updateAfterEvent", BuiltinFn::EventUpdateAfterEvent);
        self.add_builtin_fn("TimerEvent", "updateAfterEvent", BuiltinFn::EventUpdateAfterEvent);
        self.add_builtin_fn("KeyboardEvent", "updateAfterEvent", BuiltinFn::EventUpdateAfterEvent);
        for (class, pairs) in [
            ("DataEvent", &[("DATA", "data")][..]),
            ("Event", &[
                ("ACTIVATE", "activate"), ("ADDED", "added"), ("ADDED_TO_STAGE", "addedToStage"),
                ("CANCEL", "cancel"), ("CHANGE", "change"), ("CLOSE", "close"),
                ("COMPLETE", "complete"), ("CONNECT", "connect"), ("CONTEXT3D_CREATE", "context3DCreate"), ("COPY", "copy"),
                ("CUT", "cut"), ("DEACTIVATE", "deactivate"), ("ENTER_FRAME", "enterFrame"),
                ("EXIT_FRAME", "exitFrame"), ("FRAME_CONSTRUCTED", "frameConstructed"),
                ("FULLSCREEN", "fullScreen"), ("INIT", "init"), ("MOUSE_LEAVE", "mouseLeave"),
                ("OPEN", "open"), ("PASTE", "paste"), ("REMOVED", "removed"),
                ("REMOVED_FROM_STAGE", "removedFromStage"), ("RENDER", "render"),
                ("RESIZE", "resize"), ("SCROLL", "scroll"), ("SELECT", "select"),
                ("SELECT_ALL", "selectAll"), ("SOUND_COMPLETE", "soundComplete"),
                ("TAB_CHILDREN_CHANGE", "tabChildrenChange"), ("TAB_ENABLED_CHANGE", "tabEnabledChange"),
                ("TAB_INDEX_CHANGE", "tabIndexChange"), ("UNLOAD", "unload"),
                ("WORKER_STATE", "workerState"),
            ][..]),
            ("ContextMenuEvent", &[("MENU_ITEM_SELECT", "menuItemSelect"), ("MENU_SELECT", "menuSelect")][..]),
            ("MouseEvent", &[
                ("CLICK", "click"), ("DOUBLE_CLICK", "doubleClick"), ("MOUSE_DOWN", "mouseDown"),
                ("MOUSE_MOVE", "mouseMove"), ("MOUSE_OUT", "mouseOut"), ("MOUSE_OVER", "mouseOver"),
                ("MOUSE_UP", "mouseUp"), ("MOUSE_WHEEL", "mouseWheel"), ("ROLL_OUT", "rollOut"),
                ("ROLL_OVER", "rollOver"), ("CONTEXT_MENU", "contextMenu"), ("MIDDLE_CLICK", "middleClick"),
                ("MIDDLE_MOUSE_DOWN", "middleMouseDown"), ("MIDDLE_MOUSE_UP", "middleMouseUp"),
                ("RIGHT_CLICK", "rightClick"), ("RIGHT_MOUSE_DOWN", "rightMouseDown"),
                ("RIGHT_MOUSE_UP", "rightMouseUp"),
            ][..]),
            ("KeyboardEvent", &[
                ("KEY_DOWN", "keyDown"), ("KEY_UP", "keyUp"),
            ][..]),
            ("FocusEvent", &[
                ("FOCUS_IN", "focusIn"), ("FOCUS_OUT", "focusOut"),
                ("KEY_FOCUS_CHANGE", "keyFocusChange"), ("MOUSE_FOCUS_CHANGE", "mouseFocusChange"),
            ][..]),
            ("TextEvent", &[("TEXT_INPUT", "textInput"), ("LINK", "link")][..]),
            ("ProgressEvent", &[
                ("PROGRESS", "progress"), ("SOCKET_DATA", "socketData"),
                ("STANDARD_INPUT_PROGRESS", "standardInputProgress"),
                ("STANDARD_OUTPUT_PROGRESS", "standardOutputProgress"),
            ][..]),
            ("IOErrorEvent", &[("IO_ERROR", "ioError")][..]),
            ("ErrorEvent", &[("ERROR", "error")][..]),
            ("TimerEvent", &[("TIMER", "timer"), ("TIMER_COMPLETE", "timerComplete")][..]),
            ("FullScreenEvent", &[("FULL_SCREEN", "fullScreen"), ("FULL_SCREEN_CHANGE", "fullScreenChange")][..]),
            ("ActivityEvent", &[("ACTIVITY", "activity")][..]),
            ("NetStatusEvent", &[("NET_STATUS", "netStatus")][..]),
            ("StatusEvent", &[("STATUS", "status")][..]),
            ("AsyncErrorEvent", &[("ASYNC_ERROR", "asyncError")][..]),
            ("SecurityErrorEvent", &[("SECURITY_ERROR", "securityError")][..]),
            ("HTTPStatusEvent", &[("HTTP_STATUS", "httpStatus")][..]),
        ] {
            for (name, val) in pairs {
                self.add_builtin_static_prop(class, name, Value::String(Rc::from(*val)));
            }
        }
        for (name, v) in [
            ("BACKSPACE", 8), ("TAB", 9), ("ENTER", 13), ("SHIFT", 16),
            ("CONTROL", 17), ("ALT", 18), ("PAUSE", 19), ("CAPS_LOCK", 20),
            ("ESCAPE", 27), ("SPACE", 32), ("PAGE_UP", 33), ("PAGE_DOWN", 34),
            ("END", 35), ("HOME", 36), ("LEFT", 37), ("UP", 38), ("RIGHT", 39),
            ("DOWN", 40), ("INSERT", 45), ("DELETE", 46), ("MULTIPLY", 106),
            ("ADD", 107), ("SUBTRACT", 109), ("DECIMAL", 110), ("DIVIDE", 111),
            ("NUM_LOCK", 144), ("SCROLL_LOCK", 145),
        ] {
            self.add_builtin_static_prop("Keyboard", name, Value::Number(v as f64));
        }
        for i in 0..10 {
            self.add_builtin_static_prop(
                "Keyboard",
                &format!("NUMBER_{i}"),
                Value::Number((48 + i) as f64),
            );
            self.add_builtin_static_prop(
                "Keyboard",
                &format!("NUMPAD_{i}"),
                Value::Number((96 + i) as f64),
            );
        }
        for i in 0..26 {
            let name = format!("{}", (b'A' + i) as char);
            self.add_builtin_static_prop("Keyboard", &name, Value::Number((65 + i) as f64));
        }
        for i in 1..=24 {
            self.add_builtin_static_prop(
                "Keyboard",
                &format!("F{i}"),
                Value::Number((111 + i) as f64),
            );
        }
        for (name, value) in [
            ("AUTO", "auto"),
            ("ARROW", "arrow"),
            ("BUTTON", "button"),
            ("IBEAM", "ibeam"),
            ("HAND", "hand"),
        ] {
            self.add_builtin_static_prop("MouseCursor", name, Value::String(Rc::from(value)));
        }
        self.register_playerglobal_constants();
        self.add_builtin_static_prop("Mouse", "cursor", Value::String(Rc::from("auto")));
        self.add_builtin_static_fn("Mouse", "registerCursor", BuiltinFn::MouseRegisterCursor);
        self.add_builtin_static_fn("Mouse", "unregisterCursor", BuiltinFn::MouseUnregisterCursor);
        self.add_builtin_static_fn("Mouse", "hide", BuiltinFn::Noop);
        self.add_builtin_static_fn("Mouse", "show", BuiltinFn::Noop);
        self.add_builtin_static_prop("ContextMenu", "isSupported", Value::Bool(false));
        self.add_builtin_fn("ContextMenu", "hideBuiltInItems", BuiltinFn::ContextMenuHideBuiltInItems);
        self.add_builtin_fn("ContextMenu", "clone", BuiltinFn::ContextMenuClone);
        self.add_builtin_fn("ContextMenuItem", "clone", BuiltinFn::ContextMenuItemClone);
        self.add_builtin_fn("ContextMenuBuiltInItems", "clone", BuiltinFn::ObjectClone);
        self.add_builtin_fn("ContextMenuClipboardItems", "clone", BuiltinFn::ObjectClone);
        self.add_builtin_static_fn("Font", "enumerateFonts", BuiltinFn::FontEnumerateFonts);
        self.add_builtin_static_fn("Font", "registerFont", BuiltinFn::FontRegisterFont);
        self.add_builtin_fn("Font", "hasGlyphs", BuiltinFn::FontHasGlyphs);
        self.add_builtin_static_prop("Font", "isSupported", Value::Bool(true));
        for (name, v) in [("CAPTURING_PHASE", 1.0), ("AT_TARGET", 2.0), ("BUBBLING_PHASE", 3.0)] {
            self.add_builtin_static_prop("EventPhase", name, Value::Number(v));
        }
        for method in ["addChild", "addChildAt", "removeChild"] {
            self.add_builtin_method("DisplayObjectContainer", method, Rc::clone(&ret_arg0));
        }
        for method in ["getChildAt", "getChildByName", "getChildIndex"] {
            self.add_builtin_method("DisplayObjectContainer", method, Rc::clone(&ret_zero));
        }
        for method in ["contains", "hitTestObject", "hitTestPoint"] {
            self.add_builtin_method("DisplayObjectContainer", method, Rc::clone(&ret_false));
        }
        self.add_builtin_method("DisplayObject", "hitTestObject", Rc::clone(&ret_false));
        self.add_builtin_method("DisplayObject", "hitTestPoint", Rc::clone(&ret_false));
        self.add_builtin_method("EventDispatcher", "hasEventListener_placeholder", Rc::clone(&ret_false));
        // Receiver-aware DisplayObject/Container methods (replace the plain
        // native stubs above with VM-dispatched implementations).
        for (class, name, op) in [
            ("DisplayObject", "localToGlobal", DisplayOp::LocalToGlobal),
            ("DisplayObject", "globalToLocal", DisplayOp::GlobalToLocal),
            ("DisplayObject", "getBounds", DisplayOp::GetBounds),
            ("DisplayObject", "getRect", DisplayOp::GetRect),
            ("DisplayObject", "hitTestObject", DisplayOp::HitTestObject),
            ("DisplayObject", "hitTestPoint", DisplayOp::HitTestPoint),
            ("DisplayObjectContainer", "localToGlobal", DisplayOp::LocalToGlobal),
            ("DisplayObjectContainer", "globalToLocal", DisplayOp::GlobalToLocal),
            ("DisplayObjectContainer", "getBounds", DisplayOp::GetBounds),
            ("DisplayObjectContainer", "getRect", DisplayOp::GetRect),
            ("DisplayObjectContainer", "hitTestObject", DisplayOp::HitTestObject),
            ("DisplayObjectContainer", "hitTestPoint", DisplayOp::HitTestPoint),
            ("Stage", "hitTestObject", DisplayOp::HitTestObject),
            ("Stage", "hitTestPoint", DisplayOp::HitTestPoint),
            ("Stage", "invalidate", DisplayOp::StageInvalidate),
            ("DisplayObjectContainer", "addChild", DisplayOp::AddChild),
            ("DisplayObjectContainer", "addChildAt", DisplayOp::AddChildAt),
            ("DisplayObjectContainer", "removeChild", DisplayOp::RemoveChild),
            ("DisplayObjectContainer", "removeChildAt", DisplayOp::RemoveChildAt),
            ("DisplayObjectContainer", "removeChildren", DisplayOp::RemoveChildren),
            ("DisplayObjectContainer", "getChildAt", DisplayOp::GetChildAt),
            ("DisplayObjectContainer", "getChildByName", DisplayOp::GetChildByName),
            ("DisplayObjectContainer", "getChildIndex", DisplayOp::GetChildIndex),
            ("DisplayObjectContainer", "setChildIndex", DisplayOp::SetChildIndex),
            ("DisplayObjectContainer", "swapChildren", DisplayOp::SwapChildren),
            ("DisplayObjectContainer", "swapChildrenAt", DisplayOp::SwapChildrenAt),
            ("DisplayObjectContainer", "contains", DisplayOp::Contains),
            (
                "DisplayObjectContainer",
                "getObjectsUnderPoint",
                DisplayOp::GetObjectsUnderPoint,
            ),
            ("DisplayObjectContainer", "stopAllMovieClips", DisplayOp::StopAllMovieClips),
            ("MovieClip", "stop", DisplayOp::Stop),
            ("MovieClip", "play", DisplayOp::Play),
            ("Sprite", "startDrag", DisplayOp::StartDrag),
            ("Sprite", "stopDrag", DisplayOp::StopDrag),
            ("Loader", "load", DisplayOp::LoaderLoad),
            ("Loader", "loadBytes", DisplayOp::LoaderLoadBytes),
            ("Loader", "unload", DisplayOp::LoaderUnload),
            ("Loader", "unloadAndStop", DisplayOp::LoaderUnload),
        ] {
            self.add_display_fn(class, name, op);
        }
        for class in ["Point", "Rectangle", "Matrix", "ColorTransform"] {
            self.add_builtin_fn(class, "toString", BuiltinFn::GeomToString);
        }
        for (name, val) in [("RED", 1u32), ("GREEN", 2), ("BLUE", 4), ("ALPHA", 8)] {
            self.add_builtin_static_prop("BitmapDataChannel", name, Value::Number(val as f64));
        }

        // Shared stage object, installed as DisplayObject.stage/root defaults.
        let stage_obj = self.class_by_name.get("Stage").copied().map(|ci| {
            let proto = self.classes[ci].proto_obj;
            let id = self.heap.allocate(ScriptObject {
                prototype: Some(proto),
                display: Some(DisplayObject {
                    stage: None,
                    ..Default::default()
                }),
                ..Default::default()
            });
            if let Some(o) = self.heap.get_mut(id) {
                if let Some(d) = o.display.as_mut() {
                    d.stage = Some(id);
                }
            }
            id
        });
        if let Some(stage_obj) = stage_obj {
            self.stage_obj = Some(stage_obj);
            self.add_builtin_prop("DisplayObject", "stage", Value::Object(stage_obj));
            self.add_builtin_prop("DisplayObject", "root", Value::Object(stage_obj));
        }
        self.add_builtin_prop("DisplayObject", "parent", Value::Null);
        self.add_builtin_prop("DisplayObject", "alpha", Value::Number(1.0));
        self.add_builtin_prop("DisplayObject", "visible", Value::Bool(true));
        self.add_builtin_prop("DisplayObject", "x", Value::Number(0.0));
        self.add_builtin_prop("DisplayObject", "y", Value::Number(0.0));
        self.add_builtin_prop("DisplayObject", "width", Value::Number(0.0));
        self.add_builtin_prop("DisplayObject", "height", Value::Number(0.0));
        self.add_builtin_prop("DisplayObject", "scaleX", Value::Number(1.0));
        self.add_builtin_prop("DisplayObject", "scaleY", Value::Number(1.0));
        self.add_builtin_prop("DisplayObject", "scaleZ", Value::Number(1.0));
        self.add_builtin_prop("DisplayObject", "rotation", Value::Number(0.0));
        self.add_builtin_prop("DisplayObject", "rotationX", Value::Number(0.0));
        self.add_builtin_prop("DisplayObject", "rotationY", Value::Number(0.0));
        self.add_builtin_prop("DisplayObject", "rotationZ", Value::Number(0.0));
        self.add_builtin_prop("DisplayObject", "z", Value::Number(0.0));
        self.add_builtin_prop("DisplayObject", "name", Value::Null);
        self.add_builtin_prop("DisplayObject", "mask", Value::Null);
        self.add_builtin_prop("DisplayObject", "metaData", Value::Null);
        self.add_builtin_prop("DisplayObject", "opaqueBackground", Value::Null);
        self.add_builtin_prop("DisplayObject", "scrollRect", Value::Null);
        self.add_builtin_prop("DisplayObject", "blendMode", Value::String(Rc::from("normal")));
        self.add_builtin_prop("DisplayObject", "mouseX", Value::Number(0.0));
        self.add_builtin_prop("DisplayObject", "mouseY", Value::Number(0.0));
        self.add_builtin_prop("DisplayObject", "cacheAsBitmap", Value::Bool(false));
        self.add_builtin_prop("DisplayObject", "contextMenu", Value::Null);
        self.add_builtin_prop("DisplayObject", "filters", Value::Null);
        self.add_builtin_prop("DisplayObject", "scale9Grid", Value::Null);
        self.add_builtin_prop("DisplayObject", "accessibilityImplementation", Value::Null);
        self.add_builtin_prop("DisplayObject", "accessibilityProperties", Value::Null);
        self.add_builtin_prop("DisplayObject", "loaderInfo", Value::Null);
        self.add_builtin_prop("DisplayObject", "blendShader", Value::Null);
        self.add_builtin_prop("InteractiveObject", "doubleClickEnabled", Value::Bool(false));
        self.add_builtin_prop("InteractiveObject", "focusRect", Value::Null);
        self.add_builtin_prop("InteractiveObject", "mouseEnabled", Value::Bool(true));
        self.add_builtin_prop("InteractiveObject", "tabEnabled", Value::Bool(false));
        self.add_builtin_prop("InteractiveObject", "tabIndex", Value::Number(-1.0));
        self.add_builtin_prop("DisplayObjectContainer", "mouseChildren", Value::Bool(true));
        self.add_builtin_prop("DisplayObjectContainer", "tabChildren", Value::Bool(true));
        self.add_builtin_prop("DisplayObjectContainer", "numChildren", Value::Number(0.0));
        self.add_builtin_prop("Sprite", "buttonMode", Value::Bool(false));
        self.add_builtin_prop("Sprite", "dropTarget", Value::Null);
        self.add_builtin_prop("Sprite", "hitArea", Value::Null);
        self.add_builtin_prop("Sprite", "useHandCursor", Value::Bool(false));
        self.add_builtin_prop("MovieClip", "currentFrame", Value::Number(1.0));
        self.add_builtin_prop("MovieClip", "totalFrames", Value::Number(1.0));
        self.add_builtin_prop("MovieClip", "framesLoaded", Value::Number(1.0));
        self.add_builtin_prop("MovieClip", "currentFrameLabel", Value::Null);
        self.add_builtin_prop("MovieClip", "currentLabel", Value::Null);
        self.add_builtin_prop("MovieClip", "enabled", Value::Bool(true));
        if let Some(&ci) = self.class_by_name.get("TextField") {
            self.add_builtin_prop("TextField", "text", Value::String(Rc::from("")));
            self.add_builtin_prop("TextField", "htmlText", Value::String(Rc::from("")));
            self.add_builtin_prop("TextField", "length", Value::Number(0.0));
            self.add_builtin_prop("TextField", "caretIndex", Value::Number(0.0));
            self.add_builtin_prop("TextField", "selectionBeginIndex", Value::Number(0.0));
            self.add_builtin_prop("TextField", "selectionEndIndex", Value::Number(0.0));
            let _ = ci;
        }
        // Per-instance Graphics objects (returned by DisplayObject.graphics)
        // with receiver-aware drawing methods that track local bounds.
        for (class, name, op) in [
            ("Graphics", "beginFill", GraphicsOp::BeginFill),
            ("Graphics", "beginGradientFill", GraphicsOp::BeginGradientFill),
            ("Graphics", "beginBitmapFill", GraphicsOp::BeginBitmapFill),
            ("Graphics", "drawRect", GraphicsOp::DrawRect),
            ("Graphics", "drawRoundRect", GraphicsOp::DrawRoundRect),
            ("Graphics", "drawRoundRectComplex", GraphicsOp::DrawRoundRectComplex),
            ("Graphics", "drawCircle", GraphicsOp::DrawCircle),
            ("Graphics", "drawEllipse", GraphicsOp::DrawEllipse),
            ("Graphics", "drawPath", GraphicsOp::DrawPath),
            ("Graphics", "drawGraphicsData", GraphicsOp::DrawGraphicsData),
            ("Graphics", "drawTriangles", GraphicsOp::DrawTriangles),
            ("Graphics", "lineStyle", GraphicsOp::LineStyle),
            ("Graphics", "lineGradientStyle", GraphicsOp::LineGradientStyle),
            ("Graphics", "lineBitmapStyle", GraphicsOp::LineBitmapStyle),
            ("Graphics", "moveTo", GraphicsOp::MoveTo),
            ("Graphics", "lineTo", GraphicsOp::LineTo),
            ("Graphics", "curveTo", GraphicsOp::CurveTo),
            ("Graphics", "cubicCurveTo", GraphicsOp::CubicCurveTo),
            ("Graphics", "endFill", GraphicsOp::EndFill),
            ("Graphics", "clear", GraphicsOp::Clear),
        ] {
            self.add_graphics_fn(class, name, op);
        }
        // Graphics.copyFrom(source): no GraphicsOp variant (heap.rs is not
        // editable here) — registered op-less so `call_value` routes it to
        // `call_builtin_inner`, which special-cases GraphicsDispatch with a
        // None op as copyFrom.
        if let Some(&ci) = self.class_by_name.get("Graphics") {
            let proto = self.classes[ci].proto_obj;
            let id = self.heap.allocate(ScriptObject {
                builtin: Some(BuiltinFn::GraphicsDispatch),
                ..Default::default()
            });
            self.ensure_function_object(id, 0);
            if let Some(o) = self.heap.get_mut(proto) {
                o.non_enumerable.push(Rc::from("copyFrom"));
            }
            self.heap.set_prop(proto, Rc::from("copyFrom"), Value::Object(id));
        }
        // Static methods (invoked on the class object, not a prototype).
        for (class, name, marker) in [
            ("SoundMixer", "stopAll", "SoundMixer.stopAll"),
            ("ExternalInterface", "call", "ExternalInterface.call"),
            ("ExternalInterface", "addCallback", "ExternalInterface.addCallback"),
        ] {
            if let Some(&ci) = self.class_by_name.get(class) {
                let class_obj = self.classes[ci].class_obj;
                let id = self.heap.allocate(ScriptObject {
                    is_function_obj: true,
                    ..Default::default()
                });
                self.ensure_function_object(id, 0);
                if let Some(o) = self.heap.get_mut(id) {
                    o.non_enumerable.push(Rc::from(name));
                }
                self.heap.set_prop(
                    id,
                    Rc::from("__native_method"),
                    Value::String(Rc::from(marker)),
                );
                self.heap.set_prop(class_obj, Rc::from(name), Value::Object(id));
            }
        }
        // flash.media.SoundTransform accessors, SoundChannel.position/
        // soundTransform and the static SoundMixer.soundTransform (corpus
        // sound*).
        {
            let members = [
                "volume",
                "pan",
                "leftToLeft",
                "leftToRight",
                "rightToLeft",
                "rightToRight",
            ];
            if let Some(&ci) = self.class_by_name.get("SoundTransform") {
                let proto = self.classes[ci].proto_obj;
                for name in members {
                    let g = self.heap.allocate(ScriptObject {
                        is_function_obj: true,
                        ..Default::default()
                    });
                    self.ensure_function_object(g, 0);
                    self.heap.set_prop(
                        g,
                        Rc::from("__native_method"),
                        Value::String(Rc::from(format!("SoundTransform.get {name}"))),
                    );
                    let s = self.heap.allocate(ScriptObject {
                        is_function_obj: true,
                        ..Default::default()
                    });
                    self.ensure_function_object(s, 1);
                    self.heap.set_prop(
                        s,
                        Rc::from("__native_method"),
                        Value::String(Rc::from(format!("SoundTransform.set {name}"))),
                    );
                    if let Some(o) = self.heap.get_mut(proto) {
                        o.getters.push((Rc::from(name), Value::Object(g)));
                        o.setters.push((Rc::from(name), Value::Object(s)));
                    }
                }
            }
            if let Some(&ci) = self.class_by_name.get("SoundChannel") {
                let proto = self.classes[ci].proto_obj;
                for (name, marker) in [
                    ("position", "SoundChannel.get position"),
                    ("soundTransform", "SoundChannel.get soundTransform"),
                ] {
                    let g = self.heap.allocate(ScriptObject {
                        is_function_obj: true,
                        ..Default::default()
                    });
                    self.ensure_function_object(g, 0);
                    self.heap
                        .set_prop(g, Rc::from("__native_method"), Value::String(Rc::from(marker)));
                    if let Some(o) = self.heap.get_mut(proto) {
                        o.getters.push((Rc::from(name), Value::Object(g)));
                    }
                }
                let s = self.heap.allocate(ScriptObject {
                    is_function_obj: true,
                    ..Default::default()
                });
                self.ensure_function_object(s, 1);
                self.heap.set_prop(
                    s,
                    Rc::from("__native_method"),
                    Value::String(Rc::from("SoundChannel.set soundTransform")),
                );
                if let Some(o) = self.heap.get_mut(proto) {
                    o.setters.push((Rc::from("soundTransform"), Value::Object(s)));
                }
            }
            if let Some(&ci) = self.class_by_name.get("SoundMixer") {
                let class_obj = self.classes[ci].class_obj;
                let g = self.heap.allocate(ScriptObject {
                    is_function_obj: true,
                    ..Default::default()
                });
                self.ensure_function_object(g, 0);
                self.heap.set_prop(
                    g,
                    Rc::from("__native_method"),
                    Value::String(Rc::from("SoundMixer.get soundTransform")),
                );
                let s = self.heap.allocate(ScriptObject {
                    is_function_obj: true,
                    ..Default::default()
                });
                self.ensure_function_object(s, 1);
                self.heap.set_prop(
                    s,
                    Rc::from("__native_method"),
                    Value::String(Rc::from("SoundMixer.set soundTransform")),
                );
                if let Some(o) = self.heap.get_mut(class_obj) {
                    o.getters.push((Rc::from("soundTransform"), Value::Object(g)));
                    o.setters.push((Rc::from("soundTransform"), Value::Object(s)));
                }
            }
        }
        // flash.media.AV* / flash.automation.* typed classes.
        self.av_register_classes();
        // flash.net.Socket accessors: `connected` and `bytesAvailable` are
        // live reads of the connection state (corpus socket_*).
        if let Some(&ci) = self.class_by_name.get("Socket") {
            let proto = self.classes[ci].proto_obj;
            for name in ["connected", "bytesAvailable"] {
                let g = self.heap.allocate(ScriptObject {
                    is_function_obj: true,
                    ..Default::default()
                });
                self.ensure_function_object(g, 0);
                self.heap.set_prop(
                    g,
                    Rc::from("__native_method"),
                    Value::String(Rc::from(format!("Socket.get {name}"))),
                );
                if let Some(o) = self.heap.get_mut(proto) {
                    o.getters.push((Rc::from(name), Value::Object(g)));
                }
            }
        }
        // Stage3D.x / Stage3D.y: numeric viewport coords defaulting to 0
        // (corpus stage3d_x_y — string sets coerce like Number).
        if let Some(&ci) = self.class_by_name.get("Stage3D") {
            let proto = self.classes[ci].proto_obj;
            for name in ["x", "y"] {
                let g = self.heap.allocate(ScriptObject {
                    is_function_obj: true,
                    ..Default::default()
                });
                self.ensure_function_object(g, 0);
                self.heap.set_prop(
                    g,
                    Rc::from("__native_method"),
                    Value::String(Rc::from(format!("Stage3D.get {name}"))),
                );
                if let Some(o) = self.heap.get_mut(proto) {
                    o.getters.push((Rc::from(name), Value::Object(g)));
                }
                let s = self.heap.allocate(ScriptObject {
                    is_function_obj: true,
                    ..Default::default()
                });
                self.ensure_function_object(s, 0);
                self.heap.set_prop(
                    s,
                    Rc::from("__native_method"),
                    Value::String(Rc::from(format!("Stage3D.set {name}"))),
                );
                if let Some(o) = self.heap.get_mut(proto) {
                    o.setters.push((Rc::from(name), Value::Object(s)));
                }
            }
        }
        // flash.globalization.Collator members (corpus collator_*): proto
        // methods, the static getAvailableLocaleIDNames, and accessor pairs
        // — the flag setters coerce to Boolean like AS3 assignment.
        if let Some(&ci) = self.class_by_name.get("Collator") {
            let proto = self.classes[ci].proto_obj;
            let class_obj = self.classes[ci].class_obj;
            for (name, marker) in [("compare", "Collator.compare"), ("equals", "Collator.equals")] {
                let id = self.heap.allocate(ScriptObject {
                    is_function_obj: true,
                    ..Default::default()
                });
                self.ensure_function_object(id, 0);
                if let Some(o) = self.heap.get_mut(id) {
                    o.non_enumerable.push(Rc::from(name));
                }
                self.heap.set_prop(
                    id,
                    Rc::from("__native_method"),
                    Value::String(Rc::from(marker)),
                );
                if let Some(o) = self.heap.get_mut(proto) {
                    o.non_enumerable.push(Rc::from(name));
                }
                self.heap.set_prop(proto, Rc::from(name), Value::Object(id));
            }
            // Collator.getAvailableLocaleIDNames() — a fresh, growable
            // Vector.<String> per call (the corpus checks the shape only).
            {
                let id = self.heap.allocate(ScriptObject {
                    is_function_obj: true,
                    ..Default::default()
                });
                self.ensure_function_object(id, 0);
                self.heap.set_prop(
                    id,
                    Rc::from("__native_method"),
                    Value::String(Rc::from("Collator.getAvailableLocaleIDNames")),
                );
                self.heap.set_prop(
                    class_obj,
                    Rc::from("getAvailableLocaleIDNames"),
                    Value::Object(id),
                );
            }
            for name in ["requestedLocaleIDName", "lastOperationStatus"] {
                let id = self.heap.allocate(ScriptObject {
                    is_function_obj: true,
                    ..Default::default()
                });
                self.ensure_function_object(id, 0);
                self.heap.set_prop(
                    id,
                    Rc::from("__native_method"),
                    Value::String(Rc::from(format!("Collator.get {name}"))),
                );
                if let Some(o) = self.heap.get_mut(proto) {
                    o.getters.push((Rc::from(name), Value::Object(id)));
                }
            }
            for flag in [
                "ignoreCase",
                "ignoreCharacterWidth",
                "ignoreDiacritics",
                "ignoreKanaType",
                "ignoreSymbols",
                "numericComparison",
            ] {
                let g = self.heap.allocate(ScriptObject {
                    is_function_obj: true,
                    ..Default::default()
                });
                self.ensure_function_object(g, 0);
                self.heap.set_prop(
                    g,
                    Rc::from("__native_method"),
                    Value::String(Rc::from(format!("Collator.getFlag.{flag}"))),
                );
                if let Some(o) = self.heap.get_mut(proto) {
                    o.getters.push((Rc::from(flag), Value::Object(g)));
                }
                let s = self.heap.allocate(ScriptObject {
                    is_function_obj: true,
                    ..Default::default()
                });
                self.ensure_function_object(s, 0);
                self.heap.set_prop(
                    s,
                    Rc::from("__native_method"),
                    Value::String(Rc::from(format!("Collator.setFlag.{flag}"))),
                );
                if let Some(o) = self.heap.get_mut(proto) {
                    o.setters.push((Rc::from(flag), Value::Object(s)));
                }
            }
        }
        // The IGraphics* interfaces normally come from the playerglobal
        // stub table in script_execution.rs (not editable here); declare
        // them on the classes registered above so `Vector.<IGraphicsData>`
        // coercion accepts fill/stroke/path instances
        // (`graphics_bitmap_fill`).
        for (cls, ifaces) in [
            ("GraphicsBitmapFill", &["IGraphicsData", "IGraphicsFill"][..]),
            ("GraphicsSolidFill", &["IGraphicsData", "IGraphicsFill"][..]),
            ("GraphicsGradientFill", &["IGraphicsData", "IGraphicsFill"][..]),
            ("GraphicsEndFill", &["IGraphicsData", "IGraphicsFill"][..]),
            ("GraphicsStroke", &["IGraphicsData", "IGraphicsStroke"][..]),
            ("GraphicsPath", &["IGraphicsData", "IGraphicsPath"][..]),
            ("GraphicsTrianglePath", &["IGraphicsData", "IGraphicsPath"][..]),
        ] {
            if let Some(&ci) = self.class_by_name.get(cls) {
                for i in ifaces {
                    if !self.classes[ci]
                        .interfaces
                        .iter()
                        .any(|e| &**e == *i)
                    {
                        self.classes[ci].interfaces.push(Rc::from(*i));
                    }
                }
            }
        }
        // GraphicsPath.moveTo/lineTo/curveTo/cubicCurveTo append to the
        // path's own commands/data (not the owner's Graphics state) —
        // dispatched via the "__gfx_path" marker in `call_value`.
        if let Some(&ci) = self.class_by_name.get("GraphicsPath") {
            let proto = self.classes[ci].proto_obj;
            for name in ["moveTo", "lineTo", "curveTo", "cubicCurveTo"] {
                let id = self.heap.allocate(ScriptObject {
                    is_function_obj: true,
                    ..Default::default()
                });
                self.ensure_function_object(id, 0);
                if let Some(o) = self.heap.get_mut(id) {
                    o.non_enumerable.push(Rc::from(name));
                }
                self.heap.set_prop(id, Rc::from("__gfx_path"), Value::String(Rc::from(name)));
                if let Some(o) = self.heap.get_mut(proto) {
                    o.non_enumerable.push(Rc::from(name));
                }
                self.heap.set_prop(proto, Rc::from(name), Value::Object(id));
            }
        }
        // Stage3D/Context3D native methods: dispatched via the
        // "__native_method" marker in `call_value` (no BuiltinFn variants
        // needed — heap.rs is not editable here).
        for (class, name, marker) in [
            ("Stage3D", "requestContext3D", "Stage3D.requestContext3D"),
            (
                "Context3D",
                "configureBackBuffer",
                "Context3D.configureBackBuffer",
            ),
            ("Context3D", "createIndexBuffer", "Context3D.createIndexBuffer"),
            (
                "Context3D",
                "createVertexBuffer",
                "Context3D.createVertexBuffer",
            ),
            ("Context3D", "createProgram", "Context3D.createProgram"),
            (
                "Context3D",
                "setVertexBufferAt",
                "Context3D.setVertexBufferAt",
            ),
            ("Context3D", "setProgram", "Context3D.setProgram"),
            ("Context3D", "clear", "Context3D.clear"),
            ("Context3D", "drawTriangles", "Context3D.drawTriangles"),
            ("Context3D", "setBlendFactors", "Context3D.setBlendFactors"),
            ("Context3D", "drawToBitmapData", "Context3D.drawToBitmapData"),
            ("Context3D", "present", "Context3D.present"),
            (
                "Context3D",
                "setProgramConstantsFromMatrix",
                "Context3D.setProgramConstantsFromMatrix",
            ),
            (
                "Context3D",
                "setProgramConstantsFromVector",
                "Context3D.setProgramConstantsFromVector",
            ),
            (
                "Context3D",
                "setProgramConstantsFromByteArray",
                "Context3D.setProgramConstantsFromByteArray",
            ),
            ("Context3D", "setCulling", "Context3D.setCulling"),
            ("Context3D", "setStencilActions", "Context3D.setStencilActions"),
            ("Context3D", "setDepthTest", "Context3D.setDepthTest"),
            (
                "Context3D",
                "setSamplerStateAt",
                "Context3D.setSamplerStateAt",
            ),
            ("Context3D", "createTexture", "Context3D.createTexture"),
            ("Context3D", "createCubeTexture", "Context3D.createCubeTexture"),
            (
                "Context3D",
                "createRectangleTexture",
                "Context3D.createRectangleTexture",
            ),
            (
                "IndexBuffer3D",
                "uploadFromVector",
                "IndexBuffer3D.uploadFromVector",
            ),
            (
                "VertexBuffer3D",
                "uploadFromVector",
                "VertexBuffer3D.uploadFromVector",
            ),
            ("Program3D", "upload", "Program3D.upload"),
            ("ShaderJob", "start", "ShaderJob.start"),
            ("Sound", "play", "Sound.play"),
            ("Sound", "load", "Sound.load"),
            (
                "Sound",
                "loadCompressedDataFromByteArray",
                "Sound.loadCompressedDataFromByteArray",
            ),
            ("Sound", "loadPCMFromByteArray", "Sound.loadPCMFromByteArray"),
            ("SoundChannel", "stop", "SoundChannel.stop"),
            ("SoundMixer", "stopAll", "SoundMixer.stopAll"),
            ("Socket", "connect", "Socket.connect"),
            ("Socket", "close", "Socket.close"),
            ("Socket", "flush", "Socket.flush"),
            ("Socket", "readBoolean", "Socket.readBoolean"),
            ("Socket", "readByte", "Socket.readByte"),
            ("Socket", "readBytes", "Socket.readBytes"),
            ("Socket", "readDouble", "Socket.readDouble"),
            ("Socket", "readFloat", "Socket.readFloat"),
            ("Socket", "readInt", "Socket.readInt"),
            ("Socket", "readMultiByte", "Socket.readMultiByte"),
            ("Socket", "readObject", "Socket.readObject"),
            ("Socket", "readShort", "Socket.readShort"),
            ("Socket", "readUnsignedByte", "Socket.readUnsignedByte"),
            ("Socket", "readUnsignedInt", "Socket.readUnsignedInt"),
            ("Socket", "readUnsignedShort", "Socket.readUnsignedShort"),
            ("Socket", "readUTF", "Socket.readUTF"),
            ("Socket", "readUTFBytes", "Socket.readUTFBytes"),
            ("Socket", "writeBoolean", "Socket.writeBoolean"),
            ("Socket", "writeByte", "Socket.writeByte"),
            ("Socket", "writeBytes", "Socket.writeBytes"),
            ("Socket", "writeDouble", "Socket.writeDouble"),
            ("Socket", "writeFloat", "Socket.writeFloat"),
            ("Socket", "writeInt", "Socket.writeInt"),
            ("Socket", "writeMultiByte", "Socket.writeMultiByte"),
            ("Socket", "writeObject", "Socket.writeObject"),
            ("Socket", "writeShort", "Socket.writeShort"),
            ("Socket", "writeUnsignedInt", "Socket.writeUnsignedInt"),
            ("Socket", "writeUnsignedShort", "Socket.writeUnsignedShort"),
            ("Socket", "writeUTF", "Socket.writeUTF"),
            ("Socket", "writeUTFBytes", "Socket.writeUTFBytes"),
            (
                "Context3D",
                "setTextureAt",
                "Context3D.setTextureAt",
            ),
            (
                "Context3D",
                "setColorMask",
                "Context3D.setColorMask",
            ),
            (
                "Context3D",
                "setStencilReferenceValue",
                "Context3D.setStencilReferenceValue",
            ),
            ("Texture", "uploadFromBitmapData", "Texture.uploadFromBitmapData"),
            ("Texture", "uploadFromByteArray", "Texture.uploadFromByteArray"),
            ("Texture", "dispose", "Texture.dispose"),
            (
                "CubeTexture",
                "uploadFromBitmapData",
                "CubeTexture.uploadFromBitmapData",
            ),
            (
                "CubeTexture",
                "uploadFromByteArray",
                "CubeTexture.uploadFromByteArray",
            ),
            ("CubeTexture", "dispose", "CubeTexture.dispose"),
            (
                "RectangleTexture",
                "uploadFromBitmapData",
                "RectangleTexture.uploadFromBitmapData",
            ),
            (
                "RectangleTexture",
                "uploadFromByteArray",
                "RectangleTexture.uploadFromByteArray",
            ),
            ("RectangleTexture", "dispose", "RectangleTexture.dispose"),
            (
                "VertexBuffer3D",
                "uploadFromByteArray",
                "VertexBuffer3D.uploadFromByteArray",
            ),
            (
                "IndexBuffer3D",
                "uploadFromByteArray",
                "IndexBuffer3D.uploadFromByteArray",
            ),
            (
                "Texture",
                "uploadCompressedTextureFromByteArray",
                "Texture.uploadCompressedTextureFromByteArray",
            ),
            (
                "CubeTexture",
                "uploadCompressedTextureFromByteArray",
                "CubeTexture.uploadCompressedTextureFromByteArray",
            ),
            (
                "Context3D",
                "setRenderToBackBuffer",
                "Context3D.setRenderToBackBuffer",
            ),
            (
                "Context3D",
                "setRenderToTexture",
                "Context3D.setRenderToTexture",
            ),
        ] {
            if let Some(&ci) = self.class_by_name.get(class) {
                let proto = self.classes[ci].proto_obj;
                let id = self.heap.allocate(ScriptObject {
                    is_function_obj: true,
                    ..Default::default()
                });
                self.ensure_function_object(id, 0);
                if let Some(o) = self.heap.get_mut(id) {
                    o.non_enumerable.push(Rc::from(name));
                }
                self.heap.set_prop(
                    id,
                    Rc::from("__native_method"),
                    Value::String(Rc::from(marker)),
                );
                if let Some(o) = self.heap.get_mut(proto) {
                    o.non_enumerable.push(Rc::from(name));
                }
                self.heap.set_prop(proto, Rc::from(name), Value::Object(id));
            }
        }
        // Stage.stage3Ds: Flash exposes 4 Stage3D entries (corpus
        // stage3d_multistage_triangle `Available stage3ds: 4`) —
        // pre-create the lazily-cached vector so `stage.stage3Ds[0]`
        // resolves (the Stage getter only builds an empty vector, which
        // raises RangeError #1125).
        if self.stage_stage3ds.is_none() {
            if let Some(&sci) = self.class_by_name.get("Stage3D") {
                let elem = VectorElem::Class {
                    class_obj: self.classes[sci].class_obj,
                    local: self.classes[sci].name.clone(),
                    qualified: self.vector_class_display(sci),
                };
                let proto = self.classes[sci].proto_obj;
                let mut items = Vec::new();
                for _ in 0..4 {
                    let s3d = self.heap.allocate(ScriptObject {
                        prototype: Some(proto),
                        ..Default::default()
                    });
                    items.push(Value::Object(s3d));
                }
                if let Value::Object(vid) = self.new_vector_value(elem, false, items) {
                    self.stage_stage3ds = Some(vid);
                }
            }
        }
        // mx.internal::mx_internal namespace object (Flex pseudo-private
        // members). Bound as a plain object on the global so `getlex
        // mx_internal` resolves; real namespace-qualified access is a later
        // feature.
        if self.heap.lookup(self.global_scope, "mx_internal").is_none() {
            let o = self.heap.allocate(ScriptObject::default());
            self.heap.set_prop(self.global_scope, Rc::from("mx_internal"), Value::Object(o));
        }
        // `flash.utils.flash_proxy` namespace object imported by Proxy
        // subclasses (`flash_proxy` lexical reference).
        if self.heap.lookup(self.global_scope, "flash_proxy").is_none() {
            let proto = self.class_proto_obj("Namespace");
            let o = self.heap.allocate(ScriptObject {
                prototype: proto,
                namespace_uri: Some(Rc::from(
                    "http://www.adobe.com/2006/actionscript/flash/proxy",
                )),
                namespace_prefix: Some(Rc::from("flash_proxy")),
                ..Default::default()
            });
            self.heap.set_prop(self.global_scope, Rc::from("flash_proxy"), Value::Object(o));
        }
        self.register_net_builtins();
        self.register_worker_builtins();
        self.register_local_connection_builtins();
    }

    fn class_proto_obj(&self, name: &str) -> Option<ObjId> {
        self.class_by_name
            .get(name)
            .map(|&ci| self.classes[ci].proto_obj)
    }

    /// Give a callable object the `Function.prototype` chain plus the own
    /// `length` (declared required parameters) and `prototype` properties that
    /// ActionScript functions expose.
    fn ensure_function_object(&mut self, id: ObjId, length: u32) {
        let fn_proto = self.class_proto_obj("Function");
        if let Some(fp) = fn_proto {
            if fp != id {
                if let Some(o) = self.heap.get_mut(id) {
                    if o.prototype.is_none() {
                        o.prototype = Some(fp);
                    }
                }
            }
        }
        if let Some(o) = self.heap.get_mut(id) {
            o.is_function_obj = true;
        }
        let has_length = self
            .heap
            .get(id)
            .map(|o| o.props.iter().any(|(k, _)| &**k == "length"))
            .unwrap_or(false);
        if !has_length {
            self.heap.set_prop(id, Rc::from("length"), Value::Number(length as f64));
        }
        let needs_proto = self
            .heap
            .get(id)
            .map(|o| o.es3_prototype.is_none())
            .unwrap_or(false);
        if needs_proto {
            let obj_proto = self.class_proto_obj("Object");
            let prot = self.heap.allocate(ScriptObject {
                prototype: obj_proto,
                ..Default::default()
            });
            self.heap.set_prop(prot, Rc::from("constructor"), Value::Object(id));
            if let Some(o) = self.heap.get_mut(id) {
                o.es3_prototype = Some(prot);
            }
        }
    }

    fn set_builtin_method_on(&mut self, target: ObjId, name: &str, f: NativeFn) {
        let id = self.heap.allocate(ScriptObject { native: Some(f), ..Default::default() });
        self.ensure_function_object(id, 0);
        if let Some(obj) = self.heap.get_mut(target) {
            obj.non_enumerable.push(Rc::from(name));
        }
        self.heap.set_prop(target, Rc::from(name), Value::Object(id));
    }

    fn add_builtin_method(&mut self, class_name: &str, name: &str, f: NativeFn) {
        if let Some(&ci) = self.class_by_name.get(class_name) {
            let proto = self.classes[ci].proto_obj;
            self.set_builtin_method_on(proto, name, f);
        }
    }

    fn add_builtin_prop(&mut self, class_name: &str, name: &str, value: Value) {
        if let Some(&ci) = self.class_by_name.get(class_name) {
            let proto = self.classes[ci].proto_obj;
            // Class-trait defaults are non-enumerable in `for..in`.
            if let Some(obj) = self.heap.get_mut(proto) {
                obj.non_enumerable.push(Rc::from(name));
            }
            self.heap.set_prop(proto, Rc::from(name), value);
        }
    }

    fn add_builtin_fn_on(&mut self, target: ObjId, name: &str, kind: BuiltinFn) {
        let id = self.heap.allocate(ScriptObject { builtin: Some(kind), ..Default::default() });
        self.ensure_function_object(id, 0);
        if let Some(obj) = self.heap.get_mut(target) {
            obj.non_enumerable.push(Rc::from(name));
        }
        self.heap.set_prop(target, Rc::from(name), Value::Object(id));
    }

    fn add_builtin_fn(&mut self, class_name: &str, name: &str, kind: BuiltinFn) {
        if let Some(&ci) = self.class_by_name.get(class_name) {
            let proto = self.classes[ci].proto_obj;
            self.add_builtin_fn_on(proto, name, kind);
        }
    }

    fn add_bitmapdata_fn(&mut self, name: &str, op: BitmapDataOp) {
        if let Some(&ci) = self.class_by_name.get("BitmapData") {
            let proto = self.classes[ci].proto_obj;
            let id = self.heap.allocate(ScriptObject {
                builtin: Some(BuiltinFn::BitmapDataDispatch),
                bitmapdata_op: Some(op),
                ..Default::default()
            });
            self.ensure_function_object(id, 0);
            self.heap.set_prop(proto, Rc::from(name), Value::Object(id));
        }
    }

    fn add_display_fn(&mut self, class_name: &str, name: &str, op: DisplayOp) {
        if let Some(&ci) = self.class_by_name.get(class_name) {
            let proto = self.classes[ci].proto_obj;
            let id = self.heap.allocate(ScriptObject {
                builtin: Some(BuiltinFn::DisplayDispatch),
                display_op: Some(op),
                ..Default::default()
            });
            self.ensure_function_object(id, 0);
            if let Some(obj) = self.heap.get_mut(proto) {
                obj.non_enumerable.push(Rc::from(name));
            }
            self.heap.set_prop(proto, Rc::from(name), Value::Object(id));
        }
    }

    fn add_graphics_fn(&mut self, class_name: &str, name: &str, op: GraphicsOp) {
        if let Some(&ci) = self.class_by_name.get(class_name) {
            let proto = self.classes[ci].proto_obj;
            let id = self.heap.allocate(ScriptObject {
                builtin: Some(BuiltinFn::GraphicsDispatch),
                graphics_op: Some(op),
                ..Default::default()
            });
            self.ensure_function_object(id, 0);
            self.heap.set_prop(proto, Rc::from(name), Value::Object(id));
        }
    }

    fn add_builtin_static_fn(&mut self, class_name: &str, name: &str, kind: BuiltinFn) {
        if let Some(&ci) = self.class_by_name.get(class_name) {
            let class_obj = self.classes[ci].class_obj;
            self.add_builtin_fn_on(class_obj, name, kind);
        }
    }

    fn date_fn_obj(&mut self, op: DateOp) -> ObjId {
        let id = self.heap.allocate(ScriptObject {
            builtin: Some(BuiltinFn::DateDispatch),
            date_op: Some(op),
            ..Default::default()
        });
        self.ensure_function_object(id, 0);
        id
    }

    fn add_date_method(&mut self, class_name: &str, name: &str, op: DateOp) {
        if let Some(&ci) = self.class_by_name.get(class_name) {
            let proto = self.classes[ci].proto_obj;
            let fn_id = self.date_fn_obj(op);
            self.heap.set_prop(proto, Rc::from(name), Value::Object(fn_id));
        }
    }

    fn add_date_static(&mut self, class_name: &str, name: &str, op: DateOp) {
        if let Some(&ci) = self.class_by_name.get(class_name) {
            let class_obj = self.classes[ci].class_obj;
            let fn_id = self.date_fn_obj(op);
            self.heap.set_prop(class_obj, Rc::from(name), Value::Object(fn_id));
        }
    }

    fn add_date_accessor(
        &mut self,
        class_name: &str,
        name: &str,
        getter: Option<DateOp>,
        setter: Option<DateOp>,
    ) {
        if let Some(&ci) = self.class_by_name.get(class_name) {
            let proto = self.classes[ci].proto_obj;
            if let Some(op) = getter {
                let fn_id = self.date_fn_obj(op);
                if let Some(o) = self.heap.get_mut(proto) {
                    o.getters.push((Rc::from(name), Value::Object(fn_id)));
                }
            }
            if let Some(op) = setter {
                let fn_id = self.date_fn_obj(op);
                if let Some(o) = self.heap.get_mut(proto) {
                    o.setters.push((Rc::from(name), Value::Object(fn_id)));
                }
            }
        }
    }


    // -----------------------------------------------------------------
    // Vector.<T> runtime
    // -----------------------------------------------------------------

    fn vector_fn_obj(&mut self, op: VectorOp) -> ObjId {
        let id = self.heap.allocate(ScriptObject {
            builtin: Some(BuiltinFn::VectorDispatch),
            vector_op: Some(op),
            ..Default::default()
        });
        self.ensure_function_object(id, 0);
        id
    }

    fn add_vector_method(&mut self, class_name: &str, name: &str, op: VectorOp) {
        if let Some(&ci) = self.class_by_name.get(class_name) {
            let proto = self.classes[ci].proto_obj;
            let f = self.vector_fn_obj(op);
            self.heap.set_prop(proto, Rc::from(name), Value::Object(f));
        }
    }

    fn register_vector_builtins(&mut self) {
        for (name, op) in [
            ("concat", VectorOp::Concat),
            ("join", VectorOp::Join),
            ("toLocaleString", VectorOp::ToLocaleString),
            ("some", VectorOp::Some),
            ("every", VectorOp::Every),
            ("filter", VectorOp::Filter),
            ("forEach", VectorOp::ForEach),
            ("map", VectorOp::Map),
            ("indexOf", VectorOp::IndexOf),
            ("lastIndexOf", VectorOp::LastIndexOf),
            ("pop", VectorOp::Pop),
            ("push", VectorOp::Push),
            ("shift", VectorOp::Shift),
            ("unshift", VectorOp::Unshift),
            ("insertAt", VectorOp::InsertAt),
            ("removeAt", VectorOp::RemoveAt),
            ("reverse", VectorOp::Reverse),
            ("slice", VectorOp::Slice),
            ("sort", VectorOp::Sort),
            ("splice", VectorOp::Splice),
        ] {
            self.add_vector_method("Vector", name, op);
        }
        // Vector instances inherit Object.prototype.toString through the
        // prototype chain, so no explicit toString is needed here.
        if let Some(&ci) = self.class_by_name.get("Vector") {
            let proto = self.classes[ci].proto_obj;
            let op = self.vector_fn_obj(VectorOp::Join);
            // Join with default comma is Vector.toString's behavior.
            self.heap.set_prop(proto, Rc::from("toString"), Value::Object(op));
        }
    }

    // -----------------------------------------------------------------
    // flash.geom.Matrix3D / Vector3D runtime
    // -----------------------------------------------------------------

    fn geom_fn_obj(&mut self, op: GeomOp) -> ObjId {
        let id = self.heap.allocate(ScriptObject {
            builtin: Some(BuiltinFn::GeomDispatch),
            geom_op: Some(op),
            ..Default::default()
        });
        self.ensure_function_object(id, 0);
        id
    }

    fn add_geom_method(&mut self, class_name: &str, name: &str, op: GeomOp) {
        if let Some(&ci) = self.class_by_name.get(class_name) {
            let proto = self.classes[ci].proto_obj;
            let fn_id = self.geom_fn_obj(op);
            self.heap.set_prop(proto, Rc::from(name), Value::Object(fn_id));
        }
    }

    fn add_geom_static(&mut self, class_name: &str, name: &str, op: GeomOp) {
        if let Some(&ci) = self.class_by_name.get(class_name) {
            let class_obj = self.classes[ci].class_obj;
            let fn_id = self.geom_fn_obj(op);
            self.heap.set_prop(class_obj, Rc::from(name), Value::Object(fn_id));
        }
    }

    fn add_geom2d_fn(&mut self, class_name: &str, name: &str, op: Geom2dOp) {
        if let Some(&ci) = self.class_by_name.get(class_name) {
            let proto = self.classes[ci].proto_obj;
            let id = self.heap.allocate(ScriptObject {
                builtin: Some(BuiltinFn::Geom2dDispatch),
                geom2d_op: Some(op),
                ..Default::default()
            });
            self.ensure_function_object(id, 0);
            self.heap.set_prop(proto, Rc::from(name), Value::Object(id));
        }
    }

    fn add_geom2d_static(&mut self, class_name: &str, name: &str, op: Geom2dOp) {
        if let Some(&ci) = self.class_by_name.get(class_name) {
            let class_obj = self.classes[ci].class_obj;
            let id = self.heap.allocate(ScriptObject {
                builtin: Some(BuiltinFn::Geom2dDispatch),
                geom2d_op: Some(op),
                ..Default::default()
            });
            self.ensure_function_object(id, 0);
            self.heap.set_prop(class_obj, Rc::from(name), Value::Object(id));
        }
    }

    fn register_geom2d_builtins(&mut self) {
        use Geom2dOp::*;
        for (name, op) in [
            ("clone", MatrixClone),
            ("concat", MatrixConcat),
            ("copyFrom", MatrixCopyFrom),
            ("createBox", MatrixCreateBox),
            ("createGradientBox", MatrixCreateGradientBox),
            ("deltaTransformPoint", MatrixDeltaTransformPoint),
            ("identity", MatrixIdentity),
            ("invert", MatrixInvert),
            ("rotate", MatrixRotate),
            ("scale", MatrixScale),
            ("setTo", MatrixSetTo),
            ("transformPoint", MatrixTransformPoint),
            ("translate", MatrixTranslate),
            ("copyRowTo", MatrixCopyRowTo),
            ("copyColumnTo", MatrixCopyColumnTo),
            ("copyRowFrom", MatrixCopyRowFrom),
            ("copyColumnFrom", MatrixCopyColumnFrom),
        ] {
            self.add_geom2d_fn("Matrix", name, op);
        }
        for (name, op) in [
            ("clone", PointClone),
            ("add", PointAdd),
            ("subtract", PointSubtract),
            ("normalize", PointNormalize),
            ("offset", PointOffset),
            ("polar", PointPolar),
            ("equals", PointEquals),
        ] {
            self.add_geom2d_fn("Point", name, op);
        }
        for (name, op) in [
            ("distance", PointDistance),
            ("interpolate", PointInterpolate),
            ("polar", PointStaticPolar),
        ] {
            self.add_geom2d_static("Point", name, op);
        }
        for (name, op) in [
            ("clone", RectClone),
            ("inflate", RectInflate),
            ("inflatePoint", RectInflatePoint),
            ("offset", RectOffset),
            ("offsetPoint", RectOffsetPoint),
            ("contains", RectContains),
            ("containsPoint", RectContainsPoint),
            ("containsRect", RectContainsRect),
            ("intersects", RectIntersects),
            ("intersection", RectIntersection),
            ("union", RectUnion),
            ("isEmpty", RectIsEmpty),
            ("setEmpty", RectSetEmpty),
            ("equals", RectEquals),
            ("copyFrom", RectCopyFrom),
            ("setTo", RectSetTo),
        ] {
            self.add_geom2d_fn("Rectangle", name, op);
        }
        self.add_geom2d_fn("PerspectiveProjection", "toMatrix3D", PerspectiveToMatrix3D);
    }

    fn geom2d_get_property(&mut self, id: ObjId, name: &str) -> Option<Value> {
        let ci = self.class_idx_for_instance(id)?;
        if self.class_is_kind(ci, "Point") {
            if name == "length" {
                let x = self.g2_get(id, "x");
                let y = self.g2_get(id, "y");
                return Some(Value::Number((x * x + y * y).sqrt()));
            }
            return None;
        }
        if !self.class_is_kind(ci, "Rectangle") {
            return None;
        }
        let x = self.g2_get(id, "x");
        let y = self.g2_get(id, "y");
        let w = self.g2_get(id, "width");
        let h = self.g2_get(id, "height");
        match name {
            "top" => Some(Value::Number(y)),
            "bottom" => Some(Value::Number(y + h)),
            "left" => Some(Value::Number(x)),
            "right" => Some(Value::Number(x + w)),
            "topLeft" => Some(self.new_point_value(x, y)),
            "bottomRight" => Some(self.new_point_value(x + w, y + h)),
            "size" => Some(self.new_point_value(w, h)),
            _ => None,
        }
    }

    fn geom2d_set_property(
        &mut self,
        abc: &abc::AbcFile,
        id: ObjId,
        name: &str,
        value: &Value,
        offset: usize,
    ) -> Result<bool, Avm2Error> {
        let Some(ci) = self.class_idx_for_instance(id) else {
            return Ok(false);
        };
        if !self.class_is_kind(ci, "Rectangle") {
            return Ok(false);
        }
        let rx = self.g2_get_or0(id, "x");
        let ry = self.g2_get_or0(id, "y");
        let rw = self.g2_get_or0(id, "width");
        let rh = self.g2_get_or0(id, "height");
        let old_right = rx + rw;
        let old_bottom = ry + rh;
        let read_point = |vm: &mut Self| -> Result<(f64, f64), Avm2Error> {
            if let Value::Object(pid) = value {
                let px = vm
                    .heap
                    .lookup(*pid, "x")
                    .map(|v| v.as_number())
                    .unwrap_or(f64::NAN);
                let py = vm
                    .heap
                    .lookup(*pid, "y")
                    .map(|v| v.as_number())
                    .unwrap_or(f64::NAN);
                Ok((px, py))
            } else {
                Ok((f64::NAN, f64::NAN))
            }
        };
        let num = |vm: &mut Self| -> Result<f64, Avm2Error> {
            vm.coerce_to_number_vm(abc, value, offset)
        };
        match name {
            "top" => {
                let v = num(self)?;
                self.g2_set(id, "y", v);
                self.g2_set(id, "height", old_bottom - v);
            }
            "bottom" => {
                let v = num(self)?;
                self.g2_set(id, "height", v - ry);
            }
            "left" => {
                let v = num(self)?;
                self.g2_set(id, "x", v);
                self.g2_set(id, "width", old_right - v);
            }
            "right" => {
                let v = num(self)?;
                self.g2_set(id, "width", v - rx);
            }
            "topLeft" => {
                let (px, py) = read_point(self)?;
                self.g2_set(id, "x", px);
                self.g2_set(id, "y", py);
                self.g2_set(id, "width", old_right - px);
                self.g2_set(id, "height", old_bottom - py);
            }
            "bottomRight" => {
                let (px, py) = read_point(self)?;
                self.g2_set(id, "width", px - rx);
                self.g2_set(id, "height", py - ry);
            }
            "size" => {
                let (px, py) = read_point(self)?;
                self.g2_set(id, "width", px);
                self.g2_set(id, "height", py);
            }
            _ => return Ok(false),
        }
        Ok(true)
    }

    fn g2_get(&self, id: ObjId, name: &str) -> f64 {
        match self.heap.lookup(id, name) {
            Some(Value::Number(n)) => n,
            Some(Value::Bool(b)) => {
                if b {
                    1.0
                } else {
                    0.0
                }
            }
            _ => f64::NAN,
        }
    }

    fn g2_get_or0(&self, id: ObjId, name: &str) -> f64 {
        let v = self.g2_get(id, name);
        if v.is_nan() { 0.0 } else { v }
    }

    fn g2_set(&mut self, id: ObjId, name: &str, value: f64) {
        self.heap
            .set_prop(id, Rc::from(name), Value::Number(value));
    }

    fn new_matrix2d_value(
        &mut self,
        a: f64,
        b: f64,
        c: f64,
        d: f64,
        tx: f64,
        ty: f64,
    ) -> Value {
        let proto = self.class_proto_obj("Matrix");
        let id = self.heap.allocate(ScriptObject {
            prototype: proto,
            ..Default::default()
        });
        for (name, v) in [("a", a), ("b", b), ("c", c), ("d", d), ("tx", tx), ("ty", ty)] {
            self.heap.set_prop(id, Rc::from(name), Value::Number(v));
        }
        Value::Object(id)
    }

    fn geom2d_point_coords(
        &mut self,
        abc: &abc::AbcFile,
        args: &[Value],
        i: usize,
        offset: usize,
    ) -> Result<(f64, f64), Avm2Error> {
        let Some(Value::Object(pid)) = args.get(i).cloned() else {
            return Ok((f64::NAN, f64::NAN));
        };
        if self.heap.get(pid).is_none() {
            return Ok((f64::NAN, f64::NAN));
        }
        let xv = match self.heap.lookup(pid, "x") {
            Some(v) => self.coerce_to_number_vm(abc, &v, offset)?,
            None => f64::NAN,
        };
        let yv = match self.heap.lookup(pid, "y") {
            Some(v) => self.coerce_to_number_vm(abc, &v, offset)?,
            None => f64::NAN,
        };
        Ok((xv, yv))
    }

    fn geom2d_rect_coords(
        &mut self,
        abc: &abc::AbcFile,
        args: &[Value],
        i: usize,
        offset: usize,
    ) -> Result<(f64, f64, f64, f64), Avm2Error> {
        let Some(Value::Object(rid)) = args.get(i).cloned() else {
            return Ok((f64::NAN, f64::NAN, f64::NAN, f64::NAN));
        };
        if self.heap.get(rid).is_none() {
            return Ok((f64::NAN, f64::NAN, f64::NAN, f64::NAN));
        }
        let mut vals = [0.0f64; 4];
        for (slot, name) in ["x", "y", "width", "height"].iter().enumerate() {
            vals[slot] = match self.heap.lookup(rid, name) {
                Some(v) => self.coerce_to_number_vm(abc, &v, offset)?,
                None => f64::NAN,
            };
        }
        Ok((vals[0], vals[1], vals[2], vals[3]))
    }

    fn call_geom2d_op(
        &mut self,
        abc: &abc::AbcFile,
        op: Geom2dOp,
        this: &Value,
        args: &[Value],
        offset: usize,
    ) -> Result<Value, Avm2Error> {
        use Geom2dOp::*;
        let Value::Object(id) = *this else {
            return Ok(Value::Undefined);
        };
        if self.heap.get(id).is_none() {
            return Ok(Value::Undefined);
        }
        match op {
            MatrixClone => {
                let (a, b, c, d, tx, ty) = (
                    self.g2_get_or0(id, "a"),
                    self.g2_get_or0(id, "b"),
                    self.g2_get_or0(id, "c"),
                    self.g2_get_or0(id, "d"),
                    self.g2_get_or0(id, "tx"),
                    self.g2_get_or0(id, "ty"),
                );
                Ok(self.new_matrix2d_value(a, b, c, d, tx, ty))
            }
            MatrixConcat => {
                let Value::Object(mid) = args.first().cloned().unwrap_or(Value::Undefined) else {
                    return Ok(Value::Undefined);
                };
                let ma = self.g2_get_or0(mid, "a");
                let mb = self.g2_get_or0(mid, "b");
                let mc = self.g2_get_or0(mid, "c");
                let md = self.g2_get_or0(mid, "d");
                let mtx = self.g2_get_or0(mid, "tx");
                let mty = self.g2_get_or0(mid, "ty");
                let a = self.g2_get_or0(id, "a");
                let b = self.g2_get_or0(id, "b");
                let c = self.g2_get_or0(id, "c");
                let d = self.g2_get_or0(id, "d");
                let tx = self.g2_get_or0(id, "tx");
                let ty = self.g2_get_or0(id, "ty");
                let na = ma * a + mc * b;
                let nb = mb * a + md * b;
                let nc = ma * c + mc * d;
                let nd = mb * c + md * d;
                let ntx = ma * tx + mc * ty + mtx;
                let nty = mb * tx + md * ty + mty;
                self.g2_set(id, "a", na);
                self.g2_set(id, "b", nb);
                self.g2_set(id, "c", nc);
                self.g2_set(id, "d", nd);
                self.g2_set(id, "tx", ntx);
                self.g2_set(id, "ty", nty);
                Ok(Value::Undefined)
            }
            MatrixCopyFrom => {
                if let Some(Value::Object(sid)) = args.first().cloned() {
                    for name in ["a", "b", "c", "d", "tx", "ty"] {
                        let v = self.g2_get_or0(sid, name);
                        self.g2_set(id, name, v);
                    }
                }
                Ok(Value::Undefined)
            }
            MatrixCreateBox => {
                let sx = self.geom_arg_num(abc, args, 0, f64::NAN, offset)?;
                let sy = self.geom_arg_num(abc, args, 1, f64::NAN, offset)?;
                let rot = self.geom_arg_num(abc, args, 2, 0.0, offset)?;
                let tx = self.geom_arg_num(abc, args, 3, 0.0, offset)?;
                let ty = self.geom_arg_num(abc, args, 4, 0.0, offset)?;
                for (name, v) in [
                    ("a", 1.0),
                    ("b", 0.0),
                    ("c", 0.0),
                    ("d", 1.0),
                    ("tx", 0.0),
                    ("ty", 0.0),
                ] {
                    self.g2_set(id, name, v);
                }
                let sin = rot.sin();
                let cos = rot.cos();
                let a = cos;
                let b = sin;
                let c = -sin;
                let d = cos;
                self.g2_set(id, "a", a * sx);
                self.g2_set(id, "b", b * sy);
                self.g2_set(id, "c", c * sx);
                self.g2_set(id, "d", d * sy);
                self.g2_set(id, "tx", 0.0 * sx + tx);
                self.g2_set(id, "ty", 0.0 * sy + ty);
                Ok(Value::Undefined)
            }
            MatrixCreateGradientBox => {
                let w = self.geom_arg_num(abc, args, 0, f64::NAN, offset)?;
                let h = self.geom_arg_num(abc, args, 1, f64::NAN, offset)?;
                let rot = self.geom_arg_num(abc, args, 2, 0.0, offset)?;
                let tx = self.geom_arg_num(abc, args, 3, 0.0, offset)?;
                let ty = self.geom_arg_num(abc, args, 4, 0.0, offset)?;
                let sx = w / 1638.4;
                let sy = h / 1638.4;
                let sin = rot.sin();
                let cos = rot.cos();
                self.g2_set(id, "a", cos * sx);
                self.g2_set(id, "b", sin * sy);
                self.g2_set(id, "c", -sin * sx);
                self.g2_set(id, "d", cos * sy);
                self.g2_set(id, "tx", tx + w / 2.0);
                self.g2_set(id, "ty", ty + h / 2.0);
                Ok(Value::Undefined)
            }
            MatrixDeltaTransformPoint | MatrixTransformPoint => {
                let (px, py) = self.geom2d_point_coords(abc, args, 0, offset)?;
                let a = self.g2_get_or0(id, "a");
                let b = self.g2_get_or0(id, "b");
                let c = self.g2_get_or0(id, "c");
                let d = self.g2_get_or0(id, "d");
                let (mut x, mut y) = (a * px + c * py, b * px + d * py);
                if matches!(op, MatrixTransformPoint) {
                    x += self.g2_get_or0(id, "tx");
                    y += self.g2_get_or0(id, "ty");
                }
                Ok(self.new_point_value(x, y))
            }
            MatrixIdentity => {
                for (name, v) in [
                    ("a", 1.0),
                    ("b", 0.0),
                    ("c", 0.0),
                    ("d", 1.0),
                    ("tx", 0.0),
                    ("ty", 0.0),
                ] {
                    self.g2_set(id, name, v);
                }
                Ok(Value::Undefined)
            }
            MatrixInvert => {
                let a = self.g2_get_or0(id, "a");
                let b = self.g2_get_or0(id, "b");
                let c = self.g2_get_or0(id, "c");
                let d = self.g2_get_or0(id, "d");
                let tx = self.g2_get_or0(id, "tx");
                let ty = self.g2_get_or0(id, "ty");
                let det = a * d - c * b;
                let ntx = (d * tx - c * ty) / -det;
                let nty = (b * tx - a * ty) / det;
                self.g2_set(id, "a", d / det);
                self.g2_set(id, "b", b / -det);
                self.g2_set(id, "c", c / -det);
                self.g2_set(id, "d", a / det);
                self.g2_set(id, "tx", ntx);
                self.g2_set(id, "ty", nty);
                Ok(Value::Undefined)
            }
            MatrixRotate => {
                let angle = self.geom_arg_num(abc, args, 0, f64::NAN, offset)?;
                let sin = angle.sin();
                let cos = angle.cos();
                let a = self.g2_get_or0(id, "a");
                let b = self.g2_get_or0(id, "b");
                let c = self.g2_get_or0(id, "c");
                let d = self.g2_get_or0(id, "d");
                let tx = self.g2_get_or0(id, "tx");
                let ty = self.g2_get_or0(id, "ty");
                self.g2_set(id, "a", cos * a + (-sin) * b);
                self.g2_set(id, "b", sin * a + cos * b);
                self.g2_set(id, "c", cos * c + (-sin) * d);
                self.g2_set(id, "d", sin * c + cos * d);
                self.g2_set(id, "tx", cos * tx + (-sin) * ty);
                self.g2_set(id, "ty", sin * tx + cos * ty);
                Ok(Value::Undefined)
            }
            MatrixScale => {
                let sx = self.geom_arg_num(abc, args, 0, f64::NAN, offset)?;
                let sy = self.geom_arg_num(abc, args, 1, f64::NAN, offset)?;
                let a = self.g2_get_or0(id, "a");
                let b = self.g2_get_or0(id, "b");
                let c = self.g2_get_or0(id, "c");
                let d = self.g2_get_or0(id, "d");
                let tx = self.g2_get_or0(id, "tx");
                let ty = self.g2_get_or0(id, "ty");
                self.g2_set(id, "a", a * sx);
                self.g2_set(id, "b", b * sy);
                self.g2_set(id, "c", c * sx);
                self.g2_set(id, "d", d * sy);
                self.g2_set(id, "tx", tx * sx);
                self.g2_set(id, "ty", ty * sy);
                Ok(Value::Undefined)
            }
            MatrixSetTo => {
                for (i, name) in ["a", "b", "c", "d", "tx", "ty"].iter().enumerate() {
                    let v = self.geom_arg_num(abc, args, i, f64::NAN, offset)?;
                    self.g2_set(id, name, v);
                }
                Ok(Value::Undefined)
            }
            MatrixTranslate => {
                let dx = self.geom_arg_num(abc, args, 0, f64::NAN, offset)?;
                let dy = self.geom_arg_num(abc, args, 1, f64::NAN, offset)?;
                let tx = self.g2_get_or0(id, "tx");
                let ty = self.g2_get_or0(id, "ty");
                self.g2_set(id, "tx", tx + dx);
                self.g2_set(id, "ty", ty + dy);
                Ok(Value::Undefined)
            }
            MatrixCopyRowTo | MatrixCopyColumnTo => {
                let idx = self.geom_arg_u32(args, 0);
                let is_col = matches!(op, MatrixCopyColumnTo);
                if let Some(Value::Object(vid)) = args.get(1) {
                    let (x, y, z) = match (idx, is_col) {
                        (0, false) => (
                            self.g2_get(id, "a"),
                            self.g2_get(id, "c"),
                            self.g2_get(id, "tx"),
                        ),
                        (1, false) => (
                            self.g2_get(id, "b"),
                            self.g2_get(id, "d"),
                            self.g2_get(id, "ty"),
                        ),
                        (0, true) => (self.g2_get(id, "a"), self.g2_get(id, "b"), 0.0),
                        (1, true) => (self.g2_get(id, "c"), self.g2_get(id, "d"), 0.0),
                        (2, true) => (self.g2_get(id, "tx"), self.g2_get(id, "ty"), 1.0),
                        (2, false) => (0.0, 0.0, 1.0),
                        _ => (f64::NAN, f64::NAN, f64::NAN),
                    };
                    if idx <= 2 {
                        if let Some(v) = self.heap.get_mut(*vid).and_then(|o| o.vector3d.as_mut()) {
                            v[0] = x;
                            v[1] = y;
                            v[2] = z;
                        }
                    }
                }
                Ok(Value::Undefined)
            }
            MatrixCopyRowFrom | MatrixCopyColumnFrom => {
                let idx = self.geom_arg_u32(args, 0);
                let src = self.geom_arg_v3(args, 1).unwrap_or([0.0; 4]);
                match idx {
                    0 => {
                        self.g2_set(id, "a", src[0]);
                        self.g2_set(id, "c", src[1]);
                        self.g2_set(id, "tx", src[2]);
                    }
                    1 => {
                        self.g2_set(id, "b", src[0]);
                        self.g2_set(id, "d", src[1]);
                        self.g2_set(id, "ty", src[2]);
                    }
                    _ => {}
                }
                Ok(Value::Undefined)
            }
            PointClone => {
                let x = self.g2_get_or0(id, "x");
                let y = self.g2_get_or0(id, "y");
                Ok(self.new_point_value(x, y))
            }
            PointAdd | PointSubtract => {
                let (px, py) = self.geom2d_point_coords(abc, args, 0, offset)?;
                let x = self.g2_get_or0(id, "x");
                let y = self.g2_get_or0(id, "y");
                let (nx, ny) = if matches!(op, PointAdd) {
                    (x + px, y + py)
                } else {
                    (x - px, y - py)
                };
                Ok(self.new_point_value(nx, ny))
            }
            PointNormalize => {
                let thickness = self.geom_arg_num(abc, args, 0, 1.0, offset)?;
                let x = self.g2_get(id, "x");
                let y = self.g2_get(id, "y");
                let len = (x * x + y * y).sqrt();
                if len > 0.0 {
                    let inv = thickness / len;
                    self.g2_set(id, "x", x * inv);
                    self.g2_set(id, "y", y * inv);
                }
                Ok(Value::Undefined)
            }
            PointOffset => {
                let dx = self.geom_arg_num(abc, args, 0, f64::NAN, offset)?;
                let dy = self.geom_arg_num(abc, args, 1, f64::NAN, offset)?;
                let x = self.g2_get_or0(id, "x");
                let y = self.g2_get_or0(id, "y");
                self.g2_set(id, "x", x + dx);
                self.g2_set(id, "y", y + dy);
                Ok(Value::Undefined)
            }
            PointPolar => {
                let len = self.geom_arg_num(abc, args, 0, f64::NAN, offset)?;
                let angle = self.geom_arg_num(abc, args, 1, f64::NAN, offset)?;
                self.g2_set(id, "x", len * angle.cos());
                self.g2_set(id, "y", len * angle.sin());
                Ok(Value::Undefined)
            }
            PointDistance => {
                let (x1, y1) = self.geom2d_point_coords(abc, args, 0, offset)?;
                let (x2, y2) = self.geom2d_point_coords(abc, args, 1, offset)?;
                let dx = x2 - x1;
                let dy = y2 - y1;
                Ok(Value::Number((dx * dx + dy * dy).sqrt()))
            }
            PointInterpolate => {
                let (x1, y1) = self.geom2d_point_coords(abc, args, 0, offset)?;
                let (x2, y2) = self.geom2d_point_coords(abc, args, 1, offset)?;
                let f = self.geom_arg_num(abc, args, 2, f64::NAN, offset)?;
                Ok(self.new_point_value(x1 * f + x2 * (1.0 - f), y1 * f + y2 * (1.0 - f)))
            }
            PointStaticPolar => {
                let len = self.geom_arg_num(abc, args, 0, f64::NAN, offset)?;
                let angle = self.geom_arg_num(abc, args, 1, f64::NAN, offset)?;
                Ok(self.new_point_value(len * angle.cos(), len * angle.sin()))
            }
            PointEquals => {
                let (px, py) = self.geom2d_point_coords(abc, args, 0, offset)?;
                let x = self.g2_get(id, "x");
                let y = self.g2_get(id, "y");
                Ok(Value::Bool(x == px && y == py))
            }
            RectClone => {
                let (x, y, w, h) = (
                    self.g2_get_or0(id, "x"),
                    self.g2_get_or0(id, "y"),
                    self.g2_get_or0(id, "width"),
                    self.g2_get_or0(id, "height"),
                );
                Ok(self.new_rect_value(x, y, w, h))
            }
            RectInflate | RectInflatePoint => {
                let (dx, dy) = if matches!(op, RectInflate) {
                    (
                        self.geom_arg_num(abc, args, 0, f64::NAN, offset)?,
                        self.geom_arg_num(abc, args, 1, f64::NAN, offset)?,
                    )
                } else {
                    self.geom2d_point_coords(abc, args, 0, offset)?
                };
                let x = self.g2_get_or0(id, "x");
                let y = self.g2_get_or0(id, "y");
                let w = self.g2_get_or0(id, "width");
                let h = self.g2_get_or0(id, "height");
                self.g2_set(id, "x", x - dx);
                self.g2_set(id, "y", y - dy);
                self.g2_set(id, "width", w + 2.0 * dx);
                self.g2_set(id, "height", h + 2.0 * dy);
                Ok(Value::Undefined)
            }
            RectOffset | RectOffsetPoint => {
                let (dx, dy) = if matches!(op, RectOffset) {
                    (
                        self.geom_arg_num(abc, args, 0, f64::NAN, offset)?,
                        self.geom_arg_num(abc, args, 1, f64::NAN, offset)?,
                    )
                } else {
                    self.geom2d_point_coords(abc, args, 0, offset)?
                };
                let x = self.g2_get_or0(id, "x");
                let y = self.g2_get_or0(id, "y");
                self.g2_set(id, "x", x + dx);
                self.g2_set(id, "y", y + dy);
                Ok(Value::Undefined)
            }
            RectContains => {
                let x = self.geom_arg_num(abc, args, 0, f64::NAN, offset)?;
                let y = self.geom_arg_num(abc, args, 1, f64::NAN, offset)?;
                let rx = self.g2_get_or0(id, "x");
                let ry = self.g2_get_or0(id, "y");
                let rw = self.g2_get_or0(id, "width");
                let rh = self.g2_get_or0(id, "height");
                Ok(Value::Bool(
                    x >= rx && x < rx + rw && y >= ry && y < ry + rh,
                ))
            }
            RectContainsPoint => {
                let (x, y) = self.geom2d_point_coords(abc, args, 0, offset)?;
                let rx = self.g2_get_or0(id, "x");
                let ry = self.g2_get_or0(id, "y");
                let rw = self.g2_get_or0(id, "width");
                let rh = self.g2_get_or0(id, "height");
                Ok(Value::Bool(
                    x >= rx && x < rx + rw && y >= ry && y < ry + rh,
                ))
            }
            RectContainsRect => {
                let (rx, ry, rw, rh) = self.geom2d_rect_coords(abc, args, 0, offset)?;
                let x = self.g2_get_or0(id, "x");
                let y = self.g2_get_or0(id, "y");
                let w = self.g2_get_or0(id, "width");
                let h = self.g2_get_or0(id, "height");
                let r1 = rx + rw;
                let b1 = ry + rh;
                let r2 = x + w;
                let b2 = y + h;
                Ok(Value::Bool(
                    rx >= x && rx < r2 && ry >= y && ry < b2 && r1 > x && r1 <= r2 && b1 > y && b1 <= b2,
                ))
            }
            RectIntersects => {
                let (ox, oy, ow, oh) = self.geom2d_rect_coords(abc, args, 0, offset)?;
                let x = self.g2_get_or0(id, "x");
                let y = self.g2_get_or0(id, "y");
                let w = self.g2_get_or0(id, "width");
                let h = self.g2_get_or0(id, "height");
                if w <= 0.0 || h <= 0.0 || ow <= 0.0 || oh <= 0.0 {
                    return Ok(Value::Bool(false));
                }
                let rx = x.max(ox);
                let ry = y.max(oy);
                let rw = (x + w).min(ox + ow) - rx;
                let rh = (y + h).min(oy + oh) - ry;
                Ok(Value::Bool(rw > 0.0 && rh > 0.0))
            }
            RectIntersection => {
                let (ox, oy, ow, oh) = self.geom2d_rect_coords(abc, args, 0, offset)?;
                let x = self.g2_get_or0(id, "x");
                let y = self.g2_get_or0(id, "y");
                let w = self.g2_get_or0(id, "width");
                let h = self.g2_get_or0(id, "height");
                if w <= 0.0 || h <= 0.0 || ow <= 0.0 || oh <= 0.0 {
                    return Ok(self.new_rect_value(0.0, 0.0, 0.0, 0.0));
                }
                let rx = x.max(ox);
                let ry = y.max(oy);
                let rw = (x + w).min(ox + ow) - rx;
                let rh = (y + h).min(oy + oh) - ry;
                if rw <= 0.0 || rh <= 0.0 {
                    Ok(self.new_rect_value(0.0, 0.0, 0.0, 0.0))
                } else {
                    Ok(self.new_rect_value(rx, ry, rw, rh))
                }
            }
            RectUnion => {
                let (ox, oy, ow, oh) = self.geom2d_rect_coords(abc, args, 0, offset)?;
                let x = self.g2_get_or0(id, "x");
                let y = self.g2_get_or0(id, "y");
                let w = self.g2_get_or0(id, "width");
                let h = self.g2_get_or0(id, "height");
                if w <= 0.0 || h <= 0.0 {
                    return Ok(self.new_rect_value(ox, oy, ow, oh));
                }
                if ow <= 0.0 || oh <= 0.0 {
                    return Ok(self.new_rect_value(x, y, w, h));
                }
                let nan_min = |a: f64, b: f64| {
                    if a.is_nan() || b.is_nan() { f64::NAN } else if a < b { a } else { b }
                };
                let nan_max = |a: f64, b: f64| {
                    if a.is_nan() || b.is_nan() { f64::NAN } else if a > b { a } else { b }
                };
                let nx = nan_min(x, ox);
                let ny = nan_min(y, oy);
                let nw = nan_max(x + w, ox + ow) - nx;
                let nh = nan_max(y + h, oy + oh) - ny;
                Ok(self.new_rect_value(nx, ny, nw, nh))
            }
            RectIsEmpty => {
                let w = self.g2_get(id, "width");
                let h = self.g2_get(id, "height");
                Ok(Value::Bool(w <= 0.0 || h <= 0.0))
            }
            RectEquals => {
                let (rx, ry, rw, rh) = self.geom2d_rect_coords(abc, args, 0, offset)?;
                let x = self.g2_get(id, "x");
                let y = self.g2_get(id, "y");
                let w = self.g2_get(id, "width");
                let h = self.g2_get(id, "height");
                Ok(Value::Bool(x == rx && y == ry && w == rw && h == rh))
            }
            RectCopyFrom => {
                let (rx, ry, rw, rh) = self.geom2d_rect_coords(abc, args, 0, offset)?;
                for (name, v) in [("x", rx), ("y", ry), ("width", rw), ("height", rh)] {
                    self.g2_set(id, name, v);
                }
                Ok(Value::Undefined)
            }
            RectSetTo => {
                let x = self.geom_arg_num(abc, args, 0, f64::NAN, offset)?;
                let y = self.geom_arg_num(abc, args, 1, f64::NAN, offset)?;
                let w = self.geom_arg_num(abc, args, 2, f64::NAN, offset)?;
                let h = self.geom_arg_num(abc, args, 3, f64::NAN, offset)?;
                for (name, v) in [("x", x), ("y", y), ("width", w), ("height", h)] {
                    self.g2_set(id, name, v);
                }
                Ok(Value::Undefined)
            }
            RectSetEmpty => {
                for (name, v) in [("x", 0.0), ("y", 0.0), ("width", 0.0), ("height", 0.0)] {
                    self.g2_set(id, name, v);
                }
                Ok(Value::Undefined)
            }
            PerspectiveToMatrix3D => Ok(self.perspective_to_matrix3d(id)),
        }
    }

}
