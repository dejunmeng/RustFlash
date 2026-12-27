//! GPU scene adapter for Flex nodes.
//!
//! Shares `display::skin::paint_tree` with the CPU painter; the object caches it
//! emits are appended to `rustflash_render::gpu::GpuScene` instead of being
//! rasterized. `web/FlexDemo.html` replays the scene through WebGL2; when
//! WebGL2 is unavailable the CPU painter stays the fallback.

use crate::core::{NodeId, Tree};
use crate::display::skin::{paint_tree, BitmapMap, PaintEnv};
use rustflash_render::gpu::{append_cache_to_scene, GpuScene};
use rustflash_render::swf::Character;
use std::collections::HashMap;
use std::rc::Rc;

/// Build/rebuild a GPU scene for a Flex tree. `scene` should be kept across
/// repaints so `scene_id` increments and the JS texture/scene cache refreshes.
pub fn paint_gpu_into(
    tree: &Tree,
    root: NodeId,
    scene: &mut GpuScene,
    width: usize,
    height: usize,
    bg: u32,
    scale: usize,
) {
    let scale = scale.max(1);
    scene.begin_scene(width * scale, height * scale, bg);
    let hr = 4 * scale as i32;
    // 边坐标 = 布局像素 × hr，GPU 顶点必须是设备像素 = 边坐标 / 4。
    // 除以 hr 会在 scale=2 时把整个场景缩到左上 1/4（浏览器 175%+
    // 缩放时"视图变小"的根因），除数应固定为抗锯齿因子 4。
    let div = hr / scale as i32;
    let dictionary: HashMap<u16, Rc<Character>> = HashMap::new();
    let mut bitmaps: BitmapMap = HashMap::new();
    let empty_tables: &[u8] = &[];
    {
        let mut env = PaintEnv {
            dictionary: &dictionary,
            bitmaps: &mut bitmaps,
            jpeg_tables: empty_tables,
            antialias: true,
        };
        paint_tree(tree, root, hr, hr, &mut env, &mut |cache| {
            append_cache_to_scene(scene, cache, div, 0);
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::UiRoot;

    #[test]
    fn builds_nonempty_gpu_scene_and_updates_scene_id() {
        let mut root = UiRoot::new(120.0, 40.0);
        let id = root.mount(None, None);
        {
            let n = root.tree.node_mut(id);
            n.explicit = crate::core::Size::new(120.0, 40.0);
            n.actual = crate::core::Size::new(120.0, 40.0);
            n.background_color = Some(crate::core::Color::from_rgb(255, 0, 0));
            n.text = "Flex".to_string();
            n.color = crate::core::Color::from_rgb(0, 0, 0);
        }
        let mut scene = GpuScene::new();
        paint_gpu_into(&root.tree, id, &mut scene, 120, 40, 0xFFFF_FFFF, 1);
        assert!(!scene.vertices.is_empty());
        assert!(!scene.indices.is_empty());
        assert!(scene.commands.len() >= 8);
        let id0 = scene.scene_id;
        paint_gpu_into(&root.tree, id, &mut scene, 120, 40, 0xFFFF_FFFF, 1);
        assert_ne!(scene.scene_id, id0);
    }

    #[test]
    fn scaled_scene_vertices_are_device_pixels() {
        let mut root = UiRoot::new(120.0, 40.0);
        let id = root.mount(None, None);
        {
            let n = root.tree.node_mut(id);
            n.explicit = crate::core::Size::new(120.0, 40.0);
            n.actual = crate::core::Size::new(120.0, 40.0);
            n.background_color = Some(crate::core::Color::from_rgb(255, 0, 0));
        }
        let mut s1 = GpuScene::new();
        paint_gpu_into(&root.tree, id, &mut s1, 120, 40, 0xFFFF_FFFF, 1);
        let mut s2 = GpuScene::new();
        paint_gpu_into(&root.tree, id, &mut s2, 120, 40, 0xFFFF_FFFF, 2);
        assert_eq!(s2.view_w, 240);
        assert_eq!(s2.view_h, 80);
        assert_eq!(s1.vertices.len(), s2.vertices.len());
        // scale=2 的顶点应为 scale=1 的 2 倍（设备像素），不能缩在左上 1/4。
        for (a, b) in s1.vertices.iter().zip(s2.vertices.iter()) {
            assert!((b.x - a.x * 2.0).abs() < 0.01, "x: {} vs {}", a.x, b.x);
            assert!((b.y - a.y * 2.0).abs() < 0.01, "y: {} vs {}", a.y, b.y);
        }
        let max_x = s2.vertices.iter().map(|v| v.x).fold(0.0f32, f32::max);
        let max_y = s2.vertices.iter().map(|v| v.y).fold(0.0f32, f32::max);
        assert!(max_x <= 240.0 && max_y <= 80.0, "vertices exceed device bounds: {max_x},{max_y}");
    }
}
