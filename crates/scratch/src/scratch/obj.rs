//! `ScratchObj.as` / `ScratchSprite.as` / `ScratchStage.as` 的状态模型与几何/媒体方法。

use crate::blocks::{BlockIO, BlockRef};
use crate::flash::{BitmapData, Rectangle};
use crate::json::Json;
use crate::scratch::costume::ScratchCostume;
use crate::scratch::sound::ScratchSound;
use crate::specs;
use crate::utils::Color;
use crate::value::Value;
use std::cell::RefCell;
use std::rc::Rc;

pub type ObjRef = Rc<RefCell<ScratchObj>>;
pub type ListRef = Rc<RefCell<ListData>>;

pub const STAGE_W: f64 = 480.0;
pub const STAGE_H: f64 = 360.0;

#[derive(Clone, Debug)]
pub struct Variable {
    pub name: String,
    pub value: Value,
    pub watcher: Option<u64>,
    pub is_persistent: bool,
}

impl Variable {
    pub fn new(name: &str, value: Value) -> Self {
        Self {
            name: name.to_string(),
            value,
            watcher: None,
            is_persistent: false,
        }
    }
    pub fn write_json(&self) -> Json {
        let mut o = Json::object();
        o.set("name", Json::String(self.name.clone()));
        o.set("value", Json::from(&self.value));
        o.set("isPersistent", Json::Bool(self.is_persistent));
        o
    }
}

#[derive(Clone, Debug)]
pub struct ListData {
    pub list_name: String,
    pub contents: Vec<Value>,
    pub visible: bool,
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
    pub is_persistent: bool,
    /// 原版 ListWatcher.target 的 objName（读取 JSON 后解析为对象引用由 Runtime 维护）。
    pub target_name: Option<String>,
    pub watcher_id: Option<u64>,
}

impl ListData {
    pub fn new(name: &str, contents: Vec<Value>) -> Self {
        Self {
            list_name: name.to_string(),
            contents,
            visible: false,
            x: 0.0,
            y: 0.0,
            width: 100.0,
            height: 0.0,
            is_persistent: false,
            target_name: None,
            watcher_id: None,
        }
    }

    pub fn read_json(&mut self, j: &Json) {
        self.list_name = j.get_str("listName").unwrap_or_default();
        self.contents = j
            .get_array("contents")
            .map(|a| a.iter().map(Value::from).collect())
            .unwrap_or_default();
        self.visible = j.get_bool("visible").unwrap_or(false);
        self.x = j.get_f64("x").unwrap_or(0.0);
        self.y = j.get_f64("y").unwrap_or(0.0);
        self.width = j.get_f64("width").unwrap_or(100.0);
        self.height = j.get_f64("height").unwrap_or(0.0);
        self.is_persistent = j.get_bool("isPersistent").unwrap_or(false);
        self.target_name = j.get_str("target");
    }

    pub fn write_json(&self) -> Json {
        let mut o = Json::object();
        o.set("listName", Json::String(self.list_name.clone()));
        o.set(
            "contents",
            Json::Array(self.contents.iter().map(Json::from).collect()),
        );
        o.set("visible", Json::Bool(self.visible));
        o.set("x", Json::Number(self.x));
        o.set("y", Json::Number(self.y));
        o.set("width", Json::Number(self.width));
        o.set("height", Json::Number(self.height));
        o.set("isPersistent", Json::Bool(self.is_persistent));
        if let Some(t) = &self.target_name {
            o.set("target", Json::String(t.clone()));
        }
        o
    }
}

#[derive(Clone, Debug, Default)]
pub struct FilterPack {
    pub color: f64,
    pub fisheye: f64,
    pub whirl: f64,
    pub pixelate: f64,
    pub mosaic: f64,
    pub brightness: f64,
    pub ghost: f64,
}

impl FilterPack {
    pub fn reset_all(&mut self) {
        *self = Self::default();
    }
    pub fn get(&self, name: &str) -> f64 {
        match name {
            "color" => self.color,
            "fisheye" => self.fisheye,
            "whirl" => self.whirl,
            "pixelate" => self.pixelate,
            "mosaic" => self.mosaic,
            "brightness" => self.brightness,
            "ghost" => self.ghost,
            _ => 0.0,
        }
    }
    pub fn set(&mut self, name: &str, mut value: f64) {
        if value.is_nan() {
            return;
        }
        match name {
            "brightness" => value = value.clamp(-100.0, 100.0),
            "color" => value %= 200.0,
            "ghost" => value = value.clamp(0.0, 100.0),
            _ => {}
        }
        match name {
            "color" => self.color = value,
            "fisheye" => self.fisheye = value,
            "whirl" => self.whirl = value,
            "pixelate" => self.pixelate = value,
            "mosaic" => self.mosaic = value,
            "brightness" => self.brightness = value,
            "ghost" => self.ghost = value,
            _ => {}
        }
    }
}

#[derive(Clone, Debug)]
pub struct Bubble {
    pub text: String,
    pub kind: String,
    pub ask: bool,
}

#[derive(Clone, Debug)]
pub struct SpriteData {
    pub scratch_x: f64,
    pub scratch_y: f64,
    pub direction: f64,
    pub rotation_style: String,
    pub is_draggable: bool,
    pub index_in_library: i32,
    pub bubble: Option<Bubble>,
    pub pen_is_down: bool,
    pub pen_width: f64,
    pub pen_hue: f64,
    pub pen_shade: f64,
    pub pen_color_cache: i32,
    pub scale_x: f64,
    pub scale_y: f64,
    pub rotation: f64,
    pub local_motion_amount: i32,
    pub local_motion_direction: i32,
    pub local_frame_num: i32,
    pub sprite_info: Json,
}

impl Default for SpriteData {
    fn default() -> Self {
        Self {
            scratch_x: 0.0,
            scratch_y: 0.0,
            direction: 90.0,
            rotation_style: "normal".to_string(),
            is_draggable: false,
            index_in_library: 0,
            bubble: None,
            pen_is_down: false,
            pen_width: 1.0,
            pen_hue: 120.0,
            pen_shade: 50.0,
            pen_color_cache: 255,
            scale_x: 1.0,
            scale_y: 1.0,
            rotation: 0.0,
            local_motion_amount: -2,
            local_motion_direction: -2,
            local_frame_num: 0,
            sprite_info: Json::object(),
        }
    }
}

#[derive(Clone, Debug)]
pub struct StageData {
    pub info: Json,
    pub tempo_bpm: f64,
    pub pen_activity: bool,
    /// 480x360 透明 ARGB 画笔层。
    pub pen_layer: BitmapData,
    /// 用户保存时写入的 penLayerMD5（原版 `ScratchStage.penLayerMD5`）。
    pub pen_layer_md5: Option<String>,
    pub x_scroll: f64,
    pub y_scroll: f64,
    pub video_state: String,
    pub video_transparency: f64,
}

impl Default for StageData {
    fn default() -> Self {
        Self {
            info: Json::object(),
            tempo_bpm: 60.0,
            pen_activity: false,
            pen_layer: BitmapData::new(STAGE_W as u32, STAGE_H as u32),
            pen_layer_md5: None,
            x_scroll: 0.0,
            y_scroll: 0.0,
            video_state: "off".to_string(),
            video_transparency: 0.5,
        }
    }
}

#[derive(Clone, Debug)]
pub struct ScratchObj {
    pub obj_name: String,
    pub is_stage: bool,
    pub variables: Vec<Variable>,
    pub lists: Vec<ListRef>,
    pub scripts: Vec<BlockRef>,
    pub sounds: Vec<ScratchSound>,
    pub costumes: Vec<ScratchCostume>,
    pub current_costume_index: f64,
    pub volume: f64,
    pub instrument: i32,
    pub filters: FilterPack,
    pub is_clone: bool,
    pub visible: bool,
    pub sprite: Option<SpriteData>,
    pub stage: Option<StageData>,
}

impl ScratchObj {
    pub fn new_stage() -> ObjRef {
        let mut stage_bmp = BitmapData::new(STAGE_W as u32, STAGE_H as u32);
        for p in &mut stage_bmp.pixels {
            *p = 0xFFFFFFFF;
        }
        let costumes = vec![ScratchCostume::new_bitmap("scene1", stage_bmp, 99999.0, 99999.0)];
        let sounds = vec![ScratchSound::new("pop", Some(default_pop_wav()))];
        Rc::new(RefCell::new(Self {
            obj_name: "Stage".to_string(),
            is_stage: true,
            variables: Vec::new(),
            lists: Vec::new(),
            scripts: Vec::new(),
            sounds,
            costumes,
            current_costume_index: 0.0,
            volume: 100.0,
            instrument: 1,
            filters: FilterPack::default(),
            is_clone: false,
            visible: true,
            sprite: None,
            stage: Some(StageData::default()),
        }))
    }

    pub fn new_sprite(name: &str) -> ObjRef {
        let mut bmp = BitmapData::new(4, 4);
        for p in &mut bmp.pixels {
            *p = 0xFF808080;
        }
        let costumes = vec![ScratchCostume::new_bitmap("costume1", bmp, 99999.0, 99999.0)];
        let sounds = vec![ScratchSound::new("pop", Some(default_pop_wav()))];
        Rc::new(RefCell::new(Self {
            obj_name: name.to_string(),
            is_stage: false,
            variables: Vec::new(),
            lists: Vec::new(),
            scripts: Vec::new(),
            sounds,
            costumes,
            current_costume_index: 0.0,
            volume: 100.0,
            instrument: 1,
            filters: FilterPack::default(),
            is_clone: false,
            visible: true,
            sprite: Some(SpriteData::default()),
            stage: None,
        }))
    }

    /// 对应 `ScratchSprite.setCatCostumes()`。
    ///
    /// 原版从资源类加载 `ScratchCat1`/`ScratchCat2` 两个 SVG 造型；本 crate
    /// 缺少对应 SVG 资源数据，因此用空 SVG 占位并保留造型名与默认 MD5，
    /// 使 `ScratchStage.isEmpty()` 对新建项目仍判定为"空"。
    pub fn set_cat_costumes(&mut self) {
        // 默认 Scratch Cat 两个 SVG 造型已复制到仓库 assets/scratch/ 并编译期嵌入。
        const CAT1_SVG: &[u8] =
            include_bytes!(concat!(env!("CARGO_MANIFEST_DIR"), "/../../assets/scratch/ScratchCat1.svg"));
        const CAT2_SVG: &[u8] =
            include_bytes!(concat!(env!("CARGO_MANIFEST_DIR"), "/../../assets/scratch/ScratchCat2.svg"));
        let mut c1 = ScratchCostume::new_svg("ScratchCat1", CAT1_SVG, 99999.0, 99999.0);
        c1.base_layer_md5 = Some("b82f959ab7fa28a70b06c8162b7fef83.svg".to_string());
        let mut c2 = ScratchCostume::new_svg("ScratchCat2", CAT2_SVG, 99999.0, 99999.0);
        c2.base_layer_md5 = Some("df0e59dcdea889efae55eb77902edc1c.svg".to_string());
        self.costumes = vec![c1, c2];
        self.current_costume_index = 0.0;
    }

    pub fn sprite(&self) -> Option<&SpriteData> {
        self.sprite.as_ref()
    }
    pub fn sprite_mut(&mut self) -> Option<&mut SpriteData> {
        self.sprite.as_mut()
    }
    pub fn is_sprite(&self) -> bool {
        self.sprite.is_some()
    }

    pub fn clear_caches(&mut self) {
        // 原版清空 listCache/procCache/varCache；Rust 端直接按名查找，无需缓存。
    }

    pub fn show_costume_named(&mut self, name: &str) {
        let idx = self.index_of_costume_named(name);
        if idx >= 0 {
            self.show_costume(idx as f64);
        }
    }

    pub fn index_of_costume_named(&self, name: &str) -> i32 {
        for (i, c) in self.costumes.iter().enumerate() {
            if c.costume_name == name {
                return i as i32;
            }
        }
        -1
    }

    pub fn show_costume(&mut self, index: f64) {
        if self.costumes.is_empty() {
            return;
        }
        let n = self.costumes.len() as f64;
        let mut i = index % n;
        if i < 0.0 {
            i += n;
        }
        self.current_costume_index = i;
    }

    pub fn current_costume(&self) -> Option<&ScratchCostume> {
        if self.costumes.is_empty() {
            return None;
        }
        let len = self.costumes.len();
        let idx = ((self.current_costume_index.round() as i64) % len as i64 + len as i64) as usize
            % len;
        self.costumes.get(idx)
    }

    pub fn current_costume_mut(&mut self) -> Option<&mut ScratchCostume> {
        if self.costumes.is_empty() {
            return None;
        }
        let len = self.costumes.len();
        let idx = ((self.current_costume_index.round() as i64) % len as i64 + len as i64) as usize
            % len;
        self.costumes.get_mut(idx)
    }

    pub fn costume_number(&self) -> i32 {
        // 原版 `costumeNumber`: return currentCostumeIndex + 1（未取整，这里按 AS3 f64 输出转数值）
        self.current_costume_index as i32 + 1
    }

    pub fn uninstrument_name(list: &[String], default: &str, candidate: &str) -> String {
        let base = if candidate.is_empty() { default } else { candidate };
        let lower: Vec<String> = list.iter().map(|s| s.to_lowercase()).collect();
        if !lower.contains(&base.to_lowercase()) {
            return base.to_string();
        }
        let stem = without_trailing_digits(&base.to_lowercase());
        let mut n = 2;
        while lower.contains(&format!("{}{}", stem, n)) {
            n += 1;
        }
        format!("{}{}", without_trailing_digits(base), n)
    }

    pub fn unused_costume_name(&self, candidate: &str) -> String {
        let names: Vec<String> = self.costumes.iter().map(|c| c.costume_name.clone()).collect();
        let default = if self.is_stage { "scene1" } else { "costume1" };
        Self::uninstrument_name(&names, default, candidate)
    }

    pub fn unused_sound_name(&self, candidate: &str) -> String {
        let names: Vec<String> = self.sounds.iter().map(|s| s.sound_name.clone()).collect();
        Self::uninstrument_name(&names, "sound", candidate)
    }

    pub fn find_sound(&self, key: &Value) -> Option<&ScratchSound> {
        if self.sounds.is_empty() {
            return None;
        }
        match key {
            Value::Number(_) => {
                let n = key.to_number();
                let len = self.sounds.len() as i32;
                let idx = ((n.round() as i32 - 1) % len + len) % len;
                self.sounds.get(idx as usize)
            }
            Value::String(s) => {
                if let Some(snd) = self.sounds.iter().find(|snd| snd.sound_name == *s) {
                    return Some(snd);
                }
                let n: f64 = s.trim().parse().ok()?;
                self.find_sound(&Value::Number(n))
            }
            _ => None,
        }
    }

    pub fn set_volume(&mut self, v: f64) {
        self.volume = v.clamp(0.0, 100.0);
    }

    pub fn set_instrument(&mut self, v: f64) {
        self.instrument = v.round().clamp(1.0, 128.0) as i32;
    }

    pub fn procedure_definitions(&self) -> Vec<BlockRef> {
        self.scripts
            .iter()
            .filter(|b| b.borrow().op == specs::PROCEDURE_DEF)
            .cloned()
            .collect()
    }

    pub fn lookup_procedure(&self, spec: &str) -> Option<BlockRef> {
        self.scripts
            .iter()
            .find(|b| {
                let b = b.borrow();
                b.op == specs::PROCEDURE_DEF && b.spec == spec
            })
            .cloned()
    }

    pub fn var_names(&self) -> Vec<String> {
        self.variables.iter().map(|v| v.name.clone()).collect()
    }

    pub fn owns_var(&self, name: &str) -> bool {
        self.variables.iter().any(|v| v.name == name)
    }

    pub fn own_var(&self, name: &str) -> Option<&Variable> {
        self.variables.iter().find(|v| v.name == name)
    }

    pub fn own_var_mut(&mut self, name: &str) -> Option<&mut Variable> {
        self.variables.iter_mut().find(|v| v.name == name)
    }

    pub fn lookup_or_create_own_var(&mut self, name: &str) -> &mut Variable {
        if let Some(pos) = self.variables.iter().position(|v| v.name == name) {
            return &mut self.variables[pos];
        }
        self.variables.push(Variable::new(name, Value::Number(0.0)));
        self.variables.last_mut().unwrap()
    }

    pub fn list_names(&self) -> Vec<String> {
        self.lists.iter().map(|l| l.borrow().list_name.clone()).collect()
    }

    pub fn owns_list(&self, name: &str) -> bool {
        self.lists.iter().any(|l| l.borrow().list_name == name)
    }

    pub fn own_list(&self, name: &str) -> Option<ListRef> {
        self.lists
            .iter()
            .find(|l| l.borrow().list_name == name)
            .cloned()
    }

    pub fn lookup_or_create_own_list(&mut self, name: &str) -> ListRef {
        if let Some(l) = self.own_list(name) {
            return l;
        }
        let l = Rc::new(RefCell::new(ListData::new(name, Vec::new())));
        self.lists.push(l.clone());
        l
    }
}

impl ScratchObj {
    /// 对应 `ScratchSprite.duplicate()` / `initFrom(source, forClone)`。
    ///
    /// 复制变量/列表/造型/音效/脚本与自身状态；`for_clone=true` 时脚本与音效
    /// 共享（AS3 直接赋值 `scripts = source.scripts; sounds = source.sounds`），
    /// 造型仍深度复制。`indexInLibrary` 置 100000。
    /// 保留原版怪癖：新建的列表副本 `visible = true`（AS3 把另一个未使用的
    /// `ListWatcher` 置为 `visible=false`，真正 push 的那个保持默认可见）。
    pub fn duplicate_sprite(&self, for_clone: bool) -> ObjRef {
        let mut variables = Vec::new();
        for v in &self.variables {
            let mut nv = Variable::new(&v.name, v.value.clone());
            nv.is_persistent = v.is_persistent;
            variables.push(nv);
        }
        let lists: Vec<ListRef> = self
            .lists
            .iter()
            .map(|l| {
                let ld = l.borrow();
                let mut nl = ListData::new(&ld.list_name, ld.contents.clone());
                nl.visible = true;
                nl.is_persistent = ld.is_persistent;
                nl.target_name = ld.target_name.clone();
                Rc::new(RefCell::new(nl))
            })
            .collect();
        let (scripts, sounds) = if for_clone {
            (self.scripts.clone(), self.sounds.clone())
        } else {
            (
                self.scripts
                    .iter()
                    .map(|b| b.borrow().duplicate(false))
                    .collect(),
                self.sounds.clone(),
            )
        };
        let costumes: Vec<ScratchCostume> = self.costumes.iter().map(|c| c.duplicate()).collect();
        let filters = self.filters.clone();
        let sprite = self.sprite.clone().map(|sp| {
            let mut nsp = sp;
            nsp.index_in_library = 100_000;
            let d = nsp.direction;
            nsp.set_direction(d);
            nsp
        });
        Rc::new(RefCell::new(ScratchObj {
            obj_name: self.obj_name.clone(),
            is_stage: false,
            variables,
            lists,
            scripts,
            sounds,
            costumes,
            current_costume_index: self.current_costume_index,
            volume: self.volume,
            instrument: self.instrument,
            filters,
            is_clone: for_clone,
            visible: self.visible,
            sprite,
            stage: None,
        }))
    }

    /// 对应 `ScratchObj.writeJSON`（Sprite/Stage 的扩展字段由 [`crate::project_io`] 追加）。
    pub fn write_json(&self) -> Json {
        let mut o = Json::object();
        o.set("objName", Json::String(self.obj_name.clone()));
        if !self.variables.is_empty() {
            o.set(
                "variables",
                Json::Array(self.variables.iter().map(|v| v.write_json()).collect()),
            );
        }
        if !self.lists.is_empty() {
            o.set(
                "lists",
                Json::Array(self.lists.iter().map(|l| l.borrow().write_json()).collect()),
            );
        }
        if !self.scripts.is_empty() {
            o.set(
                "scripts",
                Json::Array(
                    self.scripts
                        .iter()
                        .map(|b| {
                            let bb = b.borrow();
                            Json::Array(vec![
                                Json::Number(bb.x),
                                Json::Number(bb.y),
                                BlockIO::stack_to_array(Some(b)).unwrap_or(Json::Null),
                            ])
                        })
                        .collect(),
                ),
            );
        }
        if !self.sounds.is_empty() {
            o.set(
                "sounds",
                Json::Array(self.sounds.iter().map(|s| s.write_json()).collect()),
            );
        }
        o.set(
            "costumes",
            Json::Array(self.costumes.iter().map(|c| c.write_json()).collect()),
        );
        o.set(
            "currentCostumeIndex",
            Json::Number(self.current_costume_index),
        );
        o
    }

    /// 读取公共字段与变量（列表/脚本/声音/造型由 [`Self::instantiate_from_json`] 处理）。
    pub fn read_json_base(&mut self, j: &Json) {
        self.obj_name = j.get_str("objName").unwrap_or_else(|| self.obj_name.clone());
        self.variables.clear();
        if let Some(arr) = j.get_array("variables") {
            for v in arr {
                let name = v.get_str("name").unwrap_or_default();
                let value = v.get("value").map(Value::from).unwrap_or(Value::Number(0.0));
                let mut var = Variable::new(&name, value);
                var.is_persistent = v.get_bool("isPersistent").unwrap_or(false);
                self.variables.push(var);
            }
        }
        self.current_costume_index = j.get_f64("currentCostumeIndex").unwrap_or(0.0);
    }

    /// 对应 `ScratchObj.instantiateFromJSON`：解析列表、脚本、声音、造型。
    pub fn instantiate_from_json(&mut self, j: &Json) {
        self.lists.clear();
        if let Some(arr) = j.get_array("lists") {
            for l in arr {
                let mut data = ListData::new("", Vec::new());
                data.read_json(l);
                if data.target_name.is_none() {
                    data.target_name = Some(self.obj_name.clone());
                }
                self.lists.push(Rc::new(RefCell::new(data)));
            }
        }
        self.scripts.clear();
        if let Some(arr) = j.get_array("scripts") {
            for sc in arr {
                let Some(parts) = sc.as_array() else { continue };
                if parts.len() < 3 {
                    continue;
                }
                let x = parts[0].as_f64().unwrap_or(0.0);
                let y = parts[1].as_f64().unwrap_or(0.0);
                let Some(block_arr) = parts[2].as_array() else { continue };
                if let Some(head) = BlockIO::array_to_stack(block_arr, false) {
                    head.borrow_mut().x = x;
                    head.borrow_mut().y = y;
                    self.scripts.push(head);
                }
            }
        }
        self.sounds.clear();
        if let Some(arr) = j.get_array("sounds") {
            for s in arr {
                let mut snd = ScratchSound::new("json temp", None);
                snd.read_json(s);
                self.sounds.push(snd);
            }
        }
        self.costumes.clear();
        if let Some(arr) = j.get_array("costumes") {
            for c in arr {
                let mut cost = ScratchCostume::empty("json temp");
                cost.read_json(c);
                self.costumes.push(cost);
            }
        }
    }
}

/// 去除末尾数字（`ScratchObj.withoutTrailingDigits`）。
pub fn without_trailing_digits(s: &str) -> String {
    let chars: Vec<char> = s.chars().collect();
    let mut i = chars.len();
    while i > 0 && chars[i - 1].is_ascii_digit() {
        i -= 1;
    }
    chars[..i].iter().collect()
}

/// 默认 pop 音效（原版资源为内嵌 WAV；这里合成短促脉冲以保持可听）。
pub fn default_pop_wav() -> Vec<u8> {
    let rate = 22050u32;
    let mut samples = Vec::with_capacity(rate as usize / 20);
    let n = rate as usize / 20;
    for i in 0..n {
        let t = i as f64 / rate as f64;
        let env = (1.0 - (i as f64 / n as f64)).max(0.0);
        let s = ((2.0 * std::f64::consts::PI * 880.0 * t).sin() * env * 0.4 * 32767.0) as i16;
        samples.push(s);
    }
    crate::scratch::sound::encode_wav_pcm16(&samples, rate)
}

impl SpriteData {
    pub fn set_scratch_xy(&mut self, x: f64, y: f64) {
        self.scratch_x = x;
        self.scratch_y = y;
        // 原版此处调用 updateBubble；气泡位置由渲染阶段计算
    }

    /// `ScratchSprite.setDirection`（含 `rotationStyle` 规则）。
    pub fn set_direction(&mut self, value: f64) {
        if value * 0.0 != 0.0 {
            return; // NaN
        }
        let old_flipped = self.is_costume_flipped();
        let mut d = value % 360.0;
        if d < 0.0 {
            d += 360.0;
        }
        self.direction = if d > 180.0 { d - 360.0 } else { d };
        if self.rotation_style == "normal" {
            let r = (self.direction - 90.0) % 360.0;
            self.rotation = r;
        } else {
            self.rotation = 0.0;
            if self.rotation_style == "none" {
                return;
            }
            if self.rotation_style == "leftRight" && self.is_costume_flipped() == old_flipped {
                return;
            }
        }
    }

    pub fn get_size(&self) -> f64 {
        100.0 * self.scale_x
    }

    pub fn set_size(&mut self, obj: &mut ScratchObj, percent: f64) {
        let c = match obj.current_costume() {
            Some(c) => c,
            None => return,
        };
        let w = c.width().max(1.0);
        let h = c.height().max(1.0);
        let mut scale = percent / 100.0;
        let min_scale = 1.0f64.min((5.0 / w).max(5.0 / h));
        let max_scale = (1.5 * STAGE_W / w).min(1.5 * STAGE_H / h);
        scale = scale.max(min_scale).min(max_scale);
        self.scale_x = scale;
        self.scale_y = scale;
    }

    pub fn set_pen_size(&mut self, v: f64) {
        self.pen_width = v.round().clamp(1.0, 255.0);
    }

    pub fn set_pen_color(&mut self, rgb: f64) {
        let hsv = Color::rgb2hsv(rgb);
        self.pen_hue = 200.0 * hsv[0] / 360.0;
        self.pen_shade = 50.0 * hsv[2];
        self.pen_color_cache = rgb as i32;
    }

    pub fn set_pen_hue(&mut self, mut hue: f64) {
        hue %= 200.0;
        if hue < 0.0 {
            hue += 200.0;
        }
        self.pen_hue = hue;
        self.update_cached_pen_color();
    }

    pub fn set_pen_shade(&mut self, mut shade: f64) {
        shade %= 200.0;
        if shade < 0.0 {
            shade += 200.0;
        }
        self.pen_shade = shade;
        self.update_cached_pen_color();
    }

    fn update_cached_pen_color(&mut self) {
        let base = Color::from_hsv(self.pen_hue * 180.0 / 100.0, 1.0, 1.0);
        let shade = if self.pen_shade > 100.0 {
            200.0 - self.pen_shade
        } else {
            self.pen_shade
        };
        self.pen_color_cache = if shade < 50.0 {
            Color::mix_rgb(0, base, (10.0 + shade) / 60.0)
        } else {
            Color::mix_rgb(base, 0xFFFFFF, (shade - 50.0) / 60.0)
        };
    }

    pub fn is_costume_flipped(&self) -> bool {
        self.rotation_style == "leftRight" && self.direction < 0.0
    }

    pub fn display_xy(&self) -> (f64, f64) {
        (
            STAGE_W / 2.0 + self.scratch_x.round(),
            STAGE_H / 2.0 - self.scratch_y.round(),
        )
    }
}

impl ScratchObj {
    /// `ScratchSprite.bounds`：舞台坐标系内轴对齐包围盒（含旋转/缩放/左右翻转）。
    pub fn sprite_bounds(&self) -> Rectangle {
        let sp = match &self.sprite {
            Some(s) => s,
            None => return Rectangle::default(),
        };
        let c = match self.current_costume() {
            Some(c) => c,
            None => return Rectangle::default(),
        };
        let w = c.width().max(1.0);
        let h = c.height().max(1.0);
        let cx = c.rotation_center_x;
        let cy = c.rotation_center_y;
        let flipped = sp.is_costume_flipped();
        let (lx0, lx1) = if flipped {
            (cx - w, cx)
        } else {
            (-cx, w - cx)
        };
        let ly0 = -cy;
        let ly1 = h - cy;
        let (px, py) = sp.display_xy();
        let sx = sp.scale_x;
        let sy = sp.scale_y;
        // Flash 的 rotation 仅 normal 风格非 0；leftRight/none 为 0。
        let rot = sp.rotation.to_radians();
        let (sin_r, cos_r) = rot.sin_cos();
        let pts = [
            (lx0 * sx, ly0 * sy),
            (lx1 * sx, ly0 * sy),
            (lx1 * sx, ly1 * sy),
            (lx0 * sx, ly1 * sy),
        ];
        let mut min_x = f64::INFINITY;
        let mut min_y = f64::INFINITY;
        let mut max_x = f64::NEG_INFINITY;
        let mut max_y = f64::NEG_INFINITY;
        for (x, y) in pts {
            let rx = x * cos_r - y * sin_r + px;
            let ry = x * sin_r + y * cos_r + py;
            min_x = min_x.min(rx);
            min_y = min_y.min(ry);
            max_x = max_x.max(rx);
            max_y = max_y.max(ry);
        }
        Rectangle::new(min_x, min_y, max_x - min_x, max_y - min_y)
    }

    /// 将局部造型坐标（以旋转中心为原点，未缩放/旋转）映射到舞台坐标。
    pub fn sprite_local_to_stage(&self, lx: f64, ly: f64) -> (f64, f64) {
        let sp = match &self.sprite {
            Some(s) => s,
            None => return (lx, ly),
        };
        let px = STAGE_W / 2.0 + sp.scratch_x.round();
        let py = STAGE_H / 2.0 - sp.scratch_y.round();
        let x = lx * sp.scale_x;
        let y = ly * sp.scale_y;
        let rot = sp.rotation.to_radians();
        let (sin_r, cos_r) = rot.sin_cos();
        (x * cos_r - y * sin_r + px, x * sin_r + y * cos_r + py)
    }

    /// `ScratchSprite.keepOnStage`：保证精灵包围盒与舞台内缩 18 像素的
    /// 矩形相交，否则把精灵平移回最近边界。
    pub fn keep_on_stage(&mut self) {
        if self.sprite.is_none() {
            return;
        }
        let bounds = self.sprite_bounds();
        let margin = 18.0f64.min(bounds.width.min(bounds.height) / 2.0);
        let rect = Rectangle::new(margin, margin, STAGE_W - 2.0 * margin, STAGE_H - 2.0 * margin);
        if bounds.intersects(&rect) {
            return;
        }
        let mut new_x = self
            .sprite
            .as_ref()
            .map(|s| 240.0 + s.scratch_x.round())
            .unwrap_or(240.0);
        let mut new_y = self
            .sprite
            .as_ref()
            .map(|s| 180.0 - s.scratch_y.round())
            .unwrap_or(180.0);
        if bounds.right() < rect.x {
            new_x += rect.x - bounds.right();
        }
        if bounds.x > rect.right() {
            new_x -= bounds.x - rect.right();
        }
        if bounds.bottom() < rect.y {
            new_y += rect.y - bounds.bottom();
        }
        if bounds.y > rect.bottom() {
            new_y -= bounds.y - rect.bottom();
        }
        if let Some(sp) = self.sprite.as_mut() {
            sp.scratch_x = new_x - 240.0;
            sp.scratch_y = 180.0 - new_y;
        }
    }

    /// `ScratchSprite.showBubble` / `hideBubble`（气泡文本与类型）。
    pub fn show_bubble(&mut self, text: &str, kind: &str, ask: bool) {
        if self.sprite.is_none() {
            return;
        }
        if text.is_empty() {
            if let Some(sp) = self.sprite.as_mut() {
                sp.bubble = None;
            }
            return;
        }
        if let Some(sp) = self.sprite.as_mut() {
            sp.bubble = Some(Bubble {
                text: text.to_string(),
                kind: kind.to_string(),
                ask,
            });
        }
    }

    pub fn hide_bubble(&mut self) {
        if let Some(sp) = self.sprite.as_mut() {
            sp.bubble = None;
        }
    }

    /// `ScratchObj.setTempo`: clamp 20..500（实际定义在 ScratchStage）。
    pub fn set_tempo(&mut self, bpm: f64) {
        if let Some(st) = self.stage.as_mut() {
            st.tempo_bpm = bpm.clamp(20.0, 500.0);
        }
    }

    pub fn tempo_bpm(&self) -> f64 {
        self.stage.as_ref().map(|s| s.tempo_bpm).unwrap_or(60.0)
    }

    /// 舞台坐标求逆变换到精灵局部坐标（相对旋转中心，未缩放；用于 hitTest）。
    pub fn sprite_stage_to_local(&self, x: f64, y: f64) -> Option<(f64, f64)> {
        let sp = self.sprite.as_ref()?;
        let px = STAGE_W / 2.0 + sp.scratch_x.round();
        let py = STAGE_H / 2.0 - sp.scratch_y.round();
        let dx = x - px;
        let dy = y - py;
        let rot = -sp.rotation.to_radians();
        let (sin_r, cos_r) = rot.sin_cos();
        let rx = dx * cos_r - dy * sin_r;
        let ry = dx * sin_r + dy * cos_r;
        let sx = if sp.scale_x == 0.0 { 1.0 } else { sp.scale_x };
        let sy = if sp.scale_y == 0.0 { 1.0 } else { sp.scale_y };
        Some((rx / sx, ry / sy))
    }
}
