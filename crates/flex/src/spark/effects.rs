//! spark.effects.*：Spark 效果类。
//!
//! Spark 效果内部仍复用 `mx.effects::Effect`/`EffectPlayer` 的采样与推进管线
//! （参见 `mx::effects`），本模块提供 Spark 类名到 `EffectKind` 的构造与配置
//! 组件，供 MXML/程序化创建以及 `EffectPlayer` 播放。

use crate::core::{Component, LayoutCtx, NodeId, Px, Size};
use crate::mx::effects::{
    parallel as mx_parallel, sequence as mx_sequence, Easing, Effect, EffectKind, WipeDirection,
};

/// Spark 效果配置类（非可视组件，生成 `Effect`）。
#[derive(Clone, Debug)]
pub struct SparkEffect {
    pub class: &'static str,
    pub duration: f64,
    pub easing: Easing,
    pub repeat_count: i32,
    pub repeat_delay: f64,
    pub start_delay: f64,
    /// `spark.effects.Move` 目标坐标。
    pub x_from: Option<Px>,
    pub x_to: Option<Px>,
    pub y_from: Option<Px>,
    pub y_to: Option<Px>,
    /// `spark.effects.Resize`。
    pub width_from: Option<Px>,
    pub width_to: Option<Px>,
    pub height_from: Option<Px>,
    pub height_to: Option<Px>,
    /// `spark.effects.Scale`（对应 Zoom 采样）。
    pub scale_x_from: Option<f32>,
    pub scale_x_to: Option<f32>,
    pub scale_y_from: Option<f32>,
    pub scale_y_to: Option<f32>,
    /// `spark.effects.Rotate`。
    pub angle_from: Option<f32>,
    pub angle_to: Option<f32>,
    /// `spark.effects.Fade` / `AddAction` / `RemoveAction`。
    pub alpha_from: Option<f32>,
    pub alpha_to: Option<f32>,
    /// `spark.effects.Wipe`。
    pub wipe_direction: WipeDirection,
    /// `spark.effects.Animate` / `AnimateColor` / `AnimateProperty` 目标属性。
    pub property: String,
    pub property_from: Option<f32>,
    pub property_to: Option<f32>,
    /// 嵌套子效果（Parallel/Sequence）。
    pub children: Vec<SparkEffect>,
}

impl SparkEffect {
    pub fn new(class: &'static str) -> Self {
        Self {
            class,
            duration: 500.0,
            easing: Easing::EaseInOut,
            repeat_count: 1,
            repeat_delay: 0.0,
            start_delay: 0.0,
            x_from: None,
            x_to: None,
            y_from: None,
            y_to: None,
            width_from: None,
            width_to: None,
            height_from: None,
            height_to: None,
            scale_x_from: None,
            scale_x_to: None,
            scale_y_from: None,
            scale_y_to: None,
            angle_from: None,
            angle_to: None,
            alpha_from: None,
            alpha_to: None,
            wipe_direction: WipeDirection::Right,
            property: String::new(),
            property_from: None,
            property_to: None,
            children: Vec::new(),
        }
    }
    pub fn with_duration(mut self, ms: f64) -> Self {
        self.duration = ms;
        self
    }
    pub fn with_easing(mut self, easing: Easing) -> Self {
        self.easing = easing;
        self
    }

    /// 转换为可播放的 `Effect`。
    pub fn build(&self) -> Effect {
        let kind = match self.class {
            "spark.effects.Move" | "spark.effects.Move3D" | "spark.effects.MoveBase" => {
                EffectKind::Move {
                    x_from: self.x_from,
                    x_to: self.x_to,
                    y_from: self.y_from,
                    y_to: self.y_to,
                }
            }
            "spark.effects.Resize" => EffectKind::Resize {
                width_from: self.width_from,
                width_to: self.width_to,
                height_from: self.height_from,
                height_to: self.height_to,
            },
            "spark.effects.Scale" | "spark.effects.Scale3D" => EffectKind::Zoom {
                zoom_width_from: self.scale_x_from,
                zoom_width_to: self.scale_x_to,
                zoom_height_from: self.scale_y_from,
                zoom_height_to: self.scale_y_to,
            },
            "spark.effects.Rotate" | "spark.effects.Rotate3D" => EffectKind::Rotate {
                angle_from: self.angle_from,
                angle_to: self.angle_to,
            },
            "spark.effects.Wipe" => EffectKind::Wipe {
                direction: self.wipe_direction,
                show_target: true,
            },
            "spark.effects.Animate" | "spark.effects.AnimateColor" | "spark.effects.AnimateProperty" => {
                EffectKind::AnimateProperty {
                    property: if self.property.is_empty() {
                        "alpha".to_string()
                    } else {
                        self.property.clone()
                    },
                    from_value: self.property_from,
                    to_value: self.property_to,
                }
            }
            "spark.effects.SetAction" | "spark.effects.AddAction" | "spark.effects.RemoveAction" => {
                EffectKind::Pause
            }
            "spark.effects.Parallel" | "spark.effects.ParallelList" => {
                EffectKind::Parallel(self.children.iter().map(|c| c.build()).collect())
            }
            "spark.effects.Sequence" | "spark.effects.SequenceList" => {
                EffectKind::Sequence(self.children.iter().map(|c| c.build()).collect())
            }
            "spark.effects.CrossFade" => EffectKind::Fade {
                alpha_from: self.alpha_from,
                alpha_to: self.alpha_to,
            },
            // 默认（含 spark.effects.Fade）：淡入淡出。
            _ => EffectKind::Fade { alpha_from: self.alpha_from, alpha_to: self.alpha_to },
        };
        Effect {
            kind,
            duration: self.duration,
            easing: self.easing,
            repeat_count: self.repeat_count,
            repeat_delay: self.repeat_delay,
            start_delay: self.start_delay,
            ..Effect::fade()
        }
    }

    /// 构造 `EffectPlayer`（可挂载的播放组件）。
    pub fn player(&self) -> crate::mx::effects::EffectPlayer {
        crate::mx::effects::EffectPlayer::new(self.build())
    }
}

impl Component for SparkEffect {
    fn class_name(&self) -> &'static str {
        self.class
    }
    fn measure(&mut self, _id: NodeId, _ctx: &mut LayoutCtx) -> Size {
        Size::new(0.0, 0.0)
    }
    fn as_any(&self) -> Option<&dyn std::any::Any> {
        Some(self)
    }
    fn as_any_mut(&mut self) -> Option<&mut dyn std::any::Any> {
        Some(self)
    }
}

/// `spark.effects.Fade` 工厂。
pub fn fade() -> SparkEffect {
    let mut e = SparkEffect::new("spark.effects.Fade");
    e.alpha_from = Some(0.0);
    e.alpha_to = Some(1.0);
    e
}

/// `spark.effects.Move` 工厂。
pub fn move_() -> SparkEffect {
    SparkEffect::new("spark.effects.Move")
}

/// `spark.effects.Scale` 工厂。
pub fn scale() -> SparkEffect {
    SparkEffect::new("spark.effects.Scale")
}

/// `spark.effects.Rotate` 工厂。
pub fn rotate() -> SparkEffect {
    SparkEffect::new("spark.effects.Rotate")
}

/// `spark.effects.Resize` 工厂。
pub fn resize() -> SparkEffect {
    SparkEffect::new("spark.effects.Resize")
}

/// `spark.effects.Wipe` 工厂。
pub fn wipe(direction: WipeDirection) -> SparkEffect {
    let mut e = SparkEffect::new("spark.effects.Wipe");
    e.wipe_direction = direction;
    e
}

/// `spark.effects.CrossFade` 工厂。
pub fn cross_fade() -> SparkEffect {
    let mut e = SparkEffect::new("spark.effects.CrossFade");
    e.alpha_from = Some(0.0);
    e.alpha_to = Some(1.0);
    e
}

/// `spark.effects.Animate` 工厂（目标属性插值）。
pub fn animate_property(property: impl Into<String>, from: Option<f32>, to: Option<f32>) -> SparkEffect {
    let mut e = SparkEffect::new("spark.effects.Animate");
    e.property = property.into();
    e.property_from = from;
    e.property_to = to;
    e
}

/// `spark.effects.Parallel`。
pub fn parallel(children: Vec<SparkEffect>) -> SparkEffect {
    let mut e = SparkEffect::new("spark.effects.Parallel");
    e.children = children;
    e
}

/// `spark.effects.Sequence`。
pub fn sequence(children: Vec<SparkEffect>) -> SparkEffect {
    let mut e = SparkEffect::new("spark.effects.Sequence");
    e.children = children;
    e
}

/// 将 Spark 效果转换为 mx `Effect` 并包装为可直接挂载播放的 `EffectPlayer`。
pub fn to_player(effect: &SparkEffect, target: Option<NodeId>) -> crate::mx::effects::EffectPlayer {
    let mut p = effect.player();
    if let Some(t) = target {
        p = p.with_target(t);
    }
    p
}

/// 便捷：并行播放两个 mx `Effect`（复用 mx 构造器）。
pub fn combine_parallel(a: Effect, b: Effect) -> Effect {
    mx_parallel(vec![a, b])
}

/// 便捷：顺序播放两个 mx `Effect`。
pub fn combine_sequence(a: Effect, b: Effect) -> Effect {
    mx_sequence(vec![a, b])
}

/// 把 Spark 效果配置写入节点的 style（供 MXML `<s:...Effect>` 元数据解析）。
pub fn set_target_property(component: &mut SparkEffect, name: &str, value: &str) -> bool {
    match name {
        "duration" => {
            if let Ok(v) = value.parse::<f64>() {
                component.duration = v;
                return true;
            }
        }
        "repeatCount" => {
            if let Ok(v) = value.parse::<i32>() {
                component.repeat_count = v;
                return true;
            }
        }
        "repeatDelay" => {
            if let Ok(v) = value.parse::<f64>() {
                component.repeat_delay = v;
                return true;
            }
        }
        "startDelay" => {
            if let Ok(v) = value.parse::<f64>() {
                component.start_delay = v;
                return true;
            }
        }
        "easing" => {
            component.easing = match value {
                "Linear" => Easing::Linear,
                "EaseIn" => Easing::EaseIn,
                "EaseOut" => Easing::EaseOut,
                "BounceOut" => Easing::BounceOut,
                "ElasticOut" => Easing::ElasticOut,
                _ => Easing::EaseInOut,
            };
            return true;
        }
        "xFrom" => {
            component.x_from = value.parse().ok();
            return true;
        }
        "xTo" => {
            component.x_to = value.parse().ok();
            return true;
        }
        "yFrom" => {
            component.y_from = value.parse().ok();
            return true;
        }
        "yTo" => {
            component.y_to = value.parse().ok();
            return true;
        }
        "widthFrom" => {
            component.width_from = value.parse().ok();
            return true;
        }
        "widthTo" => {
            component.width_to = value.parse().ok();
            return true;
        }
        "heightFrom" => {
            component.height_from = value.parse().ok();
            return true;
        }
        "heightTo" => {
            component.height_to = value.parse().ok();
            return true;
        }
        "scaleXFrom" => {
            component.scale_x_from = value.parse().ok();
            return true;
        }
        "scaleXTo" => {
            component.scale_x_to = value.parse().ok();
            return true;
        }
        "scaleYFrom" => {
            component.scale_y_from = value.parse().ok();
            return true;
        }
        "scaleYTo" => {
            component.scale_y_to = value.parse().ok();
            return true;
        }
        "angleFrom" => {
            component.angle_from = value.parse().ok();
            return true;
        }
        "angleTo" => {
            component.angle_to = value.parse().ok();
            return true;
        }
        "alphaFrom" => {
            component.alpha_from = value.parse().ok();
            return true;
        }
        "alphaTo" => {
            component.alpha_to = value.parse().ok();
            return true;
        }
        "property" => {
            component.property = value.to_string();
            return true;
        }
        "fromValue" => {
            component.property_from = value.parse().ok();
            return true;
        }
        "toValue" => {
            component.property_to = value.parse().ok();
            return true;
        }
        "direction" => {
            component.wipe_direction = match value {
                "left" => WipeDirection::Left,
                "up" => WipeDirection::Up,
                "down" => WipeDirection::Down,
                _ => WipeDirection::Right,
            };
            return true;
        }
        _ => {}
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::{EventKind, Event, UiRoot};

    #[test]
    fn spark_fade_builds_effect_and_player_runs() {
        let mut root = UiRoot::new(200.0, 200.0);
        let target = root.mount(None, None);
        let mut player = to_player(&fade().with_duration(100.0), Some(target));
        player.play();
        assert!(player.is_playing());
        let id = root.mount(Some(Box::new(player)), None);
        root.validate();
        root.advance_time(50.0);
        assert!(root.tree.node(target).style_overrides.contains_key("alpha"));
        root.advance_time(100.0);
        root.flush_events();
        let p = root
            .component(id)
            .and_then(|c| c.as_any())
            .and_then(|a| a.downcast_ref::<crate::mx::effects::EffectPlayer>())
            .unwrap();
        assert_eq!(p.ended_events, 1);
        assert!(!p.is_playing());
        assert_eq!(root.tree.node(target).style_overrides.get("alpha").and_then(|v| v.as_f32()), Some(1.0));
    }

    #[test]
    fn spark_move_and_wipe_classes_map_to_expected_kinds() {
        let mut e = SparkEffect::new("spark.effects.Move");
        assert!(set_target_property(&mut e, "xFrom", "10"));
        assert!(set_target_property(&mut e, "xTo", "110"));
        assert!(set_target_property(&mut e, "yFrom", "0"));
        assert!(set_target_property(&mut e, "yTo", "50"));
        match e.build().kind {
            EffectKind::Move { x_from, x_to, y_from, y_to } => {
                assert_eq!((x_from, x_to, y_from, y_to), (Some(10.0), Some(110.0), Some(0.0), Some(50.0)));
            }
            other => panic!("unexpected kind {other:?}"),
        }
        let w = wipe(WipeDirection::Up);
        assert!(matches!(w.build().kind, EffectKind::Wipe { direction: WipeDirection::Up, .. }));
        let s = SparkEffect::new("spark.effects.Scale");
        assert!(matches!(s.build().kind, EffectKind::Zoom { .. }));
        let r = SparkEffect::new("spark.effects.Rotate");
        assert!(matches!(r.build().kind, EffectKind::Rotate { .. }));
    }

    #[test]
    fn spark_parallel_and_sequence_build_nested_effects() {
        let p = parallel(vec![fade(), move_()]);
        match p.build().kind {
            EffectKind::Parallel(c) => assert_eq!(c.len(), 2),
            other => panic!("unexpected {other:?}"),
        }
        let s = sequence(vec![fade(), move_(), rotate()]);
        match s.build().kind {
            EffectKind::Sequence(c) => assert_eq!(c.len(), 3),
            other => panic!("unexpected {other:?}"),
        }
        let mut cfg = SparkEffect::new("spark.effects.Animate");
        assert!(set_target_property(&mut cfg, "property", "x"));
        assert!(set_target_property(&mut cfg, "fromValue", "0"));
        assert!(set_target_property(&mut cfg, "toValue", "80"));
        match cfg.build().kind {
            EffectKind::AnimateProperty { property, from_value, to_value } => {
                assert_eq!(property, "x");
                assert_eq!((from_value, to_value), (Some(0.0), Some(80.0)));
            }
            other => panic!("unexpected {other:?}"),
        }
        // 播放组合效果不会 panic。
        let mut root = UiRoot::new(100.0, 100.0);
        let t = root.mount(None, None);
        let mut player = to_player(&p, Some(t));
        player.play();
        let pid = root.mount(Some(Box::new(player)), None);
        root.validate();
        root.advance_time(600.0);
        root.flush_events();
        let p = root
            .component(pid)
            .and_then(|c| c.as_any())
            .and_then(|a| a.downcast_ref::<crate::mx::effects::EffectPlayer>())
            .unwrap();
        assert_eq!(p.ended_events, 1);
        let _ = (EventKind::EffectEnd, Event::with_pointer);
    }

    #[test]
    fn spark_effect_is_nonvisual_component() {
        let mut root = UiRoot::new(100.0, 100.0);
        let e = cross_fade();
        let id = root.mount(Some(Box::new(e)), None);
        root.validate();
        assert_eq!(root.tree.node(id).actual, Size::new(0.0, 0.0));
        let comp = root.component(id).unwrap();
        assert!(comp.as_any().unwrap().downcast_ref::<SparkEffect>().is_some());
        let _ = Event::with_pointer(EventKind::Click, id, 0.0, 0.0);
    }
}
