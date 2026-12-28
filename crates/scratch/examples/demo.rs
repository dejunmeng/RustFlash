//! rustflash-scratch 演示：`cargo run -p rustflash-scratch --example demo`
//! 演示 BitmapAsset / FlexBitmap / NameUtil / ByteArrayAsset / FontAsset。

use rustflash_scratch::core::FlexVersion;
use rustflash_scratch::flash::{BitmapData, DisplayObjectSnapshot, Matrix, Point};
use rustflash_scratch::{BitmapAsset, ByteArrayAsset, FlexBitmap, FontAsset, NameUtil};

fn main() {
    NameUtil::reset_counter();

    // 1) FlexBitmap：自动唯一实例名 + 位图尺寸
    let fb = FlexBitmap::new(Some(BitmapData::new(64, 32)), "auto", true);
    println!(
        "[FlexBitmap] name={:?} class={} size={}x{}",
        fb.name(),
        fb.class_name(),
        fb.width(),
        fb.height()
    );

    // 2) BitmapAsset：未启用高级布局特性时走 super.*
    let mut asset = BitmapAsset::new(Some(BitmapData::new(64, 32)), "auto", false);
    println!(
        "[BitmapAsset] name={:?} listener={} measured={}x{} layoutDirection={:?}",
        asset.name(),
        asset.added_listener_registered(),
        asset.measured_width(),
        asset.measured_height(),
        asset.layout_direction()
    );

    // 3) 设置祖先链（RTL 面板 -> 舞台）并派发 ADDED：触发镜像 layoutFeatures
    asset.set_x(100.0);
    asset.set_y(20.0);
    asset.set_ancestors(vec![
        DisplayObjectSnapshot {
            class_name: "mx.core::UIComponent".to_string(),
            name: Some("rtlPanel".to_string()),
            implements_layout_direction: true,
            layout_direction: Some("rtl".to_string()),
            global_matrix: Matrix::identity(),
            ..DisplayObjectSnapshot::default()
        },
        DisplayObjectSnapshot {
            class_name: "flash.display::Stage".to_string(),
            is_stage: true,
            global_matrix: Matrix::identity(),
            ..DisplayObjectSnapshot::default()
        },
    ]);
    asset.dispatch_added();
    let lf = asset.layout_features().expect("mirror layoutFeatures");
    println!(
        "[BitmapAsset] hasLayoutFeatures={} mirror={} layoutX={} layoutWidth={} matrix(a,b,c,d,tx,ty)=({},{},{},{},{},{})",
        asset.has_layout_features(),
        lf.mirror(),
        lf.layout_x(),
        lf.layout_width(),
        asset.flex_bitmap().transform().matrix.a,
        asset.flex_bitmap().transform().matrix.b,
        asset.flex_bitmap().transform().matrix.c,
        asset.flex_bitmap().transform().matrix.d,
        asset.flex_bitmap().transform().matrix.tx,
        asset.flex_bitmap().transform().matrix.ty,
    );

    // 设置尺寸走 layoutFeatures（width setter 同时更新 layoutWidth/layoutScaleX）
    asset.set_width(128.0);
    asset.set_height(64.0);
    let lf = asset.layout_features().unwrap();
    println!(
        "[BitmapAsset] after setActualSize(128,64): width={} height={} layoutWidth={} layoutScaleX={} layoutScaleY={}",
        asset.width(),
        asset.height(),
        lf.layout_width(),
        lf.layout_scale_x(),
        lf.layout_scale_y(),
    );
    let g = asset.flex_bitmap().local_to_global(Point::new(0.0, 0.0));
    println!("[BitmapAsset] local(0,0) -> global({}, {})", g.x, g.y);

    // 4) flexVersion 兼容检查
    for compat in [
        None,
        Some(FlexVersion::VERSION_3_0),
        Some(FlexVersion::VERSION_4_0),
        Some(FlexVersion::VERSION_4_5),
    ] {
        let a = BitmapAsset::with_flex_version(None, "auto", false, compat);
        println!(
            "[FlexVersion] compat={:?} -> ADDED listener={}",
            compat,
            a.added_listener_registered()
        );
    }

    // 5) layoutDirection 切回 ltr：关闭镜像并清空 layoutFeatures
    asset.set_ancestors(vec![
        DisplayObjectSnapshot {
            class_name: "mx.core::UIComponent".to_string(),
            name: Some("ltrPanel".to_string()),
            implements_layout_direction: true,
            layout_direction: Some("ltr".to_string()),
            global_matrix: Matrix::identity(),
            ..DisplayObjectSnapshot::default()
        },
        DisplayObjectSnapshot {
            class_name: "flash.display::Stage".to_string(),
            is_stage: true,
            global_matrix: Matrix::identity(),
            ..DisplayObjectSnapshot::default()
        },
    ]);
    // 祖先链变化对应 ADDED 事件触发 addedHandler -> invalidateLayoutDirection
    asset.dispatch_added();
    println!(
        "[BitmapAsset] back to ltr: hasLayoutFeatures={} x={} width={} height={}",
        asset.has_layout_features(),
        asset.x(),
        asset.width(),
        asset.height()
    );

    // 6) NameUtil 唯一名与显示路径
    println!(
        "[NameUtil] createUniqueName(BitmapAsset)={:?} unqualified={}",
        NameUtil::create_unique_name(Some("mx.core::BitmapAsset")),
        NameUtil::get_unqualified_class_name("mx.core::BitmapAsset")
    );
    asset.set_name(Some("icon".into()));
    println!("[NameUtil] displayObjectToString={:?}", asset.display_string());

    // 7) ByteArrayAsset / FontAsset
    let mut bytes = ByteArrayAsset::from_slice(b"Scratch2");
    let len = bytes.length();
    bytes.set_position(len);
    bytes.write_byte(b'!');
    println!(
        "[ByteArrayAsset] len={} text={} version={}",
        bytes.length(),
        bytes.to_utf8_string(),
        ByteArrayAsset::VERSION
    );
    let mut font = FontAsset::with_name("SimSun");
    font.set_registered(true);
    println!(
        "[FontAsset] fontName={} registered={} version={}",
        font.font_name(),
        font.registered(),
        FontAsset::VERSION
    );
}
