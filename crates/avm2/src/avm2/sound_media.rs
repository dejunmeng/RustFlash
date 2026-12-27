// flash.media sound classes: Sound.play/length, SoundChannel,
// SoundMixer and SoundTransform. Audio output is not emulated — channel
// state follows Ruffle's model (e.g. `SoundChannel.position` stays 0, the
// corpus's known-failure target output), while the property surface and
// the `play()` null/result rules match Flash (corpus sound_*).

impl Avm2 {
    // -----------------------------------------------------------------
    // SoundTransform
    // -----------------------------------------------------------------

    /// Build a SoundTransform instance with the pan matrix fields
    /// (`pan` maps to leftToLeft = sqrt(1-pan), rightToRight = sqrt(1+pan) —
    /// Ruffle `sound_transform.rs`).
    fn soundtransform_make(&mut self, volume: f64, pan: f64) -> ObjId {
        let id = self
            .alloc_class_instance("SoundTransform")
            .unwrap_or_else(|| self.heap.allocate(ScriptObject::default()));
        let ltl = (1.0 - pan).sqrt();
        let rtr = (1.0 + pan).sqrt();
        self.heap
            .set_prop(id, Rc::from("volume"), Value::Number(volume));
        self.heap
            .set_prop(id, Rc::from("leftToLeft"), Value::Number(ltl));
        self.heap
            .set_prop(id, Rc::from("leftToRight"), Value::Number(0.0));
        self.heap
            .set_prop(id, Rc::from("rightToLeft"), Value::Number(0.0));
        self.heap
            .set_prop(id, Rc::from("rightToRight"), Value::Number(rtr));
        id
    }

    /// Copy a SoundTransform, quantizing its fields to hundredths — the
    /// display-object / channel / SoundMixer round trip stores the values
    /// with two decimals (corpus movieclip_soundtransform).
    fn soundtransform_copy_quantized(&mut self, src: ObjId) -> ObjId {
        let get = |vm: &Self, k: &str| {
            vm.heap
                .lookup(src, k)
                .map(|v| v.as_number())
                .unwrap_or(0.0)
        };
        let q = |v: f64| (v * 100.0).trunc() / 100.0;
        let id = self
            .alloc_class_instance("SoundTransform")
            .unwrap_or_else(|| self.heap.allocate(ScriptObject::default()));
        for key in [
            "volume",
            "leftToLeft",
            "leftToRight",
            "rightToLeft",
            "rightToRight",
        ] {
            self.heap
                .set_prop(id, Rc::from(key), Value::Number(q(get(self, key))));
        }
        id
    }

    /// `SoundTransform` getter for its six members.
    pub fn soundtransform_get(&mut self, rid: ObjId, key: &str) -> Value {
        if key == "pan" {
            // pan = 0 when cross channels are set, else 1 - leftToLeft^2.
            let ltr = self
                .heap
                .lookup(rid, "leftToRight")
                .map(|v| v.as_number())
                .unwrap_or(0.0);
            let rtl = self
                .heap
                .lookup(rid, "rightToLeft")
                .map(|v| v.as_number())
                .unwrap_or(0.0);
            if ltr != 0.0 || rtl != 0.0 {
                return Value::Number(0.0);
            }
            let ltl = self
                .heap
                .lookup(rid, "leftToLeft")
                .map(|v| v.as_number())
                .unwrap_or(1.0);
            return Value::Number(1.0 - ltl * ltl);
        }
        self.heap.lookup(rid, key).unwrap_or(Value::Number(0.0))
    }

    /// `SoundTransform` setter; the `pan` setter rewrites the matrix.
    pub fn soundtransform_set(&mut self, rid: ObjId, key: &str, value: Value) {
        if key == "pan" {
            let pan = value.as_number();
            let ltl = (1.0 - pan).sqrt();
            let rtr = (1.0 + pan).sqrt();
            self.heap
                .set_prop(rid, Rc::from("leftToLeft"), Value::Number(ltl));
            self.heap
                .set_prop(rid, Rc::from("leftToRight"), Value::Number(0.0));
            self.heap
                .set_prop(rid, Rc::from("rightToLeft"), Value::Number(0.0));
            self.heap
                .set_prop(rid, Rc::from("rightToRight"), Value::Number(rtr));
            return;
        }
        self.heap.set_prop(rid, Rc::from(key), value);
    }

    // -----------------------------------------------------------------
    // Sound / SoundChannel
    // -----------------------------------------------------------------

    /// `Sound.load(urlRequest)` — only valid on a fresh Sound (corpus
    /// sound_load_multiple): a constructor URL or an earlier load moves the
    /// loading state and later calls report #2037.
    pub fn sound_load(&mut self, id: ObjId, args: &[Value], offset: usize) -> Result<Value, Avm2Error> {
        let state = self
            .heap
            .lookup(id, "__load_state")
            .map(|v| self.value_to_string(&v))
            .unwrap_or_else(|| "new".to_string());
        if state != "new" {
            let err = self.new_error_obj(
                "Error",
                "Error #2037: Functions called in incorrect sequence, or earlier call was unsuccessful.",
                2037,
            );
            return Err(Avm2Error::Threw {
                value: err,
                offset,
            });
        }
        if args.first().map(|v| matches!(v, Value::Object(_))).unwrap_or(false) {
            self.heap
                .set_prop(id, Rc::from("__load_state"), Value::String(Rc::from("loading")));
        }
        Ok(Value::Undefined)
    }

    /// `Sound.loadCompressedDataFromByteArray(bytes, length)` — no-op once
    /// loaded; a length beyond the array reports #2084.
    pub fn sound_load_compressed(
        &mut self,
        id: ObjId,
        args: &[Value],
        offset: usize,
    ) -> Result<Value, Avm2Error> {
        let state = self
            .heap
            .lookup(id, "__load_state")
            .map(|v| self.value_to_string(&v))
            .unwrap_or_else(|| "new".to_string());
        if state == "loaded" {
            return Ok(Value::Undefined);
        }
        let len = args.get(1).map(|v| v.as_number()).unwrap_or(0.0).max(0.0) as usize;
        let avail = args
            .first()
            .and_then(|v| match v {
                Value::Object(bid) => self
                    .heap
                    .get(*bid)
                    .and_then(|o| o.bytearray.as_ref())
                    .map(|b| b.bytes.len()),
                _ => None,
            })
            .unwrap_or(0);
        if len > avail {
            let err = self.new_error_obj(
                "ArgumentError",
                "Error #2084: The AMF encoding of the arguments cannot exceed 40K.",
                2084,
            );
            return Err(Avm2Error::Threw {
                value: err,
                offset,
            });
        }
        self.heap
            .set_prop(id, Rc::from("__load_state"), Value::String(Rc::from("loaded")));
        Ok(Value::Undefined)
    }

    /// `Sound.loadPCMFromByteArray(bytes, samples)` — marks the sound loaded.
    pub fn sound_load_pcm(&mut self, id: ObjId, _args: &[Value], _offset: usize) -> Result<Value, Avm2Error> {
        self.heap
            .set_prop(id, Rc::from("__load_state"), Value::String(Rc::from("loaded")));
        Ok(Value::Undefined)
    }

    /// `Sound.play(startTime, loops, sndTransform)` — returns null when the
    /// start time is past the sound's duration (corpus sound_play).
    pub fn sound_play(
        &mut self,
        id: ObjId,
        args: &[Value],
        _offset: usize,
    ) -> Result<Value, Avm2Error> {
        let start = args.first().map(|v| v.as_number()).unwrap_or(0.0);
        let length = self
            .heap
            .lookup(id, "length")
            .map(|v| v.as_number())
            .unwrap_or(0.0);
        // A start time past the sound's duration yields null (corpus
        // sound_play); unknown lengths fall through to a channel.
        if length > 0.0 && start >= length {
            return Ok(Value::Null);
        }
        let chan = self
            .alloc_class_instance("SoundChannel")
            .unwrap_or_else(|| self.heap.allocate(ScriptObject::default()));
        self.heap
            .set_prop(chan, Rc::from("position"), Value::Number(0.0));
        self.heap
            .set_prop(chan, Rc::from("stopped"), Value::Bool(false));
        let transform = match args.get(2) {
            Some(Value::Object(tid)) => {
                Value::Object(self.soundtransform_copy_quantized(*tid))
            }
            _ => Value::Object(self.soundtransform_make(1.0, 0.0)),
        };
        self.heap
            .set_prop(chan, Rc::from("soundTransform"), transform);
        Ok(Value::Object(chan))
    }

    /// `SoundChannel.stop()`.
    pub fn sound_channel_stop(&mut self, id: ObjId) -> Result<Value, Avm2Error> {
        self.heap.set_prop(id, Rc::from("stopped"), Value::Bool(true));
        Ok(Value::Undefined)
    }

    /// `SoundChannel.position` — Ruffle keeps the playback position at 0
    /// (the corpus's known-failure output target).
    pub fn sound_channel_position(&mut self, id: ObjId) -> Value {
        self.heap
            .lookup(id, "position")
            .unwrap_or(Value::Number(0.0))
    }

    // -----------------------------------------------------------------
    // SoundMixer
    // -----------------------------------------------------------------

    /// `SoundMixer.stopAll()`.
    pub fn sound_mixer_stop_all(&mut self) -> Value {
        Value::Undefined
    }

    /// `SoundMixer.soundTransform` (static).
    pub fn sound_mixer_transform_get(&mut self) -> Value {
        if let Some(v) = self.heap.lookup(self.script_global, "__mixer_transform") {
            return v;
        }
        let id = self.soundtransform_make(1.0, 0.0);
        self.heap
            .set_prop(self.script_global, Rc::from("__mixer_transform"), Value::Object(id));
        Value::Object(id)
    }

    pub fn sound_mixer_transform_set(&mut self, value: Value) {
        self.heap
            .set_prop(self.script_global, Rc::from("__mixer_transform"), value);
    }

    // -----------------------------------------------------------------
    // DisplayObject.soundTransform
    // -----------------------------------------------------------------

    /// `movieclip.soundTransform` / `simplebutton.soundTransform`: the
    /// property is never null (corpus movieclip_soundtransform reads
    /// `.volume` on it). When the object has no own transform it reflects
    /// the global SoundMixer transform (corpus soundmixer_soundtransform).
    pub fn display_sound_transform_get(&mut self, id: ObjId) -> Value {
        if let Some(v) = self.heap.lookup(id, "soundTransform") {
            return v;
        }
        // Reflect the global SoundMixer transform — a fresh copy each read
        // (an unassigned object's transform follows later mixer changes,
        // corpus soundmixer_soundtransform).
        match self.sound_mixer_transform_get() {
            Value::Object(tid) => Value::Object(self.soundtransform_copy_quantized(tid)),
            other => other,
        }
    }

    /// `obj.soundTransform = st` — stores a quantized copy (the object
    /// identity of the assigned transform is not preserved).
    pub fn display_sound_transform_set(&mut self, id: ObjId, value: &Value) {
        let stored = match value {
            Value::Object(tid) => Value::Object(self.soundtransform_copy_quantized(*tid)),
            other => other.clone(),
        };
        self.heap.set_prop(id, Rc::from("soundTransform"), stored);
    }
}
