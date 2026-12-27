//! `caurina.transitions.AuxFunctions`：颜色通道提取与对象合并工具。

use std::collections::BTreeMap;

pub fn number_to_r(num: u32) -> f64 {
    ((num >> 16) & 0xFF) as f64
}
pub fn number_to_g(num: u32) -> f64 {
    ((num >> 8) & 0xFF) as f64
}
pub fn number_to_b(num: u32) -> f64 {
    (num & 0xFF) as f64
}

/// 拼接 RGB 通道（`r`/`g`/`b` 为 0..=255）。
pub fn rgb_to_number(r: f64, g: f64, b: f64) -> u32 {
    ((r.round().clamp(0.0, 255.0) as u32) << 16)
        | ((g.round().clamp(0.0, 255.0) as u32) << 8)
        | (b.round().clamp(0.0, 255.0) as u32)
}

pub fn get_object_length(object: &BTreeMap<String, f64>) -> usize {
    object.len()
}

/// 合并两个对象：`second` 的同名键覆盖 `first`（对应 `concatObjects`）。
pub fn concat_objects(
    first: &BTreeMap<String, f64>,
    second: &BTreeMap<String, f64>,
) -> BTreeMap<String, f64> {
    let mut result = first.clone();
    result.extend(second.iter().map(|(k, v)| (k.clone(), *v)));
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn channels_round_trip() {
        assert_eq!(number_to_r(0xFF6600), 255.0);
        assert_eq!(number_to_g(0xFF6600), 102.0);
        assert_eq!(number_to_b(0xFF6600), 0.0);
        assert_eq!(rgb_to_number(255.0, 102.0, 0.0), 0xFF6600);
    }
}