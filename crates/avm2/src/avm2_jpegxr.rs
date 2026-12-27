//! JPEG-XR recognition and RGBA decoding for Loader image content.
//!
//! The `jxr` crate provides the codec; this module keeps the Loader-specific
//! byte order and error handling in one place.

use jxr::{
    AlphaMode, ChannelLayout, ColorFormat, DecodeRequest, DecodedImage, DecodedSamples, JxrView,
    PixelFormat, PlaneDescriptor, SampleFormat,
};

pub struct JpegXrImage {
    pub width: u32,
    pub height: u32,
    /// Straight (non-premultiplied) RGBA bytes.
    pub data: Vec<u8>,
}

pub fn is_jpegxr(data: &[u8]) -> bool {
    data.starts_with(&[0x49, 0x49, 0xbc, 0x01])
        || data.starts_with(&[0x4d, 0x4d, 0x00, 0xbc])
}

pub fn decode_rgba8(data: &[u8]) -> Result<JpegXrImage, String> {
    let view = JxrView::parse(data).map_err(|e| e.to_string())?;
    let info = view.info();
    let (width, height) = info.dimensions();
    let gray = info.primary.color_format == ColorFormat::Luma;
    let alpha = info.alpha_mode != AlphaMode::None;
    let (layout, channels) = match (gray, alpha) {
        (true, false) => (ChannelLayout::Luma, 1),
        (true, true) => (ChannelLayout::LumaAlpha, 2),
        (false, false) => (ChannelLayout::Rgb, 3),
        (false, true) => (ChannelLayout::Rgba, 4),
    };
    let wide = matches!(
        info.primary.sample_format,
        SampleFormat::Unsigned { bits } if bits > 8
    );
    let format = if wide {
        PixelFormat::U16(layout)
    } else {
        PixelFormat::U8(layout)
    };
    let image = view
        .decoder()
        .decode(&DecodeRequest::new(format))
        .map_err(|e| e.to_string())?;
    let plane = single_plane(&image)?;
    let samples = match &image.samples {
        DecodedSamples::U8(samples) => tightly_packed(samples, plane, 1, channels)?,
        DecodedSamples::U16(samples) => tightly_packed(samples, plane, 2, channels)?
            .into_iter()
            .map(|sample| ((u32::from(sample) + 128) / 257) as u8)
            .collect(),
        _ => return Err("Unexpected JPEG-XR decoder output".to_string()),
    };
    let data = match channels {
        1 => samples.iter().flat_map(|&l| [l, l, l, 255]).collect(),
        2 => samples
            .as_chunks::<2>()
            .0
            .iter()
            .flat_map(|&[l, a]| [l, l, l, a])
            .collect(),
        3 => samples
            .as_chunks::<3>()
            .0
            .iter()
            .flat_map(|&[r, g, b]| [r, g, b, 255])
            .collect(),
        _ => samples,
    };
    Ok(JpegXrImage {
        width,
        height,
        data,
    })
}

fn single_plane(image: &DecodedImage) -> Result<&PlaneDescriptor, String> {
    match image.planes.as_slice() {
        [plane] => Ok(plane),
        _ => Err("Unexpected JPEG-XR plane layout".to_string()),
    }
}

fn tightly_packed<T: Copy>(
    samples: &[T],
    plane: &PlaneDescriptor,
    sample_size: usize,
    samples_per_pixel: usize,
) -> Result<Vec<T>, String> {
    let row_len = plane.width as usize * samples_per_pixel;
    let stride = plane.row_stride_bytes / sample_size;
    let offset = plane.byte_offset / sample_size;
    let mut packed = Vec::with_capacity(row_len * plane.height as usize);
    for y in 0..plane.height as usize {
        let start = offset + y * stride;
        let row = samples
            .get(start..start + row_len)
            .ok_or_else(|| "JPEG-XR plane out of bounds".to_string())?;
        packed.extend_from_slice(row);
    }
    Ok(packed)
}
