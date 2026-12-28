//! `util/ProjectIO.as` 的 Rust 移植（本地 `.sb2`/`.sprite2` ZIP 读写部分）。
//!
//! 原版还包含上传/下载服务器资源的异步逻辑；本 crate 聚焦可离线运行的
//! `encodeProjectAsZipFile` / `decodeProjectFromZipFile` / 精灵 ZIP 编解码，
//! 文件命名与资源索引规则与原版一致（`0.png`、`1.svg`、`0.wav`，
//! `project.json` 内的 `baseLayerID`/`soundID` 指向这些索引）。

use crate::blocks::BlockIO;
use crate::interpreter::Interpreter;
use crate::json::Json;
use crate::obj_reader::ObjReader;
use crate::old_project_reader::OldProjectReader;
use crate::scratch::obj::{ObjRef, ScratchObj};
use crate::scratch::ScratchCostume;
use crate::utils::{md5, png, zip::ZipIO};

#[derive(Clone, Debug)]
pub struct LoadedProject {
    pub stage: ObjRef,
    pub sprites: Vec<ObjRef>,
    pub watchers: Vec<crate::watchers::Watcher>,
}

pub struct ProjectIO {
    /// 与 AS3 `this.images` 对应的资源表：`(md5, bytes)`，下标即 ZIP 内文件编号。
    pub images: Vec<(String, Option<Vec<u8>>)>,
    /// 与 AS3 `this.sounds` 对应的资源表。
    pub sounds: Vec<(String, Option<Vec<u8>>)>,
}

impl Default for ProjectIO {
    fn default() -> Self {
        Self::new()
    }
}

impl ProjectIO {
    pub fn new() -> Self {
        Self {
            images: Vec::new(),
            sounds: Vec::new(),
        }
    }

    // ---------- 编码 ----------

    /// 对应 `encodeProjectAsZipFile`：同步 `interp.info`、保存画笔层、打包项目。
    pub fn encode_project(&mut self, interp: &mut Interpreter) -> Vec<u8> {
        let stage = interp.stage.clone();
        {
            let mut st = stage.borrow_mut();
            if let Some(sd) = st.stage.as_mut() {
                sd.info = interp.info.clone();
            }
        }
        // savePenLayer：总是编码 480x360 画笔层，并写入 penLayerMD5。
        let pen_png = {
            let st = stage.borrow();
            match st.stage.as_ref() {
                Some(sd) => png::encode_png(&sd.pen_layer),
                None => png::encode_png(&crate::flash::BitmapData::new(480, 360)),
            }
        };
        let pen_md5 = format!("{}.png", md5::hash_binary(&pen_png));
        {
            let mut st = stage.borrow_mut();
            if let Some(sd) = st.stage.as_mut() {
                sd.pen_layer_md5 = Some(pen_md5.clone());
            }
        }
        self.images.clear();
        self.sounds.clear();
        let mut image_map = Vec::<(String, usize)>::new();
        let mut sound_map = Vec::<(String, usize)>::new();
        // recordImagesAndSounds 中先 recordImage(penLayerPNG, penLayerMD5)
        self.record_image(&pen_png, &pen_md5, &mut image_map);

        let mut objects: Vec<ObjRef> = interp
            .obj_list
            .iter()
            .filter(|o| !o.borrow().is_clone)
            .cloned()
            .collect();
        objects.push(stage.clone());
        self.record_images_and_sounds(&objects, &mut image_map, &mut sound_map);

        // 构造 project.json
        let mut json = self.stage_json(&stage);
        let mut children: Vec<Json> = interp
            .obj_list
            .iter()
            .filter(|o| !o.borrow().is_clone)
            .map(|s| self.sprite_json(s))
            .collect();
        // 原版 ScratchStage.writeJSON 把 Watcher 也写入 children（无 objName）。
        for w in &interp.watchers {
            children.push(w.write_json());
        }
        json.set("children", Json::Array(children));

        let zip_bytes = self.write_zip("project.json", &json);

        // clearPenLayer（只清 penLayerPNG/MD5）
        if let Some(sd) = stage.borrow_mut().stage.as_mut() {
            sd.pen_layer_md5 = None;
        }
        zip_bytes
    }

    /// 对应 `encodeSpriteAsZipFile`。
    pub fn encode_sprite_as_zip_file(&mut self, sprite: &ObjRef) -> Vec<u8> {
        self.images.clear();
        self.sounds.clear();
        let mut image_map = Vec::new();
        let mut sound_map = Vec::new();
        self.record_images_and_sounds(&[sprite.clone()], &mut image_map, &mut sound_map);
        let json = self.sprite_json(sprite);
        self.write_zip("sprite.json", &json)
    }

    fn write_zip(&self, json_name: &str, json: &Json) -> Vec<u8> {
        let mut zip = ZipIO::new();
        zip.start_write();
        zip.write(json_name, json.stringify().as_bytes(), true);
        for (i, (_, data)) in self.images.iter().enumerate() {
            if let Some(d) = data {
                let ext = ScratchCostume::file_extension(d);
                zip.write(&format!("{}{}", i, ext), d, false);
            }
        }
        for (i, (_, data)) in self.sounds.iter().enumerate() {
            if let Some(d) = data {
                let ext = if crate::scratch::ScratchSound::is_wav(d) {
                    ".wav"
                } else {
                    ".mp3"
                };
                zip.write(&format!("{}{}", i, ext), d, false);
            }
        }
        zip.end_write()
    }

    fn record_images_and_sounds(
        &mut self,
        objects: &[ObjRef],
        image_map: &mut Vec<(String, usize)>,
        sound_map: &mut Vec<(String, usize)>,
    ) {
        for obj in objects {
            let mut ob = obj.borrow_mut();
            for c in &mut ob.costumes {
                c.prepare_to_save();
                let data = c.base_layer_data.clone().unwrap_or_default();
                let key = c
                    .base_layer_md5
                    .clone()
                    .unwrap_or_else(|| format!("{}{}", md5::hash_binary(&data), ScratchCostume::file_extension(&data)));
                c.base_layer_md5 = Some(key.clone());
                c.base_layer_id = self.record_image(&data, &key, image_map) as i32;
                if c.text_layer_bitmap.is_some() {
                    let tdata = c.text_layer_data.clone().unwrap_or_default();
                    let tkey = c.text_layer_md5.clone().unwrap_or_else(|| {
                        format!(
                            "{}{}",
                            md5::hash_binary(&tdata),
                            ScratchCostume::file_extension(&tdata)
                        )
                    });
                    c.text_layer_md5 = Some(tkey.clone());
                    c.text_layer_id = self.record_image(&tdata, &tkey, image_map) as i32;
                }
            }
            for s in &mut ob.sounds {
                s.prepare_to_save();
                let data = s.sound_data.clone().unwrap_or_default();
                let key = s.md5.clone().unwrap_or_else(|| {
                    let ext = if s.format == "mp3" { ".mp3" } else { ".wav" };
                    format!("{}{}", md5::hash_binary(&data), ext)
                });
                s.md5 = Some(key.clone());
                s.sound_id = self.record_sound(&data, &key, sound_map) as i32;
            }
        }
    }

    fn record_image(&mut self, data: &[u8], md5_key: &str, map: &mut Vec<(String, usize)>) -> usize {
        if let Some((_, idx)) = map.iter().find(|(k, _)| k == md5_key) {
            return *idx;
        }
        let idx = self.images.len();
        self.images.push((md5_key.to_string(), Some(data.to_vec())));
        map.push((md5_key.to_string(), idx));
        idx
    }

    fn record_sound(&mut self, data: &[u8], md5_key: &str, map: &mut Vec<(String, usize)>) -> usize {
        if let Some((_, idx)) = map.iter().find(|(k, _)| k == md5_key) {
            return *idx;
        }
        let idx = self.sounds.len();
        self.sounds.push((md5_key.to_string(), Some(data.to_vec())));
        map.push((md5_key.to_string(), idx));
        idx
    }

    fn stage_json(&self, stage: &ObjRef) -> Json {
        let st = stage.borrow();
        let mut j = st.write_json();
        if let Some(sd) = st.stage.as_ref() {
            j.set(
                "penLayerMD5",
                sd.pen_layer_md5
                    .clone()
                    .map(Json::String)
                    .unwrap_or(Json::Null),
            );
            j.set("tempoBPM", Json::Number(sd.tempo_bpm));
            j.set("info", sd.info.clone());
        }
        j
    }

    fn sprite_json(&self, sprite: &ObjRef) -> Json {
        let sp = sprite.borrow();
        let mut j = sp.write_json();
        if let Some(sd) = sp.sprite.as_ref() {
            j.set("scratchX", Json::Number(sd.scratch_x));
            j.set("scratchY", Json::Number(sd.scratch_y));
            j.set("scale", Json::Number(sd.scale_x));
            j.set("direction", Json::Number(sd.direction));
            j.set("rotationStyle", Json::String(sd.rotation_style.clone()));
            j.set("isDraggable", Json::Bool(sd.is_draggable));
            j.set("indexInLibrary", Json::Number(sd.index_in_library as f64));
            j.set("visible", Json::Bool(sp.visible));
            j.set("spriteInfo", sd.sprite_info.clone());
        }
        j
    }

    // ---------- 解码 ----------

    fn read_zip_assets(&mut self, data: &[u8]) -> Option<Json> {
        self.images.clear();
        self.sounds.clear();
        let mut zip = ZipIO::new();
        let files = zip.read(data).ok()?;
        let mut json_data: Option<Vec<u8>> = None;
        for (name, contents) in files {
            if name.contains("__MACOSX") {
                continue;
            }
            let lower = name.to_ascii_lowercase();
            let idx = integer_name(&name);
            if lower.ends_with(".gif") || lower.ends_with(".jpg") || lower.ends_with(".png") || lower.ends_with(".svg") {
                if self.images.len() <= idx {
                    self.images.resize(idx + 1, (String::new(), None));
                }
                self.images[idx].1 = Some(contents);
            } else if lower.ends_with(".wav") || lower.ends_with(".mp3") {
                if self.sounds.len() <= idx {
                    self.sounds.resize(idx + 1, (String::new(), None));
                }
                self.sounds[idx].1 = Some(contents);
            } else if lower.ends_with(".json") {
                json_data = Some(contents);
            }
        }
        let bytes = json_data?;
        let text = String::from_utf8_lossy(&bytes).to_string();
        Json::parse(&text).ok()
    }

    /// 对应 `decodeProjectFromZipFile`（返回舞台 + 精灵列表，失去的 children 关系由本结构承载）。
    pub fn decode_project(&mut self, data: &[u8]) -> Option<LoadedProject> {
        let json = self.read_zip_assets(data)?;
        if json.get("children").is_none() {
            return None;
        }
        let stage = ScratchObj::new_stage();
        {
            let mut st = stage.borrow_mut();
            st.read_json_base(&json);
            if let Some(sd) = st.stage.as_mut() {
                sd.info = json.get("info").cloned().unwrap_or_else(Json::object);
                sd.tempo_bpm = json.get_f64("tempoBPM").unwrap_or(60.0);
                sd.pen_layer_md5 = json.get_str("penLayerMD5");
            }
            st.instantiate_from_json(&json);
        }
        // 画笔层：原版 `proj.penLayerPNG = this.images[0]`；这里进一步解码回 penLayer 位图。
        let pen_data = self
            .images
            .get(0)
            .and_then(|(_, d)| d.clone());
        if stage.borrow().stage.as_ref().and_then(|s| s.pen_layer_md5.as_ref()).is_some() {
            if let Some(bytes) = pen_data {
                if let Ok(bmp) = png::decode_png(&bytes) {
                    if let Some(sd) = stage.borrow_mut().stage.as_mut() {
                        if bmp.width == 480 && bmp.height == 360 {
                            sd.pen_layer = bmp;
                        }
                    }
                }
            }
        }
        let mut sprites = Vec::new();
        let mut child_jsons: Vec<&Json> = Vec::new();
        if let Some(children) = json.get_array("children") {
            for child in children {
                child_jsons.push(child);
                if child.get("objName").is_none() {
                    continue;
                }
                let sprite = self.sprite_from_json(child);
                sprites.push(sprite);
            }
        }
        // 原版 ScratchStage.readJSON：children 中带 sliderMin 且 target 能解析为
        // 舞台/既有精灵的对象被重建为 Watcher；否则忽略。
        let mut object_names: Vec<String> = sprites
            .iter()
            .map(|s| s.borrow().obj_name.clone())
            .collect();
        object_names.push(stage.borrow().obj_name.clone());
        object_names.push("Stage".to_string());
        let stage_name = stage.borrow().obj_name.clone();
        let mut watchers = Vec::new();
        for child in child_jsons {
            if child.get("objName").is_some() || child.get("sliderMin").is_none() {
                continue;
            }
            let Some(target_name) = child.get_str("target") else {
                continue;
            };
            if !object_names.iter().any(|n| n == &target_name) {
                continue;
            }
            let target_is_stage = target_name == stage_name || target_name == "Stage";
            watchers.push(crate::watchers::Watcher::read_json(child, target_is_stage));
        }
        let mut all = sprites.clone();
        all.push(stage.clone());
        self.install_images_and_sounds(&all);
        Some(LoadedProject {
            stage,
            sprites,
            watchers,
        })
    }

    /// 对应 `decodeSpriteFromZipFile`。
    pub fn decode_sprite(&mut self, data: &[u8]) -> Option<ObjRef> {
        let json = self.read_zip_assets(data)?;
        if json.get("direction").is_none() {
            return None;
        }
        let sprite = self.sprite_from_json(&json);
        self.install_images_and_sounds(&[sprite.clone()]);
        Some(sprite)
    }

    /// 对应原版 `ScratchRuntime.installProjectFromData` 的分派：
    /// 以 `ScratchV` 开头走旧版 `.sb`（`ObjReader` + `OldProjectReader`），
    /// 否则按 `.sb2`/`.sprite2` ZIP 解析。
    pub fn decode_project_from_data(&mut self, data: &[u8]) -> Option<LoadedProject> {
        if data.len() >= 8 && &data[..8] == b"ScratchV" {
            decode_old_project_from_data(data)
        } else {
            self.decode_project(data)
        }
    }

    /// 原版便捷入口：解析项目并直接安装进解释器。
    pub fn decode_project_into_interpreter(
        &mut self,
        data: &[u8],
        interp: &mut Interpreter,
    ) -> bool {
        let Some(loaded) = self.decode_project_from_data(data) else {
            return false;
        };
        interp.install_loaded_project(loaded);
        true
    }

    fn sprite_from_json(&self, json: &Json) -> ObjRef {
        let name = json.get_str("objName").unwrap_or_default();
        let sprite = ScratchObj::new_sprite(&name);
        {
            let mut sp = sprite.borrow_mut();
            sp.read_json_base(json);
            if json.get_bool("visible").is_none() {
                sp.visible = true;
            } else {
                sp.visible = json.get_bool("visible").unwrap_or(true);
            }
            sp.instantiate_from_json(json);
            if let Some(sd) = sp.sprite.as_mut() {
                let scratch_x = json.get_f64("scratchX").unwrap_or(0.0);
                let scratch_y = json.get_f64("scratchY").unwrap_or(0.0);
                let scale = json.get_f64("scale").unwrap_or(1.0);
                sd.scale_x = scale;
                sd.scale_y = scale;
                sd.rotation_style = json
                    .get_str("rotationStyle")
                    .unwrap_or_else(|| "normal".to_string());
                sd.is_draggable = json.get_bool("isDraggable").unwrap_or(false);
                sd.index_in_library = json.get_f64("indexInLibrary").unwrap_or(0.0) as i32;
                sd.sprite_info = json.get("spriteInfo").cloned().unwrap_or_else(Json::object);
                let direction = json.get_f64("direction").unwrap_or(90.0);
                sd.set_direction(direction);
                sd.set_scratch_xy(scratch_x, scratch_y);
            }
        }
        sprite
    }

    fn install_images_and_sounds(&self, objects: &[ObjRef]) {
        for obj in objects {
            let mut ob = obj.borrow_mut();
            for c in &mut ob.costumes {
                if c.base_layer_id >= 0 {
                    if let Some((_, Some(data))) = self.images.get(c.base_layer_id as usize) {
                        c.base_layer_data = Some(data.clone());
                    }
                }
                if c.text_layer_id >= 0 {
                    if let Some((_, Some(data))) = self.images.get(c.text_layer_id as usize) {
                        c.text_layer_data = Some(data.clone());
                    }
                }
                c.decode_base_layer();
            }
            for s in &mut ob.sounds {
                if s.sound_id >= 0 {
                    if let Some((_, Some(data))) = self.sounds.get(s.sound_id as usize) {
                        s.sound_data = Some(data.clone());
                    }
                }
            }
        }
    }
}

/// 从 ZIP 内文件名提取图像/声音索引（`integerName`）。
fn integer_name(path: &str) -> usize {
    let base = path.rsplit('/').next().unwrap_or(path);
    let stem = match base.rfind('.') {
        Some(i) => &base[..i],
        None => base,
    };
    let digits: String = stem.chars().take_while(|c| c.is_ascii_digit()).collect();
    digits.parse::<usize>().unwrap_or(0)
}

impl Interpreter {
    /// 对应 `ScratchRuntime.installProject`：安装舞台与精灵。
    pub fn install_loaded_project(&mut self, loaded: LoadedProject) {
        self.threads.clear();
        self.active_idx = None;
        self.stage = loaded.stage;
        self.obj_list = loaded.sprites;
        self.watchers = loaded.watchers;
        self.info = self
            .stage
            .borrow()
            .stage
            .as_ref()
            .map(|s| s.info.clone())
            .unwrap_or_else(Json::object);
        self.clone_count = 0;
    }

    /// 对应 `ScratchRuntime.installEmptyProject()`。
    pub fn install_empty_project(&mut self) {
        let stage = ScratchObj::new_stage();
        self.install_loaded_project(LoadedProject {
            stage,
            sprites: Vec::new(),
            watchers: Vec::new(),
        });
    }

    /// 对应 `ScratchRuntime.installNewProject()`：新建舞台 + 默认 `Sprite1`（猫造型）。
    pub fn install_new_project(&mut self) {
        let stage = ScratchObj::new_stage();
        let sprite = ScratchObj::new_sprite("Sprite1");
        sprite.borrow_mut().set_cat_costumes();
        self.install_loaded_project(LoadedProject {
            stage,
            sprites: vec![sprite],
            watchers: Vec::new(),
        });
    }

    /// 便捷编码：`ProjectIO::new().encode_project(self)`。
    pub fn encode_project_as_zip(&mut self) -> Vec<u8> {
        ProjectIO::new().encode_project(self)
    }

    /// 便捷解码：解析 `.sb2` 并安装到当前解释器。
    pub fn decode_project_from_zip(&mut self, data: &[u8]) -> bool {
        ProjectIO::new().decode_project_into_interpreter(data, self)
    }

    /// 对应 `ScratchRuntime.installProjectFromData`：自动识别旧版 `.sb` 与 `.sb2` ZIP。
    pub fn install_project_from_data(&mut self, data: &[u8]) -> bool {
        ProjectIO::new().decode_project_into_interpreter(data, self)
    }

    /// [`Self::install_project_from_data`] 的别名（便于从 `.sb` 调用）。
    pub fn decode_project_from_data(&mut self, data: &[u8]) -> bool {
        self.install_project_from_data(data)
    }
}

/// 解析旧版 `.sb` 数据为 `LoadedProject`；info 会写入舞台 `StageData.info`
/// 并按原版 `delete info.thumbnail` 移除缩略图字段。
pub fn decode_old_project_from_data(data: &[u8]) -> Option<LoadedProject> {
    let mut reader = ObjReader::new(data);
    let mut info = reader.read_info().ok()?;
    if let Json::Object(items) = &mut info {
        items.retain(|(k, _)| k != "thumbnail");
    }
    let loaded = {
        let table = reader.read_obj_table().ok()?;
        OldProjectReader::extract_project(table)?
    };
    // 对应 `decodeImagesAndInstall` -> `ProjectIO.decodeAllImages`：
    // 旧 ImageMedia 的 baseLayerData（PNG/SVG 字节）在此解析为位图或 SVG 根。
    let mut objects = loaded.sprites.clone();
    objects.push(loaded.stage.clone());
    for obj in objects {
        let mut ob = obj.borrow_mut();
        for c in &mut ob.costumes {
            if c.base_layer_data.is_some() {
                c.decode_base_layer();
            }
            if let Some(old) = c.old_composite.clone() {
                // 原版 generateOrFindComposite 会在 baseLayerBitmap 上叠加文字层；
                // 旧格式若存在 oldComposite，则保留其作为显示位图回退。
                if c.bitmap.is_none() {
                    c.bitmap = Some(old);
                }
            }
        }
    }
    if let Some(sd) = loaded.stage.borrow_mut().stage.as_mut() {
        sd.info = info;
    }
    Some(loaded)
}

/// 兼容 AS3 名称的辅助函数：`BlockIO` 栈序列化。
pub fn stack_to_string(block: Option<&crate::blocks::BlockRef>) -> String {
    BlockIO::stack_to_string(block)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::blocks::BlockIO;
    use crate::flash::BitmapData;
    use crate::json::Json;
    use crate::scratch::sound::ScratchSound;
    use crate::scratch::Variable;
    use crate::value::Value;

    fn parse_stack(json: &str) -> crate::blocks::BlockRef {
        let j = Json::parse(json).unwrap();
        BlockIO::array_to_stack(j.as_array().unwrap(), false).unwrap()
    }

    #[test]
    fn sb2_roundtrip_project_and_sprite() {
        let mut interp = Interpreter::new();
        let stage = interp.stage.clone();
        {
            let mut st = stage.borrow_mut();
            st.variables.push(Variable::new("global", Value::String("hi".into())));
            let l = st.lookup_or_create_own_list("items");
            l.borrow_mut().contents = vec![Value::String("a".into()), Value::Number(2.0)];
            l.borrow_mut().visible = true;
            let mut bmp = BitmapData::new(8, 6);
            for p in &mut bmp.pixels { *p = 0xFFFF0000; }
            st.costumes.push(ScratchCostume::new_bitmap("scene2", bmp, 4.0, 3.0));
            if let Some(sd) = st.stage.as_mut() {
                sd.tempo_bpm = 120.0;
                let mut info = Json::object();
                info.set("saved", Json::Number(1.0));
                sd.info = info;
            }
        }
        interp.info = stage.borrow().stage.as_ref().unwrap().info.clone();

        let sprite = ScratchObj::new_sprite("Cat");
        {
            let mut sp = sprite.borrow_mut();
            sp.variables.push(Variable::new("local", Value::Number(3.0)));
            let mut bmp = BitmapData::new(10, 12);
            for p in &mut bmp.pixels { *p = 0xFF00FF00; }
            sp.costumes[0] = ScratchCostume::new_bitmap("costume1", bmp, 5.0, 6.0);
            sp.sounds = vec![ScratchSound::new("pop", Some(crate::scratch::obj::default_pop_wav()))];
            sp.scripts.push(parse_stack(r#"[["whenGreenFlag"],["forward:",10]]"#));
            sp.scripts.push(parse_stack(
                r#"[["whenGreenFlag"],["doRepeat",3,[["turnRight:",15]]],["say:", "hello"]]"#,
            ));
            let sd = sp.sprite.as_mut().unwrap();
            sd.scratch_x = 42.5;
            sd.scratch_y = -17.25;
            sd.scale_x = 1.5;
            sd.scale_y = 1.5;
            sd.set_direction(180.0);
            sp.visible = false;
        }
        interp.obj_list.push(sprite.clone());

        let mut io = ProjectIO::new();
        let zip = io.encode_project(&mut interp);
        assert_eq!(&zip[0..2], b"PK");
        assert!(io.images.len() >= 3, "pen layer + two costumes");
        assert_eq!(io.sounds.len(), 1);

        let mut io2 = ProjectIO::new();
        let loaded = io2.decode_project(&zip).expect("decode project");
        {
            let st = loaded.stage.borrow();
            assert_eq!(st.obj_name, "Stage");
            let v = st.own_var("global").unwrap();
            assert_eq!(v.value.to_string_value(), "hi");
            let l = st.own_list("items").unwrap();
            assert_eq!(l.borrow().contents.len(), 2);
            assert_eq!(l.borrow().contents[0].to_string_value(), "a");
            assert_eq!(st.costumes.len(), 2);
            assert_eq!(st.costumes[0].costume_name, "scene1");
            assert_eq!(st.costumes[1].costume_name, "scene2");
            assert_eq!(st.costumes[1].rotation_center_x, 4.0);
            assert!(st.costumes[1].bitmap.is_some());
            assert_eq!(st.stage.as_ref().unwrap().tempo_bpm, 120.0);
            assert_eq!(st.stage.as_ref().unwrap().info.get_f64("saved"), Some(1.0));
        }
        assert_eq!(loaded.sprites.len(), 1);
        {
            let sp = loaded.sprites[0].borrow();
            assert_eq!(sp.obj_name, "Cat");
            assert!(!sp.visible);
            assert_eq!(sp.scripts.len(), 2);
            assert_eq!(sp.scripts[0].borrow().op, "whenGreenFlag");
            assert_eq!(sp.scripts[1].borrow().op, "whenGreenFlag");
            assert_eq!(
                sp.scripts[1].borrow().next_block.as_ref().unwrap().borrow().op,
                "doRepeat"
            );
            assert_eq!(sp.own_var("local").unwrap().value.to_number(), 3.0);
            assert_eq!(sp.sounds.len(), 1);
            assert_eq!(sp.sounds[0].sound_name, "pop");
            assert!(sp.sounds[0].sound_data.is_some());
            let sd = sp.sprite.as_ref().unwrap();
            assert_eq!(sd.scratch_x, 42.5);
            assert_eq!(sd.scratch_y, -17.25);
            assert_eq!(sd.scale_x, 1.5);
            assert_eq!(sd.direction, 180.0);
            assert!(sd.rotation_style == "normal");
        }
        // BlockIO stack roundtrip
        let arr = BlockIO::stack_to_array(Some(&loaded.sprites[0].borrow().scripts[0])).unwrap();
        assert_eq!(arr.as_array().unwrap().len(), 2);

        // Sprite zip roundtrip
        let mut io3 = ProjectIO::new();
        let szip = io3.encode_sprite_as_zip_file(&sprite);
        let mut io4 = ProjectIO::new();
        let dec = io4.decode_sprite(&szip).expect("decode sprite");
        assert_eq!(dec.borrow().obj_name, "Cat");
        assert_eq!(dec.borrow().scripts.len(), 2);
        assert!(dec.borrow().sprite.is_some());
        assert!(dec.borrow().costumes[0].bitmap.is_some());
    }

    #[test]
    fn sb2_roundtrip_watchers_var_and_reporter() {
        let mut interp = Interpreter::new();
        let stage = interp.stage.clone();
        interp.set_var(&stage, "score", Value::Number(7.0));
        let mut var_w = crate::watchers::Watcher::new();
        var_w.init_for_var("Stage", "score", true);
        var_w.set_slider_min_max(0.0, 50.0, 7.0);
        var_w.set_mode(crate::watchers::SLIDER_MODE);
        var_w.x = 10.0;
        var_w.y = 20.0;
        interp.watchers.push(var_w);
        let mut timer_w = crate::watchers::Watcher::new();
        timer_w.init_watcher(Some("Stage".into()), "timer", None, 123456, "timer");
        timer_w.set_mode(crate::watchers::LARGE_MODE);
        timer_w.visible = false;
        interp.watchers.push(timer_w);

        let zip = interp.encode_project_as_zip();
        let mut fresh = Interpreter::new();
        assert!(fresh.decode_project_from_zip(&zip));
        assert_eq!(fresh.watchers.len(), 2);
        let vw = &fresh.watchers[0];
        assert_eq!(vw.cmd, "getVar:");
        assert_eq!(vw.param.as_deref(), Some("score"));
        assert_eq!(vw.target_name.as_deref(), Some("Stage"));
        assert_eq!(vw.label, "score");
        assert_eq!(vw.readout.get_color(), crate::specs::VARIABLE_COLOR);
        assert_eq!(vw.mode, crate::watchers::SLIDER_MODE);
        assert_eq!((vw.slider_min, vw.slider_max), (0.0, 50.0));
        assert!(vw.is_discrete);
        assert_eq!((vw.x, vw.y), (10.0, 20.0));
        let tw = &fresh.watchers[1];
        assert_eq!(tw.cmd, "timer");
        assert_eq!(tw.param, None);
        assert_eq!(tw.label, "timer");
        assert_eq!(tw.readout.get_color(), 123456);
        assert_eq!(tw.mode, crate::watchers::LARGE_MODE);
        assert!(!tw.visible);
        fresh.step_runtime();
        assert_eq!(fresh.watchers[0].readout.contents, "7");
        assert_eq!(fresh.watchers[1].readout.contents, ""); // visible=false 不 step
    }

    #[test]
    fn decode_project_into_interpreter_installs_objects() {
        let mut interp = Interpreter::new();
        let sprite = ScratchObj::new_sprite("Dog");
        interp.obj_list.push(sprite);
        let zip = interp.encode_project_as_zip();
        let mut fresh = Interpreter::new();
        assert!(fresh.decode_project_from_zip(&zip));
        assert_eq!(fresh.stage.borrow().obj_name, "Stage");
        assert_eq!(fresh.obj_list.len(), 1);
        assert_eq!(fresh.obj_list[0].borrow().obj_name, "Dog");
        assert!(fresh.obj_named("Dog").is_some());
    }
}
