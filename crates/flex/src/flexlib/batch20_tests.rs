//! 第20批：ICO/ICNS 图标解析器二进制格式与 IconLoader 加载。

use super::*;
use crate::flexlib::controls::iconLoaderClasses::{
    IIconParser, IconPixels, decompress_bitmap,
};
use crate::flexlib::controls::{IconLoader, IcnsParser, IcoParser};

fn u16le(v: u16) -> [u8; 2] {
    v.to_le_bytes()
}
fn u32le(v: u32) -> [u8; 4] {
    v.to_le_bytes()
}
fn u32be(v: u32) -> [u8; 4] {
    v.to_be_bytes()
}

/// 构造含一个 2x2、32bpp BI_RGB 图标的 ICO（像素自底向上 BGRA）。
fn synthetic_ico() -> Vec<u8> {
    let mut data = Vec::new();
    data.extend_from_slice(&u16le(0));
    data.extend_from_slice(&u16le(1));
    data.extend_from_slice(&u16le(1));
    // ICONDIRENTRY
    data.push(2); // w
    data.push(2); // h
    data.push(0); // colors
    data.push(0); // reserved
    data.extend_from_slice(&u16le(1)); // planes
    data.extend_from_slice(&u16le(32)); // bit count
    let header_len = 40u32;
    let pixel_len = 2 * 2 * 4; // biHeight=4 → XOR 行数 2
    data.extend_from_slice(&u32le(header_len + pixel_len));
    data.extend_from_slice(&u32le(6 + 16));
    // BITMAPINFOHEADER（biHeight = 2*2）
    data.extend_from_slice(&u32le(40));
    data.extend_from_slice(&u32le(2));
    data.extend_from_slice(&u32le(4));
    data.extend_from_slice(&u16le(1));
    data.extend_from_slice(&u16le(32));
    data.extend_from_slice(&u32le(0)); // BI_RGB
    data.extend_from_slice(&u32le(pixel_len as u32));
    data.extend_from_slice(&u32le(0));
    data.extend_from_slice(&u32le(0));
    data.extend_from_slice(&u32le(0));
    data.extend_from_slice(&u32le(0));
    // XOR 像素（自底向上）：底行红、绿；顶行蓝、白（BGRA）
    for px in [[0, 0, 255, 255], [0, 255, 0, 255], [255, 0, 0, 255], [255, 255, 255, 255]] {
        data.extend_from_slice(&px);
    }
    data
}

#[test]
fn ico_parser_parses_header_dirs_and_pixels() {
    let data = synthetic_ico();
    let mut p = IcoParser::new();
    p.set_data(data);
    p.parse();
    assert!(p.valid_icon());
    assert_eq!(p.sizes(), vec![2]);
    assert_eq!(p.num_icons, 1);
    assert_eq!(p.dir_entries[0].w_bit_count, 32);
    let px: IconPixels = p.get_icon_for_size(2).expect("icon");
    assert_eq!(px.size, 2);
    // 翻转后顶行应为蓝/白（大端 ARGB）
    assert_eq!(px.pixel(0, 0), 0xFF0000FF);
    assert_eq!(px.pixel(1, 0), 0xFFFFFFFF);
    assert_eq!(px.pixel(0, 1), 0xFFFF0000);
    // 降级：请求 16 → 取唯一可用尺寸 2
    assert_eq!(p.get_icon_for_size(16).map(|i| i.size), Some(2));
    // trait 接口一致
    let mut q = IcoParser::new();
    q.set_data(synthetic_ico());
    IIconParser::parse(&mut q);
    assert!(IIconParser::valid_icon(&q));
    assert_eq!(IIconParser::sizes(&q), &[2]);
}

#[test]
fn ico_parser_rejects_bad_magic() {
    let mut p = IcoParser::new();
    p.set_data(vec![0, 0, 2, 0, 0, 0]);
    p.parse();
    assert!(!p.valid_icon());
    assert!(p.get_icon_for_size(16).is_none());
}

#[test]
fn icns_decompress_rle_channels() {
    // R/G 通道压缩 run（0x81 → runLen=2, 值 10/20），B 通道未压缩（0x01 → 2 字节）
    let raw = [0x81, 10, 0x81, 20, 0x01, 30, 40];
    let out = decompress_bitmap(&raw, 2);
    assert_eq!(out, vec![0xFF, 10, 20, 30, 0xFF, 10, 20, 40]);
}

#[test]
fn icns_parser_parses_16_icon_and_mask() {
    // is32（16x16，RLE 三通道各两段未压缩 run）+ s8mk（16x16 蒙版）
    let mut body = Vec::new();
    for channel_val in [200u8, 100, 50] {
        body.push(127);
        body.extend(std::iter::repeat_n(channel_val, 128));
        body.push(127);
        body.extend(std::iter::repeat_n(channel_val, 128));
    }
    let mut mask = Vec::new();
    mask.extend(std::iter::repeat_n(0xFFu8, 256));
    let mut data = Vec::new();
    data.extend_from_slice(b"icns");
    let total_len = 8 + (8 + body.len()) + (8 + mask.len());
    data.extend_from_slice(&u32be(total_len as u32));
    data.extend_from_slice(b"is32");
    data.extend_from_slice(&u32be((8 + body.len()) as u32));
    data.extend_from_slice(&body);
    data.extend_from_slice(b"s8mk");
    data.extend_from_slice(&u32be((8 + mask.len()) as u32));
    data.extend_from_slice(&mask);

    let mut p = IcnsParser::new();
    p.set_data(data);
    p.parse();
    assert!(p.valid_icon());
    assert_eq!(p.sizes_list(), vec![16]);
    let px = p.get_icon_for_size(16).expect("icns icon");
    assert_eq!(px.pixel(0, 0), 0xFFC86432);
    assert_eq!(px.pixel(15, 15), 0xFFC86432);
}

#[test]
fn icon_loader_loads_bytes_and_selects_parser() {
    let mut loader = IconLoader::new();
    loader.load_bytes(synthetic_ico());
    assert!(loader.valid_icon());
    assert_eq!(loader.sizes(), vec![2]);
    assert_eq!(loader.icon_for_size(2).map(|i| i.size), Some(2));
    assert_eq!(loader.measured_size(), crate::core::Size::new(2.0, 2.0));
    loader.load_bytes(vec![1, 2, 3]);
    assert!(!loader.valid_icon());
    assert!(loader.sizes().is_empty());
}