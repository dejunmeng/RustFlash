//! `util/OldProjectReader.as` 的 Rust 移植：把旧版 `.sb` 对象表装配为运行时项目对象。
//!
//! 主要行为：
//! - 先 `recordSpriteNames` 预记录所有 Sprite 名称（供脚本参数中的对象引用转换）；
//! - 按对象表顺序装配 Stage / Sprite 的变量、脚本、媒体、列表、舞台属性；
//! - 按原版 `setMedia` 规则：声音恒被替换为旧媒体中的声音；造型仅在新造型列表非空时替换，
//!   当前造型通过 `indexOf` 对应旧对象引用（找不到时为 -1 → `showCostume(-1)`）；
//! - 精灵坐标：`setScratchXY(bounds.x + rotCenterX - 240, 180 - (bounds.y + rotCenterY))`；
//! - 缩放沿用原版怪癖：`scaleX` 与 `scaleY` 都取旧 Scale 点（fixed Point）的第 0 个元素；
//! - 方向：`setDirection(oldDirection - 270)`（旧格式 0° 为向右，需转换为 Scratch 方向）；
//! - Watcher：仅变量监视器（`cmd == "getVar:"`）会挂到目标对象的同名变量 `watcher` 上；
//! - Stage/ListWatcher 的 `lists` 字段按 `[名称?, ListWatcher记录, ...]` 成对解析。

use crate::blocks::{BlockIO, BlockRef};
use crate::json::Json;
use crate::obj_reader::{
    as_bool, as_number, deval, decode_costume_from_table, decode_sound_from_table, is_null_value,
    DeVal, ObjRecord, ObjVal,
};
use crate::project_io::LoadedProject;
use crate::scratch::obj::{ListData, ListRef, ObjRef, ScratchObj, Variable};
use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

pub struct OldProjectReader;

impl OldProjectReader {
    /// 对应 `OldProjectReader.extractProject`。
    pub fn extract_project(table: &[ObjRecord]) -> Option<LoadedProject> {
        let stage = ScratchObj::new_stage();
        let mut built: HashMap<usize, ObjRef> = HashMap::new();
        let mut sprite_order: Vec<usize> = Vec::new();
        let mut submorphs_deval: Vec<DeVal> = Vec::new();
        let mut library_order: Vec<DeVal> = Vec::new();
        let mut stage_idx: Option<usize> = None;

        // recordSpriteNames：先记录所有 Sprite 的 objName（用于脚本中的对象引用转名）。
        let mut sprite_names: HashMap<usize, String> = HashMap::new();
        for (idx, rec) in table.iter().enumerate() {
            if rec.class_id == 124 {
                if let Some(v) = rec.fields.get(6) {
                    let name = deval(table, v).to_scratch_string();
                    sprite_names.insert(idx, name);
                }
            }
        }

        for (idx, rec) in table.iter().enumerate() {
            let class_id = rec.class_id;
            if class_id == 125 {
                let f = &rec.fields;
                stage_idx = Some(idx);
                let mut st = stage.borrow_mut();
                st.obj_name = f
                    .get(6)
                    .map(|v| deval(table, v).to_scratch_string())
                    .unwrap_or_else(|| "Stage".to_string());
                st.variables = build_vars(table, f.get(7));
                st.scripts = build_scripts(table, f.get(8));
                apply_media(table, &mut st, f.get(10), f.get(11));
                if let Some(sd) = st.stage.as_mut() {
                    if f.len() > 18 {
                        if let Some(v) = f.get(18) {
                            sd.tempo_bpm = as_number(table, v).unwrap_or(60.0);
                        }
                    }
                }
                if f.len() > 20 {
                    st.lists = build_lists(table, f.get(20), &st.obj_name);
                }
                drop(st);
                // 保存待后续解析的 stage 字段（submorphs/library order）。
                if let Some(v) = f.get(2) {
                    if let DeVal::Array(a) = deval(table, v) {
                        submorphs_deval = a;
                    }
                }
                if f.len() > 16 {
                    if let Some(v) = f.get(16) {
                        if let DeVal::Array(a) = deval(table, v) {
                            library_order = a;
                        }
                    }
                }
                built.insert(idx, stage.clone());
            } else if class_id == 124 {
                let f = &rec.fields;
                let name = sprite_names
                    .get(&idx)
                    .cloned()
                    .unwrap_or_else(|| "Sprite".to_string());
                let sprite = ScratchObj::new_sprite(&name);
                {
                    let mut sp = sprite.borrow_mut();
                    sp.obj_name = name.clone();
                    sp.variables = build_vars(table, f.get(7));
                    sp.scripts = build_scripts(table, f.get(8));
                    apply_media(table, &mut sp, f.get(10), f.get(11));

                    // visible = (field4 & 1) == 0
                    let flags = f
                        .get(4)
                        .and_then(|v| as_number(table, v))
                        .unwrap_or(0.0) as i64;
                    sp.visible = (flags & 1) == 0;

                    // scaleX / scaleY 都取 row[16]（field13）的第 0 项（保留原版怪癖）。
                    let scale = f
                        .get(13)
                        .and_then(|v| match deval(table, v) {
                            DeVal::Array(a) => Some(a),
                            _ => None,
                        })
                        .unwrap_or_default();
                    let s0 = scale
                        .get(0)
                        .map(|v| v.to_scratch_number())
                        .unwrap_or(1.0);

                    let rot_style = f
                        .get(15)
                        .map(|v| deval(table, v).to_scratch_string())
                        .unwrap_or_else(|| "normal".to_string());
                    let raw_dir = f
                        .get(14)
                        .and_then(|v| as_number(table, v))
                        .unwrap_or(0.0);
                    if let Some(sd) = sp.sprite.as_mut() {
                        sd.scale_x = s0;
                        sd.scale_y = s0;
                        sd.rotation_style = rot_style;
                        sd.set_direction(raw_dir - 270.0);
                    }
                    if f.len() > 18 {
                        if let Some(v) = f.get(18) {
                            if let Some(sd) = sp.sprite.as_mut() {
                                sd.is_draggable = as_bool(table, v).unwrap_or(false);
                            }
                        }
                    }
                    if f.len() > 20 {
                        sp.lists = build_lists(table, f.get(20), &sp.obj_name);
                    }

                    // setScratchXY(bounds.x + currentCostume.rotationCenterX - 240,
                    //              180 - (bounds.y + currentCostume.rotationCenterY))
                    let bounds = f
                        .get(0)
                        .map(|v| deval(table, v))
                        .and_then(|d| match d {
                            DeVal::Array(a) => Some(a),
                            _ => None,
                        })
                        .unwrap_or_default();
                    let bx = bounds
                        .get(0)
                        .map(|v| v.to_scratch_number())
                        .unwrap_or(0.0);
                    let by = bounds
                        .get(1)
                        .map(|v| v.to_scratch_number())
                        .unwrap_or(0.0);
                    let (rcx, rcy) = sp
                        .current_costume()
                        .map(|c| (c.rotation_center_x, c.rotation_center_y))
                        .unwrap_or((0.0, 0.0));
                    if let Some(sd) = sp.sprite.as_mut() {
                        sd.set_scratch_xy(bx + rcx - 240.0, 180.0 - (by + rcy));
                    }
                }
                built.insert(idx, sprite.clone());
                sprite_order.push(idx);
            }
        }

        // recordSpriteLibraryOrder：旧 stage 的 library order 数组决定精灵库顺序。
        for (order, item) in library_order.iter().enumerate() {
            if let DeVal::Record(ri) = item {
                if let Some(obj) = built.get(ri) {
                    if let Some(sd) = obj.borrow_mut().sprite.as_mut() {
                        sd.index_in_library = order as i32;
                    }
                }
            }
        }

        // 原版倒序 addChild 到 stagePane；最终 children（以及 sprites()）为逆序。
        let mut sprites: Vec<ObjRef> = Vec::new();
        for item in submorphs_deval.iter().rev() {
            if let DeVal::Record(ri) = item {
                let Some(rec) = table.get(*ri) else { continue };
                if rec.class_id == 124 {
                    if let Some(obj) = built.get(ri) {
                        sprites.push(obj.clone());
                    }
                }
            }
        }
        // 若旧文件未在 submorphs 列出精灵，仍把已装配精灵补入，避免丢对象。
        if sprites.is_empty() && !sprite_order.is_empty() {
            for ri in &sprite_order {
                if let Some(obj) = built.get(ri) {
                    sprites.push(obj.clone());
                }
            }
        }

        // fixWatchers：变量监视器挂到对应变量的 watcher 标记上。
        fix_variable_watchers(table, &built, &submorphs_deval);
        let watchers = build_watchers(table, &submorphs_deval);

        // 保留未使用告警消除：stage_idx 用于调试/文档目的。
        let _ = stage_idx;
        Some(LoadedProject {
            stage,
            sprites,
            watchers,
        })
    }
}

/// 解析旧 `variables` 数组（`[name, value, name, value, ...]`）。
fn build_vars(table: &[ObjRecord], field: Option<&ObjVal>) -> Vec<Variable> {
    let Some(v) = field else {
        return Vec::new();
    };
    let DeVal::Array(items) = deval(table, v) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    let mut i = 0usize;
    while i + 1 < items.len() {
        let name = items[i].to_scratch_string();
        let value = items[i + 1].to_value();
        out.push(Variable::new(&name, value));
        i += 2;
    }
    out
}

/// 解析旧 `lists` 数组：`[listName?, ListWatcherRef, ...]` 成对出现，目标恒为拥有者对象。
fn build_lists(table: &[ObjRecord], field: Option<&ObjVal>, owner_name: &str) -> Vec<ListRef> {
    let Some(v) = field else {
        return Vec::new();
    };
    let DeVal::Array(items) = deval(table, v) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    let mut i = 0usize;
    while i + 1 < items.len() {
        if let DeVal::Record(ri) = &items[i + 1] {
            if let Some(rec) = table.get(*ri) {
                if rec.class_id == 175 {
                    if let Some(list) = decode_list_watcher(table, rec, owner_name) {
                        out.push(list);
                    }
                }
            }
        }
        i += 2;
    }
    out
}

/// 对应 `ObjReader.initListWatchers` + `buildLists`：从 class 175 记录装配 ListData。
fn decode_list_watcher(
    table: &[ObjRecord],
    rec: &ObjRecord,
    owner_name: &str,
) -> Option<ListRef> {
    let f = &rec.fields;
    let bounds = f
        .get(0)
        .map(|v| deval(table, v))
        .and_then(|d| match d {
            DeVal::Array(a) => Some(a),
            _ => None,
        })
        .unwrap_or_default();
    let b0 = bounds.get(0).map(|v| v.to_scratch_number()).unwrap_or(0.0);
    let b1 = bounds.get(1).map(|v| v.to_scratch_number()).unwrap_or(0.0);
    let b2 = bounds.get(2).map(|v| v.to_scratch_number()).unwrap_or(0.0);
    let b3 = bounds.get(3).map(|v| v.to_scratch_number()).unwrap_or(0.0);
    let owner_null = f
        .get(1)
        .map(|v| is_null_value(table, v))
        .unwrap_or(true);
    let (x, y) = if owner_null {
        (5.0, 5.0)
    } else {
        (b0 + 1.0, b1 + 1.0)
    };
    // AS3 setWidthHeight(int, int)：参数转换为 int（截断）。
    let width = (b2 - b0 - 2.0) as i32 as f64;
    let height = (b3 - b1 - 2.0) as i32 as f64;
    let name = f
        .get(8)
        .map(|v| deval(table, v).to_scratch_string())
        .unwrap_or_default();
    let contents = f
        .get(9)
        .map(|v| match deval(table, v) {
            DeVal::Array(a) => a.iter().map(|x| x.to_value()).collect(),
            _ => Vec::new(),
        })
        .unwrap_or_default();
    let target_name = f
        .get(10)
        .and_then(|v| match deval(table, v) {
            DeVal::Record(ri) => record_obj_name(table, ri),
            _ => None,
        })
        .unwrap_or_else(|| owner_name.to_string());
    let data = ListData {
        list_name: name,
        contents,
        visible: true,
        x,
        y,
        width,
        height,
        is_persistent: false,
        target_name: Some(target_name),
        watcher_id: None,
    };
    Some(Rc::new(RefCell::new(data)))
}

/// 对应 `OldProjectReader.buildScripts`：每个脚本 `[point, blockArray]`。
fn build_scripts(table: &[ObjRecord], field: Option<&ObjVal>) -> Vec<BlockRef> {
    let Some(v) = field else {
        return Vec::new();
    };
    let DeVal::Array(scripts) = deval(table, v) else {
        return Vec::new();
    };
    // 原版：if (!(param1[0] is Array)) return [];
    if !matches!(scripts.first(), Some(DeVal::Array(_))) {
        return Vec::new();
    }
    let mut out = Vec::new();
    for sc in scripts {
        let DeVal::Array(parts) = sc else { continue };
        if parts.len() < 2 {
            continue;
        }
        let pos = match &parts[0] {
            DeVal::Array(a) => a,
            _ => continue,
        };
        let x = pos.get(0).map(|v| v.to_scratch_number()).unwrap_or(0.0);
        let y = pos.get(1).map(|v| v.to_scratch_number()).unwrap_or(0.0);
        let json = parts[1].to_json(table);
        let Json::Array(arr) = json else { continue };
        if let Some(head) = BlockIO::array_to_stack(&arr, false) {
            {
                let mut b = head.borrow_mut();
                b.x = x;
                b.y = y;
            }
            out.push(head);
        }
    }
    out
}

/// 对应 `ScratchObj.setMedia(param1, param2)`。
fn apply_media(
    table: &[ObjRecord],
    target: &mut ScratchObj,
    media_field: Option<&ObjVal>,
    current_field: Option<&ObjVal>,
) {
    let media_items = media_field
        .map(|v| match deval(table, v) {
            DeVal::Array(a) => a,
            _ => Vec::new(),
        })
        .unwrap_or_default();
    let mut costumes = Vec::new();
    let mut costume_recs: Vec<usize> = Vec::new();
    let mut sounds = Vec::new();
    for item in media_items {
        let DeVal::Record(ri) = item else { continue };
        let Some(rec) = table.get(ri) else { continue };
        match rec.class_id {
            162 => {
                if let Some(c) = decode_costume_from_table(table, ri) {
                    costumes.push(c);
                    costume_recs.push(ri);
                }
            }
            164 => {
                if let Some(s) = decode_sound_from_table(table, ri) {
                    sounds.push(s);
                }
            }
            _ => {}
        }
    }
    target.sounds = sounds;
    if !costumes.is_empty() {
        target.costumes = costumes;
    }
    // 当前造型对应 param2：旧对象引用；在新 costumes 数组里按记录索引匹配。
    let current_rec = current_field.and_then(|v| match deval(table, v) {
        DeVal::Record(ri) => Some(ri),
        _ => None,
    });
    let found: i32 = if !costume_recs.is_empty() && matches!(current_rec, Some(_)) {
        let cr = current_rec.unwrap();
        costume_recs
            .iter()
            .position(|x| *x == cr)
            .map(|i| i as i32)
            .unwrap_or(-1)
    } else {
        -1
    };
    target.current_costume_index = if found < 0 { 0.0 } else { found as f64 };
    target.show_costume(found as f64);
}

/// 旧对象表记录（class 124 Sprite / 125 Stage）的对象名（字段6）。
fn record_obj_name(table: &[ObjRecord], idx: usize) -> Option<String> {
    let rec = table.get(idx)?;
    if rec.class_id != 124 && rec.class_id != 125 {
        return None;
    }
    rec.fields
        .get(6)
        .map(|v| deval(table, v).to_scratch_string())
}

/// 对应 `ObjReader.initWatchers` + `OldProjectReader` 中舞台 children 的 Watcher 子对象。
///
/// 原版顺序：`OldProjectReader.extractProject` 按 submorphs 逆序 `addChild`，
/// 因此这里也逆序遍历舞台 submorphs，只保留 class 155 的 Watcher 记录。
fn build_watchers(table: &[ObjRecord], submorphs: &[DeVal]) -> Vec<crate::watchers::Watcher> {
    let mut out = Vec::new();
    for item in submorphs.iter().rev() {
        let DeVal::Record(ri) = item else { continue };
        let Some(rec) = table.get(*ri) else { continue };
        if rec.class_id != 155 {
            continue;
        }
        let f = &rec.fields;
        // 字段0(row3)：bounds [x, y, w, h]；只取 x/y 作为 Watcher 坐标。
        let bounds = f
            .get(0)
            .map(|v| deval(table, v))
            .and_then(|d| match d {
                DeVal::Array(a) => Some(a),
                _ => None,
            })
            .unwrap_or_default();
        let x = bounds.first().map(|v| v.to_scratch_number()).unwrap_or(0.0);
        let y = bounds.get(1).map(|v| v.to_scratch_number()).unwrap_or(0.0);

        // 字段13(row16)：label TextField 记录（class 105），其 field8 是标签文本。
        let label = f
            .get(13)
            .and_then(|v| match deval(table, v) {
                DeVal::Record(ridx) => table.get(ridx),
                _ => None,
            })
            .and_then(|label_rec| label_rec.fields.get(8))
            .map(|v| deval(table, v).to_scratch_string())
            .unwrap_or_default();

        // 字段14(row17)：readout 记录（class 106）：
        // field8 = 初始读数字符串（只用于 setSliderMinMax 的第三个参数），
        // field10 = target、field11 = cmd、field13 = param。
        let readout_rec = f.get(14).and_then(|v| match deval(table, v) {
            DeVal::Record(ridx) => table.get(ridx),
            _ => None,
        });
        let Some(readout_rec) = readout_rec else { continue };
        let current_text = readout_rec
            .fields
            .get(8)
            .map(|v| deval(table, v).to_scratch_number())
            .unwrap_or(0.0);
        let target_name = readout_rec
            .fields
            .get(10)
            .and_then(|v| match deval(table, v) {
                DeVal::Record(ti) => record_obj_name(table, ti),
                _ => None,
            });
        let cmd = readout_rec
            .fields
            .get(11)
            .map(|v| match deval(table, v) {
                DeVal::Null => String::new(),
                d => d.to_scratch_string(),
            })
            .unwrap_or_default();
        let param = readout_rec.fields.get(13).and_then(|v| match deval(table, v) {
            DeVal::Null => None,
            d => Some(d.to_scratch_string()),
        });

        // 字段15(row18)：frame 记录（class 173）：field3 = fillColor，field0 = bounds。
        let frame_rec = f.get(15).and_then(|v| match deval(table, v) {
            DeVal::Record(fr) => table.get(fr),
            _ => None,
        });
        let color = frame_rec
            .and_then(|fr| fr.fields.get(3))
            .map(|v| deval(table, v).to_scratch_number())
            .unwrap_or(crate::specs::VARIABLE_COLOR as f64) as i64 as i32;
        let frame_height = frame_rec
            .and_then(|fr| fr.fields.get(0))
            .map(|v| match deval(table, v) {
                DeVal::Array(a) => {
                    let top = a.get(1).map(|x| x.to_scratch_number()).unwrap_or(0.0);
                    let bottom = a.get(3).map(|x| x.to_scratch_number()).unwrap_or(0.0);
                    bottom - top
                }
                _ => 0.0,
            })
            .unwrap_or(0.0);

        let mut w = crate::watchers::Watcher::new();
        w.init_watcher(target_name, &cmd, param, color, &label);
        w.x = x;
        w.y = y;
        if rec.version > 3 {
            let min = f
                .get(20)
                .map(|v| deval(table, v).to_scratch_number())
                .unwrap_or(0.0);
            let max = f
                .get(21)
                .map(|v| deval(table, v).to_scratch_number())
                .unwrap_or(100.0);
            w.set_slider_min_max(min, max, current_text);
        }
        let has_slider = f
            .get(16)
            .map(|v| !is_null_value(table, v))
            .unwrap_or(false);
        let mode = if has_slider {
            crate::watchers::SLIDER_MODE
        } else if frame_height <= 14.0 {
            crate::watchers::NORMAL_MODE
        } else {
            crate::watchers::LARGE_MODE
        };
        w.set_mode(mode);
        out.push(w);
    }
    out
}

/// 对应 `OldProjectReader.fixWatchers`：把 Watcher 的 cmd/param/target 与目标变量匹配。
fn fix_variable_watchers(
    table: &[ObjRecord],
    built: &HashMap<usize, ObjRef>,
    submorphs: &[DeVal],
) {
    for item in submorphs {
        let DeVal::Record(ri) = item else { continue };
        let Some(rec) = table.get(*ri) else { continue };
        if rec.class_id != 155 {
            continue;
        }
        let f = &rec.fields;
        // row17 = field14：UpdatingString 读数器
        let readout = f
            .get(14)
            .and_then(|v| match deval(table, v) {
                DeVal::Record(ridx) => table.get(ridx),
                _ => None,
            });
        let Some(readout) = readout else { continue };
        // 读数器字段：row13 = field10 target，row14 = field11 cmd，row16 = field13 param。
        let target_idx = readout
            .fields
            .get(10)
            .and_then(|v| match deval(table, v) {
                DeVal::Record(ridx) => Some(ridx),
                _ => None,
            });
        let cmd = readout
            .fields
            .get(11)
            .map(|v| deval(table, v).to_scratch_string())
            .unwrap_or_default();
        let param = readout
            .fields
            .get(13)
            .map(|v| deval(table, v).to_scratch_string())
            .unwrap_or_default();
        if cmd != "getVar:" {
            continue;
        }
        let Some(ti) = target_idx else { continue };
        let Some(target) = built.get(&ti) else { continue };
        let mut tv = target.borrow_mut();
        for var in tv.variables.iter_mut() {
            if var.name == param {
                var.watcher = Some(*ri as u64 + 1);
            }
        }
    }
}


#[cfg(test)]
mod tests {
    use super::*;
    use crate::blocks::block_arg::BlockArg;
    use crate::project_io::decode_old_project_from_data;
    use crate::watchers::Watcher;
    use crate::value::Value;
    use std::path::PathBuf;

    fn load_sample(rel: &str) -> LoadedProject {
        let mut path = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
        path.push("..");
        path.push("..");
        path.push("web/samples");
        let file_name = std::path::Path::new(rel)
            .file_name()
            .expect("sample file name");
        path.push(file_name);
        let data = std::fs::read(&path)
            .unwrap_or_else(|e| panic!("read {}: {e}", path.display()));
        decode_old_project_from_data(&data)
            .unwrap_or_else(|| panic!("decode old project {}", path.display()))
    }

    #[test]
    fn old_project_pong_bitmap_and_script() {
        let loaded = load_sample("Games/4 Pong.sb");
        {
            let st = loaded.stage.borrow();
            assert_eq!(st.obj_name, "Background");
            assert_eq!(st.costumes.len(), 1);
            let costume = &st.costumes[0];
            assert_eq!(costume.costume_name, "red bottom");
            let bmp = costume.bitmap.as_ref().expect("Pong stage bitmap");
            assert_eq!((bmp.width, bmp.height), (480, 360));
            // 480x360 背景：上方 347 行白色（480*347=166560）+ 底部 13 行红色
            // 横条（480*13=6240）；像素数组从下标 0 顺序解码，无透明像素。
            let red = bmp.pixels.iter().filter(|&&p| p == 0xFFFF0000).count();
            let white = bmp.pixels.iter().filter(|&&p| p == 0xFFFFFFFF).count();
            let transparent = bmp.pixels.iter().filter(|&&p| p == 0).count();
            assert_eq!(red, 6240);
            assert_eq!(white, 166560);
            assert_eq!(transparent, 0);
            assert_eq!(red + white + transparent, 480 * 360);
            assert_eq!(bmp.pixels[0], 0xFFFFFFFF);
            assert_eq!(bmp.pixels[347 * 480], 0xFFFF0000);
            assert!(st.stage.as_ref().unwrap().info.get("thumbnail").is_none());
        }
        assert_eq!(loaded.sprites.len(), 2);

        let ball = loaded.sprites[0].borrow();
        assert_eq!(ball.obj_name, "ball");
        assert_eq!(ball.scripts.len(), 3);
        assert_eq!(ball.sounds.len(), 1);
        let sound = &ball.sounds[0];
        assert_eq!(sound.sound_name, "water_drop");
        assert_eq!(sound.format, "squeak");
        assert_eq!(sound.rate, 22050);
        assert_eq!(sound.sample_count, 12160);
        let sd = ball.sprite.as_ref().unwrap();
        assert!((sd.direction - 169.0459).abs() < 0.01);
        assert_eq!(sd.scale_x, 1.0 + BlockArg::EPSILON);
        assert_eq!(sd.scale_y, 1.0 + BlockArg::EPSILON);
        assert_eq!(sd.rotation_style, "none");
        assert!((sd.scratch_x + 17.22).abs() < 0.05);
        assert!((sd.scratch_y - 134.0).abs() < 0.05);
        // 旧脚本参数中的对象引用应转换为对象名
        let mut found_touching_name = false;
        for script in &ball.scripts {
            let root = script.borrow().clone();
            let mut stack = vec![root];
            while let Some(b) = stack.pop() {
                if b.op == "touching:" {
                    if let Some(arg) = b.args.first() {
                        if let Some(v) = arg.literal_value() {
                            if v.to_string_value() == "paddle" {
                                found_touching_name = true;
                            }
                        }
                    }
                }
                for arg in &b.args {
                    if let Some(nested) = arg.as_block() {
                        stack.push(nested.borrow().clone());
                    }
                }
                if let Some(n) = &b.next_block {
                    stack.push(n.borrow().clone());
                }
                if let Some(sub) = &b.sub_stack1 {
                    stack.push(sub.borrow().clone());
                }
                if let Some(sub) = &b.sub_stack2 {
                    stack.push(sub.borrow().clone());
                }
            }
        }
        assert!(found_touching_name, "touching object ref should become paddle");
        drop(ball);

        let paddle = loaded.sprites[1].borrow();
        assert_eq!(paddle.obj_name, "paddle");
        assert_eq!(paddle.scripts.len(), 1);
        let sd = paddle.sprite.as_ref().unwrap();
        assert!((sd.direction - 90.0).abs() < 1e-6);
        assert!((sd.scratch_x).abs() < 0.05);
        assert!((sd.scratch_y - 24.0).abs() < 0.05);
    }

    #[test]
    fn old_project_pong_squeak_prepare_to_save() {
        let loaded = load_sample("Games/4 Pong.sb");
        let ball = loaded.sprites[0].borrow_mut();
        let mut sound = ball.sounds[0].clone();
        sound.prepare_to_save();
        assert_eq!(sound.format, "adpcm");
        assert_eq!(sound.bits_per_sample, 4);
        assert_eq!(sound.sample_count, 12160);
        let data = sound.sound_data.as_ref().unwrap();
        assert!(crate::scratch::sound::ScratchSound::is_wav(data));
        let info = crate::scratch::sound::parse_wav_info(data).unwrap();
        assert_eq!(info.encoding, 17);
        assert_eq!(info.sample_count, 12160);
        assert_eq!(info.samples_per_second, 22050);
        assert!(sound.md5.as_deref().unwrap().ends_with(".wav"));
        let mut again = sound.clone();
        let samples = again.get_samples();
        // 512 字节块 / 1017 样本每块：12160 样本需要 12 块，共 12*1017 样本
        assert_eq!(samples.len(), 12 * 1017);
    }

    #[test]
    fn old_project_ideas_lists_and_sprite_flags() {
        let loaded = load_sample("Animation/2 Ideas.sb");
        {
            let st = loaded.stage.borrow();
            assert_eq!(st.lists.len(), 1);
            let list = st.lists[0].borrow();
            assert_eq!(list.list_name, "ideas");
            assert_eq!(list.contents.len(), 25);
            assert!(list.contents[0].to_string_value().starts_with("I could try clicking"));
            assert_eq!(
                list.contents[24].to_string_value(),
                "I could make a project about a poem"
            );
        }
        assert_eq!(loaded.sprites.len(), 2);
        let boy = loaded.sprites.iter().find(|o| o.borrow().obj_name == "boy").unwrap();
        let boy = boy.borrow();
        let sd = boy.sprite.as_ref().unwrap();
        assert!((sd.direction + 90.0).abs() < 1e-6);
        assert_eq!(sd.rotation_style, "leftRight");
        assert!(sd.is_draggable);
        assert_eq!(sd.scale_x, 1.0 + BlockArg::EPSILON);
    }

    #[test]
    fn old_project_wheee_watchers_and_list_layout() {
        let loaded = load_sample("Interactive Art/6 WHEEE.sb");
        assert_eq!(loaded.watchers.len(), 2);
        let speed = loaded
            .watchers
            .iter()
            .find(|w| w.cmd == "getVar:" && w.param_str() == "speed")
            .expect("speed watcher");
        assert_eq!(speed.target_name.as_deref(), Some("Background"));
        assert_eq!(speed.label, "speed");
        assert_eq!(speed.mode, crate::watchers::SLIDER_MODE);
        assert_eq!((speed.x, speed.y), (8.0, 31.0));
        assert_eq!((speed.slider_min, speed.slider_max), (0.0, 40.0));
        assert!(speed.is_discrete); // readout 初始文本 "24" 也是整数
        assert!(speed.slider_visible && speed.knob_visible);
        assert_eq!(speed.frame.h, 31);
        assert_eq!(speed.readout.contents, ""); // 旧格式不把 readout 文本直接写入 UI
        assert_eq!(speed.knob_x, 6.0);
        assert_eq!(speed.knob_y, 19.0);
        let turn = loaded
            .watchers
            .iter()
            .find(|w| w.param_str() == "turnyness")
            .expect("turnyness watcher");
        assert_eq!((turn.slider_min, turn.slider_max), (-45.0, 45.0));
        assert_eq!(turn.mode, crate::watchers::SLIDER_MODE);
        // fixWatchers：目标变量 watcher 指针（record index + 1）
        let stage = loaded.stage.borrow();
        let sv = stage.own_var("speed").unwrap();
        assert!(sv.watcher.is_some());
        // ListWatcher 布局辅助：原版构造 setWidthHeight(100,200) + 标题/计数
        let mut list = ListData::new_watcher(
            "melody",
            vec![Value::String("60".into()), Value::String("64".into())],
            Some("Stage".into()),
        );
        assert_eq!((list.width, list.height), (100.0, 200.0));
        assert!(list.visible);
        assert_eq!(list.title_text(true), "melody");
        assert_eq!(list.title_text(false), "Stage melody");
        assert_eq!(list.element_count_text(), "length: 2");
        assert_eq!(list.first_visible_index_after_scroll(1), 1);
        assert_eq!(list.export_list_text(), "60\n64");
        list.set_width_height(120.0 as i32, 220.0 as i32);
        let layout = list.layout(true);
        assert_eq!(layout.cell_pane_x, 1.0);
        assert_eq!(layout.mask_w, 103.0);
        assert_eq!(layout.mask_h, 178.0);
        assert_eq!(layout.scrollbar_x, 108.0);
    }

    #[test]
    fn old_project_watcher_step_updates_readout_and_slider_writes_var() {
        let loaded = load_sample("Interactive Art/6 WHEEE.sb");
        let mut interp = crate::interpreter::Interpreter::new();
        interp.install_loaded_project(loaded);
        assert_eq!(interp.watchers.len(), 2);
        interp.step_runtime();
        let speed_idx = interp
            .watchers
            .iter()
            .position(|w| w.param_str() == "speed")
            .unwrap();
        assert_eq!(interp.watchers[speed_idx].readout.contents, "24");
        assert_eq!(interp.watchers[speed_idx].last_value, Some(Value::Number(24.0)));
        // 滑块设置变量并四舍五入（离散）
        let stage = interp.stage.clone();
        let mut w = interp.watchers[speed_idx].clone();
        w.set_slider_value(12.6, &mut interp);
        assert_eq!(w.readout.contents, "13");
        assert_eq!(interp.lookup_var(&stage, "speed"), Some(Value::Number(13.0)));
        // 连续模式四舍五入到 0.01
        w.is_discrete = false;
        w.set_slider_value(12.345, &mut interp);
        assert_eq!(w.readout.contents, "12.35");
        interp.watchers[speed_idx] = w;
        // 更新 step：浮点读数会 round 到 1/1000
        let mut speed_watcher = interp.watchers[speed_idx].clone();
        speed_watcher.show_value(&Value::Number(24.5678));
        assert_eq!(speed_watcher.readout.contents, "24.568");
        // 隐藏 watcher 不参与 step
        let mut hidden = Watcher::new();
        hidden.init_for_var("Background", "speed", true);
        hidden.visible = false;
        interp.watchers.push(hidden);
        interp.step_runtime();
        assert_eq!(interp.watchers.last().unwrap().readout.contents, "");
        // removeObsoleteWatchers 移除 target 不存在的监视器
        let mut bad = Watcher::new();
        bad.init_watcher(Some("NoSuch".into()), "timer", None, 0, "x");
        interp.watchers.push(bad);
        interp.remove_obsolete_watchers();
        assert!(interp.watchers.iter().all(|w| w.target_name.as_deref() != Some("NoSuch")));
    }

    #[test]
    fn old_project_trampoline_sounds() {
        let loaded = load_sample("Animation/3 Trampoline.sb");
        let tramp = loaded
            .sprites
            .iter()
            .find(|o| o.borrow().obj_name == "Trampoline")
            .unwrap();
        let tramp = tramp.borrow();
        let sound = &tramp.sounds[0];
        assert_eq!(sound.sound_name, "pop");
        assert_eq!(sound.format, "squeak");
        assert_eq!(sound.sample_count, 512);
        assert_eq!(sound.rate, 11025);
    }
}
