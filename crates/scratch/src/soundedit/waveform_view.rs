//! `WaveformView.as` 的 Rust 移植。
//!
//! 原版继承 Flash `Sprite` 并负责波形绘制、鼠标选区、声音剪辑；
//! 本 crate 保留核心数据与编辑算法（采样/缩略波形/缩放/滚动/选区/
//! 撤销重做/剪贴板/特效/播放录音状态机），绘制输出交给未来渲染层。
//!
//! 与原版的差异（均已文档标注）：
//! - 无 Flash `Microphone`/`SoundChannel`/`MP3Loader`：录音通过
//!   [`WaveformView::record_float_samples`] 注入，MP3 采样解码暂未实现，
//!   播放只维护状态机不输出音频；
//! - `targetSound` 使用内部快照 [`WaveformView::target_sound`]（原版是对象
//!   引用）；初始 `edit_sound` 与编辑过程会写回快照，调用方可用
//!   [`WaveformView::sync_to_sound`] 同步回 [`ScratchSound`]；
//! - 原版反编译构造函数把 `recordSamples` 初始化为空 `Vector`，这会让
//!   `isRecording()` 启动即为真；这里按 `null`/`None` 初始化以便首次
//!   `toggle_recording` 正常开始录音。

use crate::scratch::sound::{ScratchSound, SoundEditorData, SoundUndoRecord};
use std::cell::RefCell;

thread_local! {
    /// 原版静态 `PasteBuffer:Vector.<int>`。
    static PASTE_BUFFER: RefCell<Vec<i16>> = const { RefCell::new(Vec::new()) };
}

pub const BACKGROUND_COLOR: i32 = 16185078;
pub const SELECTION_COLOR: i32 = 13684991;
pub const SHORT_SELECTION_COLOR: i32 = 10526928;
pub const WAVEFORM_COLOR: i32 = 3158064;
pub const PLAY_CURSOR_COLOR: i32 = 255;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SelectMode {
    New,
    Start,
    End,
}

#[derive(Clone, Debug)]
pub struct WaveformView {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
    pub target_sound: Option<ScratchSound>,
    pub samples: Vec<i16>,
    pub sampling_rate: i32,
    pub condensed_samples: Vec<i32>,
    pub samples_per_condensed_sample: i32,
    pub scroll_start: i32,
    pub selection_start: i32,
    pub selection_end: i32,
    pub record_samples: Option<Vec<i16>>,
    pub play_index: i32,
    pub play_end_index: i32,
    pub play_start: f64,
    pub playback_starting: bool,
    pub playing: bool,
    pub play_cursor_x: f64,
    pub play_cursor_visible: bool,
    pub recording_indicator_visible: bool,
    pub select_mode: Option<SelectMode>,
    pub start_offset: i32,
    /// 最近一次 `scrollTo` 传给滚动条的 `positionFraction` 与 `sliderSizeFraction`。
    pub scroll_value: f64,
    pub scroll_fraction: f64,
    /// 最近一次录音注入的峰值电平（0..100）。
    pub last_mic_level: f64,
    pub last_mouse_local_x: f64,
}

impl Default for WaveformView {
    fn default() -> Self {
        Self::new()
    }
}

impl WaveformView {
    /// 对应 `new WaveformView(editor)`；`editor` 仅用于回刷滚动条/电平表/指示器，
    /// 本 crate 无循环引用，相关状态由 [`SoundEditor`](super::SoundEditor) 同步。
    pub fn new() -> Self {
        Self {
            x: 0.0,
            y: 0.0,
            width: 0.0,
            height: 0.0,
            target_sound: None,
            samples: Vec::new(),
            sampling_rate: 22050,
            condensed_samples: Vec::new(),
            samples_per_condensed_sample: 32,
            scroll_start: 0,
            selection_start: 0,
            selection_end: 0,
            record_samples: None,
            play_index: 0,
            play_end_index: 0,
            play_start: 0.0,
            playback_starting: false,
            playing: false,
            play_cursor_x: 1.0,
            play_cursor_visible: false,
            recording_indicator_visible: false,
            select_mode: None,
            start_offset: 0,
            scroll_value: f64::NAN,
            scroll_fraction: f64::NAN,
            last_mic_level: 0.0,
            last_mouse_local_x: 0.0,
        }
    }

    pub fn set_width_height(&mut self, width: i32, height: i32) {
        self.width = width as f64;
        self.height = height as f64;
        self.draw_wave();
    }

    /// 对应 `editSound(sound)`。会按原版流程安装 `editorData` 并重置选区/滚动。
    pub fn edit_sound(&mut self, sound: &mut ScratchSound) {
        self.target_sound = Some(sound.clone());
        self.sampling_rate = sound.rate;
        if let Some(ed) = sound.editor_data.clone() {
            self.samples = ed.samples;
            self.condensed_samples = ed.condensed_samples;
            self.samples_per_condensed_sample = ed.samples_per_condensed_sample;
        } else if sound.format == "mp3" {
            // 原版异步调用 MP3Loader；无 MP3 解码器时按空样本初始化。
            self.samples = Vec::new();
            self.condensed_samples = Vec::new();
            self.adjust_time_scale();
            self.init_editor_data();
        } else {
            let s = self
                .target_sound
                .as_mut()
                .map(|t| t.get_samples())
                .unwrap_or_default();
            self.samples = s;
            self.adjust_time_scale();
            self.init_editor_data();
        }
        self.selection_start = 0;
        self.selection_end = 0;
        self.scroll_to(0.0);
        // 把 prepareToSave/initEditorData 的结果同步回调用方（原版共享引用）。
        if let Some(ts) = &self.target_sound {
            *sound = ts.clone();
        }
    }

    /// 内部快照写回调用方声音对象。
    pub fn sync_to_sound(&self, sound: &mut ScratchSound) {
        if let Some(ts) = &self.target_sound {
            *sound = ts.clone();
        }
    }

    fn init_editor_data(&mut self) {
        if let Some(ts) = &mut self.target_sound {
            ts.editor_data = Some(SoundEditorData {
                samples: self.samples.clone(),
                condensed_samples: self.condensed_samples.clone(),
                samples_per_condensed_sample: self.samples_per_condensed_sample,
                undo_list: Vec::new(),
                undo_index: 0,
            });
        }
    }

    fn sync_editor_data(&mut self) {
        let Some(ts) = &mut self.target_sound else {
            return;
        };
        let ed = ts.editor_data.get_or_insert_with(SoundEditorData::default);
        ed.samples = self.samples.clone();
        ed.condensed_samples = self.condensed_samples.clone();
        ed.samples_per_condensed_sample = self.samples_per_condensed_sample;
    }

    pub fn set_scroll(&mut self, fraction: f64) {
        let max = as3_max(0.0, self.condensed_samples.len() as f64 - self.width);
        self.scroll_start = self.clip_to(fraction * max, 0.0, max) as i32;
        self.draw_wave();
    }

    /// 对应私有 `scrollTo(int)`。
    pub fn scroll_to(&mut self, position: f64) {
        let max = as3_max(0.0, self.condensed_samples.len() as f64 - self.width);
        self.scroll_start = self.clip_to(position, 0.0, max) as i32;
        self.scroll_value = self.scroll_start as f64 / max;
        self.scroll_fraction = self.width / self.condensed_samples.len() as f64;
        self.draw_wave();
    }

    pub fn zoom_in(&mut self) {
        let new_cond = as3_max(self.samples_per_condensed_sample as f64 / 2.0, 32.0) as i32;
        self.set_condensation(new_cond);
    }

    pub fn zoom_out(&mut self) {
        let new_cond = as3_min(self.samples_per_condensed_sample as f64 * 2.0, 512.0) as i32;
        self.set_condensation(new_cond);
    }

    fn adjust_time_scale(&mut self) {
        let duration = self.samples.len() as f64 / self.sampling_rate as f64;
        let mut target = 512i32;
        if duration <= 120.0 {
            target = 256;
        }
        if duration <= 30.0 {
            target = 128;
        }
        if duration <= 10.0 {
            target = 64;
        }
        if duration <= 2.0 {
            target = 32;
        }
        self.samples_per_condensed_sample = 0;
        self.set_condensation(target);
    }

    fn set_condensation(&mut self, condensation: i32) {
        if condensation == self.samples_per_condensed_sample {
            return;
        }
        let condensation = condensation.max(1);
        let ratio = self.samples_per_condensed_sample as f64 / condensation as f64;
        self.samples_per_condensed_sample = condensation;
        self.compute_condensed_samples();
        self.selection_start = (self.selection_start as f64 * ratio) as i32;
        self.selection_end = (self.selection_end as f64 * ratio) as i32;
        let new_scroll = (self.scroll_start as f64 * ratio) as i32;
        self.scroll_to(new_scroll as f64);
    }

    fn compute_condensed_samples(&mut self) {
        let mut peak = 0i32;
        let mut count = 0i32;
        let mut out = Vec::new();
        for &sample in &self.samples {
            let mut v = sample as i32;
            if v < 0 {
                v = -v;
            }
            if v > peak {
                peak = v;
            }
            count += 1;
            if count == self.samples_per_condensed_sample {
                out.push(peak);
                peak = 0;
                count = 0;
            }
        }
        // 原版尾随 push：即使刚好整除也会多压一个 0（保留怪癖）。
        count += 1;
        if count > 0 {
            out.push(peak);
        }
        self.condensed_samples = out;
    }

    fn draw_wave(&mut self) {
        self.recording_indicator_visible = self.is_recording();
    }

    fn clip_to(&self, value: f64, min: f64, mut max: f64) -> f64 {
        if max < min {
            max = min;
        }
        if value < min {
            return min;
        }
        if value > max {
            return max;
        }
        value
    }

    pub fn stop_all(&mut self) {
        self.stop_playing();
        self.stop_recording();
        self.draw_wave();
    }

    pub fn toggle_recording(&mut self) {
        if self.is_recording() {
            self.stop_recording();
        } else {
            self.stop_all();
            self.record_samples = Some(Vec::new());
        }
        self.draw_wave();
    }

    pub fn is_recording(&self) -> bool {
        self.record_samples.is_some()
    }

    fn stop_recording(&mut self) {
        if let Some(recorded) = self.record_samples.take() {
            if !recorded.is_empty() {
                self.append_recording(recorded);
            }
        }
        self.draw_wave();
    }

    /// 注入麦克风浮点采样（对应 `recordData`）：截断为 i16 并记录峰值。
    pub fn record_float_samples(&mut self, floats: &[f32]) {
        let Some(record) = self.record_samples.as_mut() else {
            return;
        };
        let mut max_abs = 0.0f64;
        for &f in floats {
            let v = f as f64;
            let abs = v.abs();
            if abs > max_abs {
                max_abs = abs;
            }
            let scaled = v * 32767.0;
            record.push(scaled as i16);
        }
        self.last_mic_level = 100.0 * max_abs;
    }

    fn append_recording(&mut self, recorded: Vec<i16>) {
        let insert_at = if self.selection_start == 0 && self.selection_end - self.selection_start < 5 {
            0
        } else {
            self.selection_end
        };
        let prefix = self.extract(0, insert_at);
        let suffix = self.extract(insert_at, -1);
        let mut combined = Vec::with_capacity(prefix.len() + recorded.len() + suffix.len());
        combined.extend_from_slice(&prefix);
        combined.extend_from_slice(&recorded);
        combined.extend_from_slice(&suffix);
        self.update_contents(combined, false, 128);
        let sps = self.samples_per_condensed_sample.max(1) as f64;
        self.selection_start = (prefix.len() as f64 / sps) as i32;
        self.selection_end = ((prefix.len() + recorded.len()) as f64 / sps) as i32;
        let sel = self.selection_start;
        self.scroll_to(sel as f64);
    }

    pub fn start_playing(&mut self) {
        self.stop_all();
        if self.samples.is_empty() {
            return;
        }
        let len = self.samples.len() as f64;
        self.play_index = self.clip_to(
            self.selection_start as f64 * self.samples_per_condensed_sample as f64,
            0.0,
            len,
        ) as i32;
        self.play_end_index = self.clip_to(
            self.selection_end as f64 * self.samples_per_condensed_sample as f64,
            0.0,
            len,
        ) as i32;
        if self.selection_end - self.selection_start <= 1 {
            if self.condensed_samples.len() as i32 - self.selection_start < 2 {
                self.play_index = 0;
            }
            self.play_end_index = self.samples.len() as i32;
        }
        self.play_start =
            self.play_index as f64 / self.samples_per_condensed_sample as f64;
        self.playback_starting = true;
        self.playing = true;
        self.play_cursor_visible = true;
        self.draw_wave();
    }

    pub fn is_playing(&self) -> bool {
        self.playing
    }

    pub fn stop_playing(&mut self) {
        self.playing = false;
        self.play_cursor_visible = false;
        self.draw_wave();
    }

    pub fn toggle_playing(&mut self) {
        if self.playing {
            self.stop_playing();
        } else {
            self.start_playing();
        }
    }

    /// 推进播放游标（原版 `step` 中根据 `SoundChannel.position` 计算）。
    pub fn step_playback(&mut self, channel_position_ms: f64) {
        if !self.playing {
            return;
        }
        let mut idx = self.play_start
            + channel_position_ms * self.sampling_rate as f64
                / (1000.0 * self.samples_per_condensed_sample as f64);
        let min = self.condensed_samples.len() as f64;
        if idx > min {
            idx = min;
        }
        let idx_i = idx as i32;
        if idx_i < self.scroll_start {
            self.scroll_to(idx_i as f64);
        }
        if idx_i >= self.scroll_start + self.width as i32 {
            self.scroll_to(idx_i as f64);
        }
        self.play_cursor_x = self.clip_to(
            (idx_i - self.scroll_start) as f64 + 1.0,
            1.0,
            self.width - 1.0,
        );
    }

    pub fn left_arrow(&mut self) {
        if self.selection_start > 0 {
            self.selection_start -= 1;
            self.selection_end -= 1;
            self.draw_wave();
        }
    }

    pub fn right_arrow(&mut self) {
        if self.selection_end < self.condensed_samples.len() as i32 {
            self.selection_start += 1;
            self.selection_end += 1;
            self.draw_wave();
        }
    }

    pub fn copy(&mut self) {
        let buf = self.extract(self.selection_start, self.selection_end);
        PASTE_BUFFER.with(|b| *b.borrow_mut() = buf);
    }

    pub fn paste_buffer_snapshot() -> Vec<i16> {
        PASTE_BUFFER.with(|b| b.borrow().clone())
    }

    pub fn cut(&mut self) {
        self.copy();
        self.delete_selection(false);
    }

    pub fn delete_selection(&mut self, shift_key: bool) {
        let new_samples = if shift_key {
            self.extract(self.selection_start, self.selection_end)
        } else {
            let a = self.extract(0, self.selection_start);
            let b = self.extract(self.selection_end, -1);
            let mut v = a;
            v.extend_from_slice(&b);
            v
        };
        self.update_contents(new_samples, false, -1);
    }

    pub fn paste(&mut self) {
        let mut prefix = self.extract(0, self.selection_start);
        let suffix = self.extract(self.selection_end, -1);
        let buf = Self::paste_buffer_snapshot();
        prefix.extend_from_slice(&buf);
        prefix.extend_from_slice(&suffix);
        self.update_contents(prefix, false, -1);
    }

    pub fn select_all(&mut self) {
        self.selection_start = 0;
        self.selection_end = (self.condensed_samples.len() as i32 - 1).max(0);
        self.draw_wave();
    }

    /// 对应 `extract(start, end=-1)`：按缩略样本索引截取原始 i16 样本。
    pub fn extract(&self, start: i32, end: i32) -> Vec<i16> {
        let end = if end == -1 {
            self.condensed_samples.len() as i32
        } else {
            end
        };
        let sps = self.samples_per_condensed_sample as f64;
        let len = self.samples.len() as f64;
        let a = self.clip_to(start as f64 * sps, 0.0, len) as i32;
        let b = self.clip_to(end as f64 * sps, 0.0, len) as i32;
        if a >= b {
            return Vec::new();
        }
        self.samples[a as usize..b as usize].to_vec()
    }

    fn update_contents(
        &mut self,
        new_samples: Vec<i16>,
        update_selection: bool,
        new_condensation: i32,
    ) {
        self.record_for_undo();
        self.samples = new_samples;
        if new_condensation > 0 {
            self.samples_per_condensed_sample = new_condensation;
        }
        self.compute_condensed_samples();
        self.sync_editor_data();
        let samples_for_save = self.samples.clone();
        if let Some(ts) = &mut self.target_sound {
            ts.save_edits(&samples_for_save, self.sampling_rate);
        }
        let last_condensed = self.condensed_samples.len() as i32 - 1;
        self.scroll_start = self.clip_to(
            self.scroll_start as f64,
            0.0,
            last_condensed as f64 - self.width,
        ) as i32;
        if update_selection {
            self.selection_start =
                self.clip_to(self.selection_start as f64, 0.0, last_condensed as f64) as i32;
            self.selection_end =
                self.clip_to(self.selection_end as f64, 0.0, last_condensed as f64) as i32;
        } else {
            let clipped =
                self.clip_to(self.selection_start as f64, 0.0, last_condensed as f64) as i32;
            self.selection_start = clipped;
            self.selection_end = clipped;
        }
        self.draw_wave();
    }

    pub fn apply_effect(&mut self, effect: &str, shift_key: bool) {
        if self.empty_selection() {
            return;
        }
        let prefix = self.extract(0, self.selection_start);
        let mut mid = self.extract(self.selection_start, self.selection_end);
        let suffix = self.extract(self.selection_end, -1);
        match effect {
            "fade in" => Self::fade_in(&mut mid),
            "fade out" => Self::fade_out(&mut mid),
            "louder" => Self::louder(&mut mid, shift_key),
            "softer" => Self::softer(&mut mid, shift_key),
            "silence" => Self::silence(&mut mid),
            "reverse" => Self::reverse(&mut mid),
            _ => {}
        }
        let mut all = prefix;
        all.extend_from_slice(&mid);
        all.extend_from_slice(&suffix);
        self.update_contents(all, true, -1);
    }

    fn empty_selection(&self) -> bool {
        self.selection_end - self.selection_start <= 1
    }

    fn fade_in(samples: &mut [i16]) {
        let n = samples.len();
        for i in 0..n {
            let v = i as f64 / n as f64 * samples[i] as f64;
            samples[i] = v as i16;
        }
    }

    fn fade_out(samples: &mut [i16]) {
        let n = samples.len();
        for i in 0..n {
            let v = (n - i) as f64 / n as f64 * samples[i] as f64;
            samples[i] = v as i16;
        }
    }

    fn louder(samples: &mut [i16], shift_key: bool) {
        let mut max_abs = 0i32;
        for &s in samples.iter() {
            max_abs = max_abs.max((s as i32).abs());
        }
        let scale = as3_min(Self::loudness_scale(shift_key), 32767.0 / max_abs as f64);
        for s in samples.iter_mut() {
            *s = (scale * *s as f64) as i16;
        }
    }

    fn softer(samples: &mut [i16], shift_key: bool) {
        let mut max_abs = 0i32;
        for &s in samples.iter() {
            max_abs = max_abs.max((s as i32).abs());
        }
        let scale = as3_max(
            1.0 / Self::loudness_scale(shift_key),
            as3_min(1.0, 512.0 / max_abs as f64),
        );
        for s in samples.iter_mut() {
            *s = (scale * *s as f64) as i16;
        }
    }

    fn loudness_scale(shift_key: bool) -> f64 {
        if shift_key { 1.3 } else { 3.0 }
    }

    fn silence(samples: &mut [i16]) {
        for s in samples.iter_mut() {
            *s = 0;
        }
    }

    fn reverse(samples: &mut [i16]) {
        samples.reverse();
    }

    pub fn undo(&mut self) {
        let record = {
            let Some(ts) = &mut self.target_sound else {
                return;
            };
            let ed = ts.editor_data.get_or_insert_with(SoundEditorData::default);
            if ed.undo_index == ed.undo_list.len() {
                ed.undo_list.push(SoundUndoRecord {
                    samples: self.samples.clone(),
                    condensed_samples: self.condensed_samples.clone(),
                    samples_per_condensed_sample: self.samples_per_condensed_sample,
                });
            }
            if ed.undo_index > 0 {
                ed.undo_index -= 1;
                Some(ed.undo_list[ed.undo_index].clone())
            } else {
                None
            }
        };
        if let Some(record) = record {
            self.install_undo_record(record);
        }
    }

    pub fn redo(&mut self) {
        let record = {
            let Some(ts) = &mut self.target_sound else {
                return;
            };
            let ed = ts.editor_data.get_or_insert_with(SoundEditorData::default);
            if (ed.undo_index as i64) < (ed.undo_list.len() as i64 - 1) {
                ed.undo_index += 1;
                Some(ed.undo_list[ed.undo_index].clone())
            } else {
                None
            }
        };
        if let Some(record) = record {
            self.install_undo_record(record);
        }
    }

    fn install_undo_record(&mut self, record: SoundUndoRecord) {
        self.stop_all();
        self.samples = record.samples;
        self.condensed_samples = record.condensed_samples;
        self.samples_per_condensed_sample = record.samples_per_condensed_sample;
        self.selection_start = 0;
        self.selection_end = 0;
        self.scroll_to(0.0);
    }

    fn record_for_undo(&mut self) {
        let rec = SoundUndoRecord {
            samples: self.samples.clone(),
            condensed_samples: self.condensed_samples.clone(),
            samples_per_condensed_sample: self.samples_per_condensed_sample,
        };
        let Some(ts) = &mut self.target_sound else {
            return;
        };
        let ed = ts.editor_data.get_or_insert_with(SoundEditorData::default);
        if ed.undo_list.len() > ed.undo_index {
            ed.undo_list.truncate(ed.undo_index);
        }
        ed.undo_list.push(rec);
        ed.undo_index = ed.undo_list.len();
    }

    pub fn drag_begin(&mut self, mouse_local_x: f64) {
        let tolerance = 8.0f64;
        let offset = self.offset_at_mouse(mouse_local_x);
        self.start_offset = (offset - 1).max(0);
        self.select_mode = Some(SelectMode::New);
        if self.empty_selection() {
            if (self.start_offset as f64 - self.selection_start as f64).abs() < tolerance {
                self.start_offset = self.selection_start;
            }
            if self.mouse_past_end(mouse_local_x) {
                self.start_offset = self.condensed_samples.len() as i32;
            }
        } else if (self.start_offset as f64 - self.selection_start as f64).abs() < tolerance {
            self.select_mode = Some(SelectMode::Start);
        } else if (self.start_offset as f64 - self.selection_end as f64).abs() < tolerance {
            self.select_mode = Some(SelectMode::End);
        }
        self.drag_move(mouse_local_x);
    }

    pub fn drag_move(&mut self, mouse_local_x: f64) {
        self.last_mouse_local_x = mouse_local_x;
        let pos = self.offset_at_mouse(mouse_local_x);
        match self.select_mode {
            Some(SelectMode::Start) => {
                self.selection_start = pos;
                self.selection_end = pos.max(self.selection_end);
            }
            Some(SelectMode::End) => {
                self.selection_start = pos.min(self.selection_start);
                self.selection_end = pos;
            }
            Some(SelectMode::New) => {
                if pos < self.start_offset {
                    self.selection_start = pos;
                    self.selection_end = self.start_offset;
                } else {
                    self.selection_start = self.start_offset;
                    self.selection_end = pos;
                }
            }
            None => {}
        }
        self.draw_wave();
    }

    pub fn drag_end(&mut self) {
        self.select_mode = None;
    }

    fn offset_at_mouse(&self, mouse_local_x: f64) -> i32 {
        self.clip_to(
            self.scroll_start as f64 + mouse_local_x,
            0.0,
            self.condensed_samples.len() as f64,
        ) as i32
    }

    fn mouse_past_end(&self, mouse_local_x: f64) -> bool {
        self.scroll_start as f64 + mouse_local_x > self.condensed_samples.len() as f64
    }

    /// 对应 `step` 中的拖拽自动滚动部分。
    pub fn step_drag(&mut self, mouse_local_x: f64) {
        if self.select_mode.is_some() {
            if mouse_local_x < 0.0 {
                let target = self.scroll_start as f64 + mouse_local_x / 4.0;
                self.scroll_to(target);
            } else if mouse_local_x > self.width {
                let target = self.scroll_start as f64 + (mouse_local_x - self.width) / 4.0;
                self.scroll_to(target);
            }
            self.drag_move(mouse_local_x);
        }
    }
}

fn as3_min(a: f64, b: f64) -> f64 {
    if a.is_nan() || b.is_nan() {
        f64::NAN
    } else {
        a.min(b)
    }
}

fn as3_max(a: f64, b: f64) -> f64 {
    if a.is_nan() || b.is_nan() {
        f64::NAN
    } else {
        a.max(b)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::scratch::sound::ScratchSound;

    fn pcm_sound(samples: &[i16], rate: i32) -> ScratchSound {
        let mut s = ScratchSound::new("test", None);
        s.rate = rate;
        s.save_edits(samples, rate);
        s
    }

    #[test]
    fn edit_sound_adjusts_condensation_and_trailing_peak_quirk() {
        // 1 秒 @ 22050 -> condensation 32
        let samples: Vec<i16> = (0..64).map(|i| if i == 40 { -30000 } else { 100 }).collect();
        let mut sound = pcm_sound(&samples, 22050);
        let mut view = WaveformView::new();
        view.set_width_height(100, 100);
        view.edit_sound(&mut sound);
        assert_eq!(view.sampling_rate, 22050);
        assert_eq!(view.samples_per_condensed_sample, 32);
        assert_eq!(view.samples.len(), 64);
        // 前 32 峰 100，后 32 峰 30000；尾随怪癖再多压一个 0
        assert_eq!(view.condensed_samples, vec![100, 30000, 0]);
        assert_eq!(view.selection_start, 0);
        assert_eq!(view.selection_end, 0);
        assert!(sound.editor_data.is_some());
        let ed = sound.editor_data.as_ref().unwrap();
        assert_eq!(ed.samples_per_condensed_sample, 32);
        assert_eq!(ed.condensed_samples, vec![100, 30000, 0]);
        assert_eq!(ed.undo_list.len(), 0);
        // 时长阈值：5 秒 -> 64，20 秒 -> 128，60 秒 -> 256，200 秒 -> 512
        for (rate, secs, expected) in [
            (1000, 5, 64),
            (1000, 20, 128),
            (1000, 60, 256),
            (1000, 200, 512),
        ] {
            let s = pcm_sound(&vec![1; (rate * secs) as usize], rate);
            let mut snd = s;
            let mut v = WaveformView::new();
            v.edit_sound(&mut snd);
            assert_eq!(v.samples_per_condensed_sample, expected, "{}s", secs);
        }
    }

    #[test]
    fn selection_extract_copy_paste_delete_and_undo_redo() {
        let samples: Vec<i16> = (0..128).map(|i| i as i16).collect();
        let mut sound = pcm_sound(&samples, 22050);
        let mut view = WaveformView::new();
        view.set_width_height(200, 100);
        view.edit_sound(&mut sound);
        // 128 samples @32 -> [32,32,32,32,0] 共 5 个 condensed
        assert_eq!(view.condensed_samples.len(), 5);
        // 选区 [1,3) => 样本 32..96
        view.selection_start = 1;
        view.selection_end = 3;
        view.copy();
        assert_eq!(WaveformView::paste_buffer_snapshot(), (32..96).collect::<Vec<i16>>());
        // 删除选区
        view.delete_selection(false);
        assert_eq!(view.samples.len(), 128 - 64);
        assert_eq!(&view.samples[..32], &(0..32).collect::<Vec<i16>>()[..]);
        assert_eq!(&view.samples[32..], &(96..128).collect::<Vec<i16>>()[..]);
        // 原版 updateContents(false) 把选区折叠到旧 selectionStart 处
        assert_eq!(view.selection_start, 1);
        assert_eq!(view.selection_end, 1);
        // 目标声音快照已保存编辑后的 WAV
        assert_eq!(
            view.target_sound.as_ref().unwrap().sample_count,
            (128 - 64) as i32
        );
        // 粘贴恢复
        view.paste();
        assert_eq!(view.samples.len(), 128);
        assert_eq!(view.samples, (0..128).map(|i| i as i16).collect::<Vec<i16>>());
        // 撤销粘贴 -> 回到删除后的 64 样本
        view.undo();
        assert_eq!(view.samples.len(), 64);
        // 重做 -> 回到 128 样本
        view.redo();
        assert_eq!(view.samples.len(), 128);
        // shift 删除保留选区内容（恢复原状）
        view.selection_start = 1;
        view.selection_end = 3;
        view.delete_selection(true);
        assert_eq!(view.samples.len(), 64);
        assert_eq!(view.samples, (32..96).collect::<Vec<i16>>());
    }

    #[test]
    fn effects_fade_silence_reverse_louder_softer() {
        let samples: Vec<i16> = vec![1000; 128];
        let mut sound = pcm_sound(&samples, 22050);
        let mut view = WaveformView::new();
        view.set_width_height(100, 100);
        view.edit_sound(&mut sound);
        view.selection_start = 0;
        view.selection_end = 2; // 样本 0..64
        view.apply_effect("fade in", false);
        // 第一个样本 0，最后一个选区样本约 1000*(63/64)=984（截断）
        assert_eq!(view.samples[0], 0);
        assert_eq!(view.samples[63], 984);
        assert_eq!(view.samples[64], 1000);

        // 撤销 fade in 恢复初始数据后测试 fade out
        view.undo();
        view.selection_start = 0;
        view.selection_end = 2;
        view.apply_effect("fade out", false);
        assert_eq!(view.samples[0], 1000);
        // (64-63)/64*1000 = 15.625 -> 15
        assert_eq!(view.samples[63], 15);

        // reverse
        let mut s2 = pcm_sound(&[1, 2, 3, 4, 5, 6, 7, 8], 22050);
        let mut v2 = WaveformView::new();
        v2.set_width_height(100, 100);
        v2.edit_sound(&mut s2);
        v2.selection_start = 0;
        v2.selection_end = 2; // 64 样本但只有 8 个，extract clips 到 8
        v2.apply_effect("reverse", false);
        assert_eq!(v2.samples, vec![8, 7, 6, 5, 4, 3, 2, 1]);

        // silence
        let mut s3 = pcm_sound(&[1000; 64], 22050);
        let mut v3 = WaveformView::new();
        v3.set_width_height(100, 100);
        v3.edit_sound(&mut s3);
        v3.selection_start = 0;
        v3.selection_end = 2;
        v3.apply_effect("silence", false);
        assert!(v3.samples.iter().all(|&x| x == 0));

        // louder / softer：shift 为 1.3x，否则 3x；受 32767 限幅
        let mut s4 = pcm_sound(&[1000; 64], 22050);
        let mut v4 = WaveformView::new();
        v4.set_width_height(100, 100);
        v4.edit_sound(&mut s4);
        v4.selection_start = 0;
        v4.selection_end = 2;
        v4.apply_effect("louder", true);
        assert_eq!(v4.samples[0], 1300);
        v4.apply_effect("louder", false);
        assert_eq!(v4.samples[0], 3900);
        v4.apply_effect("softer", false);
        // scale = max(1/3, min(1, 512/maxabs)) 其中 maxabs=3900 => min=0.13128, max(0.3333, ..)=0.3333
        // 3900 / 3 = 1300
        assert_eq!(v4.samples[0], 1300);

        // 空选区（<=1）不产生效果也不记录撤销
        let undo_before = v4.target_sound.as_ref().unwrap().editor_data.as_ref().unwrap().undo_list.len();
        v4.selection_end = 1;
        v4.apply_effect("louder", false);
        assert_eq!(
            v4.target_sound.as_ref().unwrap().editor_data.as_ref().unwrap().undo_list.len(),
            undo_before
        );
    }

    #[test]
    fn zoom_condensation_scaling_and_scroll() {
        let samples: Vec<i16> = vec![500; 1024];
        let mut sound = pcm_sound(&samples, 22050);
        let mut view = WaveformView::new();
        view.set_width_height(10, 100);
        view.edit_sound(&mut sound);
        // 1024 samples / 32 = 32 condensed + 尾随 0 = 33
        assert_eq!(view.samples_per_condensed_sample, 32);
        assert_eq!(view.condensed_samples.len(), 33);
        view.selection_start = 4;
        view.selection_end = 8;
        view.scroll_to(5.0);
        assert_eq!(view.scroll_start, 5);
        // 滚动条比例：(33 - 10) = 23；5/23 与 10/33
        assert!((view.scroll_value - 5.0 / 23.0).abs() < 1e-9);
        assert!((view.scroll_fraction - 10.0 / 33.0).abs() < 1e-9);
        // zoomOut: 32 -> 64；ratio = 32/64 = 0.5
        view.zoom_out();
        assert_eq!(view.samples_per_condensed_sample, 64);
        // 1024/64=16 condensed + trailing =17
        assert_eq!(view.condensed_samples.len(), 17);
        assert_eq!(view.selection_start, 2);
        assert_eq!(view.selection_end, 4);
        assert_eq!(view.scroll_start, 2); // 5*0.5=2.5 -> int 2
        view.zoom_in();
        assert_eq!(view.samples_per_condensed_sample, 32);
        assert_eq!(view.selection_start, 4);
        assert_eq!(view.selection_end, 8);
        // 不能低于 32 或高于 512
        view.zoom_in();
        view.zoom_in();
        assert_eq!(view.samples_per_condensed_sample, 32);
        for _ in 0..10 {
            view.zoom_out();
        }
        assert_eq!(view.samples_per_condensed_sample, 512);
        // set_scroll 只改 scroll_start，不更新 scrollbar 比例字段
        view.scroll_value = 0.25;
        view.set_scroll(0.5);
        assert_eq!(view.scroll_value, 0.25);
        // 长度 1024@512 => 2 + trailing = 3, width10 => max scroll 0
        view.set_scroll(0.5);
        assert_eq!(view.scroll_start, 0);
    }

    #[test]
    fn playback_recording_and_drag_selection() {
        let samples: Vec<i16> = (0..128).map(|i| (i * 100) as i16).collect();
        let mut sound = pcm_sound(&samples, 22050);
        let mut view = WaveformView::new();
        view.set_width_height(100, 100);
        view.edit_sound(&mut sound);
        // 选区 1..3 -> 播放范围 [32,96)
        view.selection_start = 1;
        view.selection_end = 3;
        view.start_playing();
        assert!(view.is_playing());
        assert!(view.play_cursor_visible);
        assert_eq!(view.play_index, 32);
        assert_eq!(view.play_end_index, 96);
        assert!((view.play_start - 1.0).abs() < 1e-9);
        view.stop_playing();
        assert!(!view.is_playing());
        assert!(!view.play_cursor_visible);
        // 空选区自动播放全部
        view.selection_start = 0;
        view.selection_end = 1;
        view.start_playing();
        // selectionStart=0 -> playIndex=0；余量 condensed.len - 0 >= 2 不触发归零
        assert_eq!(view.play_index, 0);
        assert_eq!(view.play_end_index, 128);
        view.toggle_playing();
        assert!(!view.is_playing());

        // 录音状态机（初始不为录音）
        assert!(!view.is_recording());
        view.toggle_recording();
        assert!(view.is_recording());
        view.record_float_samples(&[0.5, -1.0, 0.0]);
        assert_eq!(view.record_samples.as_ref().unwrap().len(), 3);
        assert!((view.last_mic_level - 100.0).abs() < 1e-6);
        view.toggle_recording();
        assert!(!view.is_recording());
        // 录音插入到 selectionStart=0 && 选区<5 -> 插入位置 0；更新后 sps=128
        assert_eq!(view.samples_per_condensed_sample, 128);
        assert_eq!(view.samples.len(), 131);
        assert_eq!(view.selection_start, 0);
        // (0 + 3)/128 = 0
        assert_eq!(view.selection_end, 0);

        // 鼠标拖动选择（需要足够多 condensed 样本，避免鼠标坐标被 clip）
        let long_samples: Vec<i16> = vec![100; 4096];
        let mut long_sound = pcm_sound(&long_samples, 22050);
        let mut dv = WaveformView::new();
        dv.set_width_height(100, 100);
        dv.edit_sound(&mut long_sound);
        assert_eq!(dv.samples_per_condensed_sample, 32);
        assert_eq!(dv.condensed_samples.len(), 129);
        dv.scroll_start = 0;
        dv.selection_start = 0;
        dv.selection_end = 0;
        dv.drag_begin(10.0);
        assert_eq!(dv.select_mode, Some(SelectMode::New));
        dv.drag_move(20.0);
        assert_eq!(dv.selection_start, 9);
        assert_eq!(dv.selection_end, 20);
        dv.drag_end();
        assert_eq!(dv.select_mode, None);
        // 左/右箭头移动选区
        dv.selection_start = 5;
        dv.selection_end = 8;
        dv.left_arrow();
        assert_eq!((dv.selection_start, dv.selection_end), (4, 7));
        dv.right_arrow();
        assert_eq!((dv.selection_start, dv.selection_end), (5, 8));
        // 播放步进游标
        dv.playing = true;
        dv.play_start = 0.0;
        dv.sampling_rate = 1000;
        dv.samples_per_condensed_sample = 32;
        dv.condensed_samples = vec![1; 100];
        dv.width = 50.0;
        dv.scroll_start = 0;
        dv.step_playback(32.0 * 10.0); // 10*32/32 = 10 condensed
        assert_eq!(dv.play_cursor_x, 11.0);
        dv.step_playback(32.0 * 60.0); // 60 -> 滚动到最大 100-50=50
        assert_eq!(dv.scroll_start, 50);
    }

    #[test]
    fn sync_to_sound_copies_edited_data() {
        let samples: Vec<i16> = (1..=96).map(|i| i as i16).collect();
        let mut sound = pcm_sound(&samples, 22050);
        let mut view = WaveformView::new();
        view.set_width_height(100, 100);
        view.edit_sound(&mut sound);
        view.selection_start = 0;
        view.selection_end = 2; // condensed 选区 0..2 -> 前 64 个样本
        view.apply_effect("silence", false);
        // 视图快照已变；调用方原对象需显式 sync
        view.sync_to_sound(&mut sound);
        let expected: Vec<i16> = std::iter::repeat(0).take(64).chain(65..=96).collect();
        assert_eq!(sound.editor_data.as_ref().unwrap().samples, expected);
        assert_eq!(sound.sample_count, 96);
    }
}
