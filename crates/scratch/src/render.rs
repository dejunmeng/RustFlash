//! Scratch 舞台的软件光栅化（`ScratchStage.updateImage` + `BitmapData.draw`
//! 的最小纯 Rust 实现），用于无头测试、FLV 录制帧与 wasm 演示。
//!
//! 性能说明：渲染热路径避免逐像素调用 `sin_cos`/`rem_euclid`，每个精灵每帧
//! 只建立一次仿射逆变换，背景每行只计算一次源坐标；`touching color?` 使用
//! 目标包围盒对应的 ROI 区域渲染，避免每次检测都重绘整个 480×360 舞台。

use crate::flash::BitmapData;
use crate::interpreter::Interpreter;
use crate::scratch::obj::{FilterPack, ObjRef, ScratchObj, STAGE_H, STAGE_W};

/// 把一张 ARGB 位图按 alpha 混合写入目标像素。
#[inline]
pub fn blend_pixel(dst: &mut u32, src: u32) {
    let sa = ((src >> 24) & 0xFF) as u32;
    if sa == 0 {
        return;
    }
    if sa == 255 {
        *dst = src;
        return;
    }
    let da = ((*dst >> 24) & 0xFF) as u32;
    let sr = (src >> 16) & 0xFF;
    let sg = (src >> 8) & 0xFF;
    let sb = src & 0xFF;
    let dr = (*dst >> 16) & 0xFF;
    let dg = (*dst >> 8) & 0xFF;
    let db = *dst & 0xFF;
    let inv = 255 - sa;
    let out_a = sa + (da * inv) / 255;
    let r = (sr * sa + dr * inv) / 255;
    let g = (sg * sa + dg * inv) / 255;
    let b = (sb * sa + db * inv) / 255;
    *dst = (out_a << 24) | (r << 16) | (g << 8) | b;
}

/// Scratch 2 `BitmapData.threshold` 的颜色容差掩码（0xF0F8F8F0）：R/B 高 4 位、
/// G 高 5 位以及 Alpha 高 4 位相等即视为同色；用于 `touching color` / `color sees`。
#[inline]
pub fn color_matches(pixel: u32, target: u32) -> bool {
    const MASK: u32 = 0xF0F8_F8F0;
    let p = (pixel | 0xFF00_0000) & MASK;
    let t = target & MASK;
    p == t
}

/// 精灵的逆仿射采样器：构造时一次性算好 `sin/cos` 与缩放，逐像素只做乘加。
struct SpriteSampler<'a> {
    bmp: &'a BitmapData,
    a: f64,
    b: f64,
    c: f64,
    d: f64,
    ox: f64,
    oy: f64,
    cx: f64,
    cy: f64,
    flipped: bool,
}

impl<'a> SpriteSampler<'a> {
    fn new(ob: &'a ScratchObj) -> Option<Self> {
        let sp = ob.sprite.as_ref()?;
        let costume = ob.current_costume()?;
        let bmp = costume.bitmap.as_ref()?;
        if bmp.width == 0 || bmp.height == 0 {
            return None;
        }
        let px = STAGE_W / 2.0 + sp.scratch_x.round();
        let py = STAGE_H / 2.0 - sp.scratch_y.round();
        // 与 `ScratchObj::sprite_stage_to_local` 完全一致：先旋转 -rotation 再缩放。
        let rot = -sp.rotation.to_radians();
        let (sin_r, cos_r) = rot.sin_cos();
        let sx = if sp.scale_x == 0.0 { 1.0 } else { sp.scale_x };
        let sy = if sp.scale_y == 0.0 { 1.0 } else { sp.scale_y };
        let a = cos_r / sx;
        let b = -sin_r / sx;
        let c = sin_r / sy;
        let d = cos_r / sy;
        let ox = -(a * px + b * py);
        let oy = -(c * px + d * py);
        Some(Self {
            bmp,
            a,
            b,
            c,
            d,
            ox,
            oy,
            cx: costume.rotation_center_x,
            cy: costume.rotation_center_y,
            flipped: sp.is_costume_flipped(),
        })
    }

    /// 舞台坐标处是否有不透明像素；命中返回 ARGB。
    #[inline(always)]
    fn sample(&self, x: f64, y: f64) -> Option<u32> {
        let lx = self.a * x + self.b * y + self.ox;
        let ly = self.c * x + self.d * y + self.oy;
        let px = if self.flipped {
            self.cx - lx
        } else {
            lx + self.cx
        };
        let py = ly + self.cy;
        if px < 0.0 || py < 0.0 {
            return None;
        }
        let px = px.floor() as i64;
        let py = py.floor() as i64;
        if px < 0 || py < 0 || px as u32 >= self.bmp.width || py as u32 >= self.bmp.height {
            return None;
        }
        let c = self.bmp.pixels[(py as u32 * self.bmp.width + px as u32) as usize];
        if (c >> 24) == 0 {
            None
        } else {
            Some(c)
        }
    }
}

/// 渲染完整舞台到 480x360 位图（不透明背景）。
pub fn render_stage_bitmap(interp: &Interpreter) -> BitmapData {
    render_stage_bitmap_excluding(interp, None)
}

/// 渲染舞台，但跳过指定精灵（用于碰撞/颜色检测的 `bitmapWithoutSprite`）。
pub fn render_stage_bitmap_excluding(interp: &Interpreter, skip: Option<&ObjRef>) -> BitmapData {
    render_stage_region_excluding(
        interp,
        skip,
        0,
        0,
        STAGE_W as i32,
        STAGE_H as i32,
    )
}

/// 只渲染舞台的一个矩形区域（世界坐标 `[x0,x1)×[y0,y1)`，输出尺寸即区域大小）。
///
/// 供 `touching color?` 使用：只重绘目标精灵包围盒覆盖的区域，而不是整幅舞台。
pub fn render_stage_region_excluding(
    interp: &Interpreter,
    skip: Option<&ObjRef>,
    x0: i32,
    y0: i32,
    x1: i32,
    y1: i32,
) -> BitmapData {
    let x0 = x0.clamp(0, STAGE_W as i32);
    let y0 = y0.clamp(0, STAGE_H as i32);
    let x1 = x1.clamp(x0, STAGE_W as i32);
    let y1 = y1.clamp(y0, STAGE_H as i32);
    if x1 <= x0 || y1 <= y0 {
        return BitmapData::new(0, 0);
    }
    let rw = (x1 - x0) as u32;
    let rh = (y1 - y0) as u32;
    let mut out = BitmapData::new(rw, rh);
    out.pixels.fill(0xFFFF_FFFF);
    // 舞台背景造型（含滚动）与画笔层
    {
        let stage = interp.stage.borrow();
        if let Some(stage_data) = &stage.stage {
            if let Some(costume) = stage.current_costume() {
                if let Some(bmp) = &costume.bitmap {
                    draw_stage_background_region(
                        &mut out,
                        bmp,
                        stage_data.x_scroll,
                        stage_data.y_scroll,
                        x0,
                        y0,
                        x1,
                        y1,
                    );
                }
            }
            // 画笔层合成到背景之上、精灵之下
            if stage_data.pen_layer.width == STAGE_W as u32
                && stage_data.pen_layer.height == STAGE_H as u32
            {
                composite_pen_region(
                    &mut out,
                    &stage_data.pen_layer,
                    x0,
                    y0,
                    x1,
                    y1,
                );
            }
        }
    }
    // 精灵按从底到顶合成
    for obj in &interp.obj_list {
        if let Some(skip_obj) = skip {
            if std::rc::Rc::ptr_eq(obj, skip_obj) {
                continue;
            }
        }
        let ob = obj.borrow();
        if !ob.visible || !ob.is_sprite() {
            continue;
        }
        draw_sprite_onto_region(&mut out, &ob, None, x0, y0, x1, y1);
    }
    // 变量监视器与气泡不参与颜色/碰撞检测（对应 AS3 `invisibleForColorTouching`），
    // 只在完整舞台输出时叠加到最上层。
    if skip.is_none()
        && x0 == 0
        && y0 == 0
        && x1 == STAGE_W as i32
        && y1 == STAGE_H as i32
    {
        draw_watchers(&mut out, interp);
        draw_list_watchers(&mut out, interp);
    }
    out
}

/// 在完整舞台位图上叠加可见的变量/ reporter 监视器（Watcher）。
fn draw_watchers(out: &mut BitmapData, interp: &Interpreter) {
    for w in &interp.watchers {
        if !w.visible {
            continue;
        }
        let ox = w.x.round() as i32;
        let oy = w.y.round() as i32;
        let fw = w.frame.w;
        let fh = w.frame.h;
        if w.frame_visible {
            // 外层灰框
            fill_round_rect(
                out,
                ox,
                oy,
                fw,
                fh,
                w.frame.corner_radius,
                (w.frame.border_color as u32) | 0xFF00_0000,
            );
            fill_round_rect(
                out,
                ox + w.frame.border_width.max(1),
                oy + w.frame.border_width.max(1),
                (fw - 2 * w.frame.border_width.max(1)).max(0),
                (fh - 2 * w.frame.border_width.max(1)).max(0),
                (w.frame.corner_radius - 1).max(0),
                ((w.frame.fill_color as u32) & 0x00FF_FFFF) | 0xFF00_0000,
            );
        }
        if w.label_visible {
            crate::font5x7::draw_text(
                out,
                ox + 4,
                oy + 2,
                &w.label,
                0xFF00_0000,
            );
        }
        // 读数框（彩色内框 + 白色文字）
        let rx = ox + w.readout_x;
        let ry = oy + w.readout_y;
        let rw = w.readout.frame.w;
        let rh = w.readout.frame.h;
        let rfill = ((w.readout.frame.fill_color as u32) & 0x00FF_FFFF) | 0xFF00_0000;
        fill_round_rect(out, rx, ry, rw, rh, w.readout.frame.corner_radius, 0xFFFF_FFFF);
        fill_round_rect(
            out,
            rx + 1,
            ry + 1,
            (rw - 2).max(0),
            (rh - 2).max(0),
            (w.readout.frame.corner_radius - 1).max(0),
            rfill,
        );
        let text = &w.readout.contents;
        let tw = crate::font5x7::text_width(text);
        let tx = rx + (rw - tw) / 2;
        let ty = ry + (rh - crate::font5x7::CELL_H) / 2;
        crate::font5x7::draw_text(out, tx, ty, text, 0xFFFF_FFFF);

        if w.slider_visible && w.slider_width > 0 {
            let sx = ox + w.slider_x;
            let sy = oy + w.slider_y;
            fill_round_rect(out, sx, sy, w.slider_width, 5, 2, 0xFFC0_C0C0);
        }
        if w.knob_visible {
            let cx = ox + w.knob_x.round() as i32 + 5;
            let cy = oy + w.knob_y.round() as i32 + 5;
            fill_circle(out, cx, cy, 5, 0xFF80_8080);
            fill_circle(out, cx, cy, 4, 0xFFFF_FFFF);
        }
    }
}

/// 在完整舞台位图上叠加可见的列表监视器（对应 `ListWatcher`）。
fn draw_list_watchers(out: &mut BitmapData, interp: &Interpreter) {
    for obj in interp.all_objects() {
        let ob = obj.borrow();
        let target_is_stage = ob.is_stage;
        for list_ref in &ob.lists {
            let l = list_ref.borrow();
            if l.visible {
                draw_list_watcher(out, &l, target_is_stage);
            }
        }
    }
}

fn fit_watcher_text(text: &str, max_w: i32) -> String {
    if crate::font5x7::text_width(text) <= max_w {
        return text.to_string();
    }
    let mut out = String::new();
    for ch in text.chars() {
        let mut cand = out.clone();
        cand.push(ch);
        cand.push_str("...");
        if crate::font5x7::text_width(&cand) > max_w {
            break;
        }
        out.push(ch);
    }
    out.push_str("...");
    out
}

/// 绘制单个列表监视器：灰框、标题、行号 + 橙色单元格、底部长度与滚动条。
fn draw_list_watcher(out: &mut BitmapData, l: &crate::scratch::obj::ListData, target_is_stage: bool) {
    let ox = l.x.round() as i32;
    let oy = l.y.round() as i32;
    let w = (l.width.round() as i32).max(60);
    let h = (l.height.round() as i32).max(60);
    // 外框与底色（WatcherFrame(9736593, 12698823, 14, false, 2)）
    fill_round_rect(out, ox, oy, w, h, 14, 0xFF94_9191);
    fill_round_rect(
        out,
        ox + 2,
        oy + 2,
        (w - 4).max(0),
        (h - 4).max(0),
        12,
        0xFFC1_C4C7,
    );
    // 标题（居中，y=2）
    let title = fit_watcher_text(&l.title_text(target_is_stage), (w - 8).max(0));
    let tw = crate::font5x7::text_width(&title);
    crate::font5x7::draw_text(out, ox + (w - tw) / 2, oy + 2, &title, 0xFF00_0000);

    // 单元格区域：cellPane 位于 (1,22)，裁剪尺寸 (w-17, h-42)
    let pane_x = ox + 1;
    let pane_y = oy + 22;
    let pane_w = (w - 17).max(0);
    let pane_h = (h - 42).max(0);
    let cell_num_w = 7i32; // 原版 cellNumWidth(0) 约一个数字宽度
    let cell_x_local = cell_num_w + 14;
    let cell_w = (pane_w - cell_x_local - 1).max(15);
    let frame_h = 21i32;
    let row_stride = 20i32;
    let list_color = (crate::specs::runtime_list_color() as u32 & 0x00FF_FFFF) | 0xFF00_0000;
    let mut row_y = 0i32;
    for (i, val) in l.contents.iter().enumerate() {
        if row_y + frame_h > pane_h + 1 {
            break;
        }
        let text = val.to_string_value();
        let cx = pane_x + cell_x_local;
        let cy = pane_y + row_y;
        // 单元格：白色边框 + 橙色填充
        fill_round_rect(out, cx, cy, cell_w, frame_h, 6, 0xFFFF_FFFF);
        fill_round_rect(
            out,
            cx + 1,
            cy + 1,
            (cell_w - 2).max(0),
            (frame_h - 2).max(0),
            5,
            list_color,
        );
        let fitted = fit_watcher_text(&text, (cell_w - 8).max(0));
        let tx = cx + 4;
        let ty = cy + (frame_h - crate::font5x7::CELL_H) / 2;
        crate::font5x7::draw_text(out, tx, ty, &fitted, 0xFF00_0000);
        // 行号（右对齐到 cell_x_local - 3）
        let num = (i + 1).to_string();
        let nw = crate::font5x7::text_width(&num);
        let nx = pane_x + cell_x_local - 3 - nw;
        let ny = cy + (frame_h - crate::font5x7::CELL_H) / 2;
        crate::font5x7::draw_text(out, nx, ny, &num, 0xFF00_0000);
        row_y += row_stride;
    }
    // 滚动条底线与滑块（仅当内容超出可见区域时显示滑块）
    let sb_x = ox + w - 12;
    let sb_y = oy + 20;
    if pane_h > 0 {
        fill_round_rect(out, sb_x, sb_y, 10, pane_h, 5, 0xFFBE_C1C3);
        let total = l.contents.len();
        let visible_rows = ((pane_h + 1) / row_stride).max(1) as usize;
        if total > visible_rows && visible_rows > 0 {
            let thumb_h = (pane_h * visible_rows as i32 / total as i32).max(10);
            fill_round_rect(out, sb_x, sb_y, 10, thumb_h, 5, 0xFF8F_9295);
        }
    }
    // 底部元素数量（居中，原版 y = frame.h - height + 1）
    let count = l.element_count_text();
    let cw = crate::font5x7::text_width(&count);
    crate::font5x7::draw_text(
        out,
        ox + (w - cw) / 2,
        oy + h - crate::font5x7::CELL_H - 2,
        &count,
        0xFF00_0000,
    );
    // 左下角新增按钮（+），与 IconButton("addItem") 对应；播放模式下只显示不可编辑
    let bx = ox + 2;
    let by = oy + h - 16;
    fill_round_rect(out, bx, by, 14, 14, 7, 0xFF94_9191);
    fill_round_rect(out, bx + 1, by + 1, 12, 12, 6, 0xFFE8_EAEC);
    fill_rect(out, bx + 3, by + 6, 8, 2, 0xFF55_5555);
    fill_rect(out, bx + 6, by + 3, 2, 8, 0xFF55_5555);
}

fn fill_rect(out: &mut BitmapData, x: i32, y: i32, w: i32, h: i32, color: u32) {
    if w <= 0 || h <= 0 {
        return;
    }
    let x0 = x.max(0);
    let y0 = y.max(0);
    let x1 = (x + w).min(out.width as i32);
    let y1 = (y + h).min(out.height as i32);
    if x0 >= x1 || y0 >= y1 {
        return;
    }
    for py in y0..y1 {
        let row = py as u32 * out.width;
        for px in x0..x1 {
            out.pixels[(row + px as u32) as usize] = color;
        }
    }
}

/// 在 ARGB 位图上填充圆角矩形（不透明，越界裁剪）。
fn fill_round_rect(out: &mut BitmapData, x: i32, y: i32, w: i32, h: i32, r: i32, color: u32) {
    if w <= 0 || h <= 0 {
        return;
    }
    let r = r.max(0).min(w / 2).min(h / 2);
    let x0 = x.max(0);
    let y0 = y.max(0);
    let x1 = (x + w).min(out.width as i32);
    let y1 = (y + h).min(out.height as i32);
    if x0 >= x1 || y0 >= y1 {
        return;
    }
    for py in y0..y1 {
        for px in x0..x1 {
            let lx = px - x;
            let ly = py - y;
            let mut inside = true;
            if r > 0 {
                let dx = if lx < r {
                    r - lx - 1
                } else if lx >= w - r {
                    lx - (w - r)
                } else {
                    0
                };
                let dy = if ly < r {
                    r - ly - 1
                } else if ly >= h - r {
                    ly - (h - r)
                } else {
                    0
                };
                if dx > 0 || dy > 0 {
                    // 用像素中心判断圆角
                    let fx = dx as f64;
                    let fy = dy as f64;
                    inside = fx * fx + fy * fy <= (r as f64) * (r as f64);
                }
            }
            if inside {
                out.pixels[(py as u32 * out.width + px as u32) as usize] = color;
            }
        }
    }
}

fn fill_circle(out: &mut BitmapData, cx: i32, cy: i32, radius: i32, color: u32) {
    let r2 = radius * radius;
    let x0 = (cx - radius).max(0);
    let y0 = (cy - radius).max(0);
    let x1 = (cx + radius + 1).min(out.width as i32);
    let y1 = (cy + radius + 1).min(out.height as i32);
    for py in y0..y1 {
        for px in x0..x1 {
            let dx = px - cx;
            let dy = py - cy;
            if dx * dx + dy * dy <= r2 {
                out.pixels[(py as u32 * out.width + px as u32) as usize] = color;
            }
        }
    }
}

/// 舞台背景绘制：只填充输出位图对应的 `[rx0,rx1)×[ry0,ry1)` 世界区域。
fn draw_stage_background_region(
    out: &mut BitmapData,
    bmp: &BitmapData,
    x_scroll: f64,
    y_scroll: f64,
    rx0: i32,
    ry0: i32,
    rx1: i32,
    ry1: i32,
) {
    if bmp.width == 0 || bmp.height == 0 {
        return;
    }
    let rw = (rx1 - rx0) as usize;
    let out_w = out.width as usize;
    let sw = STAGE_W as u32;
    let sh = STAGE_H as u32;
    let big_w = bmp.width.max(sw) as f64;
    let big_h = bmp.height.max(sh) as f64;
    let mut xs = if big_w == 0.0 { 0.0 } else { x_scroll % big_w };
    let mut ys = if big_h == 0.0 { 0.0 } else { y_scroll % big_h };
    if xs < 0.0 {
        xs += big_w;
    }
    if ys < 0.0 {
        ys += big_h;
    }
    let center_dx = if bmp.width < sw {
        ((sw - bmp.width) / 2) as i32
    } else {
        0
    };
    let center_dy = if bmp.height < sh {
        ((sh - bmp.height) / 2) as i32
    } else {
        0
    };
    let tile_w = big_w as i32;
    let tile_h = big_h as i32;
    let xs_i = xs as i32;
    let ys_i = ys as i32;
    // 列源坐标只算一次（480 列），避免逐像素 rem_euclid。
    let mut src_x = vec![0i32; rw];
    for (col, sx) in src_x.iter_mut().enumerate() {
        let wx = rx0 + col as i32;
        *sx = if tile_w > 0 {
            (wx - xs_i - center_dx).rem_euclid(tile_w)
        } else {
            -1
        };
    }
    let bmp_w = bmp.width as i32;
    let bmp_h = bmp.height as i32;
    for wy in ry0..ry1 {
        let sy = if tile_h > 0 {
            (wy + ys_i - center_dy).rem_euclid(tile_h)
        } else {
            -1
        };
        if sy < 0 || sy >= bmp_h {
            continue;
        }
        let src_row = (sy as usize) * (bmp.width as usize);
        let dst_row = ((wy - ry0) as usize) * out_w;
        for col in 0..rw {
            let sx = src_x[col];
            if sx < 0 || sx >= bmp_w {
                continue;
            }
            let p = bmp.pixels[src_row + sx as usize];
            if (p >> 24) == 0 {
                continue;
            }
            let dst = &mut out.pixels[dst_row + col];
            if (p >> 24) == 255 {
                *dst = p;
            } else {
                blend_pixel(dst, p);
            }
        }
    }
}

/// 把舞台画笔层在指定世界区域合成到输出位图。
fn composite_pen_region(
    out: &mut BitmapData,
    layer: &BitmapData,
    rx0: i32,
    ry0: i32,
    rx1: i32,
    ry1: i32,
) {
    let rw = (rx1 - rx0) as usize;
    let out_w = out.width as usize;
    let stage_w = STAGE_W as usize;
    for wy in ry0..ry1 {
        let src_base = (wy as usize) * stage_w + rx0 as usize;
        let dst_base = ((wy - ry0) as usize) * out_w;
        for col in 0..rw {
            let p = layer.pixels[src_base + col];
            if (p >> 24) == 0 {
                continue;
            }
            let dst = &mut out.pixels[dst_base + col];
            if (p >> 24) == 255 {
                *dst = p;
            } else {
                blend_pixel(dst, p);
            }
        }
    }
}

/// 将一个精灵绘制到目标位图（包含位移/缩放/旋转/翻转与滤镜）。
/// `skip` 用于 `bitmapWithoutSprite` 跳过某个精灵；`filter_color` 仅保留匹配色。
pub fn draw_sprite_onto(
    out: &mut BitmapData,
    ob: &ScratchObj,
    skip: Option<&ObjRef>,
    filter_color: Option<u32>,
) {
    let _ = skip; // 调用方决定跳过列表
    let w = out.width as i32;
    let h = out.height as i32;
    draw_sprite_onto_region(out, ob, filter_color, 0, 0, w, h);
}

/// 将精灵绘制到输出位图对应的 `[rx0,rx1)×[ry0,ry1)` 世界区域。
/// `out` 的宽高必须等于该区域尺寸；调用方保证区域已裁剪到舞台内。
fn draw_sprite_onto_region(
    out: &mut BitmapData,
    ob: &ScratchObj,
    filter_color: Option<u32>,
    rx0: i32,
    ry0: i32,
    rx1: i32,
    ry1: i32,
) {
    if ob.sprite.is_none() {
        return;
    }
    let sampler = match SpriteSampler::new(ob) {
        Some(s) => s,
        None => return,
    };
    let bounds = ob.sprite_bounds();
    let x0 = (bounds.x.floor() as i32).max(rx0);
    let y0 = (bounds.y.floor() as i32).max(ry0);
    let x1 = (bounds.right().ceil() as i32).min(rx1);
    let y1 = (bounds.bottom().ceil() as i32).min(ry1);
    if x0 >= x1 || y0 >= y1 {
        return;
    }
    let filters = &ob.filters;
    let alpha_mul = ((100.0 - filters.ghost.clamp(0.0, 100.0)) / 100.0).clamp(0.0, 1.0);
    let has_filters = filters.brightness != 0.0 || filters.color != 0.0;
    let out_w = out.width as usize;
    for y in y0..y1 {
        let row_base = ((y - ry0) as usize) * out_w;
        let yc = y as f64 + 0.5;
        for x in x0..x1 {
            // 取像素中心做逆变换命中检查（sin/cos 已在采样器构造时预计算）
            let Some(mut color) = sampler.sample(x as f64 + 0.5, yc) else {
                continue;
            };
            if let Some(target) = filter_color {
                if !color_matches(color, target) {
                    continue;
                }
                color = target;
            }
            if alpha_mul < 1.0 {
                let a = (((color >> 24) & 0xFF) as f64 * alpha_mul) as u32;
                color = (a << 24) | (color & 0x00FF_FFFF);
            }
            if has_filters {
                color = apply_filters(color, filters);
            }
            let dst = &mut out.pixels[row_base + (x - rx0) as usize];
            blend_pixel(dst, color);
        }
    }
}

/// 近似滤镜：ghost 由调用方处理；brightness/color 使用 HSV 平移。
pub fn apply_filters(color: u32, filters: &FilterPack) -> u32 {
    let mut r = ((color >> 16) & 0xFF) as f64;
    let mut g = ((color >> 8) & 0xFF) as f64;
    let mut b = (color & 0xFF) as f64;
    let a = (color >> 24) & 0xFF;
    if filters.brightness != 0.0 {
        let add = filters.brightness.clamp(-100.0, 100.0) * 2.55;
        r = (r + add).clamp(0.0, 255.0);
        g = (g + add).clamp(0.0, 255.0);
        b = (b + add).clamp(0.0, 255.0);
    }
    if filters.color != 0.0 {
        let rgb = ((r as i32) << 16) | ((g as i32) << 8) | b as i32;
        let hsv = crate::utils::Color::rgb2hsv(rgb as f64);
        let hue = (hsv[0] + 360.0 * filters.color / 200.0).rem_euclid(360.0);
        let out = crate::utils::Color::from_hsv(hue, hsv[1], hsv[2]);
        r = ((out >> 16) & 0xFF) as f64;
        g = ((out >> 8) & 0xFF) as f64;
        b = (out & 0xFF) as f64;
    }
    (a << 24) | ((r as u32) << 16) | ((g as u32) << 8) | b as u32
}

/// 像素级命中测试：两个精灵在舞台上是否有重叠的不透明像素（考虑旋转/缩放）。
pub fn sprites_touching(a: &ScratchObj, b: &ScratchObj) -> bool {
    if !a.visible || !b.visible {
        return false;
    }
    let (Some(sa), Some(sb)) = (SpriteSampler::new(a), SpriteSampler::new(b)) else {
        return false;
    };
    let ra = a.sprite_bounds();
    let rb = b.sprite_bounds();
    if !ra.intersects(&rb) {
        return false;
    }
    let x0 = ra.x.max(rb.x).floor() as i32;
    let y0 = ra.y.max(rb.y).floor() as i32;
    let x1 = ra.right().min(rb.right()).ceil() as i32;
    let y1 = ra.bottom().min(rb.bottom()).ceil() as i32;
    for y in y0..y1 {
        let yc = y as f64 + 0.5;
        for x in x0..x1 {
            let xc = x as f64 + 0.5;
            if sa.sample(xc, yc).is_none() {
                continue;
            }
            if sb.sample(xc, yc).is_some() {
                return true;
            }
        }
    }
    false
}

/// 某舞台坐标处精灵是否有不透明像素。
pub fn sprite_pixel_at(ob: &ScratchObj, x: f64, y: f64) -> Option<u32> {
    SpriteSampler::new(ob)?.sample(x, y)
}

/// 带颜色筛选的精灵像素（`color sees` 用），返回 ARGB。
pub fn sprite_pixel_at_filtered(ob: &ScratchObj, x: f64, y: f64, color: u32) -> Option<u32> {
    let c = sprite_pixel_at(ob, x, y)?;
    if color_matches(c, color) {
        Some(color)
    } else {
        None
    }
}

/// 已知不含目标精灵的舞台区域位图（世界坐标起点 `region_x0,region_y0`）上，
/// 检测目标精灵是否有像素与 `stage_color` 重合（可限定目标像素颜色）。
///
/// 与逐像素 `sprite_pixel_at` 等价的预计算逆变换版本，避免碰撞检测每像素算三角函数。
pub fn sprite_touches_stage_region(
    target: &ScratchObj,
    region: &BitmapData,
    region_x0: i32,
    region_y0: i32,
    target_color: Option<u32>,
    stage_color: u32,
) -> bool {
    let Some(sampler) = SpriteSampler::new(target) else {
        return false;
    };
    if region.width == 0 || region.height == 0 || region.pixels.is_empty() {
        return false;
    }
    let bounds = target.sprite_bounds();
    let x0 = (bounds.x.floor() as i32).max(region_x0);
    let y0 = (bounds.y.floor() as i32).max(region_y0);
    let x1 = (bounds.right().ceil() as i32).min(region_x0 + region.width as i32);
    let y1 = (bounds.bottom().ceil() as i32).min(region_y0 + region.height as i32);
    let reg_w = region.width as usize;
    for y in y0..y1 {
        let row = ((y - region_y0) as usize) * reg_w;
        let yc = y as f64 + 0.5;
        for x in x0..x1 {
            let Some(tc) = sampler.sample(x as f64 + 0.5, yc) else {
                continue;
            };
            if let Some(expect) = target_color {
                if !color_matches(tc, expect) {
                    continue;
                }
            }
            let sc = region.pixels[row + (x - region_x0) as usize];
            if color_matches(sc, stage_color) {
                return true;
            }
        }
    }
    false
}

/// 舞台背景+画笔层（不含任何精灵）某点颜色，用于 `touching color`。
pub fn stage_pixel_without_sprite(interp: &Interpreter, x: u32, y: u32) -> u32 {
    let stage = interp.stage.borrow();
    let mut color = 0xFFFF_FFFFu32;
    if let Some(stage_data) = &stage.stage {
        if let Some(costume) = stage.current_costume() {
            if let Some(bmp) = &costume.bitmap {
                // 背景按舞台渲染时的居中/滚动采样
                let sw = STAGE_W as i32;
                let sh = STAGE_H as i32;
                let center_dx = if bmp.width < sw as u32 {
                    ((sw as u32 - bmp.width) / 2) as i32
                } else {
                    0
                };
                let center_dy = if bmp.height < sh as u32 {
                    ((sh as u32 - bmp.height) / 2) as i32
                } else {
                    0
                };
                let big_w = bmp.width.max(sw as u32) as i32;
                let big_h = bmp.height.max(sh as u32) as i32;
                let xs = stage_data.x_scroll.rem_euclid(big_w as f64) as i32;
                let ys = stage_data.y_scroll.rem_euclid(big_h as f64) as i32;
                let sx = (x as i32 - xs - center_dx).rem_euclid(big_w);
                let sy = (y as i32 + ys - center_dy).rem_euclid(big_h);
                if sx >= 0
                    && sy >= 0
                    && (sx as u32) < bmp.width
                    && (sy as u32) < bmp.height
                {
                    blend_pixel(
                        &mut color,
                        bmp.pixels[(sy as u32 * bmp.width + sx as u32) as usize],
                    );
                }
            }
        }
        if stage_data.pen_layer.width == STAGE_W as u32
            && stage_data.pen_layer.height == STAGE_H as u32
        {
            blend_pixel(
                &mut color,
                stage_data.pen_layer.pixels[(y * STAGE_W as u32 + x) as usize],
            );
        }
    }
    color
}

/// 画笔直线绘制（对应 `ScratchStage.newPenStrokes.graphics.lineStyle/lineTo`）。
pub fn pen_line(
    interp: &mut Interpreter,
    x0: f64,
    y0: f64,
    x1: f64,
    y1: f64,
    width: u32,
    rgb: i32,
) {
    let color = 0xFF00_0000u32 | (rgb as u32 & 0x00FF_FFFF);
    let mut stage = interp.stage.borrow_mut();
    let stage_data = match stage.stage.as_mut() {
        Some(s) => s,
        None => return,
    };
    stage_data.pen_activity = true;
    let layer = &mut stage_data.pen_layer;
    let w = width.max(1).min(255) as i32;
    let steps = ((x1 - x0).abs().max((y1 - y0).abs()).ceil() as i32).max(1);
    let radius = (w - 1) / 2;
    for i in 0..=steps {
        let t = i as f64 / steps as f64;
        let cx = (x0 + (x1 - x0) * t).round() as i32;
        let cy = (y0 + (y1 - y0) * t).round() as i32;
        for dy in -radius..=radius {
            for dx in -radius..=radius {
                let px = cx + dx;
                let py = cy + dy;
                if px >= 0 && py >= 0 && px < STAGE_W as i32 && py < STAGE_H as i32 {
                    let idx = (py as u32 * STAGE_W as u32 + px as u32) as usize;
                    if let Some(p) = layer.pixels.get_mut(idx) {
                        blend_pixel(p, color);
                    }
                }
            }
        }
    }
}

/// 将精灵盖章到画笔层（`stampCostume`）。
pub fn stamp_sprite(interp: &mut Interpreter, target: &ObjRef) {
    let ob = target.borrow().clone();
    let bounds = ob.sprite_bounds();
    let x0 = (bounds.x.floor() as i32).max(0);
    let y0 = (bounds.y.floor() as i32).max(0);
    let x1 = (bounds.right().ceil() as i32).min(STAGE_W as i32);
    let y1 = (bounds.bottom().ceil() as i32).min(STAGE_H as i32);
    if x0 >= x1 || y0 >= y1 {
        return;
    }
    let mut layer = BitmapData::new((x1 - x0) as u32, (y1 - y0) as u32);
    draw_sprite_onto_region(&mut layer, &ob, None, x0, y0, x1, y1);
    let rw = (x1 - x0) as usize;
    let mut stage = interp.stage.borrow_mut();
    if let Some(sd) = stage.stage.as_mut() {
        sd.pen_activity = true;
        for wy in y0..y1 {
            for wx in x0..x1 {
                let p = layer.pixels
                    [((wy - y0) as usize) * rw + ((wx - x0) as usize)];
                if (p >> 24) == 0 {
                    continue;
                }
                let dst_idx = (wy as usize) * (STAGE_W as usize) + (wx as usize);
                if let Some(dst) = sd.pen_layer.pixels.get_mut(dst_idx) {
                    blend_pixel(dst, p);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn color_matches_uses_scratch_threshold_mask() {
        // Scratch 2 使用 0xF0F8F8F0 容差：PacMan 造型里紫色像素 0xFF310063
        // 与积木参数里保存的 0xFF330066 视为同色；迷宫绿色也有同样的低位容差。
        assert!(color_matches(0xFF31_0063, 0xFF33_0066));
        assert!(color_matches(0xFF00_CE42, 0xFF00_CC44));
        assert!(!color_matches(0xFF00_FF00, 0xFF00_00FF));
        assert!(!color_matches(0xFFFF_0000, 0xFF00_FF00));
    }
}
