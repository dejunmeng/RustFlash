//! `caurina.transitions.Equations`：42 个缓动过渡函数。
//!
//! 签名与原版一致：`f(c_from, c_to, p, d, ...params)`，`p` 为已逝时间、
//! `d` 为总时长，返回插值后的值。`linear` / `easeNone` 为恒速；
//! `easeIn*` / `easeOut*` / `easeInOut*` / `easeOutIn*`（后者先 `Out` 后 `In`）。
//! Elastic 额外参数：`amplitude`（默认 1）、`period`（默认 `0.3*d`）；
//! Back 额外参数：`overshoot`（默认 1.70158）。

use std::f64::consts::PI;

pub type EaseFn = fn(f64, f64, f64, f64, &[f64]) -> f64;

fn param(params: &[f64], index: usize, default: f64) -> f64 {
    params.get(index).copied().unwrap_or(default)
}

pub fn ease_none(c_from: f64, c_to: f64, p: f64, d: f64, _params: &[f64]) -> f64 {
    c_from + (c_to - c_from) * (p / d)
}

pub fn ease_in_quad(c_from: f64, c_to: f64, p: f64, d: f64, _params: &[f64]) -> f64 {
    let c = c_to - c_from;
    c * (p / d) * (p / d) + c_from
}

pub fn ease_out_quad(c_from: f64, c_to: f64, p: f64, d: f64, _params: &[f64]) -> f64 {
    let c = c_to - c_from;
    let t = p / d;
    -c * t * (t - 2.0) + c_from
}

pub fn ease_in_out_quad(c_from: f64, c_to: f64, p: f64, d: f64, _params: &[f64]) -> f64 {
    let c = c_to - c_from;
    let t = p / (d / 2.0);
    if t < 1.0 {
        0.5 * c * t * t + c_from
    } else {
        let t = t - 1.0;
        -0.5 * c * (t * (t - 2.0) - 1.0) + c_from
    }
}

pub fn ease_out_in_quad(c_from: f64, c_to: f64, p: f64, d: f64, _params: &[f64]) -> f64 {
    if p < d / 2.0 {
        ease_out_quad(c_from, (c_from + c_to) / 2.0, p, d / 2.0, _params)
    } else {
        ease_in_quad((c_from + c_to) / 2.0, c_to, p - d / 2.0, d / 2.0, _params)
    }
}

pub fn ease_in_cubic(c_from: f64, c_to: f64, p: f64, d: f64, _params: &[f64]) -> f64 {
    let c = c_to - c_from;
    c * (p / d).powi(3) + c_from
}

pub fn ease_out_cubic(c_from: f64, c_to: f64, p: f64, d: f64, _params: &[f64]) -> f64 {
    let c = c_to - c_from;
    let t = p / d - 1.0;
    c * (t * t * t + 1.0) + c_from
}

pub fn ease_in_out_cubic(c_from: f64, c_to: f64, p: f64, d: f64, _params: &[f64]) -> f64 {
    let c = c_to - c_from;
    let mut t = p / (d / 2.0);
    if t < 1.0 {
        0.5 * c * t.powi(3) + c_from
    } else {
        t -= 2.0;
        0.5 * c * (t.powi(3) + 2.0) + c_from
    }
}

pub fn ease_out_in_cubic(c_from: f64, c_to: f64, p: f64, d: f64, _params: &[f64]) -> f64 {
    if p < d / 2.0 {
        ease_out_cubic(c_from, (c_from + c_to) / 2.0, p, d / 2.0, _params)
    } else {
        ease_in_cubic((c_from + c_to) / 2.0, c_to, p - d / 2.0, d / 2.0, _params)
    }
}

pub fn ease_in_quart(c_from: f64, c_to: f64, p: f64, d: f64, _params: &[f64]) -> f64 {
    let c = c_to - c_from;
    c * (p / d).powi(4) + c_from
}

pub fn ease_out_quart(c_from: f64, c_to: f64, p: f64, d: f64, _params: &[f64]) -> f64 {
    let c = c_to - c_from;
    let t = p / d - 1.0;
    -c * (t.powi(4) - 1.0) + c_from
}

pub fn ease_in_out_quart(c_from: f64, c_to: f64, p: f64, d: f64, _params: &[f64]) -> f64 {
    let c = c_to - c_from;
    let mut t = p / (d / 2.0);
    if t < 1.0 {
        0.5 * c * t.powi(4) + c_from
    } else {
        t -= 2.0;
        -0.5 * c * (t.powi(4) - 2.0) + c_from
    }
}

pub fn ease_out_in_quart(c_from: f64, c_to: f64, p: f64, d: f64, _params: &[f64]) -> f64 {
    if p < d / 2.0 {
        ease_out_quart(c_from, (c_from + c_to) / 2.0, p, d / 2.0, _params)
    } else {
        ease_in_quart((c_from + c_to) / 2.0, c_to, p - d / 2.0, d / 2.0, _params)
    }
}

pub fn ease_in_quint(c_from: f64, c_to: f64, p: f64, d: f64, _params: &[f64]) -> f64 {
    let c = c_to - c_from;
    c * (p / d).powi(5) + c_from
}

pub fn ease_out_quint(c_from: f64, c_to: f64, p: f64, d: f64, _params: &[f64]) -> f64 {
    let c = c_to - c_from;
    let t = p / d - 1.0;
    c * (t.powi(5) + 1.0) + c_from
}

pub fn ease_in_out_quint(c_from: f64, c_to: f64, p: f64, d: f64, _params: &[f64]) -> f64 {
    let c = c_to - c_from;
    let mut t = p / (d / 2.0);
    if t < 1.0 {
        0.5 * c * t.powi(5) + c_from
    } else {
        t -= 2.0;
        0.5 * c * (t.powi(5) + 2.0) + c_from
    }
}

pub fn ease_out_in_quint(c_from: f64, c_to: f64, p: f64, d: f64, _params: &[f64]) -> f64 {
    if p < d / 2.0 {
        ease_out_quint(c_from, (c_from + c_to) / 2.0, p, d / 2.0, _params)
    } else {
        ease_in_quint((c_from + c_to) / 2.0, c_to, p - d / 2.0, d / 2.0, _params)
    }
}

pub fn ease_in_expo(c_from: f64, c_to: f64, p: f64, d: f64, _params: &[f64]) -> f64 {
    if p == 0.0 {
        c_from
    } else {
        c_from + (c_to - c_from) * 2.0f64.powf(10.0 * (p / d - 1.0))
    }
}

pub fn ease_out_expo(c_from: f64, c_to: f64, p: f64, d: f64, _params: &[f64]) -> f64 {
    if p == d {
        c_from + (c_to - c_from)
    } else {
        c_from + (c_to - c_from) * (-2.0f64.powf(-10.0 * p / d) + 1.0)
    }
}

pub fn ease_in_out_expo(c_from: f64, c_to: f64, p: f64, d: f64, _params: &[f64]) -> f64 {
    if p == 0.0 {
        return c_from;
    }
    if p == d {
        return c_from + (c_to - c_from);
    }
    let c = c_to - c_from;
    let mut t = p / (d / 2.0);
    if t < 1.0 {
        0.5 * c * 2.0f64.powf(10.0 * (t - 1.0)) + c_from
    } else {
        t -= 1.0;
        0.5 * c * (-2.0f64.powf(-10.0 * t) + 2.0) + c_from
    }
}

pub fn ease_out_in_expo(c_from: f64, c_to: f64, p: f64, d: f64, _params: &[f64]) -> f64 {
    if p < d / 2.0 {
        ease_out_expo(c_from, (c_from + c_to) / 2.0, p, d / 2.0, _params)
    } else {
        ease_in_expo((c_from + c_to) / 2.0, c_to, p - d / 2.0, d / 2.0, _params)
    }
}

pub fn ease_in_circ(c_from: f64, c_to: f64, p: f64, d: f64, _params: &[f64]) -> f64 {
    let c = c_to - c_from;
    let t = p / d;
    -c * ((1.0 - t * t).sqrt() - 1.0) + c_from
}

pub fn ease_out_circ(c_from: f64, c_to: f64, p: f64, d: f64, _params: &[f64]) -> f64 {
    let c = c_to - c_from;
    let t = p / d - 1.0;
    c * (1.0 - t * t).sqrt() + c_from
}

pub fn ease_in_out_circ(c_from: f64, c_to: f64, p: f64, d: f64, _params: &[f64]) -> f64 {
    let c = c_to - c_from;
    let mut t = p / (d / 2.0);
    if t < 1.0 {
        -0.5 * c * ((1.0 - t * t).sqrt() - 1.0) + c_from
    } else {
        t -= 2.0;
        0.5 * c * ((1.0 - t * t).sqrt() + 1.0) + c_from
    }
}

pub fn ease_out_in_circ(c_from: f64, c_to: f64, p: f64, d: f64, _params: &[f64]) -> f64 {
    if p < d / 2.0 {
        ease_out_circ(c_from, (c_from + c_to) / 2.0, p, d / 2.0, _params)
    } else {
        ease_in_circ((c_from + c_to) / 2.0, c_to, p - d / 2.0, d / 2.0, _params)
    }
}

fn elastic_phase(amplitude: f64, period: f64) -> f64 {
    if amplitude < 1.0 {
        period / 4.0
    } else {
        period / (2.0 * PI) * (1.0 / amplitude).asin()
    }
}

pub fn ease_in_elastic(c_from: f64, c_to: f64, p: f64, d: f64, params: &[f64]) -> f64 {
    if p == 0.0 {
        return c_from;
    }
    if p == d {
        return c_from + (c_to - c_from);
    }
    let period = param(params, 1, 0.3 * d);
    let mut amplitude = param(params, 0, 1.0);
    if amplitude < 1.0 {
        amplitude = 1.0;
    }
    let s = elastic_phase(amplitude, period);
    -amplitude * 2.0f64.powf(10.0 * (p / d - 1.0)) * ((p - s) * (2.0 * PI / period)).sin() + c_from
}

pub fn ease_out_elastic(c_from: f64, c_to: f64, p: f64, d: f64, params: &[f64]) -> f64 {
    if p == 0.0 {
        return c_from;
    }
    if p == d {
        return c_from + (c_to - c_from);
    }
    let c = c_to - c_from;
    let period = param(params, 1, 0.3 * d);
    let mut amplitude = param(params, 0, 1.0);
    if amplitude < 1.0 {
        amplitude = 1.0;
    }
    let s = elastic_phase(amplitude, period);
    amplitude * 2.0f64.powf(-10.0 * p / d) * ((p - s) * (2.0 * PI / period)).sin() + c_from + c
}

pub fn ease_in_out_elastic(c_from: f64, c_to: f64, p: f64, d: f64, params: &[f64]) -> f64 {
    if p == 0.0 {
        return c_from;
    }
    if p == d {
        return c_from + (c_to - c_from);
    }
    let c = c_to - c_from;
    let period = param(params, 1, 0.3 * d);
    let mut amplitude = param(params, 0, 1.0);
    if amplitude < 1.0 {
        amplitude = 1.0;
    }
    let s = period / 4.0;
    let mut t = p / (d / 2.0);
    if t < 1.0 {
        -0.5 * amplitude * 2.0f64.powf(10.0 * (t - 1.0)) * ((t - 1.0 - s) * (2.0 * PI / period)).sin() + c_from
    } else {
        t -= 1.0;
        amplitude * 2.0f64.powf(-10.0 * t) * ((t - s) * (2.0 * PI / period)).sin() * 0.5 + c_from + c
    }
}

pub fn ease_out_in_elastic(c_from: f64, c_to: f64, p: f64, d: f64, params: &[f64]) -> f64 {
    if p < d / 2.0 {
        ease_out_elastic(c_from, (c_from + c_to) / 2.0, p, d / 2.0, params)
    } else {
        ease_in_elastic((c_from + c_to) / 2.0, c_to, p - d / 2.0, d / 2.0, params)
    }
}

pub fn ease_in_back(c_from: f64, c_to: f64, p: f64, d: f64, params: &[f64]) -> f64 {
    let c = c_to - c_from;
    let s = param(params, 0, 1.70158);
    let t = p / d;
    c * t.powi(3) * ((s + 1.0) * t - s) + c_from
}

pub fn ease_out_back(c_from: f64, c_to: f64, p: f64, d: f64, params: &[f64]) -> f64 {
    let c = c_to - c_from;
    let s = param(params, 0, 1.70158);
    let t = p / d - 1.0;
    c * (t.powi(2) * ((s + 1.0) * t + s) + 1.0) + c_from
}

pub fn ease_in_out_back(c_from: f64, c_to: f64, p: f64, d: f64, params: &[f64]) -> f64 {
    let c = c_to - c_from;
    let mut s = param(params, 0, 1.70158);
    s *= 1.525;
    let mut t = p / (d / 2.0);
    if t < 1.0 {
        0.5 * c * t.powi(3) * ((s + 1.0) * t - s) + c_from
    } else {
        t -= 2.0;
        0.5 * c * (t.powi(2) * ((s + 1.0) * t + s) + 2.0) + c_from
    }
}

pub fn ease_out_in_back(c_from: f64, c_to: f64, p: f64, d: f64, params: &[f64]) -> f64 {
    if p < d / 2.0 {
        ease_out_back(c_from, (c_from + c_to) / 2.0, p, d / 2.0, params)
    } else {
        ease_in_back((c_from + c_to) / 2.0, c_to, p - d / 2.0, d / 2.0, params)
    }
}

pub fn ease_out_bounce(c_from: f64, c_to: f64, p: f64, d: f64, _params: &[f64]) -> f64 {
    let c = c_to - c_from;
    let t = p / d;
    if t < 1.0 / 2.75 {
        c * (7.5625 * t * t) + c_from
    } else if t < 2.0 / 2.75 {
        let t = t - 1.5 / 2.75;
        c * (7.5625 * t * t + 0.75) + c_from
    } else if t < 2.5 / 2.75 {
        let t = t - 2.25 / 2.75;
        c * (7.5625 * t * t + 0.9375) + c_from
    } else {
        let t = t - 2.625 / 2.75;
        c * (7.5625 * t * t + 0.984375) + c_from
    }
}

pub fn ease_in_bounce(c_from: f64, c_to: f64, p: f64, d: f64, _params: &[f64]) -> f64 {
    c_from + (c_to - c_from) - ease_out_bounce(0.0, c_to - c_from, d - p, d, _params)
}

pub fn ease_in_out_bounce(c_from: f64, c_to: f64, p: f64, d: f64, _params: &[f64]) -> f64 {
    let c = c_to - c_from;
    if p < d / 2.0 {
        0.5 * ease_in_bounce(0.0, c, 2.0 * p, d, _params) + c_from
    } else {
        0.5 * ease_out_bounce(0.0, c, 2.0 * (p - d / 2.0), d, _params) + c_from + 0.5 * c
    }
}

pub fn ease_out_in_bounce(c_from: f64, c_to: f64, p: f64, d: f64, _params: &[f64]) -> f64 {
    if p < d / 2.0 {
        ease_out_bounce(c_from, (c_from + c_to) / 2.0, p, d / 2.0, _params)
    } else {
        ease_in_bounce((c_from + c_to) / 2.0, c_to, p - d / 2.0, d / 2.0, _params)
    }
}

pub fn ease_in_sine(c_from: f64, c_to: f64, p: f64, d: f64, _params: &[f64]) -> f64 {
    (c_to - c_from) * (-((p / d) * (PI / 2.0)).cos()) + c_from + (c_to - c_from)
}

pub fn ease_out_sine(c_from: f64, c_to: f64, p: f64, d: f64, _params: &[f64]) -> f64 {
    (c_to - c_from) * ((p / d) * (PI / 2.0)).sin() + c_from
}

pub fn ease_in_out_sine(c_from: f64, c_to: f64, p: f64, d: f64, _params: &[f64]) -> f64 {
    -(c_to - c_from) / 2.0 * (((p / d) * PI).cos() - 1.0) + c_from
}

pub fn ease_out_in_sine(c_from: f64, c_to: f64, p: f64, d: f64, _params: &[f64]) -> f64 {
    if p < d / 2.0 {
        ease_out_sine(c_from, (c_from + c_to) / 2.0, p, d / 2.0, _params)
    } else {
        ease_in_sine((c_from + c_to) / 2.0, c_to, p - d / 2.0, d / 2.0, _params)
    }
}

/// 按名称（大小写不敏感）查找内置过渡。
pub fn transition_by_name(name: &str) -> Option<EaseFn> {
    builtin_transitions()
        .into_iter()
        .find(|(n, _)| *n == name.to_lowercase())
        .map(|(_, f)| f)
}

/// 内置过渡注册表：名称（小写）→ 函数。`Equations.init` 在 Tweener 中注册。
pub fn builtin_transitions() -> Vec<(&'static str, EaseFn)> {
    vec![
        ("linear", ease_none),
        ("easenone", ease_none),
        ("easeinquad", ease_in_quad),
        ("easeoutquad", ease_out_quad),
        ("easeinoutquad", ease_in_out_quad),
        ("easeoutinquad", ease_out_in_quad),
        ("easeincubic", ease_in_cubic),
        ("easeoutcubic", ease_out_cubic),
        ("easeinoutcubic", ease_in_out_cubic),
        ("easeoutincubic", ease_out_in_cubic),
        ("easeinquart", ease_in_quart),
        ("easeoutquart", ease_out_quart),
        ("easeinoutquart", ease_in_out_quart),
        ("easeoutinquart", ease_out_in_quart),
        ("easeinquint", ease_in_quint),
        ("easeoutquint", ease_out_quint),
        ("easeinoutquint", ease_in_out_quint),
        ("easeoutinquint", ease_out_in_quint),
        ("easeinexpo", ease_in_expo),
        ("easeoutexpo", ease_out_expo),
        ("easeinoutexpo", ease_in_out_expo),
        ("easeoutinexpo", ease_out_in_expo),
        ("easeincirc", ease_in_circ),
        ("easeoutcirc", ease_out_circ),
        ("easeinoutcirc", ease_in_out_circ),
        ("easeoutincirc", ease_out_in_circ),
        ("easeinelastic", ease_in_elastic),
        ("easeoutelastic", ease_out_elastic),
        ("easeinoutelastic", ease_in_out_elastic),
        ("easeoutinelastic", ease_out_in_elastic),
        ("easeinback", ease_in_back),
        ("easeoutback", ease_out_back),
        ("easeinoutback", ease_in_out_back),
        ("easeoutinback", ease_out_in_back),
        ("easeinbounce", ease_in_bounce),
        ("easeoutbounce", ease_out_bounce),
        ("easeinoutbounce", ease_in_out_bounce),
        ("easeoutinbounce", ease_out_in_bounce),
        ("easeinsine", ease_in_sine),
        ("easeoutsine", ease_out_sine),
        ("easeinoutsine", ease_in_out_sine),
        ("easeoutinsine", ease_out_in_sine),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn endpoints_and_linear() {
        for (name, f) in builtin_transitions() {
            assert!((f(10.0, 20.0, 0.0, 1.0, &[]) - 10.0).abs() < 1e-9, "{name} start");
            assert!((f(10.0, 20.0, 1.0, 1.0, &[]) - 20.0).abs() < 1e-9, "{name} end");
        }
        assert_eq!(ease_none(0.0, 100.0, 0.25, 1.0, &[]), 25.0);
        assert_eq!(ease_in_quad(0.0, 100.0, 0.5, 1.0, &[]), 25.0);
        assert_eq!(ease_out_quad(0.0, 100.0, 0.5, 1.0, &[]), 75.0);
    }

    #[test]
    fn sine_in_is_monotonic_and_elastic_overshoots() {
        let mut prev = ease_in_sine(0.0, 1.0, 0.0, 1.0, &[]);
        for i in 1..=10 {
            let v = ease_in_sine(0.0, 1.0, i as f64 / 10.0, 1.0, &[]);
            assert!(v >= prev);
            prev = v;
        }
        assert!(ease_out_elastic(0.0, 1.0, 0.4, 1.0, &[]).abs() > 1.0);
    }
}