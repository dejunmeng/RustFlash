//! `primitives/MotionAndPenPrims.as` 的 Rust 移植。

use crate::blocks::BlockRef;
use crate::interpreter::Interpreter;
use crate::render::pen_line;
use crate::scratch::obj::{ObjRef, STAGE_H, STAGE_W};
use crate::value::Value;

pub fn dispatch_motion_and_pen(interp: &mut Interpreter, op: &str, block: &BlockRef) -> Value {
    match op {
        "forward:" => {
            interp.prim_move(block);
            Value::Null
        }
        "turnRight:" => {
            interp.prim_turn_right(block);
            Value::Null
        }
        "turnLeft:" => {
            interp.prim_turn_left(block);
            Value::Null
        }
        "heading:" => {
            interp.prim_set_direction(block);
            Value::Null
        }
        "pointTowards:" => {
            interp.prim_point_towards(block);
            Value::Null
        }
        "gotoX:y:" => {
            interp.prim_goto(block);
            Value::Null
        }
        "gotoSpriteOrMouse:" => {
            interp.prim_goto_sprite_or_mouse(block);
            Value::Null
        }
        "glideSecs:toX:y:elapsed:from:" => {
            interp.prim_glide(block);
            Value::Null
        }
        "changeXposBy:" => {
            if let Some(t) = interp.target_sprite() {
                let d = interp.numarg(block, 0);
                let (x, y) = pos(&t);
                interp.move_sprite_to(&t, x + d, y);
            }
            Value::Null
        }
        "xpos:" => {
            if let Some(t) = interp.target_sprite() {
                let nx = interp.numarg(block, 0);
                let (_, y) = pos(&t);
                interp.move_sprite_to(&t, nx, y);
            }
            Value::Null
        }
        "changeYposBy:" => {
            if let Some(t) = interp.target_sprite() {
                let d = interp.numarg(block, 0);
                let (x, y) = pos(&t);
                interp.move_sprite_to(&t, x, y + d);
            }
            Value::Null
        }
        "ypos:" => {
            if let Some(t) = interp.target_sprite() {
                let ny = interp.numarg(block, 0);
                let (x, _) = pos(&t);
                interp.move_sprite_to(&t, x, ny);
            }
            Value::Null
        }
        "bounceOffEdge" => {
            interp.prim_bounce_off_edge();
            Value::Null
        }
        "xpos" => Value::Number(
            interp
                .target_sprite()
                .and_then(|t| t.borrow().sprite.as_ref().map(|s| s.scratch_x))
                .unwrap_or(0.0),
        ),
        "ypos" => Value::Number(
            interp
                .target_sprite()
                .and_then(|t| t.borrow().sprite.as_ref().map(|s| s.scratch_y))
                .unwrap_or(0.0),
        ),
        "heading" => Value::Number(
            interp
                .target_sprite()
                .and_then(|t| t.borrow().sprite.as_ref().map(|s| s.direction))
                .unwrap_or(0.0),
        ),
        "clearPenTrails" => {
            interp.clear_pen_strokes();
            Value::Null
        }
        "putPenDown" => {
            interp.prim_pen_down();
            Value::Null
        }
        "putPenUp" => {
            if let Some(t) = interp.target_sprite() {
                if let Some(sp) = t.borrow_mut().sprite.as_mut() {
                    sp.pen_is_down = false;
                }
            }
            Value::Null
        }
        "penColor:" => {
            let v = interp.numarg(block, 0);
            if let Some(t) = interp.target_sprite() {
                if let Some(sp) = t.borrow_mut().sprite.as_mut() {
                    sp.set_pen_color(v);
                }
            }
            Value::Null
        }
        "setPenHueTo:" => {
            let v = interp.numarg(block, 0);
            if let Some(t) = interp.target_sprite() {
                if let Some(sp) = t.borrow_mut().sprite.as_mut() {
                    sp.set_pen_hue(v);
                }
            }
            Value::Null
        }
        "changePenHueBy:" => {
            let d = interp.numarg(block, 0);
            if let Some(t) = interp.target_sprite() {
                if let Some(sp) = t.borrow_mut().sprite.as_mut() {
                    let h = sp.pen_hue;
                    sp.set_pen_hue(h + d);
                }
            }
            Value::Null
        }
        "setPenShadeTo:" => {
            let v = interp.numarg(block, 0);
            if let Some(t) = interp.target_sprite() {
                if let Some(sp) = t.borrow_mut().sprite.as_mut() {
                    sp.set_pen_shade(v);
                }
            }
            Value::Null
        }
        "changePenShadeBy:" => {
            let d = interp.numarg(block, 0);
            if let Some(t) = interp.target_sprite() {
                if let Some(sp) = t.borrow_mut().sprite.as_mut() {
                    let s = sp.pen_shade;
                    sp.set_pen_shade(s + d);
                }
            }
            Value::Null
        }
        "penSize:" => {
            let v = interp.numarg(block, 0);
            if let Some(t) = interp.target_sprite() {
                if let Some(sp) = t.borrow_mut().sprite.as_mut() {
                    sp.set_pen_size(v);
                }
            }
            Value::Null
        }
        "changePenSizeBy:" => {
            let d = interp.numarg(block, 0);
            if let Some(t) = interp.target_sprite() {
                if let Some(sp) = t.borrow_mut().sprite.as_mut() {
                    let w = sp.pen_width;
                    sp.set_pen_size(w + d);
                }
            }
            Value::Null
        }
        "stampCostume" => {
            if let Some(t) = interp.target_sprite() {
                crate::render::stamp_sprite(interp, &t);
                interp.redraw();
            }
            Value::Null
        }
        _ => Value::Null,
    }
}

fn pos(t: &ObjRef) -> (f64, f64) {
    t.borrow()
        .sprite
        .as_ref()
        .map(|s| (s.scratch_x, s.scratch_y))
        .unwrap_or((0.0, 0.0))
}

impl Interpreter {
    pub fn prim_move(&mut self, block: &BlockRef) {
        let Some(t) = self.target_sprite() else {
            return;
        };
        let dir = t.borrow().sprite.as_ref().map(|s| s.direction).unwrap_or(90.0);
        let angle = std::f64::consts::PI * (90.0 - dir) / 180.0;
        let steps = self.numarg(block, 0);
        let (x, y) = pos(&t);
        self.move_sprite_to(&t, x + steps * angle.cos(), y + steps * angle.sin());
    }

    pub fn prim_turn_right(&mut self, block: &BlockRef) {
        let Some(t) = self.target_sprite() else {
            return;
        };
        let delta = self.numarg(block, 0);
        let dir = t.borrow().sprite.as_ref().map(|s| s.direction).unwrap_or(90.0);
        t.borrow_mut().sprite.as_mut().unwrap().set_direction(dir + delta);
        let visible = t.borrow().visible;
        if visible {
            self.redraw();
        }
    }

    pub fn prim_turn_left(&mut self, block: &BlockRef) {
        let Some(t) = self.target_sprite() else {
            return;
        };
        let delta = self.numarg(block, 0);
        let dir = t.borrow().sprite.as_ref().map(|s| s.direction).unwrap_or(90.0);
        t.borrow_mut().sprite.as_mut().unwrap().set_direction(dir - delta);
        let visible = t.borrow().visible;
        if visible {
            self.redraw();
        }
    }

    pub fn prim_set_direction(&mut self, block: &BlockRef) {
        let Some(t) = self.target_sprite() else {
            return;
        };
        let d = self.numarg(block, 0);
        t.borrow_mut().sprite.as_mut().unwrap().set_direction(d);
        let visible = t.borrow().visible;
        if visible {
            self.redraw();
        }
    }

    pub fn prim_point_towards(&mut self, block: &BlockRef) {
        let Some(t) = self.target_sprite() else {
            return;
        };
        let arg0 = self.arg(block, 0);
        let target_pos = self.mouse_or_sprite_position(&arg0);
        let Some((tx, ty)) = target_pos else {
            return;
        };
        let (x, y) = pos(&t);
        let dx = tx - x;
        let dy = ty - y;
        let dir = 90.0 - dy.atan2(dx) * 180.0 / std::f64::consts::PI;
        t.borrow_mut().sprite.as_mut().unwrap().set_direction(dir);
        let visible = t.borrow().visible;
        if visible {
            self.redraw();
        }
    }

    pub fn prim_goto(&mut self, block: &BlockRef) {
        let Some(t) = self.target_sprite() else {
            return;
        };
        let x = self.numarg(block, 0);
        let y = self.numarg(block, 1);
        self.move_sprite_to(&t, x, y);
    }

    pub fn prim_goto_sprite_or_mouse(&mut self, block: &BlockRef) {
        let Some(t) = self.target_sprite() else {
            return;
        };
        let arg = self.arg(block, 0);
        let Some((x, y)) = self.mouse_or_sprite_position(&arg) else {
            return;
        };
        self.move_sprite_to(&t, x, y);
    }

    pub fn prim_glide(&mut self, block: &BlockRef) {
        let Some(t) = self.target_sprite() else {
            return;
        };
        let first_time = self
            .active_thread()
            .map(|th| th.first_time)
            .unwrap_or(false);
        if first_time {
            let secs = self.numarg(block, 0);
            let tx = self.numarg(block, 1);
            let ty = self.numarg(block, 2);
            if secs <= 0.0 {
                self.move_sprite_to(&t, tx, ty);
                return;
            }
            let (x, y) = pos(&t);
            let now = self.current_msecs;
            if let Some(th) = self.active_thread_mut() {
                th.glide = Some([now, 1000.0 * secs, x, y, tx, ty]);
            }
            self.start_timer(secs);
        } else {
            let glide = self.active_thread().and_then(|th| th.glide);
            let due = self.check_timer();
            if let Some(g) = glide {
                if !due {
                    let progress = if g[1] == 0.0 {
                        1.0
                    } else {
                        (self.current_msecs - g[0]) / g[1]
                    };
                    let nx = g[2] + progress * (g[4] - g[2]);
                    let ny = g[3] + progress * (g[5] - g[3]);
                    self.move_sprite_to(&t, nx, ny);
                } else {
                    self.move_sprite_to(&t, g[4], g[5]);
                    if let Some(th) = self.active_thread_mut() {
                        th.glide = None;
                    }
                }
            }
        }
    }

    pub fn mouse_or_sprite_position(&self, key: &Value) -> Option<(f64, f64)> {
        let s = key.to_string_value();
        if s == "_mouse_" {
            return Some((self.mouse_x, self.mouse_y));
        }
        let target = self.sprite_named(&s)?;
        let p = pos(&target);
        Some(p)
    }

    pub fn prim_bounce_off_edge(&mut self) {
        let Some(t) = self.target_sprite() else {
            return;
        };
        if !self.turn_away_from_edge(&t) {
            return;
        }
        self.ensure_on_stage_on_bounce(&t);
        let visible = t.borrow().visible;
        if visible {
            self.redraw();
        }
    }

    fn turn_away_from_edge(&mut self, t: &ObjRef) -> bool {
        let bounds = t.borrow().sprite_bounds();
        let left = 0.0f64.max(bounds.x);
        let top = 0.0f64.max(bounds.y);
        let right = 0.0f64.max(STAGE_W - bounds.right());
        let bottom = 0.0f64.max(STAGE_H - bounds.bottom());
        let mut edge = 0;
        let mut min_dist = 100000.0f64;
        if left < min_dist {
            min_dist = left;
            edge = 1;
        }
        if top < min_dist {
            min_dist = top;
            edge = 2;
        }
        if right < min_dist {
            min_dist = right;
            edge = 3;
        }
        if bottom < min_dist {
            min_dist = bottom;
            edge = 4;
        }
        if min_dist > 0.0 {
            return false;
        }
        let dir = t.borrow().sprite.as_ref().map(|s| s.direction).unwrap_or(90.0);
        let angle = (90.0 - dir) * std::f64::consts::PI / 180.0;
        let mut c = angle.cos();
        let mut s = -angle.sin();
        match edge {
            1 => c = 0.2f64.max(c.abs()),
            2 => s = 0.2f64.max(s.abs()),
            3 => c = -0.2f64.max(c.abs()),
            4 => s = -0.2f64.max(s.abs()),
            _ => {}
        }
        let new_dir = 180.0 * s.atan2(c) / std::f64::consts::PI + 90.0;
        t.borrow_mut()
            .sprite
            .as_mut()
            .unwrap()
            .set_direction(new_dir);
        true
    }

    fn ensure_on_stage_on_bounce(&mut self, t: &ObjRef) {
        let bounds = t.borrow().sprite_bounds();
        let (x, y) = pos(t);
        if bounds.x < 0.0 {
            self.move_sprite_to(t, x - bounds.x, y);
        }
        // 重新读取边界：与 AS3 逐项判断使用同一份 _loc_2（调用 moveSpriteTo 会移动），
        // 原版使用最初 getRect 的结果；这里保持一致地用更新后的坐标逐项修正近似。
        let bounds = t.borrow().sprite_bounds();
        let (x, y) = pos(t);
        if bounds.y < 0.0 {
            self.move_sprite_to(t, x, y + bounds.y);
        }
        let bounds = t.borrow().sprite_bounds();
        let (x, y) = pos(t);
        if bounds.right() > STAGE_W {
            self.move_sprite_to(t, x - (bounds.right() - STAGE_W), y);
        }
        let bounds = t.borrow().sprite_bounds();
        let (x, y) = pos(t);
        if bounds.bottom() > STAGE_H {
            self.move_sprite_to(t, x, y + (bounds.bottom() - STAGE_H));
        }
    }

    pub fn prim_pen_down(&mut self) {
        let Some(t) = self.target_sprite() else {
            return;
        };
        let (x, y, width, color) = {
            let mut ob = t.borrow_mut();
            let sp = ob.sprite.as_mut().unwrap();
            sp.pen_is_down = true;
            (sp.scratch_x, sp.scratch_y, sp.pen_width, sp.pen_color_cache)
        };
        self.stroke(&t, x, y, x + 0.2, y + 0.2);
        let _ = (width, color);
        self.redraw();
    }

    /// `MotionAndPenPrims.stroke`：把 Scratch 坐标线段写入舞台笔迹层。
    pub fn stroke(&mut self, _t: &ObjRef, x0: f64, y0: f64, x1: f64, y1: f64) {
        let (width, color) = {
            let Some(t) = self.target_sprite() else {
                return;
            };
            let sp = t.borrow();
            let Some(sp) = sp.sprite.as_ref() else {
                return;
            };
            (sp.pen_width, sp.pen_color_cache)
        };
        pen_line(
            self,
            240.0 + x0,
            180.0 - y0,
            240.0 + x1,
            180.0 - y1,
            width as u32,
            color,
        );
    }

    pub fn move_sprite_to(&mut self, t: &ObjRef, x: f64, y: f64) {
        // 原版要求 parent is ScratchStage；本 crate 的精灵均在舞台子列表。
        if !t.borrow().is_sprite() {
            return;
        }
        let (old_x, old_y, pen_down) = {
            let ob = t.borrow();
            let sp = ob.sprite.as_ref().unwrap();
            (sp.scratch_x, sp.scratch_y, sp.pen_is_down)
        };
        {
            let mut ob = t.borrow_mut();
            ob.sprite.as_mut().unwrap().set_scratch_xy(x, y);
        }
        t.borrow_mut().keep_on_stage();
        let (nx, ny) = pos(t);
        if pen_down {
            self.stroke(t, old_x, old_y, nx, ny);
        }
        let visible = t.borrow().visible;
        if pen_down || visible {
            self.redraw();
        }
    }
}
