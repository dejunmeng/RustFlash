//! `webcamui/inspirit/` Canny 边缘检测器占位实现。
//!
//! 原版由 7 个极小的 `mx.core.ByteArrayAsset` 子类组成（AGAL shader 字节码），
//! 主类 `InspiritCannyEdgeDetector` 通过 `ShaderFilter` 在 GPU 上执行灰化、
//! 高斯模糊、Sobel 边缘幅值/方向、非极大值抑制与滞后阈值。仓库仅有 subclasses
//! 的反编译占位（各 14 行），主 AS3 文件缺失于 Legacy；这里提供 CPU 近似
//! 参考实现与资源类型占位，供 [`super::web_cam_pane`] 调用。

use crate::flash::BitmapData;

#[derive(Clone, Debug, Default)]
pub struct InspiritCannyEdgeDetectorBytesToBitmap;
#[derive(Clone, Debug, Default)]
pub struct InspiritCannyEdgeDetectorEdgeDiff;
#[derive(Clone, Debug, Default)]
pub struct InspiritCannyEdgeDetectorEdgeMagnitude;
#[derive(Clone, Debug, Default)]
pub struct InspiritCannyEdgeDetectorGaussBlur;
#[derive(Clone, Debug, Default)]
pub struct InspiritCannyEdgeDetectorGray;
#[derive(Clone, Debug, Default)]
pub struct InspiritCannyEdgeDetectorHysteresis;

/// 对应 `InspiritCannyEdgeDetector`：CPU 版灰度 + Sobel 幅值 + 滞后阈值近似。
/// 原版参数 `lowThreshold` / `highThreshold` 由 WebCamPane 设置。
#[derive(Clone, Debug)]
pub struct InspiritCannyEdgeDetector {
    pub low_threshold: f64,
    pub high_threshold: f64,
    pub width: u32,
    pub height: u32,
    pub last_edge_map: Vec<u8>,
}

impl Default for InspiritCannyEdgeDetector {
    fn default() -> Self {
        Self::new(0.2, 0.8)
    }
}

impl InspiritCannyEdgeDetector {
    pub fn new(low: f64, high: f64) -> Self {
        Self {
            low_threshold: low,
            high_threshold: high,
            width: 0,
            height: 0,
            last_edge_map: Vec::new(),
        }
    }

    /// 对输入位图生成边缘图（0..255），返回与输入同尺寸的灰度边缘位图。
    pub fn detect(&mut self, source: &BitmapData) -> BitmapData {
        let w = source.width as usize;
        let h = source.height as usize;
        self.width = w as u32;
        self.height = h as u32;
        if w == 0 || h == 0 {
            self.last_edge_map.clear();
            return BitmapData::new(0, 0);
        }
        let mut gray = vec![0f64; w * h];
        for i in 0..w * h {
            let p = source.pixels[i];
            let a = ((p >> 24) & 255) as f64 / 255.0;
            let lum = (0.299 * ((p >> 16) & 255) as f64
                + 0.587 * ((p >> 8) & 255) as f64
                + 0.114 * (p & 255) as f64)
                * a;
            gray[i] = lum;
        }
        let mut mag = vec![0f64; w * h];
        for y in 1..h.saturating_sub(1) {
            for x in 1..w.saturating_sub(1) {
                let gx = -gray[(y - 1) * w + x - 1] + gray[(y - 1) * w + x + 1]
                    - 2.0 * gray[y * w + x - 1]
                    + 2.0 * gray[y * w + x + 1]
                    - gray[(y + 1) * w + x - 1]
                    + gray[(y + 1) * w + x + 1];
                let gy = -gray[(y - 1) * w + x - 1]
                    - 2.0 * gray[(y - 1) * w + x]
                    - gray[(y - 1) * w + x + 1]
                    + gray[(y + 1) * w + x - 1]
                    + 2.0 * gray[(y + 1) * w + x]
                    + gray[(y + 1) * w + x + 1];
                mag[y * w + x] = (gx * gx + gy * gy).sqrt();
            }
        }
        let max_mag = mag.iter().cloned().fold(0.0f64, f64::max).max(1.0);
        let mut edges = vec![0u8; w * h];
        let high = (self.high_threshold.max(0.0).min(1.0) * max_mag).max(1.0);
        let low = (self.low_threshold.max(0.0).min(1.0) * max_mag).max(0.0);
        for i in 0..w * h {
            if mag[i] >= high {
                edges[i] = 255;
            } else if mag[i] >= low {
                edges[i] = 128;
            }
        }
        // 滞后阈值：仅保留与强边缘 8 邻接的弱边缘
        let mut out_edges = edges.clone();
        for y in 0..h {
            for x in 0..w {
                let idx = y * w + x;
                if edges[idx] != 128 {
                    continue;
                }
                let mut strong = false;
                'outer: for dy in -1i32..=1 {
                    for dx in -1i32..=1 {
                        let nx = x as i32 + dx;
                        let ny = y as i32 + dy;
                        if nx >= 0 && ny >= 0 && (nx as usize) < w && (ny as usize) < h {
                            if edges[ny as usize * w + nx as usize] == 255 {
                                strong = true;
                                break 'outer;
                            }
                        }
                    }
                }
                out_edges[idx] = if strong { 255 } else { 0 };
            }
        }
        self.last_edge_map = out_edges;
        let mut pixels = vec![0u32; w * h];
        for i in 0..w * h {
            let v = self.last_edge_map[i] as u32;
            pixels[i] = 0xFF00_0000 | (v << 16) | (v << 8) | v;
        }
        BitmapData::from_pixels(w as u32, h as u32, pixels)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn canny_detects_rectangle_edges() {
        let w = 8u32;
        let h = 8u32;
        let mut px = vec![0xFF00_0000u32; (w * h) as usize];
        for y in 2..6 {
            for x in 2..6 {
                px[(y * w + x) as usize] = 0xFFFF_FFFF;
            }
        }
        let src = BitmapData::from_pixels(w, h, px);
        let mut det = InspiritCannyEdgeDetector::new(0.1, 0.5);
        let out = det.detect(&src);
        assert_eq!(out.width, 8);
        assert_eq!(out.height, 8);
        assert!(det.last_edge_map.iter().any(|&v| v == 255));
        // 中心为纯色内部，无强边缘（Sobel 应为 0）
        assert_eq!(det.last_edge_map[(4 * 8 + 4) as usize], 0);
    }
}
