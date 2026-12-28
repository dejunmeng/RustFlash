//! SVG 场景的纯 Rust 软光栅化（填充扫描线 + 描边胶囊 + 内嵌位图），
//! 让 SVG 造型在无 Flash 显示树/AVM2 的运行时里也能作为位图采样与命中测试。
//!
//! 使用 3×3 超采样做抗锯齿；只支持运行时实际需要的路径填充/描边与内嵌图，
//! 渐变近似的取平均色（ScratchCat 等默认资源均为纯色）。

use crate::flash::{BitmapData, Matrix, Point};
use crate::svgutils::{
    SvgDrawItem, SvgFillStyle, SvgGraphicsCommand, SvgImageDraw, SvgRenderedPath, SvgScene,
    SvgWinding,
};

const SS: usize = 3; // 每个像素 3×3 子采样
const MAX_DIM: u32 = 4096;

/// 把扁平化的 SVG 场景渲染为 ARGB 位图（背景透明）。
pub fn rasterize_scene(scene: &SvgScene, width: u32, height: u32) -> BitmapData {
    let mut out = BitmapData::new(width.min(MAX_DIM), height.min(MAX_DIM));
    if out.width == 0 || out.height == 0 {
        return out;
    }
    for item in &scene.items {
        match item {
            SvgDrawItem::Path {
                rendered, transform, ..
            } => {
                let subpaths = flatten_path(rendered, transform.as_ref());
                if let Some(fill) = &rendered.fill {
                    if let Some((color, alpha)) = resolve_fill(fill) {
                        // 原版 fill="none" 用白色 alpha=0.01 占位，不产生可见填充
                        if alpha > 0.02 {
                            rasterize_fill(&mut out, &subpaths, rendered.winding, color, alpha);
                        }
                    }
                }
                if let Some(stroke) = &rendered.stroke {
                    let alpha = stroke.alpha.clamp(0.0, 1.0);
                    if alpha > 0.0 && stroke.width > 0.0 {
                        let color = (stroke.color as u32) & 0x00FF_FFFF;
                        rasterize_stroke(&mut out, &subpaths, stroke.width, color, alpha);
                    }
                }
            }
            SvgDrawItem::Image(draw) => draw_image(&mut out, draw),
            SvgDrawItem::Text(_) => {
                // 原版文本依赖 Flash TextField；默认 Scratch 资源不含 SVG 文本。
            }
        }
    }
    out
}

fn resolve_fill(fill: &SvgFillStyle) -> Option<(u32, f64)> {
    match fill {
        SvgFillStyle::Solid { color, alpha } => Some((*color & 0x00FF_FFFF, alpha.clamp(0.0, 1.0))),
        SvgFillStyle::Gradient { stops, .. } => {
            if stops.is_empty() {
                return None;
            }
            // 简化：取色标平均色/平均 alpha（纯色路径不受影响）。
            let mut sr = 0.0;
            let mut sg = 0.0;
            let mut sb = 0.0;
            let mut sa = 0.0;
            for s in stops {
                let c = s.color & 0x00FF_FFFF;
                sr += ((c >> 16) & 0xFF) as f64;
                sg += ((c >> 8) & 0xFF) as f64;
                sb += (c & 0xFF) as f64;
                sa += s.alpha.clamp(0.0, 1.0);
            }
            let n = stops.len() as f64;
            Some((
                0x00FF_FFFF
                    & ((((sr / n).round() as u32) << 16)
                        | (((sg / n).round() as u32) << 8)
                        | ((sb / n).round() as u32)),
                (sa / n).clamp(0.0, 1.0),
            ))
        }
    }
}

fn flatten_point(x: f64, y: f64, m: Option<&Matrix>) -> (f64, f64) {
    match m {
        Some(m) => {
            let p = m.transform_point(Point::new(x, y));
            (p.x, p.y)
        }
        None => (x, y),
    }
}

/// 把路径命令展开为折线子路径；原有直线段保留，二次曲线按长度细分。
fn flatten_path(rendered: &SvgRenderedPath, transform: Option<&Matrix>) -> Vec<Vec<(f64, f64)>> {
    let mut subpaths: Vec<Vec<(f64, f64)>> = Vec::new();
    let mut cur: Vec<(f64, f64)> = Vec::new();
    let mut cur_pt = (0.0, 0.0);
    for cmd in &rendered.commands {
        match *cmd {
            SvgGraphicsCommand::MoveTo { x, y } => {
                if cur.len() >= 2 {
                    subpaths.push(std::mem::take(&mut cur));
                } else {
                    cur.clear();
                }
                let p = flatten_point(x, y, transform);
                cur.push(p);
                cur_pt = p;
            }
            SvgGraphicsCommand::LineTo { x, y } => {
                let p = flatten_point(x, y, transform);
                if cur.is_empty() {
                    cur.push(cur_pt);
                }
                cur.push(p);
                cur_pt = p;
            }
            SvgGraphicsCommand::CurveTo {
                control_x,
                control_y,
                anchor_x,
                anchor_y,
            } => {
                let p0 = cur_pt;
                let p1 = flatten_point(control_x, control_y, transform);
                let p2 = flatten_point(anchor_x, anchor_y, transform);
                if cur.is_empty() {
                    cur.push(p0);
                }
                let approx_len =
                    ((p1.0 - p0.0).hypot(p1.1 - p0.1) + (p2.0 - p1.0).hypot(p2.1 - p1.1)) * 1.5;
                let steps = ((approx_len / 2.0).ceil() as usize).clamp(4, 24);
                for i in 1..=steps {
                    let t = i as f64 / steps as f64;
                    let u = 1.0 - t;
                    let x = u * u * p0.0 + 2.0 * u * t * p1.0 + t * t * p2.0;
                    let y = u * u * p0.1 + 2.0 * u * t * p1.1 + t * t * p2.1;
                    cur.push((x, y));
                }
                cur_pt = p2;
            }
        }
    }
    if cur.len() >= 2 {
        subpaths.push(cur);
    }
    // 原版 close_path 生成显式 LineTo 回到起点；若仍缺失则填充时隐式闭合。
    subpaths
}

fn pixel_blend(out: &mut BitmapData, x: u32, y: u32, color: u32, alpha: f64) {
    if alpha <= 0.0 {
        return;
    }
    let a = (alpha.clamp(0.0, 1.0) * 255.0).round() as u32;
    if a == 0 {
        return;
    }
    let src = (a << 24) | (color & 0x00FF_FFFF);
    let dst = &mut out.pixels[(y * out.width + x) as usize];
    crate::render::blend_pixel(dst, src);
}

fn rasterize_fill(
    out: &mut BitmapData,
    subpaths: &[Vec<(f64, f64)>],
    winding: SvgWinding,
    color: u32,
    alpha: f64,
) {
    let w = out.width as usize;
    let h = out.height as usize;
    if w == 0 || h == 0 || subpaths.is_empty() {
        return;
    }
    // 所有子路径的边合并后统一做扫描线，正确处理 evenodd/nonzero 与孔洞。
    let mut edges: Vec<(f64, f64, f64, f64)> = Vec::new();
    let mut min_y = f64::INFINITY;
    let mut max_y = f64::NEG_INFINITY;
    for sp in subpaths {
        if sp.len() < 2 {
            continue;
        }
        for i in 0..sp.len() {
            let (x0, y0) = sp[i];
            let (x1, y1) = sp[(i + 1) % sp.len()];
            if !x0.is_finite() || !y0.is_finite() || !x1.is_finite() || !y1.is_finite() {
                continue;
            }
            if y0 == y1 {
                continue;
            }
            let (lo, hi) = if y0 < y1 { (y0, y1) } else { (y1, y0) };
            if hi < 0.0 || lo > h as f64 {
                continue;
            }
            min_y = min_y.min(lo);
            max_y = max_y.max(hi);
            edges.push((x0, y0, x1, y1));
        }
    }
    if edges.is_empty() {
        return;
    }
    let row_lo = (min_y.floor().max(0.0) as usize * SS).min(h * SS);
    let row_hi = (max_y.ceil().min(h as f64).max(0.0) as usize * SS).min(h * SS);
    let mut cover = vec![0.0f32; w * h];
    let mut xs: Vec<(f64, i8)> = Vec::new();
    let inv_ss = 1.0 / SS as f64;
    for ys in row_lo..row_hi {
        let y = (ys as f64 + 0.5) * inv_ss;
        xs.clear();
        for &(x0, y0, x1, y1) in &edges {
            let crosses = (y0 <= y && y1 > y) || (y1 <= y && y0 > y);
            if !crosses {
                continue;
            }
            let t = (y - y0) / (y1 - y0);
            let x = x0 + t * (x1 - x0);
            xs.push((x, if y1 > y0 { 1 } else { -1 }));
        }
        if xs.len() < 2 {
            continue;
        }
        xs.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap_or(std::cmp::Ordering::Equal));
        let py = ys / SS;
        let mut spans: Vec<(f64, f64)> = Vec::new();
        match winding {
            SvgWinding::EvenOdd => {
                let mut i = 0;
                while i + 1 < xs.len() {
                    spans.push((xs[i].0, xs[i + 1].0));
                    i += 2;
                }
            }
            SvgWinding::NonZero => {
                let mut wn = 0i32;
                let mut start: Option<f64> = None;
                for &(x, dir) in &xs {
                    let prev = wn;
                    wn += dir as i32;
                    if prev == 0 && wn != 0 {
                        start = Some(x);
                    } else if prev != 0 && wn == 0 {
                        if let Some(sx) = start.take() {
                            if x > sx {
                                spans.push((sx, x));
                            }
                        }
                    }
                }
            }
        }
        for (xa, xb) in spans {
            if xb <= xa {
                continue;
            }
            let k0 = ((xa * SS as f64) - 0.5).ceil() as i64;
            let k1 = ((xb * SS as f64) - 0.5).ceil() as i64;
            let k0 = k0.clamp(0, (w * SS) as i64);
            let k1 = k1.clamp(0, (w * SS) as i64);
            for k in k0..k1 {
                let px = (k as usize) / SS;
                cover[py * w + px] += 1.0;
            }
        }
    }
    let denom = (SS * SS) as f32;
    for y in 0..h {
        for x in 0..w {
            let c = cover[y * w + x];
            if c > 0.0 {
                let cov = (c / denom) as f64;
                pixel_blend(out, x as u32, y as u32, color, alpha * cov);
            }
        }
    }
}

fn rasterize_stroke(
    out: &mut BitmapData,
    subpaths: &[Vec<(f64, f64)>],
    width: f64,
    color: u32,
    alpha: f64,
) {
    let half = width.max(0.0) / 2.0;
    if half <= 0.0 {
        return;
    }
    let inv_ss = 1.0 / SS as f64;
    for sp in subpaths {
        if sp.len() < 2 {
            continue;
        }
        for i in 0..sp.len() - 1 {
            let (x0, y0) = sp[i];
            let (x1, y1) = sp[i + 1];
            if !x0.is_finite() || !y0.is_finite() || !x1.is_finite() || !y1.is_finite() {
                continue;
            }
            let min_x = (x0.min(x1) - half).floor() as i32;
            let max_x = (x0.max(x1) + half).ceil() as i32;
            let min_y = (y0.min(y1) - half).floor() as i32;
            let max_y = (y0.max(y1) + half).ceil() as i32;
            let px0 = min_x.clamp(0, out.width as i32);
            let px1 = max_x.clamp(0, out.width as i32);
            let py0 = min_y.clamp(0, out.height as i32);
            let py1 = max_y.clamp(0, out.height as i32);
            let dx = x1 - x0;
            let dy = y1 - y0;
            let len2 = dx * dx + dy * dy;
            for py in py0..py1 {
                for px in px0..px1 {
                    let mut hits = 0usize;
                    for sy in 0..SS {
                        let y = py as f64 + (sy as f64 + 0.5) * inv_ss;
                        for sx in 0..SS {
                            let x = px as f64 + (sx as f64 + 0.5) * inv_ss;
                            let d2 = if len2 <= f64::EPSILON {
                                (x - x0) * (x - x0) + (y - y0) * (y - y0)
                            } else {
                                let t = (((x - x0) * dx + (y - y0) * dy) / len2).clamp(0.0, 1.0);
                                let cx = x0 + t * dx;
                                let cy = y0 + t * dy;
                                (x - cx) * (x - cx) + (y - cy) * (y - cy)
                            };
                            if d2 <= half * half {
                                hits += 1;
                            }
                        }
                    }
                    if hits > 0 {
                        let cov = hits as f64 / (SS * SS) as f64;
                        pixel_blend(out, px as u32, py as u32, color, alpha * cov);
                    }
                }
            }
        }
    }
}

fn draw_image(out: &mut BitmapData, draw: &SvgImageDraw) {
    let bmp = &draw.bitmap;
    if bmp.width == 0 || bmp.height == 0 {
        return;
    }
    let alpha = draw.alpha.clamp(0.0, 1.0);
    if alpha <= 0.0 {
        return;
    }
    // 目标包围盒：根据 x/y 与 transform 计算。
    let corners_local = [
        (0.0, 0.0),
        (bmp.width as f64, 0.0),
        (bmp.width as f64, bmp.height as f64),
        (0.0, bmp.height as f64),
    ];
    let map = |lx: f64, ly: f64| -> (f64, f64) {
        match &draw.transform {
            Some(m) => {
                // 原版有 transform 时忽略 image 的 x/y
                let p = m.transform_point(Point::new(lx, ly));
                (p.x, p.y)
            }
            None => (draw.x + lx, draw.y + ly),
        }
    };
    let mut min_x = f64::INFINITY;
    let mut min_y = f64::INFINITY;
    let mut max_x = f64::NEG_INFINITY;
    let mut max_y = f64::NEG_INFINITY;
    for (lx, ly) in corners_local {
        let (tx, ty) = map(lx, ly);
        min_x = min_x.min(tx);
        min_y = min_y.min(ty);
        max_x = max_x.max(tx);
        max_y = max_y.max(ty);
    }
    if !min_x.is_finite() || !min_y.is_finite() || !max_x.is_finite() || !max_y.is_finite() {
        return;
    }
    let px0 = min_x.floor().clamp(0.0, out.width as f64) as u32;
    let px1 = max_x.ceil().clamp(0.0, out.width as f64) as u32;
    let py0 = min_y.floor().clamp(0.0, out.height as f64) as u32;
    let py1 = max_y.ceil().clamp(0.0, out.height as f64) as u32;
    // 计算逆变换（dest -> local）
    let inv = match &draw.transform {
        Some(m) => {
            let mut copy = *m;
            copy.invert();
            Some(copy)
        }
        None => None,
    };
    for py in py0..py1 {
        for px in px0..px1 {
            let (dx, dy) = (px as f64 + 0.5, py as f64 + 0.5);
            let (sx, sy) = match inv {
                Some(m) => {
                    let p = m.transform_point(Point::new(dx, dy));
                    (p.x, p.y)
                }
                None => (dx - draw.x, dy - draw.y),
            };
            if sx < 0.0 || sy < 0.0 || sx >= bmp.width as f64 || sy >= bmp.height as f64 {
                continue;
            }
            let src = bmp.pixels[(sy.floor() as u32 * bmp.width + sx.floor() as u32) as usize];
            let sa = ((src >> 24) & 0xFF) as f64 / 255.0 * alpha;
            if sa <= 0.0 {
                continue;
            }
            let color = src & 0x00FF_FFFF;
            pixel_blend(out, px, py, color, sa);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rasterize_rect_fill_and_stroke() {
        let svg = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 20 10">
            <rect x="2" y="2" width="8" height="6" fill="#FF0000"/>
            <path d="M 12 2 L 18 2 L 18 8" fill="none" stroke="#000000" stroke-width="2"/>
        </svg>"##;
        let mut imp = crate::svgutils::SVGImporter::from_str(std::str::from_utf8(svg).unwrap());
        imp.load_all_images();
        let scene = crate::svgutils::SVGDisplayRender::render_sprite(imp.root.as_ref().unwrap(), false);
        let bmp = rasterize_scene(&scene, 20, 10);
        // 填充内部应为红色（alpha 255）
        assert_eq!(bmp.pixels[4 * 20 + 5], 0xFFFF_0000);
        // 外部透明
        assert_eq!(bmp.pixels[0], 0);
        // 描边附近存在深色像素
        let dark = bmp
            .pixels
            .iter()
            .any(|&p| (p >> 24) > 0 && ((p >> 16) & 0xFF) < 80 && (p & 0xFF) < 80);
        assert!(dark);
    }
}
