//! `svgeditor/ShapePropertyUI.as` 的 Rust 移植：填充/描边颜色与线宽属性面板。
//!
//! 原版是 Flash `Sprite`，依赖位图资源（`buggyIMG`、`paintbucketOff`、`pathOff`）与
//! Graphics 绘制；这里保留全部状态、调色板数据、选中/透明色切换、线宽滑块与
//! 变更事件记录，绘制函数仅记录目标颜色/透明度与按钮几何参数。

use crate::uiwidgets::IconButton;
use crate::webcamui::Slider;
use crate::svgutils::ShapeProperties;

pub const ONCHANGE: &str = "onchange";
pub const TM_FILL: u32 = 0;
pub const TM_STROKE: u32 = 1;
pub const LINK_COLOR: i32 = 2105504;

pub const COLOR_LEVELS: [u32; 9] = [0, 4210752, 6381921, 9539985, 11447982, 12763842, 13553358, 14935011, 16777215];
pub const COLORS: [u32; 60] = [9241856, 15536128, 15700736, 15922176, 3994368, 3863027, 4816099, 253, 9240828, 15466748, 14200740, 15123138, 15653312, 15919038, 13622982, 13030871, 12635886, 12965609, 13551583, 14534354, 13597026, 14389904, 15385230, 15850118, 11521178, 10271424, 10336236, 10074847, 11181519, 13147829, 10165760, 12454400, 14125847, 14924288, 6922299, 4553353, 3960788, 4160705, 6375588, 10176886, 8069121, 9307392, 11033344, 11766272, 3830016, 1592152, 1396170, 1199505, 3217268, 7084613, 5508864, 6226432, 7355648, 7887872, 2640384, 995643, 1916805, 734049, 1904460, 4591664];

/// 调色板色块（原版每个色块是 Sprite + paletteDict 映射）。
#[derive(Clone, Debug, PartialEq)]
pub struct ColorSelector {
    pub id: usize,
    pub color: u32,
    pub is_transparent: bool,
    pub selected: bool,
    pub x: f64,
    pub y: f64,
}

/// 单次绘制按钮记录（对应 `drawButton(graphics,color,alpha,selected)`）。
#[derive(Clone, Debug, PartialEq)]
pub struct ButtonDraw {
    pub color: u32,
    pub alpha: f64,
    pub selected: bool,
    pub line_style_width: f64,
    pub line_color: u32,
    pub line_alpha: f64,
    pub round_rect: (f64, f64, f64, f64, f64, f64),
    pub highlight_rect: Option<(f64, f64, f64, f64, f64, f64)>,
    pub transparent_cross: bool,
}

#[derive(Clone, Debug)]
pub struct ShapePropertyUI {
    pub tool_mode: u32,
    pub color_selectors: Vec<ColorSelector>,
    pub palette_dict: std::collections::HashMap<usize, u32>,
    pub palette_reverse_dict: std::collections::HashMap<u32, usize>,
    pub transparent_color_id: usize,
    pub selected_color: Option<usize>,
    pub stroke_width_slider: Slider,
    pub stroke_width_display: StrokeWidthDisplay,
    pub fill_button: IconButton,
    pub stroke_button: IconButton,
    pub fill_button_visible: bool,
    pub fill_button_mouse_enabled: bool,
    pub fill_button_icon_visible: bool,
    pub fill_tab_draw_selected: Option<ButtonDraw>,
    pub fill_tab_draw_unselected: Option<ButtonDraw>,
    pub stroke_tab_draw_selected: Option<ButtonDraw>,
    pub stroke_tab_draw_unselected: Option<ButtonDraw>,
    pub current_values: ShapeProperties,
    pub disable_events: bool,
    pub last_opaque_fill: u32,
    pub info_link: InfoLink,
    pub change_events: Vec<String>,
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
    /// `Resources.createBmp("buggyIMG")` 位置占位。
    pub buggy_bm_pos: (f64, f64),
}

#[derive(Clone, Debug, Default)]
pub struct StrokeWidthDisplay {
    pub x: f64,
    pub y: f64,
    pub line_width: f64,
    pub line_color: u32,
    pub line_alpha: f64,
    pub has_glow: bool,
    pub glow_color: u32,
    pub line_from: (f64, f64),
    pub line_to: (f64, f64),
}

#[derive(Clone, Debug)]
pub struct InfoLink {
    pub text: String,
    pub x: f64,
    pub y: f64,
    pub text_color: i32,
    pub rollover: bool,
}

impl Default for ShapePropertyUI {
    fn default() -> Self {
        Self::new()
    }
}

impl ShapePropertyUI {
    pub fn new() -> Self {
        let mut ui = Self {
            tool_mode: 0,
            color_selectors: Vec::new(),
            palette_dict: std::collections::HashMap::new(),
            palette_reverse_dict: std::collections::HashMap::new(),
            transparent_color_id: 0,
            selected_color: None,
            stroke_width_slider: Slider::new(20.0, 0.05),
            stroke_width_display: StrokeWidthDisplay::default(),
            fill_button: IconButton::new("fill", 30.0, 30.0, false),
            stroke_button: IconButton::new("stroke", 30.0, 30.0, false),
            fill_button_visible: true,
            fill_button_mouse_enabled: true,
            fill_button_icon_visible: true,
            fill_tab_draw_selected: None,
            fill_tab_draw_unselected: None,
            stroke_tab_draw_selected: None,
            stroke_tab_draw_unselected: None,
            current_values: ShapeProperties::default(),
            disable_events: false,
            last_opaque_fill: 0,
            info_link: InfoLink {
                text: "Learn more".to_string(),
                x: 0.0,
                y: 0.0,
                text_color: LINK_COLOR,
                rollover: false,
            },
            change_events: Vec::new(),
            x: 200.0,
            y: 0.0,
            width: 0.0,
            height: 0.0,
            buggy_bm_pos: (0.0, 0.0),
        };
        ui.make_tabs();
        ui.make_color_palette();
        ui.pick_color(None);
        ui.last_opaque_fill = ui.current_values.fill_color;
        ui.tool_mode = TM_STROKE;
        ui.pick_color(None);
        ui.make_stroke_width_ui();
        ui.stroke_width_display.x = ui.stroke_width_slider.x + 10.0;
        ui.stroke_width_display.y = 70.0;
        ui.update_stroke_width_display();
        ui.buggy_bm_pos = (ui.width + 8.0, 0.0);
        ui.add_info_link();
        ui
    }

    pub fn toggle_fill_ui(&mut self, enable: bool) {
        if !enable {
            // 原版派发 strokeButton 的 MOUSE_DOWN -> changeMode(stroke)
            self.change_mode(false);
        }
        self.fill_button_visible = enable;
        self.fill_button_mouse_enabled = enable;
        self.fill_button_icon_visible = enable;
    }

    pub fn update_stroke_width_display(&mut self) {
        let props = &self.current_values;
        self.stroke_width_display.line_width = props.stroke_width;
        self.stroke_width_display.line_color = props.stroke_color;
        self.stroke_width_display.line_alpha = props.stroke_alpha;
        self.stroke_width_display.has_glow = props.stroke_alpha == 0.0;
        self.stroke_width_display.glow_color = 2663898;
        self.stroke_width_display.line_from = (0.0, 0.0);
        self.stroke_width_display.line_to = (80.0, 0.0);
    }

    pub fn make_stroke_width_ui(&mut self) {
        self.stroke_width_slider = Slider::new(20.0, 0.05);
        self.stroke_width_slider.x = 10.0;
        self.stroke_width_slider.y = 90.0;
        self.stroke_width_slider.visible = true;
        // 原版监听 SliderEvent.UPDATE -> updateStrokeWidth；这里直接赋值 value=1
        self.stroke_width_slider.set_value(1.0);
        self.stroke_width_slider.take_events();
    }

    /// 对应 `updateStrokeWidth(event)`：由滑块值更新当前描边宽度。
    pub fn update_stroke_width(&mut self) {
        self.current_values.stroke_width = self.stroke_width_slider.value();
        self.update_stroke_width_display();
        self.dispatch_change();
    }

    pub fn settings(&self) -> ShapeProperties {
        self.current_values.clone()
    }

    pub fn select_last_opaque_fill(&mut self) {
        self.current_values.fill_color = self.last_opaque_fill;
        self.current_values.fill_alpha = 1.0;
        let props = self.current_values.clone();
        self.set_settings(&props);
    }

    /// 对应 `set settings(props)`：刷新当前值并重选颜色与线宽滑块。
    pub fn set_settings(&mut self, props: &ShapeProperties) {
        self.current_values = props.clone();
        if self.current_values.fill_alpha != 0.0 {
            self.last_opaque_fill = self.current_values.fill_color;
        }
        // 原版切到另一模式 pickColor 再切回，以刷新两个 tab 的选中色
        let saved = self.tool_mode;
        self.tool_mode = if self.tool_mode == TM_FILL {
            TM_STROKE
        } else {
            TM_FILL
        };
        self.pick_color(None);
        self.tool_mode = saved;
        self.pick_color(None);
        // strokeWidthSlider.value = param1.strokeWidth（触发 updateStrokeWidth）
        if self.stroke_width_slider.set_value(props.stroke_width) {
            self.stroke_width_slider.take_events();
            self.current_values.stroke_width = self.stroke_width_slider.value();
        }
        self.update_stroke_width_display();
    }

    pub fn update_ui(&mut self, props: &ShapeProperties) {
        self.disable_events = true;
        self.set_settings(props);
        self.disable_events = false;
    }

    pub fn dispatch_change(&mut self) {
        if !self.disable_events {
            self.change_events.push(ONCHANGE.to_string());
        }
    }

    pub fn take_changes(&mut self) -> Vec<String> {
        std::mem::take(&mut self.change_events)
    }

    pub fn make_tabs(&mut self) {
        self.fill_button = IconButton::new("fill", 30.0, 30.0, false);
        self.fill_button.x = 25.0;
        self.fill_button.y = 2.0;
        self.render_fill_tab(self.current_values.fill_color, 1.0);
        self.stroke_button = IconButton::new("stroke", 30.0, 30.0, false);
        self.stroke_button.x = 60.0;
        self.stroke_button.y = 2.0;
        self.stroke_button.set_on(true);
        self.render_stroke_tab(0, 1.0);
    }

    pub fn set_mode(&mut self, mode: u32) {
        self.tool_mode = if mode == TM_FILL { TM_FILL } else { TM_STROKE };
        if self.tool_mode == TM_FILL {
            self.fill_button.turn_on();
            self.stroke_button.turn_off();
        } else {
            self.stroke_button.turn_on();
            self.fill_button.turn_off();
        }
        self.pick_color(None);
    }

    pub fn change_mode(&mut self, fill: bool) {
        self.tool_mode = if fill { TM_FILL } else { TM_STROKE };
        if fill {
            self.fill_button.turn_on();
            self.stroke_button.turn_off();
        } else {
            self.stroke_button.turn_on();
            self.fill_button.turn_off();
        }
        self.pick_color(None);
    }

    /// 对应 `pickColor(param1:Sprite = null)`：`id` 为色块 id，`None` 表示自动按当前值选择。
    pub fn pick_color(&mut self, id: Option<usize>) {
        if let Some(new_id) = id {
            if let Some(old) = self.selected_color {
                if let Some(s) = self.color_selectors.get_mut(old) {
                    s.selected = false;
                }
            }
            if let Some(s) = self.color_selectors.get_mut(new_id) {
                s.selected = true;
            }
            self.selected_color = Some(new_id);
        } else {
            let alpha = if self.tool_mode == TM_FILL {
                self.current_values.fill_alpha
            } else {
                self.current_values.stroke_alpha
            };
            if alpha == 0.0 {
                self.pick_color(Some(self.transparent_color_id));
            } else {
                let color = if self.tool_mode == TM_FILL {
                    self.current_values.fill_color
                } else {
                    self.current_values.stroke_color
                };
                if let Some(&sid) = self.palette_reverse_dict.get(&color) {
                    self.pick_color(Some(sid));
                }
            }
            if self.tool_mode == TM_FILL {
                let c = self.current_values.fill_color;
                let a = self.current_values.fill_alpha;
                self.render_fill_tab(c, a);
                if a != 0.0 {
                    self.last_opaque_fill = c;
                }
            } else {
                let c = self.current_values.stroke_color;
                let a = self.current_values.stroke_alpha;
                self.render_stroke_tab(c, a);
            }
        }
    }

    pub fn render_fill_tab(&mut self, color: u32, alpha: f64) {
        self.fill_tab_draw_selected = Some(self.draw_button_record(color, alpha, true));
        self.fill_tab_draw_unselected = Some(self.draw_button_record(color, alpha, false));
    }

    pub fn render_stroke_tab(&mut self, color: u32, alpha: f64) {
        self.stroke_tab_draw_selected = Some(self.draw_button_record(color, alpha, true));
        self.stroke_tab_draw_unselected = Some(self.draw_button_record(color, alpha, false));
    }

    fn draw_button_record(&self, color: u32, alpha: f64, selected: bool) -> ButtonDraw {
        let cross = alpha == 0.0;
        ButtonDraw {
            color,
            alpha,
            selected,
            line_style_width: 3.0,
            line_color: 0,
            line_alpha: 0.0,
            round_rect: (0.0, 0.0, 30.0, 30.0, 6.0, 6.0),
            highlight_rect: if selected {
                Some((-25.0, 0.0, 55.0, 30.0, 6.0, 6.0))
            } else {
                None
            },
            transparent_cross: cross,
        }
    }

    pub fn make_color_palette(&mut self) {
        self.palette_dict.clear();
        self.palette_reverse_dict.clear();
        self.color_selectors.clear();
        // 原版从 strokeButton 右边界 +20 开始；IconButton 宽度 30
        let start_x = self.stroke_button.right() + 20.0;
        let step = 16.0;
        for (i, &color) in COLOR_LEVELS.iter().enumerate() {
            let id = self.make_color_selector(color, false);
            let s = &mut self.color_selectors[id];
            s.x = i as f64 * step + start_x;
            s.y = 0.0;
        }
        let id = self.make_color_selector(0xFFFFFF, true);
        self.transparent_color_id = id;
        self.color_selectors[id].x = COLOR_LEVELS.len() as f64 * step + start_x;
        self.color_selectors[id].y = 0.0;
        let second_y = step + 2.0;
        for (i, &color) in COLORS.iter().enumerate() {
            let id = self.make_color_selector(color, false);
            let s = &mut self.color_selectors[id];
            s.x = (i % 10) as f64 * step + start_x;
            s.y = second_y + (i / 10) as f64 * step;
        }
    }

    fn make_color_selector(&mut self, color: u32, transparent: bool) -> usize {
        let id = self.color_selectors.len();
        self.color_selectors.push(ColorSelector {
            id,
            color,
            is_transparent: transparent,
            selected: false,
            x: 0.0,
            y: 0.0,
        });
        if transparent {
            self.transparent_color_id = id;
        } else {
            self.palette_dict.insert(id, color);
            self.palette_reverse_dict.insert(color, id);
        }
        id
    }

    /// 对应鼠标在色块上按下 `setColor(event)`：透明色块为 (0, alpha=0)。
    pub fn set_color(&mut self, selector_id: usize) {
        let Some(selector) = self.color_selectors.get(selector_id) else {
            return;
        };
        let (color, alpha) = if selector.is_transparent {
            (0u32, 0.0)
        } else {
            (self.palette_dict.get(&selector_id).copied().unwrap_or(0), 1.0)
        };
        if self.tool_mode == TM_FILL {
            self.current_values.fill_color = color;
            self.current_values.fill_alpha = alpha;
            self.render_fill_tab(color, alpha);
        } else {
            self.current_values.stroke_color = color;
            self.current_values.stroke_alpha = alpha;
            self.render_stroke_tab(color, alpha);
            self.update_stroke_width_display();
        }
        self.pick_color(None);
        self.dispatch_change();
    }

    pub fn add_info_link(&mut self) {
        self.info_link.x = self.buggy_bm_pos.0 + 12.0;
        self.info_link.y = self.buggy_bm_pos.1 + 84.0;
    }

    pub fn roll_over(&mut self, over: bool) {
        self.info_link.rollover = over;
        self.info_link.text_color = if over { 0x999999 } else { LINK_COLOR };
    }

    pub fn link_url(&self) -> &'static str {
        "http://alpha.scratch.mit.edu/forums/topic/96/"
    }

    pub fn geometry(&self) -> (f64, f64, f64, f64) {
        (self.x, self.y, self.width, self.height)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn palette_sizes_and_color_pick_events() {
        let mut ui = ShapePropertyUI::new();
        assert_eq!(ui.color_selectors.len(), 9 + 1 + COLORS.len());
        assert_eq!(
            ui.palette_reverse_dict.len(),
            COLOR_LEVELS.len() + COLORS.len()
        );
        // 默认初始化流程结束后 tool_mode=TM_STROKE，初始描边色 16777215(白)
        assert_eq!(ui.tool_mode, TM_STROKE);
        assert_eq!(
            ui.selected_color,
            Some(ui.palette_reverse_dict[&0xFFFFFF])
        );
        ui.take_changes();
        // 切到填充模式并选择第一个红色
        ui.set_mode(TM_FILL);
        ui.take_changes();
        let red_color = COLORS[0];
        let red_id = ui.palette_reverse_dict[&red_color];
        ui.set_color(red_id);
        assert_eq!(ui.current_values.fill_color, red_color);
        assert_eq!(ui.current_values.fill_alpha, 1.0);
        assert_eq!(ui.last_opaque_fill, red_color);
        assert_eq!(ui.take_changes(), vec!["onchange".to_string()]);
        // 透明色块：fillColor=0 alpha=0
        let tid = ui.transparent_color_id;
        ui.set_color(tid);
        assert_eq!(ui.current_values.fill_color, 0);
        assert_eq!(ui.current_values.fill_alpha, 0.0);
        // lastOpaqueFill 保持不变
        assert_eq!(ui.last_opaque_fill, red_color);
        // selectLastOpaqueFill 恢复
        ui.select_last_opaque_fill();
        assert_eq!(ui.current_values.fill_color, red_color);
        assert_eq!(ui.current_values.fill_alpha, 1.0);
    }

    #[test]
    fn update_ui_suppresses_events_and_sets_slider() {
        let mut ui = ShapePropertyUI::new();
        ui.take_changes();
        let mut props = ShapeProperties::default();
        props.fill_color = 255;
        props.stroke_color = 0;
        props.stroke_width = 4.0;
        props.stroke_alpha = 0.5;
        ui.update_ui(&props);
        assert_eq!(ui.current_values.fill_color, 255);
        assert_eq!(ui.current_values.stroke_color, 0);
        assert_eq!(ui.current_values.stroke_width, 4.0);
        assert!((ui.stroke_width_slider.value() - 4.0).abs() < 1e-9);
        assert!(ui.take_changes().is_empty());
        // 直接 set_settings 更新数值与显示
        let mut p2 = props.clone();
        p2.stroke_width = 2.0;
        ui.set_settings(&p2);
        assert!((ui.current_values.stroke_width - 2.0).abs() < 1e-9);
        // updateStrokeWidthDisplay 记录描边参数
        assert!((ui.stroke_width_display.line_width - 2.0).abs() < 1e-9);
        assert_eq!(ui.stroke_width_display.line_color, 0);
        assert!(!ui.stroke_width_display.has_glow);
        // toggleFillUI(false) 切换回描边并隐藏填充按钮
        ui.toggle_fill_ui(false);
        assert_eq!(ui.tool_mode, TM_STROKE);
        assert!(!ui.fill_button_visible);
        assert!(!ui.fill_button_mouse_enabled);
        assert!(!ui.fill_button_icon_visible);
        // 描边透明时显示 glow
        ui.set_mode(TM_STROKE);
        let tid = ui.transparent_color_id;
        ui.set_color(tid);
        assert_eq!(ui.current_values.stroke_alpha, 0.0);
        assert!(ui.stroke_width_display.has_glow);
        assert_eq!(ui.stroke_width_display.glow_color, 2663898);
        // 颜色按钮绘制记录
        let f = ui.fill_tab_draw_selected.as_ref().unwrap();
        assert!(f.selected);
        assert!(f.highlight_rect.is_some());
    }
}
