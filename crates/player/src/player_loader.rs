// Loader request preparation and SWF content instantiation.
//
// This is included by `player.rs` so the loader bridge can use the display
// list's timeline template builders without making those helpers public.

/// Return the uncompressed representation exposed by LoaderInfo.bytes. A CWS
/// header keeps its original declared length while its body is inflated.
fn uncompressed_loader_bytes(data: &[u8]) -> Vec<u8> {
    if data.starts_with(b"FWS") || data.len() < 8 || !data.starts_with(b"CWS") {
        return data.to_vec();
    }
    let declared_length = u32::from_le_bytes(data[4..8].try_into().unwrap());
    let Ok(body) = miniz_oxide::inflate::decompress_to_vec_zlib(&data[8..]) else {
        return data.to_vec();
    };
    let mut out = Vec::with_capacity(8 + body.len());
    out.extend_from_slice(b"FWS");
    out.push(data[3]);
    out.extend_from_slice(&declared_length.to_le_bytes());
    out.extend_from_slice(&body);
    out
}

/// Read a request and, when `emit_events` is true, emit its open/progress
/// events. SWF content is completed by `complete_prepared_loader_request` on
/// a later host update.
fn prepare_loader_request(
    vm: &mut Avm2,
    base_dir: &Option<String>,
    req: &crate::avm2::LoaderRequest,
    emit_events: bool,
) -> Result<crate::avm2::LoaderRequest, String> {
    let url = req.url.split(['?', '#']).next().unwrap_or(&req.url);
    let resolved_url = crate::avm2::resolve_loader_url(&req.loader_url, url);
    let path = crate::avm2::loader_local_path(base_dir, &resolved_url);
    let bytes = match &req.bytes {
        Some(bytes) => bytes.clone(),
        None => std::fs::read(&path)
            .map_err(|e| format!("Loader load '{}': {e}", path.display()))?,
    };
    let is_swf = bytes.starts_with(b"FWS")
        || bytes.starts_with(b"CWS")
        || bytes.starts_with(b"ZWS")
        || bytes.windows(3).any(|w| w == b"CWS");
    let swf_offset = if bytes.starts_with(b"FWS")
        || bytes.starts_with(b"CWS")
        || bytes.starts_with(b"ZWS")
    {
        0
    } else {
        bytes.windows(3).position(|w| w == b"CWS").unwrap_or(0)
    };
    let info_bytes = if is_swf {
        uncompressed_loader_bytes(&bytes[swf_offset..])
    } else {
        bytes.clone()
    };
    let req = crate::avm2::LoaderRequest {
        bytes: Some(info_bytes),
        init_event: is_swf,
        bytes_total: if req.bytes.is_some() { req.bytes_total } else { bytes.len() },
        started: emit_events,
        ..req.clone()
    };
    if emit_events {
        vm.begin_loader_request(&req)
            .map_err(|e| format!("AVM2 Loader start: {e:?}"))?;
    }
    Ok(req)
}

/// Install the symbol, bitmap and BinaryData tables belonging to a loaded
/// SWF. These tables are needed while its document class and timeline children
/// are constructed; a later load replaces them with its own SWF's tables.
fn register_loaded_swf_resources(vm: &mut Avm2, swf: &Swf) {
    let (mut timelines, class_ids) = build_symbol_timelines(&swf.tags, &swf.dictionary);
    // A loaded document class is not itself a dictionary symbol.  Give its
    // root the same reserved timeline definition used for the main root so
    // gotoAndStop/gotoAndPlay can resolve labels while the constructor runs.
    const LOADED_ROOT_DEF_ID: u16 = 0xFFFF;
    let root_frame_count = swf
        .tags
        .iter()
        .filter(|t| matches!(t, Tag::ShowFrame))
        .count() as u16;
    let mut root_dict = swf.dictionary.clone();
    root_dict.insert(
        LOADED_ROOT_DEF_ID,
        Rc::new(crate::swf::Character::Sprite(Rc::new(
            crate::swf::SpriteDef {
                id: LOADED_ROOT_DEF_ID,
                frame_count: root_frame_count,
                tags: swf.tags.clone(),
            },
        ))),
    );
    let (root_defs, _) = build_symbol_timelines(&swf.tags, &root_dict);
    if let Some(def) = root_defs.get(&LOADED_ROOT_DEF_ID) {
        timelines.insert(LOADED_ROOT_DEF_ID, Rc::clone(def));
    }
    vm.register_symbol_timelines(timelines, class_ids);
    vm.register_font_metrics(&swf.dictionary);

    let mut bitmap_assets = HashMap::new();
    for (id, character) in &swf.dictionary {
        if let Character::Bitmap(def) = &**character {
            if let Ok(decoded) = crate::bitmap::decode_bitmap(def, &swf.jpeg_tables) {
                bitmap_assets.insert(*id, decoded);
            }
        }
    }
    vm.register_bitmap_assets(bitmap_assets);

    let mut bytearray_assets = HashMap::new();
    for tag in &swf.tags {
        if let Tag::BinaryData { id, data } = tag {
            bytearray_assets.insert(*id, Rc::clone(data));
        }
    }
    vm.register_bytearray_assets(bytearray_assets);
}

/// Build a temporary display list for a loaded SWF and snapshot its first
/// frame. Loader roots live in the AVM2 display tree rather than the main
/// Player's root thread, but their initial timeline children are the same
/// SWF placements used by a normal document root.
fn loaded_root_timeline(swf: &Swf) -> Vec<crate::avm2::TimelineChildSpec> {
    let width = ((swf.frame_size.xmax - swf.frame_size.xmin) as f64 / 20.0).max(1.0) as usize;
    let height = ((swf.frame_size.ymax - swf.frame_size.ymin) as f64 / 20.0).max(1.0) as usize;
    let mut display = DisplayList::new(
        swf.dictionary.clone(),
        swf.jpeg_tables.clone(),
        swf.frame_size,
        swf.background,
        width,
        height,
    );
    let tags = Rc::new(swf.tags.clone());
    let root_tid = display.create_root_thread(tags, swf.frame_count.max(1));
    display.draw_frame(root_tid, 0, true);
    root_timeline_specs(&display, root_tid, &swf.tags, &swf.dictionary)
}

/// Finish a loaded child, or queue the publication half of a loadBytes
/// request for the next host update. Construction and LoaderInfo events are
/// deliberately separate so nested loadBytes callbacks observe Flash's order.
fn finish_loaded_child(
    vm: &mut Avm2,
    req: &crate::avm2::LoaderRequest,
    child: crate::avm2::ObjId,
) -> Result<(), String> {
    if req.from_bytes && req.content.is_none() {
        let mut final_request = req.clone();
        final_request.content = Some(child);
        vm.queue_loader_request(final_request);
        return Ok(());
    }
    if let Err(e) = vm.complete_loader(req, child) {
        let invalid_data = vm.is_error_with_id(&e, 2136);
        if invalid_data {
            // The error was thrown by an ActionScript COMPLETE callback. It
            // is an uncaught script error, not a host loader failure.
            vm.report_loader_root_error(&e);
            return Ok(());
        }
        return Err(format!("AVM2 Loader complete: {e:?}"));
    }
    Ok(())
}

/// Instantiate prepared content and publish the final LoaderInfo state.
fn complete_prepared_loader_request(
    vm: &mut Avm2,
    req: &crate::avm2::LoaderRequest,
) -> Result<(), String> {
    let bytes = req.bytes.clone().unwrap_or_default();
    if bytes.starts_with(&crate::avm2_png_codec::PNG_SIGNATURE) {
        if let Ok(img) = crate::avm2_png_codec::decode_png(&bytes) {
            return vm
                .complete_loader_with_bitmap(
                    req,
                    img.width,
                    img.height,
                    img.has_alpha,
                    img.pixels,
                    "image/png",
                    bytes.len(),
                )
                .map(|_| ())
                .map_err(|e| format!("AVM2 Loader image complete: {e:?}"));
        }
    }
    if bytes.starts_with(&[0xFF, 0xD8]) {
        if let Ok(img) = crate::bitmap::decode_jpeg(&bytes) {
            return vm
                .complete_loader_with_bitmap(
                    req,
                    img.width as u32,
                    img.height as u32,
                    false,
                    img.pixels,
                    "image/jpeg",
                    bytes.len(),
                )
                .map(|_| ())
                .map_err(|e| format!("AVM2 Loader image complete: {e:?}"));
        }
    }
    if crate::avm2_jpegxr::is_jpegxr(&bytes) {
        if let Ok(img) = crate::avm2_jpegxr::decode_rgba8(&bytes) {
            let transparent = img.data.chunks_exact(4).any(|p| p[3] != 255);
            let pixels = img
                .data
                .chunks_exact(4)
                .map(|p| {
                    ((p[3] as u32) << 24)
                        | ((p[0] as u32) << 16)
                        | ((p[1] as u32) << 8)
                        | p[2] as u32
                })
                .collect();
            return vm
                .complete_loader_with_bitmap(
                    req,
                    img.width,
                    img.height,
                    transparent,
                    pixels,
                    "image/jpegxr",
                    bytes.len(),
                )
                .map(|_| ())
                .map_err(|e| format!("AVM2 Loader image complete: {e:?}"));
        }
    }
    let is_swf = bytes.starts_with(b"FWS")
        || bytes.starts_with(b"CWS")
        || bytes.starts_with(b"ZWS")
        || bytes.windows(3).any(|w| w == b"CWS");
    let is_known_image = bytes.starts_with(&crate::avm2_png_codec::PNG_SIGNATURE)
        || bytes.starts_with(&[0xFF, 0xD8]);
    if !is_swf && !is_known_image {
        return vm
            .complete_loader_unknown(req)
            .map(|_| ())
            .map_err(|e| format!("AVM2 Loader unknown content: {e:?}"));
    }
    if req.from_bytes {
        if let Some(child) = req.content {
            return finish_loaded_child(vm, req, child);
        }
    }
    let previous_domain = vm.enter_application_domain(req.domain);
    vm.set_remote_sandbox_for_url(&req.url);
    let content_url = crate::avm2::resolve_loader_content_url(req);
    let previous_movie_url = vm.replace_current_movie_url(content_url);
    let result = (|| -> Result<(), String> {
    let swf = parse_swf(&bytes)
        .map_err(|e| format!("Loader parse '{}': {e}", req.url))?;
    if !is_as3_swf(&swf) {
        // AVM1 is intentionally unsupported: this runtime is AVM2-only.
        return Err(format!(
            "Loader '{}': AVM1 SWF content is not supported (AVM2-only build)",
            req.url
        ));
    }
    let mut parsed: Vec<(String, Rc<AbcFile>)> = Vec::new();
    for tag in &swf.tags {
        let Tag::DoAbc { name, data, .. } = tag else { continue };
        let label = if name.is_empty() { "<unnamed>".to_string() } else { name.clone() };
        let abc = AbcFile::parse_lossy(data).map_err(|e| format!("ABC {label}: {e:?}"))?;
        let stored = vm
            .load_abc(&abc)
            .map_err(|e| format!("AVM2 {label}: {e:?}"))?;
        parsed.push((label, stored));
    }

    register_loaded_swf_resources(vm, &swf);
    let timeline = loaded_root_timeline(&swf);
    vm.run_pending_eager_scripts()
        .map_err(|e| format!("AVM2 <eager>: {e:?}"))?;

    let mut entries: Vec<(u16, &str)> = Vec::new();
    for tag in &swf.tags {
        if let Tag::SymbolClass(classes) = tag {
            for (id, name) in classes {
                if !name.is_empty() {
                    entries.push((*id, name.as_str()));
                }
            }
        }
    }
    let doc_name = entries
        .iter()
        .find(|(id, _)| *id == 0)
        .or_else(|| {
            entries.iter().find(|(id, _)| {
                !swf.dictionary.contains_key(id)
                    && !swf.tags.iter().any(|tag| {
                        matches!(tag, Tag::BinaryData { id: bid, .. } if bid == id)
                    })
            })
        })
        .map(|(_, name)| name.to_string());
    let Some(doc_name) = doc_name else {
        let Some((_, abc)) = parsed.first() else {
            return Ok(());
        };
        match vm.instantiate_loaded_root_without_document_class(abc, req.info, &timeline) {
            Ok(Some(child)) => {
                finish_loaded_child(vm, req, child)?;
            }
            Ok(None) => {}
            Err(e) => vm.report_loader_root_error(&e),
        }
        return Ok(());
    };

    let mut child: Option<crate::avm2::ObjId> = None;
    for (label, abc) in &parsed {
        match vm.instantiate_loaded_root(abc, &doc_name, req.info, &timeline) {
            Ok(crate::avm2::RootInstantiation::Instantiated) => {
                child = vm.loaded_root_obj();
                break;
            }
            Ok(crate::avm2::RootInstantiation::NotFound) => continue,
            Ok(crate::avm2::RootInstantiation::NotSprite(line)) => {
                return Err(format!("AVM2 {label}: {line}"));
            }
            Err(e) => {
                vm.report_loader_root_error(&e);
                return Ok(());
            }
        }
    }
    let Some(child) = child else {
        return Err(format!("AVM2: loaded document class {doc_name} not found"));
    };
    finish_loaded_child(vm, req, child)
    })();
    vm.leave_application_domain(previous_domain);
    // Keep the loaded movie URL active for its addedToStage callbacks;
    // recursive loadBytes requests must derive their next dynamic URL from
    // this movie rather than from the outer document.
    let _ = previous_movie_url;
    result
}

/// Complete one pending Loader request against the AVM2 runtime.
fn complete_loader_for_player(
    player: &mut Player,
    req: &crate::avm2::LoaderRequest,
) -> Result<(), String> {
    match player.avm2.as_mut() {
        Some(vm) => complete_prepared_loader_request(vm, req),
        None => Ok(()),
    }
}
