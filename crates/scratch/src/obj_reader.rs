//! `util/ObjReader.as` 的 Rust 移植：旧版 `.sb`（ScratchV01 / ScratchV02）二进制读取。
//!
//! 文件结构：
//! - 10 字节魔数 `ScratchV01` / `ScratchV02`，随后一个 `int32`（原版只读取不使用）
//! - 两个 Squeak 对象表；每表头为 `ObjS\x01Stch\x01` + `int32 count`
//! - 每条记录：`classID < 99` 为 fixed 值；`classID >= 99` 为 `version + fieldCount + fields`
//! - 字段 tag 99 为 3 字节 big-endian **1-based** 引用，其余为 inline fixed 值
//!
//! 原版怪癖（保留）：
//! - `readFixedFormat(8)` 读取 double 后若 `value is int`（AS3 数值按整数值判定）会加上
//!   `BlockArg.epsilon`（2.32831e-10）；这里按「有限、整数且在 int32 范围」近似判定。
//! - `type 13`（位图词数组）**必须消费 `4 * n` 字节**，否则后续对象错位；负长度按 nil/空处理。
//! - 反编译 AS3 源码中的 `vec[++idx]` / `out[++i]` 为字节码 `vec[idx++]` 的反编译假象，
//!   实际像素/字数组从下标 0 顺序写入（若按前增量会整体错位 1 像素/1 个字，导致旧
//!   `.sb` 文字与位图横向错切）。
//! - 位图颜色表、16 位 RGB565 转换、默认 256 色调色板与 MacRoman 解码表均照原版。

use crate::blocks::block_arg::BlockArg;
use crate::flash::BitmapData;
use crate::scratch::costume::ScratchCostume;
use crate::scratch::sound::{encode_wav_pcm16_bytes, ScratchSound};

pub const OBJ_REF: u8 = 99;

pub const DEFAULT_ONE_BIT_COLOR_MAP: [u32; 2] = [0xFFFFFFFF, 0xFF000000];

/// 旧 `.sb` 中 fixed-format 类型码（`< OBJ_REF`）以及 user class ID 的统一值模型。
#[derive(Clone, Debug, PartialEq)]
pub enum ObjVal {
    Null,
    Bool(bool),
    Number(f64),
    String(String),
    Bytes(Vec<u8>),
    /// 类型 13 的原始 32 位词数组，以及数组/点/矩形/表单等嵌套值。
    Array(Vec<ObjVal>),
    /// 指向对象表的 0-based 索引（读取时由 1-based 转为 0-based）。
    Ref(usize),
    /// 已解码的 Squeak Form/ColorForm 位图。
    Bitmap(BitmapData),
}

impl Default for ObjVal {
    fn default() -> Self {
        ObjVal::Null
    }
}

impl ObjVal {
    pub fn is_null(&self) -> bool {
        matches!(self, ObjVal::Null)
    }
}

#[derive(Clone, Debug)]
pub struct ObjRecord {
    pub class_id: u8,
    pub version: u8,
    /// user class 字段（classID >= 99）；fixed 记录为空。
    pub fields: Vec<ObjVal>,
    /// fixed 记录的解析值（classID < 99）；user 记录为 None。
    pub fixed_value: Option<ObjVal>,
}

impl ObjRecord {
    pub fn is_fixed(&self) -> bool {
        self.class_id < OBJ_REF
    }
    pub fn fixed(&self) -> Option<&ObjVal> {
        self.fixed_value.as_ref()
    }
}

/// 完整递归解引用后的值（对应 AS3 `fixReferences` 之后的数组/字段视图）。
#[derive(Clone, Debug)]
pub enum DeVal {
    Null,
    Bool(bool),
    Number(f64),
    String(String),
    Bytes(Vec<u8>),
    Array(Vec<DeVal>),
    Bitmap(BitmapData),
    /// 指向 user class 记录的引用（AS3 中非实例化 user row 的数组形态）。
    Record(usize),
}

impl DeVal {
    pub fn as_f64(&self) -> Option<f64> {
        match self {
            DeVal::Number(n) => Some(*n),
            DeVal::Bool(b) => Some(if *b { 1.0 } else { 0.0 }),
            _ => None,
        }
    }
    pub fn as_str(&self) -> Option<&str> {
        match self {
            DeVal::String(s) => Some(s),
            _ => None,
        }
    }
    pub fn as_array(&self) -> Option<&[DeVal]> {
        match self {
            DeVal::Array(v) => Some(v),
            _ => None,
        }
    }
    pub fn to_value(&self) -> crate::value::Value {
        use crate::value::Value;
        match self {
            DeVal::Null => Value::Null,
            DeVal::Bool(b) => Value::Bool(*b),
            DeVal::Number(n) => Value::Number(*n),
            DeVal::String(s) => Value::String(s.clone()),
            DeVal::Bytes(_) => Value::String(String::new()),
            DeVal::Bitmap(_) => Value::String(String::new()),
            DeVal::Array(items) => Value::Array(items.iter().map(|v| v.to_value()).collect()),
            DeVal::Record(_) => Value::String(String::new()),
        }
    }
    pub fn to_scratch_string(&self) -> String {
        self.to_value().to_string_value()
    }
    pub fn to_scratch_number(&self) -> f64 {
        self.to_value().to_number()
    }
    pub fn to_json(&self, table: &[ObjRecord]) -> crate::json::Json {
        use crate::json::Json;
        match self {
            DeVal::Null => Json::Null,
            DeVal::Bool(b) => Json::Bool(*b),
            DeVal::Number(n) => Json::Number(*n),
            DeVal::String(s) => Json::String(s.clone()),
            DeVal::Bytes(_) | DeVal::Bitmap(_) => Json::Null,
            DeVal::Array(items) => {
                Json::Array(items.iter().map(|v| v.to_json(table)).collect())
            }
            DeVal::Record(idx) => {
                // AS3 BlockIO.arrayToBlock 把 ScratchObj（Sprite/Stage）替换为 objName。
                let rec = &table[*idx];
                if rec.class_id == 124 || rec.class_id == 125 {
                    let name = record_obj_name(table, rec).unwrap_or_default();
                    Json::String(name)
                } else if rec.class_id == 105 {
                    // Squeak String morph 的 f8 是内容。
                    let s = rec
                        .fields
                        .get(8)
                        .and_then(|v| deval(table, v).as_str().map(|x| x.to_string()))
                        .unwrap_or_default();
                    Json::String(s)
                } else {
                    Json::Null
                }
            }
        }
    }
}

/// 读取 `record` 的 objName：Sprite/Stage 的 field6 为字符串引用。
pub fn record_obj_name(table: &[ObjRecord], rec: &ObjRecord) -> Option<String> {
    let v = rec.fields.get(6)?;
    match deval(table, v) {
        DeVal::String(s) => Some(s),
        DeVal::Number(n) => Some(crate::value::number_to_string(n)),
        _ => None,
    }
}

/// 递归解引用；`depth` 用于防止损坏文件的循环引用。
pub fn deval(table: &[ObjRecord], v: &ObjVal) -> DeVal {
    deval_depth(table, v, 0)
}

fn deval_depth(table: &[ObjRecord], v: &ObjVal, depth: usize) -> DeVal {
    if depth > 64 {
        return DeVal::Null;
    }
    match v {
        ObjVal::Null => DeVal::Null,
        ObjVal::Bool(b) => DeVal::Bool(*b),
        ObjVal::Number(n) => DeVal::Number(*n),
        ObjVal::String(s) => DeVal::String(s.clone()),
        ObjVal::Bytes(b) => DeVal::Bytes(b.clone()),
        ObjVal::Bitmap(b) => DeVal::Bitmap(b.clone()),
        ObjVal::Array(items) => DeVal::Array(
            items
                .iter()
                .map(|x| deval_depth(table, x, depth + 1))
                .collect(),
        ),
        ObjVal::Ref(idx) => {
            if let Some(rec) = table.get(*idx) {
                if rec.is_fixed() {
                    match rec.fixed_value.as_ref() {
                        Some(x) => deval_depth(table, x, depth + 1),
                        None => DeVal::Null,
                    }
                } else {
                    DeVal::Record(*idx)
                }
            } else {
                DeVal::Null
            }
        }
    }
}

/// 单层解引用（对应 AS3 `deRef` 返回 fixed_value；user record 不在 fixed 中时返回 None）。
pub fn resolve_clone(table: &[ObjRecord], v: &ObjVal) -> Option<ObjVal> {
    match v {
        ObjVal::Ref(idx) => table.get(*idx)?.fixed_value.clone(),
        _ => Some(v.clone()),
    }
}

pub fn deref_record<'a>(table: &'a [ObjRecord], v: &ObjVal) -> Option<(usize, &'a ObjRecord)> {
    if let ObjVal::Ref(idx) = v {
        let rec = table.get(*idx)?;
        if !rec.is_fixed() {
            return Some((*idx, rec));
        }
    }
    None
}

pub fn as_number(table: &[ObjRecord], v: &ObjVal) -> Option<f64> {
    match resolve_clone(table, v)? {
        ObjVal::Number(n) => Some(n),
        ObjVal::Bool(b) => Some(if b { 1.0 } else { 0.0 }),
        ObjVal::Null => None,
        _ => None,
    }
}

pub fn as_u32(table: &[ObjRecord], v: &ObjVal) -> Option<u32> {
    let n = as_number(table, v)?;
    Some(f64_to_u32(n))
}

pub fn f64_to_u32(n: f64) -> u32 {
    if !n.is_finite() {
        return 0;
    }
    let m = n.trunc();
    let u = ((m % 4294967296.0) + 4294967296.0) % 4294967296.0;
    u as u32
}

pub fn as_string(table: &[ObjRecord], v: &ObjVal) -> Option<String> {
    match resolve_clone(table, v)? {
        ObjVal::String(s) => Some(s),
        ObjVal::Number(n) => Some(crate::value::number_to_string(n)),
        ObjVal::Bool(b) => Some(if b { "true" } else { "false" }.to_string()),
        ObjVal::Null => None,
        _ => None,
    }
}

pub fn as_bytes(table: &[ObjRecord], v: &ObjVal) -> Option<Vec<u8>> {
    match resolve_clone(table, v)? {
        ObjVal::Bytes(b) => Some(b),
        _ => None,
    }
}

pub fn as_bool(table: &[ObjRecord], v: &ObjVal) -> Option<bool> {
    match resolve_clone(table, v)? {
        ObjVal::Bool(b) => Some(b),
        ObjVal::Number(n) => Some(n != 0.0),
        ObjVal::Null => Some(false),
        _ => None,
    }
}

pub fn as_u8(table: &[ObjRecord], v: &ObjVal) -> Option<u8> {
    as_number(table, v).map(|n| f64_to_u32(n) as u8)
}

pub fn is_null_value(table: &[ObjRecord], v: &ObjVal) -> bool {
    match v {
        ObjVal::Null => true,
        ObjVal::Ref(idx) => table
            .get(*idx)
            .map(|r| r.fixed_value.as_ref().map(|x| x.is_null()).unwrap_or(false))
            .unwrap_or(true),
        _ => false,
    }
}

/// 按行索引读取 AS3 对象数组接口：fixed 行 `[0]` 为值；user 行 `[1]`=classID，
/// `[2]`=version，`[3+j]`=fields[j]。
pub fn row_field(rec: &ObjRecord, row: usize) -> Option<&ObjVal> {
    if rec.is_fixed() {
        if row == 0 {
            rec.fixed_value.as_ref()
        } else {
            None
        }
    } else if row >= 3 {
        rec.fields.get(row - 3)
    } else {
        None
    }
}

pub fn class_name_for_id(class_id: u8) -> String {
    match class_id {
        1 => "nil".into(),
        2 => "true".into(),
        3 => "false".into(),
        4 => "Integer".into(),
        5 => "SmallInteger".into(),
        6 => "LargePositiveInteger".into(),
        7 => "LargeNegativeInteger".into(),
        8 => "Float".into(),
        9 => "String".into(),
        10 => "Symbol".into(),
        11 => "ByteArray".into(),
        12 => "SoundBuffer".into(),
        13 => "Bitmap".into(),
        14 => "Utf8".into(),
        20..=23 => "Array".into(),
        24 | 25 => "Dictionary".into(),
        30 | 31 => "Color".into(),
        32 => "Point".into(),
        33 => "Rectangle".into(),
        34 => "Form".into(),
        35 => "ColorForm".into(),
        100 => "Morph".into(),
        104 => "Alignment".into(),
        105 => "String".into(),
        106 => "UpdatingString".into(),
        109 => "SampledSound".into(),
        110 => "ImageMorph".into(),
        124 => "Sprite".into(),
        125 => "Stage".into(),
        155 => "Watcher".into(),
        162 => "ImageMedia".into(),
        164 => "SoundMedia".into(),
        171 => "MultilineString".into(),
        173 => "WatcherReadoutFrame".into(),
        174 => "WatcherSlider".into(),
        175 => "ListWatcher".into(),
        other => format!("Unknown({})", other),
    }
}

pub struct ObjReader<'a> {
    data: &'a [u8],
    pos: usize,
    obj_table: Vec<ObjRecord>,
}

impl<'a> ObjReader<'a> {
    pub fn new(data: &'a [u8]) -> Self {
        Self {
            data,
            pos: 0,
            obj_table: Vec::new(),
        }
    }

    pub fn position(&self) -> usize {
        self.pos
    }

    pub fn obj_table(&self) -> &[ObjRecord] {
        &self.obj_table
    }

    pub fn obj_table_mut(&mut self) -> &mut Vec<ObjRecord> {
        &mut self.obj_table
    }

    fn take(&mut self, n: usize) -> Result<&'a [u8], String> {
        let end = self
            .pos
            .checked_add(n)
            .ok_or_else(|| "ObjReader: position overflow".to_string())?;
        if end > self.data.len() {
            return Err(format!(
                "ObjReader: unexpected EOF at {} (need {} bytes, len {})",
                self.pos,
                n,
                self.data.len()
            ));
        }
        let out = &self.data[self.pos..end];
        self.pos = end;
        Ok(out)
    }

    fn read_u8(&mut self) -> Result<u8, String> {
        Ok(self.take(1)?[0])
    }

    fn read_i16(&mut self) -> Result<i16, String> {
        let b = self.take(2)?;
        Ok(i16::from_be_bytes([b[0], b[1]]))
    }

    fn read_i32(&mut self) -> Result<i32, String> {
        let b = self.take(4)?;
        Ok(i32::from_be_bytes([b[0], b[1], b[2], b[3]]))
    }

    fn read_f64(&mut self) -> Result<f64, String> {
        let b = self.take(8)?;
        Ok(f64::from_be_bytes([
            b[0], b[1], b[2], b[3], b[4], b[5], b[6], b[7],
        ]))
    }

    /// 对齐 `ObjReader.readInfo()`：读取 10 字节头与 4 字节长度，再解析 info 对象表并
    /// 组装顶层字段对象（info 表首项为 fixed Dictionary）。
    pub fn read_info(&mut self) -> Result<crate::json::Json, String> {
        let header = self.take(10)?;
        if header != b"ScratchV01" && header != b"ScratchV02" {
            return Err("Not a valid Scratch file".to_string());
        }
        let _info_len = self.read_i32()?;
        self.read_obj_table_internal()?;
        self.extract_info_json()
    }

    /// 对齐 `ObjReader.readObjTable()`：从当前位置解析下一张对象表（info 之后即为 project 表）。
    pub fn read_obj_table(&mut self) -> Result<&[ObjRecord], String> {
        self.read_obj_table_internal()?;
        Ok(&self.obj_table)
    }

    fn extract_info_json(&self) -> Result<crate::json::Json, String> {
        use crate::json::Json;
        let mut out = Json::object();
        let Some(rec) = self.obj_table.first() else {
            return Ok(out);
        };
        let Some(ObjVal::Array(items)) = rec.fixed_value.as_ref() else {
            return Ok(out);
        };
        let mut i = 0usize;
        while i + 1 < items.len() {
            let key = match deval(&self.obj_table, &items[i]) {
                DeVal::String(s) => s,
                DeVal::Number(n) => crate::value::number_to_string(n),
                DeVal::Bool(b) => b.to_string(),
                _ => String::new(),
            };
            let val = deval(&self.obj_table, &items[i + 1]).to_json(&self.obj_table);
            out.set(key, val);
            i += 2;
        }
        Ok(out)
    }

    fn read_obj_table_internal(&mut self) -> Result<(), String> {
        if self.take(4)? != b"ObjS" || self.read_u8()? != 1 {
            return Err("ObjReader: expected ObjS/1".to_string());
        }
        if self.take(4)? != b"Stch" || self.read_u8()? != 1 {
            return Err("ObjReader: expected Stch/1".to_string());
        }
        let count = self.read_i32()?;
        if count < 0 || count as usize > self.data.len() {
            return Err(format!("ObjReader: invalid object count {}", count));
        }
        let mut table = Vec::with_capacity(count as usize);
        for _ in 0..count {
            table.push(self.read_obj()?);
        }
        self.obj_table = table;
        self.decode_squeak_images()?;
        Ok(())
    }

    fn read_obj(&mut self) -> Result<ObjRecord, String> {
        let tag = self.read_u8()?;
        if tag < OBJ_REF {
            let val = self.read_fixed_format(tag)?;
            Ok(ObjRecord {
                class_id: tag,
                version: 0,
                fields: Vec::new(),
                fixed_value: Some(val),
            })
        } else {
            let version = self.read_u8()?;
            let field_count = self.read_u8()?;
            let mut fields = Vec::with_capacity(field_count as usize);
            for _ in 0..field_count {
                fields.push(self.read_field()?);
            }
            Ok(ObjRecord {
                class_id: tag,
                version,
                fields,
                fixed_value: None,
            })
        }
    }

    fn read_field(&mut self) -> Result<ObjVal, String> {
        let tag = self.read_u8()?;
        if tag == OBJ_REF {
            let b0 = self.read_u8()? as usize;
            let b1 = self.read_u8()? as usize;
            let b2 = self.read_u8()? as usize;
            let raw = (b0 << 16) | (b1 << 8) | b2;
            if raw == 0 {
                return Ok(ObjVal::Ref(usize::MAX));
            }
            Ok(ObjVal::Ref(raw - 1))
        } else {
            self.read_fixed_format(tag)
        }
    }

    fn read_fixed_format(&mut self, tag: u8) -> Result<ObjVal, String> {
        match tag {
            1 => Ok(ObjVal::Null),
            2 => Ok(ObjVal::Bool(true)),
            3 => Ok(ObjVal::Bool(false)),
            4 => Ok(ObjVal::Number(self.read_i32()? as f64)),
            5 => Ok(ObjVal::Number(self.read_i16()? as f64)),
            6 | 7 => {
                let n = self.read_i16()?;
                let mut v = 0f64;
                let mut mult = 1f64;
                if n > 0 {
                    for _ in 0..n {
                        v += mult * self.read_u8()? as f64;
                        mult *= 256.0;
                    }
                }
                Ok(ObjVal::Number(v))
            }
            8 => {
                let mut v = self.read_f64()?;
                if is_as3_int(v) {
                    v += BlockArg::EPSILON;
                }
                Ok(ObjVal::Number(v))
            }
            9 | 10 => {
                let n = self.read_i32()?;
                if n <= 0 {
                    return Ok(ObjVal::String(String::new()));
                }
                let bytes = self.take(n as usize)?;
                Ok(ObjVal::String(decode_mac_roman(bytes)))
            }
            11 => {
                let n = self.read_i32()?;
                if n > 0 {
                    Ok(ObjVal::Bytes(self.take(n as usize)?.to_vec()))
                } else {
                    Ok(ObjVal::Bytes(Vec::new()))
                }
            }
            12 => {
                let n = self.read_i32()?;
                if n > 0 {
                    let len = (n as usize)
                        .checked_mul(2)
                        .ok_or_else(|| "ObjReader: sound buffer too large".to_string())?;
                    Ok(ObjVal::Bytes(self.take(len)?.to_vec()))
                } else {
                    Ok(ObjVal::Bytes(Vec::new()))
                }
            }
            13 => {
                let n = self.read_i32()?;
                if n < 0 {
                    return Ok(ObjVal::Null);
                }
                let n = n as usize;
                if n > 64_000_000 {
                    return Err(format!("ObjReader: bitmap words too large {}", n));
                }
                let bytes = self.take(n.checked_mul(4).ok_or("ObjReader: overflow")?)?;
                let mut out = Vec::with_capacity(n);
                for chunk in bytes.chunks_exact(4) {
                    let w = u32::from_be_bytes([chunk[0], chunk[1], chunk[2], chunk[3]]);
                    out.push(ObjVal::Number(w as f64));
                }
                Ok(ObjVal::Array(out))
            }
            14 => {
                let n = self.read_i32()?;
                if n <= 0 {
                    return Ok(ObjVal::String(String::new()));
                }
                let bytes = self.take(n as usize)?;
                Ok(ObjVal::String(String::from_utf8_lossy(bytes).to_string()))
            }
            20..=23 => {
                let n = self.read_i32()?;
                if n < 0 {
                    return Ok(ObjVal::Null);
                }
                let n = n as usize;
                if n > self.data.len() + 1 {
                    return Err(format!("ObjReader: array too long {}", n));
                }
                let mut out = Vec::with_capacity(n);
                for _ in 0..n {
                    out.push(self.read_field()?);
                }
                Ok(ObjVal::Array(out))
            }
            24 | 25 => {
                let n = self.read_i32()?;
                if n < 0 {
                    return Ok(ObjVal::Null);
                }
                let n2 = (n as usize)
                    .checked_mul(2)
                    .ok_or_else(|| "ObjReader: dictionary too long".to_string())?;
                if n2 > self.data.len() + 1 {
                    return Err(format!("ObjReader: dictionary too long {}", n2));
                }
                let mut out = Vec::with_capacity(n2);
                for _ in 0..n2 {
                    out.push(self.read_field()?);
                }
                Ok(ObjVal::Array(out))
            }
            30 | 31 => {
                let c = self.read_i32()? as u32;
                let alpha = if tag == 31 { self.read_u8()? } else { 255 };
                let r = (c >> 22) & 255;
                let g = (c >> 12) & 255;
                let b = (c >> 2) & 255;
                let color = ((alpha as u32) << 24) | (r << 16) | (g << 8) | b;
                Ok(ObjVal::Number(color as f64))
            }
            32 => Ok(ObjVal::Array(vec![self.read_field()?, self.read_field()?])),
            33 => {
                let mut out = Vec::with_capacity(4);
                for _ in 0..4 {
                    out.push(self.read_field()?);
                }
                Ok(ObjVal::Array(out))
            }
            34 | 35 => {
                let mut out = Vec::with_capacity(if tag == 35 { 6 } else { 5 });
                for _ in 0..5 {
                    out.push(self.read_field()?);
                }
                if tag == 35 {
                    out.push(self.read_field()?);
                }
                Ok(ObjVal::Array(out))
            }
            other => Err(format!(
                "ObjReader: unknown fixed-format class {} at {}",
                other, self.pos
            )),
        }
    }

    fn decode_squeak_images(&mut self) -> Result<(), String> {
        let len = self.obj_table.len();
        for i in 0..len {
            let class_id = self.obj_table[i].class_id;
            if class_id != 34 && class_id != 35 {
                continue;
            }
            let form_fields = match self.obj_table[i].fixed_value.as_ref() {
                Some(ObjVal::Array(v)) => v.clone(),
                _ => continue,
            };
            if form_fields.len() < 5 {
                return Err(format!("ObjReader: malformed form at object {}", i));
            }
            let wf = as_number(&self.obj_table, &form_fields[0])
                .ok_or_else(|| format!("ObjReader: form width missing at {}", i))?;
            let hf = as_number(&self.obj_table, &form_fields[1])
                .ok_or_else(|| format!("ObjReader: form height missing at {}", i))?;
            let df = as_number(&self.obj_table, &form_fields[2])
                .ok_or_else(|| format!("ObjReader: form depth missing at {}", i))?;
            let w = wf as i64;
            let h = hf as i64;
            if w < 0 || h < 0 {
                return Err(format!("ObjReader: negative form size {}x{}", w, h));
            }
            let depth = df as i32;
            let pixel_count = (w as usize)
                .checked_mul(h as usize)
                .ok_or_else(|| "ObjReader: form size overflow".to_string())?;
            if pixel_count > 64_000_000 {
                return Err(format!("ObjReader: form too large {} pixels", pixel_count));
            }
            let bits_val = resolve_clone(&self.obj_table, &form_fields[4])
                .ok_or_else(|| format!("ObjReader: form bits missing at {}", i))?;
            let words = decode_pixels(&self.obj_table, &bits_val, depth == 32)?;
            let mut pixels = vec![0u32; pixel_count];
            if depth <= 8 {
                let cmap = if depth <= 1 {
                    DEFAULT_ONE_BIT_COLOR_MAP.to_vec()
                } else if depth <= 8 {
                    DEFAULT_COLOR_MAP.to_vec()
                } else {
                    Vec::new()
                };
                let cmap = if form_fields.len() > 5 && !is_null_value(&self.obj_table, &form_fields[5])
                {
                    let arr = match resolve_clone(&self.obj_table, &form_fields[5]) {
                        Some(ObjVal::Array(a)) => a,
                        _ => Vec::new(),
                    };
                    build_custom_colormap(&self.obj_table, depth, &arr)
                } else {
                    cmap
                };
                pixels = unpack_pixels(&words, w as usize, h as usize, depth, &cmap);
                if pixels.len() < pixel_count {
                    pixels.resize(pixel_count, 0);
                } else if pixels.len() > pixel_count {
                    pixels.truncate(pixel_count);
                }
            } else if depth == 16 {
                pixels = raster16to32(&words, w as usize, h as usize);
                if pixels.len() < pixel_count {
                    pixels.resize(pixel_count, 0);
                } else if pixels.len() > pixel_count {
                    pixels.truncate(pixel_count);
                }
            } else if depth == 32 {
                for (dst, src) in pixels.iter_mut().zip(words.iter()) {
                    *dst = *src;
                }
            }
            let bmp = BitmapData::from_pixels(w as u32, h as u32, pixels);
            self.obj_table[i].fixed_value = Some(ObjVal::Bitmap(bmp));
        }
        Ok(())
    }

    pub fn decode_costume(&self, idx: usize) -> Option<ScratchCostume> {
        decode_costume_from_table(&self.obj_table, idx)
    }

    pub fn decode_sound(&self, idx: usize) -> Option<ScratchSound> {
        decode_sound_from_table(&self.obj_table, idx)
    }
}

/// 从对象表装配 `ScratchCostume`（对应 `ObjReader.initCostumes`）。
pub fn decode_costume_from_table(table: &[ObjRecord], idx: usize) -> Option<ScratchCostume> {
    let rec = table.get(idx)?;
    if rec.class_id != 162 {
        return None;
    }
    let f = &rec.fields;
    let name = f
        .get(0)
        .and_then(|v| as_string(table, v))
        .unwrap_or_default();
    let bitmap = f.get(1).and_then(|v| match resolve_clone(table, v) {
        Some(ObjVal::Bitmap(b)) => Some(b),
        _ => None,
    });
    let center = f
        .get(2)
        .and_then(|v| match resolve_clone(table, v) {
            Some(ObjVal::Array(a)) => Some(a),
            _ => None,
        })
        .unwrap_or_default();
    let cx = center
        .get(0)
        .and_then(|v| as_number(table, v))
        .unwrap_or(0.0);
    let cy = center
        .get(1)
        .and_then(|v| as_number(table, v))
        .unwrap_or(0.0);
    let mut c = ScratchCostume::default();
    c.costume_name = name;
    c.bitmap = bitmap.clone();
    c.rotation_center_x = cx;
    c.rotation_center_y = cy;
    c.base_layer_id = -1;
    c.text_layer_id = -1;
    // field3（AS3 row6）：文本元数据数组，长度 >= 15 时解析。
    if let Some(tv) = f.get(3) {
        if let Some(ObjVal::Array(items)) = resolve_clone(table, tv) {
            if items.len() >= 15 {
                let text_arr = items
                    .get(14)
                    .map(|v| deval(table, v))
                    .and_then(|d| match d {
                        DeVal::Array(v) => Some(v),
                        _ => None,
                    })
                    .unwrap_or_default();
                let mut text = String::new();
                for ch in text_arr {
                    text.push_str(&ch.to_scratch_string());
                }
                c.text = Some(text);
                if let Some(DeVal::Array(r)) = items
                    .get(3)
                    .map(|v| deval(table, v))
                {
                    if r.len() >= 4 {
                        c.text_rect = Some([
                            r[0].to_scratch_number(),
                            r[1].to_scratch_number(),
                            r[2].to_scratch_number(),
                            r[3].to_scratch_number(),
                        ]);
                    }
                }
                if let Some(col) = items
                    .get(12)
                    .and_then(|v| as_number(table, v))
                {
                    c.text_color = Some(f64_to_u32(col) as i32);
                }
                if let Some(DeVal::Array(font)) = items
                    .get(11)
                    .map(|v| deval(table, v))
                {
                    c.font_name = font.get(0).map(|v| v.to_scratch_string());
                    c.font_size = font.get(1).map(|v| v.to_scratch_number());
                }
            }
        }
    }
    // field4（AS3 row7）：老版本无 bitmap 时提供 baseLayerData 字节。
    let base_data = f
        .get(4)
        .filter(|v| !is_null_value(table, v))
        .and_then(|v| as_bytes(table, v));
    if let Some(data) = base_data {
        c.base_layer_data = Some(data);
        c.bitmap = None;
        c.base_layer_bitmap = None;
    } else {
        c.base_layer_bitmap = c.bitmap.clone();
    }
    // field5（AS3 row8）：oldComposite，若存在则同时作为 bitmap。
    if let Some(v) = f.get(5).filter(|v| !is_null_value(table, v)) {
        if let Some(ObjVal::Bitmap(b)) = resolve_clone(table, v) {
            c.old_composite = Some(b.clone());
            c.bitmap = Some(b);
        }
    }
    Some(c)
}



pub fn decode_sound_from_table(table: &[ObjRecord], idx: usize) -> Option<ScratchSound> {
    let rec = table.get(idx)?;
    if rec.class_id != 164 {
        return None;
    }
    let f = &rec.fields;
    let name = f
        .get(0)
        .and_then(|v| as_string(table, v))
        .unwrap_or_default();
    let mut s = ScratchSound::new(&name, None);
    let field6_null = f
        .get(6)
        .map(|v| is_null_value(table, v))
        .unwrap_or(true);
    if field6_null {
        // 旧 Squeak 未压缩样本：SampledSound 的 field3 为 16-bit 字节（大端？），
        // field4 为采样率；reverseBytes 两两交换后包装为 WAV。
        let sampled = f.get(1).and_then(|v| deref_record(table, v));
        let Some((_, sr)) = sampled else {
            return Some(s);
        };
        let data = sr
            .fields
            .get(3)
            .and_then(|v| as_bytes(table, v))
            .unwrap_or_default();
        let rate = sr
            .fields
            .get(4)
            .and_then(|v| as_number(table, v))
            .unwrap_or(11025.0) as i32;
        let sample_count = (data.len() / 2) as i32;
        let rev = reverse_bytes(&data);
        let wav = encode_wav_pcm16_bytes(&rev, rate);
        s.format = String::new();
        s.rate = rate;
        s.bits_per_sample = 16;
        s.sample_count = sample_count;
        s.channels = 1;
        s.sound_data = Some(wav);
    } else {
        // 新格式压缩 Squeak 声音：field4=rate, field5=bits, field6=数据。
        let data = f
            .get(6)
            .and_then(|v| as_bytes(table, v))
            .unwrap_or_default();
        let rate = f
            .get(4)
            .and_then(|v| as_number(table, v))
            .unwrap_or(11025.0) as i32;
        let bits = f
            .get(5)
            .and_then(|v| as_number(table, v))
            .unwrap_or(4.0) as i32;
        let sample_count = if bits > 0 {
            ((8 * data.len() as i64) / bits as i64) as i32
        } else {
            0
        };
        s.format = "squeak".to_string();
        s.rate = rate;
        s.bits_per_sample = bits;
        s.sample_count = sample_count;
        s.channels = 0;
        s.sound_data = Some(data);
    }
    Some(s)
}




fn is_as3_int(n: f64) -> bool {
    n.is_finite()
        && n.fract() == 0.0
        && n >= i32::MIN as f64
        && n <= i32::MAX as f64
}

fn reverse_bytes(data: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(data.len());
    let mut i = 0usize;
    while i + 1 < data.len() {
        out.push(data[i + 1]);
        out.push(data[i]);
        i += 2;
    }
    out
}

fn decode_pixels(
    table: &[ObjRecord],
    bits: &ObjVal,
    alpha: bool,
) -> Result<Vec<u32>, String> {
    if let ObjVal::Array(items) = bits {
        let mut out = Vec::with_capacity(items.len());
        for it in items {
            let mut c = as_u32(table, it).unwrap_or(0);
            if alpha && c != 0 {
                c |= 0xFF000000;
            }
            out.push(c);
        }
        return Ok(out);
    }
    let bytes = match bits {
        ObjVal::Bytes(b) => b.as_slice(),
        ObjVal::Null => &[],
        _ => &[],
    };
    let mut pos = 0usize;
    let read_int = |bytes: &[u8], pos: &mut usize| -> Result<u32, String> {
        if *pos >= bytes.len() {
            return Err("ObjReader: decodePixels unexpected EOF".to_string());
        }
        let b = bytes[*pos];
        *pos += 1;
        if b <= 223 {
            return Ok(b as u32);
        }
        if b <= 254 {
            if *pos >= bytes.len() {
                return Err("ObjReader: decodePixels truncated int".to_string());
            }
            let lo = bytes[*pos] as u32;
            *pos += 1;
            return Ok((b as u32 - 224) * 256 + lo);
        }
        if *pos + 4 > bytes.len() {
            return Err("ObjReader: decodePixels truncated uint32".to_string());
        }
        let v = u32::from_be_bytes([
            bytes[*pos],
            bytes[*pos + 1],
            bytes[*pos + 2],
            bytes[*pos + 3],
        ]);
        *pos += 4;
        Ok(v)
    };
    let n = read_int(bytes, &mut pos)? as usize;
    if n > 64_000_000 {
        return Err(format!("ObjReader: decoded pixel vector too large {}", n));
    }
    // 注意：反编译源码里的 `vec[++idx]` 是前增量假象（ActionScript 字节码实际为
    // 写入后自增），按标准 Squeak Bitmap 连续序列解码：index 0 起顺序写入 n 个字。
    let mut out = vec![0u32; n];
    let mut idx = 0usize;
    while pos < bytes.len() && idx < n {
        let code = read_int(bytes, &mut pos)?;
        let run = (code >> 2) as usize;
        let kind = code & 3;
        match kind {
            0 => {
                idx = idx.saturating_add(run);
            }
            1 => {
                if pos >= bytes.len() {
                    return Err("ObjReader: decodePixels EOF in kind1".to_string());
                }
                let b = bytes[pos] as u32;
                pos += 1;
                let mut color = (b << 24) | (b << 16) | (b << 8) | b;
                if alpha && color != 0 {
                    color |= 0xFF000000;
                }
                for _ in 0..run {
                    set_seq(&mut out, &mut idx, color);
                }
            }
            2 => {
                if pos + 4 > bytes.len() {
                    return Err("ObjReader: decodePixels EOF in kind2".to_string());
                }
                let mut color = u32::from_be_bytes([
                    bytes[pos],
                    bytes[pos + 1],
                    bytes[pos + 2],
                    bytes[pos + 3],
                ]);
                pos += 4;
                if alpha && color != 0 {
                    color |= 0xFF000000;
                }
                for _ in 0..run {
                    set_seq(&mut out, &mut idx, color);
                }
            }
            3 => {
                for _ in 0..run {
                    if pos + 4 > bytes.len() {
                        return Err("ObjReader: decodePixels EOF in kind3".to_string());
                    }
                    let mut color = u32::from_be_bytes([
                        bytes[pos],
                        bytes[pos + 1],
                        bytes[pos + 2],
                        bytes[pos + 3],
                    ]);
                    pos += 4;
                    if alpha && color != 0 {
                        color |= 0xFF000000;
                    }
                    set_seq(&mut out, &mut idx, color);
                }
            }
            _ => unreachable!(),
        }
    }
    Ok(out)
}

fn build_custom_colormap(table: &[ObjRecord], depth: i32, colors: &[ObjVal]) -> Vec<u32> {
    let size = if depth >= 0 && depth <= 30 {
        1usize << depth
    } else {
        256
    };
    let mut out = vec![0u32; size];
    for (i, v) in colors.iter().enumerate() {
        let c = as_u32(table, v).unwrap_or(0);
        if i < out.len() {
            out[i] = c;
        }
    }
    out
}

/// 顺序写入（`vec[idx++] = val`）；非 fixed Vector 允许越界追加。
fn set_seq(vec: &mut Vec<u32>, idx: &mut usize, val: u32) {
    let i = *idx;
    *idx += 1;
    if i < vec.len() {
        vec[i] = val;
    } else if i == vec.len() {
        vec.push(val);
    } else if i < 64_000_000 {
        vec.resize(i + 1, 0);
        vec[i] = val;
    }
}

fn unpack_pixels(
    pixels: &[u32],
    w: usize,
    h: usize,
    depth: i32,
    cmap: &[u32],
) -> Vec<u32> {
    let len = w.saturating_mul(h);
    // 按像素线性顺序从 0 起写入（反编译的 `[++_loc_10]` 同为字节码后增量假象）。
    let mut out = vec![0u32; len];
    if h == 0 || w == 0 || depth <= 0 {
        return out;
    }
    let words_per_row = pixels.len() as f64 / h as f64;
    let mask: u32 = if depth >= 32 {
        u32::MAX
    } else {
        (1u32 << depth) - 1
    };
    let per_word = (32 / depth).max(1);
    let mut out_idx = 0usize;
    for y in 0..h {
        // AS3 `_loc_12` 声明为 int，赋值 Number 时先截断为整数。
        let mut rp = (y as f64 * words_per_row) as i32;
        let mut shift: i32 = -1;
        let mut word: u32 = 0;
        for _x in 0..w {
            if shift < 0 {
                shift = depth * (per_word - 1);
                let wi = if rp < 0 { 0 } else { rp as usize };
                word = pixels.get(wi).copied().unwrap_or(0);
                rp = rp.saturating_add(1);
            }
            let val = ((word >> shift) & mask) as usize;
            let color = cmap.get(val).copied().unwrap_or(0);
            set_seq(&mut out, &mut out_idx, color);
            shift -= depth;
        }
    }
    out
}

fn raster16to32(pixels: &[u32], w: usize, h: usize) -> Vec<u32> {
    // 按 16 位像素顺序从 0 起写入。
    let mut out = vec![0u32; pixels.len().saturating_mul(2)];
    let mut wi = 0usize;
    let mut out_idx = 0usize;
    for _y in 0..h {
        let mut bitpos: i32 = -1;
        let mut word: u32 = 0;
        for _x in 0..w {
            if bitpos < 0 {
                bitpos = 16;
                word = pixels.get(wi).copied().unwrap_or(0);
                wi += 1;
            }
            let mut v = ((word >> bitpos) & 0xFFFF) as u32;
            if v != 0 {
                let r = (v >> 7) & 248;
                let g = (v >> 2) & 248;
                let b = (v << 3) & 248;
                v = 0xFF000000 | (r << 16) | (g << 8) | b;
            }
            set_seq(&mut out, &mut out_idx, v);
            bitpos -= 16;
        }
    }
    out
}

/// 原版 `ObjReader.defaultColorMap`（256 色，alpha 在原版写为 0xFF）。
pub const DEFAULT_COLOR_MAP: [u32; 256] = [
    0x00000000, 0xFF000000, 0xFFFFFFFF, 0xFF808080, 0xFFFF0000, 0xFF00FF00, 0xFF0000FF, 0xFF00FFFF,
    0xFFFFFF00, 0xFFFF00FF, 0xFF202020, 0xFF404040, 0xFF606060, 0xFF9F9F9F, 0xFFBFBFBF, 0xFFDFDFDF,
    0xFF080808, 0xFF101010, 0xFF181818, 0xFF282828, 0xFF303030, 0xFF383838, 0xFF484848, 0xFF505050,
    0xFF585858, 0xFF686868, 0xFF707070, 0xFF787878, 0xFF878787, 0xFF8F8F8F, 0xFF979797, 0xFFA7A7A7,
    0xFFAFAFAF, 0xFFB7B7B7, 0xFFC7C7C7, 0xFFCFCFCF, 0xFFD7D7D7, 0xFFE7E7E7, 0xFFEFEFEF, 0xFFF7F7F7,
    0xFF000000, 0xFF003300, 0xFF006600, 0xFF009900, 0xFF00CC00, 0xFF00FF00, 0xFF000033, 0xFF003333,
    0xFF006633, 0xFF009933, 0xFF00CC33, 0xFF00FF33, 0xFF000066, 0xFF003366, 0xFF006666, 0xFF009966,
    0xFF00CC66, 0xFF00FF66, 0xFF000099, 0xFF003399, 0xFF006699, 0xFF009999, 0xFF00CC99, 0xFF00FF99,
    0xFF0000CC, 0xFF0033CC, 0xFF0066CC, 0xFF0099CC, 0xFF00CCCC, 0xFF00FFCC, 0xFF0000FF, 0xFF0033FF,
    0xFF0066FF, 0xFF0099FF, 0xFF00CCFF, 0xFF00FFFF, 0xFF330000, 0xFF333300, 0xFF336600, 0xFF339900,
    0xFF33CC00, 0xFF33FF00, 0xFF330033, 0xFF333333, 0xFF336633, 0xFF339933, 0xFF33CC33, 0xFF33FF33,
    0xFF330066, 0xFF333366, 0xFF336666, 0xFF339966, 0xFF33CC66, 0xFF33FF66, 0xFF330099, 0xFF333399,
    0xFF336699, 0xFF339999, 0xFF33CC99, 0xFF33FF99, 0xFF3300CC, 0xFF3333CC, 0xFF3366CC, 0xFF3399CC,
    0xFF33CCCC, 0xFF33FFCC, 0xFF3300FF, 0xFF3333FF, 0xFF3366FF, 0xFF3399FF, 0xFF33CCFF, 0xFF33FFFF,
    0xFF660000, 0xFF663300, 0xFF666600, 0xFF669900, 0xFF66CC00, 0xFF66FF00, 0xFF660033, 0xFF663333,
    0xFF666633, 0xFF669933, 0xFF66CC33, 0xFF66FF33, 0xFF660066, 0xFF663366, 0xFF666666, 0xFF669966,
    0xFF66CC66, 0xFF66FF66, 0xFF660099, 0xFF663399, 0xFF666699, 0xFF669999, 0xFF66CC99, 0xFF66FF99,
    0xFF6600CC, 0xFF6633CC, 0xFF6666CC, 0xFF6699CC, 0xFF66CCCC, 0xFF66FFCC, 0xFF6600FF, 0xFF6633FF,
    0xFF6666FF, 0xFF6699FF, 0xFF66CCFF, 0xFF66FFFF, 0xFF990000, 0xFF993300, 0xFF996600, 0xFF999900,
    0xFF99CC00, 0xFF99FF00, 0xFF990033, 0xFF993333, 0xFF996633, 0xFF999933, 0xFF99CC33, 0xFF99FF33,
    0xFF990066, 0xFF993366, 0xFF996666, 0xFF999966, 0xFF99CC66, 0xFF99FF66, 0xFF990099, 0xFF993399,
    0xFF996699, 0xFF999999, 0xFF99CC99, 0xFF99FF99, 0xFF9900CC, 0xFF9933CC, 0xFF9966CC, 0xFF9999CC,
    0xFF99CCCC, 0xFF99FFCC, 0xFF9900FF, 0xFF9933FF, 0xFF9966FF, 0xFF9999FF, 0xFF99CCFF, 0xFF99FFFF,
    0xFFCC0000, 0xFFCC3300, 0xFFCC6600, 0xFFCC9900, 0xFFCCCC00, 0xFFCCFF00, 0xFFCC0033, 0xFFCC3333,
    0xFFCC6633, 0xFFCC9933, 0xFFCCCC33, 0xFFCCFF33, 0xFFCC0066, 0xFFCC3366, 0xFFCC6666, 0xFFCC9966,
    0xFFCCCC66, 0xFFCCFF66, 0xFFCC0099, 0xFFCC3399, 0xFFCC6699, 0xFFCC9999, 0xFFCCCC99, 0xFFCCFF99,
    0xFFCC00CC, 0xFFCC33CC, 0xFFCC66CC, 0xFFCC99CC, 0xFFCCCCCC, 0xFFCCFFCC, 0xFFCC00FF, 0xFFCC33FF,
    0xFFCC66FF, 0xFFCC99FF, 0xFFCCCCFF, 0xFFCCFFFF, 0xFFFF0000, 0xFFFF3300, 0xFFFF6600, 0xFFFF9900,
    0xFFFFCC00, 0xFFFFFF00, 0xFFFF0033, 0xFFFF3333, 0xFFFF6633, 0xFFFF9933, 0xFFFFCC33, 0xFFFFFF33,
    0xFFFF0066, 0xFFFF3366, 0xFFFF6666, 0xFFFF9966, 0xFFFFCC66, 0xFFFFFF66, 0xFFFF0099, 0xFFFF3399,
    0xFFFF6699, 0xFFFF9999, 0xFFFFCC99, 0xFFFFFF99, 0xFFFF00CC, 0xFFFF33CC, 0xFFFF66CC, 0xFFFF99CC,
    0xFFFFCCCC, 0xFFFFFFCC, 0xFFFF00FF, 0xFFFF33FF, 0xFFFF66FF, 0xFFFF99FF, 0xFFFFCCFF, 0xFFFFFFFF,
];

/// MacRoman 高 128 字节到 Unicode 码点映射。
pub const MAC_ROMAN_HIGH: [u32; 128] = [
    0x00C4, 0x00C5, 0x00C7, 0x00C9, 0x00D1, 0x00D6, 0x00DC, 0x00E1,
    0x00E0, 0x00E2, 0x00E4, 0x00E3, 0x00E5, 0x00E7, 0x00E9, 0x00E8,
    0x00EA, 0x00EB, 0x00ED, 0x00EC, 0x00EE, 0x00EF, 0x00F1, 0x00F3,
    0x00F2, 0x00F4, 0x00F6, 0x00F5, 0x00FA, 0x00F9, 0x00FB, 0x00FC,
    0x2020, 0x00B0, 0x00A2, 0x00A3, 0x00A7, 0x2022, 0x00B6, 0x00DF,
    0x00AE, 0x00A9, 0x2122, 0x00B4, 0x00A8, 0x2260, 0x00C6, 0x00D8,
    0x221E, 0x00B1, 0x2264, 0x2265, 0x00A5, 0x00B5, 0x2202, 0x2211,
    0x220F, 0x03C0, 0x222B, 0x00AA, 0x00BA, 0x03A9, 0x00E6, 0x00F8,
    0x00BF, 0x00A1, 0x00AC, 0x221A, 0x0192, 0x2248, 0x2206, 0x00AB,
    0x00BB, 0x2026, 0x00A0, 0x00C0, 0x00C3, 0x00D5, 0x0152, 0x0153,
    0x2013, 0x2014, 0x201C, 0x201D, 0x2018, 0x2019, 0x00F7, 0x25CA,
    0x00FF, 0x0178, 0x2044, 0x20AC, 0x2039, 0x203A, 0xFB01, 0xFB02,
    0x2021, 0x00B7, 0x201A, 0x201E, 0x2030, 0x00C2, 0x00CA, 0x00C1,
    0x00CB, 0x00C8, 0x00CD, 0x00CE, 0x00CF, 0x00CC, 0x00D3, 0x00D4,
    0xF8FF, 0x00D2, 0x00DA, 0x00DB, 0x00D9, 0x0131, 0x02C6, 0x02DC,
    0x00AF, 0x02D8, 0x02D9, 0x02DA, 0x00B8, 0x02DD, 0x02DB, 0x02C7,
];

/// MacRoman 解码（对应 AS3 `readMultiByte(n, "macintosh")`）。
pub fn decode_mac_roman(bytes: &[u8]) -> String {
    let mut s = String::with_capacity(bytes.len());
    for &b in bytes {
        if b < 128 {
            s.push(b as char);
        } else {
            let cp = MAC_ROMAN_HIGH[(b - 128) as usize];
            if let Some(ch) = char::from_u32(cp) {
                s.push(ch);
            }
        }
    }
    s
}
