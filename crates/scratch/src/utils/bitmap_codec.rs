//! `ScratchCostume.fileExtension` / 图像格式识别与解码（PNG/JPEG/SVG 原件保存）。

use crate::flash::BitmapData;
use crate::utils::png::decode_png;

#[derive(Clone, Debug)]
pub enum DecodedImage {
    /// 位图（PNG/JPEG），像素为 0xAARRGGBB。
    Bitmap(BitmapData),
    /// 原始 SVG 文本；矢量渲染在 SVG 子系统中处理。
    Svg(String),
}

pub fn decode_image(data: &[u8]) -> Result<DecodedImage, String> {
    if is_svg_data(data) {
        let text = String::from_utf8_lossy(strip_bom(data)).to_string();
        return Ok(DecodedImage::Svg(text));
    }
    if data.len() >= 8 && &data[..8] == b"\x89PNG\r\n\x1a\n" {
        return decode_png(data).map(DecodedImage::Bitmap);
    }
    if data.len() >= 2 && data[0] == 0xFF && data[1] == 0xD8 {
        return decode_jpeg(data).map(DecodedImage::Bitmap);
    }
    Err("unsupported image format".to_string())
}

pub fn strip_bom(data: &[u8]) -> &[u8] {
    if data.starts_with(&[0xEF, 0xBB, 0xBF]) {
        &data[3..]
    } else {
        data
    }
}

/// `ScratchCostume.isSVGData`: 跳过 BOM/空白后以 `<svg` 或 `<?xml` 开头。
pub fn is_svg_data(data: &[u8]) -> bool {
    let d = strip_bom(data);
    let text = String::from_utf8_lossy(&d[..d.len().min(512)]);
    let t = text.trim_start();
    t.starts_with("<svg") || t.starts_with("<?xml") || t.starts_with("<!DOCTYPE svg")
}

/// `ScratchCostume.fileExtension`: 识别 PNG/JPEG/GIF/SVG 扩展名。
pub fn file_extension(data: &[u8]) -> &'static str {
    if is_svg_data(data) {
        return ".svg";
    }
    if data.len() >= 8 && &data[..8] == b"\x89PNG\r\n\x1a\n" {
        return ".png";
    }
    if data.len() >= 2 && data[0] == 0xFF && data[1] == 0xD8 {
        return ".jpg";
    }
    if data.len() >= 6 && &data[..6] == b"GIF89a" || data.len() >= 6 && &data[..6] == b"GIF87a" {
        return ".gif";
    }
    ".bin"
}

/// 对应 `ScratchCostume.scaleForScratch`: 将过大的位图按 Scratch 规则缩小到
/// 480x360 视口内（细节见原版 `ScratchCostume.as`）。
pub fn scale_for_scratch(bmp: &BitmapData) -> BitmapData {
    let w = bmp.width as f64;
    let h = bmp.height as f64;
    if w <= 480.0 && h <= 360.0 {
        return bmp.clone();
    }
    let s = (480.0 / w).min(360.0 / h);
    let nw = (w * s).round().max(1.0) as u32;
    let nh = (h * s).round().max(1.0) as u32;
    resample_nearest(bmp, nw, nh)
}

pub fn resample_nearest(src: &BitmapData, nw: u32, nh: u32) -> BitmapData {
    let mut out = BitmapData::new(nw.max(1), nh.max(1));
    for y in 0..out.height {
        for x in 0..out.width {
            let sx = ((x as f64 + 0.5) * src.width as f64 / out.width as f64).floor() as usize;
            let sy = ((y as f64 + 0.5) * src.height as f64 / out.height as f64).floor() as usize;
            let sx = sx.min(src.width.saturating_sub(1) as usize);
            let sy = sy.min(src.height.saturating_sub(1) as usize);
            out.pixels[(y * out.width + x) as usize] =
                *src.pixels.get(sy * src.width as usize + sx).unwrap_or(&0);
        }
    }
    out
}

pub fn decode_jpeg(bytes: &[u8]) -> Result<BitmapData, String> {
    let mut decoder = jpeg_decoder::Decoder::new(std::io::Cursor::new(bytes));
    let pixels = decoder.decode().map_err(|e| format!("jpeg: {e}"))?;
    let info = decoder.info().ok_or_else(|| "jpeg: no info".to_string())?;
    let w = info.width as usize;
    let h = info.height as usize;
    let mut out = vec![0xFF00_0000u32; w * h];
    match info.pixel_format {
        jpeg_decoder::PixelFormat::RGB24 => {
            for i in 0..(w * h).min(pixels.len() / 3) {
                out[i] = 0xFF00_0000
                    | ((pixels[i * 3] as u32) << 16)
                    | ((pixels[i * 3 + 1] as u32) << 8)
                    | pixels[i * 3 + 2] as u32;
            }
        }
        jpeg_decoder::PixelFormat::L8 => {
            for i in 0..(w * h).min(pixels.len()) {
                let v = pixels[i] as u32;
                out[i] = 0xFF00_0000 | (v << 16) | (v << 8) | v;
            }
        }
        jpeg_decoder::PixelFormat::L16 => {
            for i in 0..(w * h).min(pixels.len() / 2) {
                let v = pixels[i * 2] as u32;
                out[i] = 0xFF00_0000 | (v << 16) | (v << 8) | v;
            }
        }
        jpeg_decoder::PixelFormat::CMYK32 => {
            for i in 0..(w * h).min(pixels.len() / 4) {
                let c = pixels[i * 4] as u32;
                let m = pixels[i * 4 + 1] as u32;
                let y = pixels[i * 4 + 2] as u32;
                let k = pixels[i * 4 + 3] as u32;
                let r = 255u32.saturating_sub((c * k) / 255) as u32;
                let g = 255u32.saturating_sub((m * k) / 255) as u32;
                let b = 255u32.saturating_sub((y * k) / 255) as u32;
                out[i] = 0xFF00_0000 | (r << 16) | (g << 8) | b;
            }
        }
    }
    Ok(BitmapData::from_pixels(w as u32, h as u32, out))
}
