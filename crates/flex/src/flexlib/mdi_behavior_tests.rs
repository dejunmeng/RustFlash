//! MDI 行为对照测试：命中区域、拖动/缩放边界与最小尺寸、吸附、
//! 层叠焦点、最小化托盘、平铺/层叠与显示全部窗口。

use super::*;

fn win(title: &str, x: f32, y: f32, w: f32, h: f32) -> MDIWindow {
    MDIWindow::new(title).with_rect(x, y, w, h).fit_min_size()
}

fn drag(index: usize, from: (f32, f32), to: (f32, f32), m: &mut MDIManager) {
    let w = &m.window_list[index];
    let session = MDIDragSession {
        window: index,
        handle: None,
        start_pointer: from,
        grab_offset: (from.0 - w.x, from.1 - w.y),
        original_rect: w.rect(),
    };
    m.drag_window(index, &session, to.0, to.1);
}

fn resize(index: usize, handle: &'static str, from: (f32, f32), to: (f32, f32), m: &mut MDIManager) {
    let w = &m.window_list[index];
    let session = MDIDragSession {
        window: index,
        handle: Some(handle),
        start_pointer: from,
        grab_offset: (0.0, 0.0),
        original_rect: w.rect(),
    };
    m.resize_window_with(index, &session, to.0, to.1);
}

#[test]
fn mdi_window_hit_zones_and_controls() {
    let w = win("Hit", 100.0, 100.0, 400.0, 250.0);
    assert_eq!(w.hit_test(-1.0, 5.0), MDIWindowHit::Outside);
    assert_eq!(w.hit_test(10.0, 5.0), MDIWindowHit::Resize(MDIResizeHandle::TOP_LEFT));
    assert_eq!(w.hit_test(200.0, 10.0), MDIWindowHit::TitleBar);
    assert_eq!(w.hit_test(200.0, 100.0), MDIWindowHit::Client);
    assert_eq!(w.hit_test(399.0, 100.0), MDIWindowHit::Resize(MDIResizeHandle::RIGHT));
    assert_eq!(w.hit_test(2.0, 120.0), MDIWindowHit::Resize(MDIResizeHandle::LEFT));
    assert_eq!(w.hit_test(200.0, 249.0), MDIWindowHit::Resize(MDIResizeHandle::BOTTOM));
    assert_eq!(w.hit_test(398.0, 248.0), MDIWindowHit::Resize(MDIResizeHandle::BOTTOM_RIGHT));
    assert_eq!(w.hit_test(2.0, 248.0), MDIWindowHit::Resize(MDIResizeHandle::BOTTOM_LEFT));
    // 按钮优先于标题栏与右上缩放手柄。
    assert_eq!(w.hit_test(350.0, 8.0), MDIWindowHit::MinimizeButton);
    assert_eq!(w.hit_test(365.0, 8.0), MDIWindowHit::MaximizeButton);
    assert_eq!(w.hit_test(390.0, 8.0), MDIWindowHit::CloseButton);
    // 最小化后只保留标题栏还原热区。
    let mut min = w.clone();
    min.minimize();
    assert_eq!(min.hit_test(10.0, 5.0), MDIWindowHit::TitleBar);
    assert_eq!(min.hit_test(100.0, 15.0), MDIWindowHit::TitleBar);
    assert_eq!(min.hit_test(100.0, 40.0), MDIWindowHit::Outside);
    // 最大化禁用缩放手柄。
    let mut max = w.clone();
    max.maximize(800.0, 600.0);
    assert_eq!(max.rect(), (0.0, 0.0, 800.0, 600.0));
    assert_eq!(max.hit_test(2.0, 2.0), MDIWindowHit::TitleBar);
    // 关闭按钮功能时不再命中按钮，右上角恢复为缩放手柄。
    let mut plain = w.clone();
    plain.show_controls = false;
    assert_eq!(plain.hit_test(360.0, 8.0), MDIWindowHit::TitleBar);
    assert_eq!(plain.hit_test(398.0, 2.0), MDIWindowHit::Resize(MDIResizeHandle::TOP_RIGHT));
}

#[test]
fn mdi_drag_respects_grab_offset_and_boundaries() {
    let mut m = MDIManager::new(600.0, 400.0);
    m.adopt(win("A", 50.0, 40.0, 200.0, 150.0));
    // 抓在标题栏 (60 + 20)，拖到 (210, 130) => 窗口左上角 (100, 60)。
    drag(0, (80.0, 60.0), (210.0, 130.0), &mut m);
    assert_eq!(m.window_list[0].rect(), (180.0, 110.0, 200.0, 150.0));
    assert!(m.window_list[0].dragging);
    m.window_list[0].end_drag();
    assert!(!m.window_list[0].dragging);
    // 左/上越界被夹紧到 0。
    drag(0, (140.0, 100.0), (-500.0, -400.0), &mut m);
    assert_eq!(m.window_list[0].rect(), (0.0, 0.0, 200.0, 150.0));
    // 右/下越界被夹紧到 容器 - 尺寸。
    drag(0, (10.0, 10.0), (9999.0, 9999.0), &mut m);
    assert_eq!(m.window_list[0].rect(), (400.0, 250.0, 200.0, 150.0));
    // 关闭边界约束时允许移出容器。
    m.enforce_boundaries = false;
    drag(0, (410.0, 260.0), (900.0, 700.0), &mut m);
    assert_eq!(m.window_list[0].rect(), (890.0, 690.0, 200.0, 150.0));
    // 最大化窗口不可拖动。
    m.window_list[0].maximize(600.0, 400.0);
    drag(0, (50.0, 10.0), (200.0, 200.0), &mut m);
    assert_eq!(m.window_list[0].rect(), (0.0, 0.0, 600.0, 400.0));
}

#[test]
fn mdi_resize_handles_and_min_size_clamp() {
    let mut m = MDIManager::new(800.0, 600.0);
    m.adopt(win("R", 100.0, 100.0, 300.0, 250.0));
    // 右下角 +40,+30。
    resize(0, MDIResizeHandle::BOTTOM_RIGHT, (400.0, 350.0), (440.0, 380.0), &mut m);
    assert_eq!(m.window_list[0].rect(), (100.0, 100.0, 340.0, 280.0));
    assert!(m.window_list[0].resizing);
    // 左边缘向右 +40：x 增、宽减。
    let (x, y, w, h) = m.window_list[0].rect();
    resize(0, MDIResizeHandle::LEFT, (x, y + 100.0), (x + 40.0, y + 100.0), &mut m);
    assert_eq!(m.window_list[0].rect(), (140.0, 100.0, 300.0, 280.0));
    // 上边缘向下 +50：y 增、高减。
    let (x, y, w, h) = m.window_list[0].rect();
    resize(0, MDIResizeHandle::TOP, (x + 100.0, y), (x + 100.0, y + 50.0), &mut m);
    assert_eq!(m.window_list[0].rect(), (140.0, 150.0, 300.0, 230.0));
    // 右/下各 +30。
    let (x, y, w, h) = m.window_list[0].rect();
    resize(0, MDIResizeHandle::RIGHT, (x + w, y + 80.0), (x + w + 30.0, y + 80.0), &mut m);
    assert_eq!(m.window_list[0].width, 330.0);
    let (x, y, w, h) = m.window_list[0].rect();
    resize(0, MDIResizeHandle::BOTTOM, (x + 80.0, y + h), (x + 80.0, y + h + 30.0), &mut m);
    assert_eq!(m.window_list[0].height, 260.0);
    // 左上角向左上 -20,-10：x/y 减、宽高增。
    let (x, y, w, h) = m.window_list[0].rect();
    resize(0, MDIResizeHandle::TOP_LEFT, (x, y), (x - 20.0, y - 10.0), &mut m);
    assert_eq!(m.window_list[0].rect(), (120.0, 140.0, 350.0, 270.0));
    // 左下角：x 减、宽增、高增。
    let (x, y, w, h) = m.window_list[0].rect();
    resize(0, MDIResizeHandle::BOTTOM_LEFT, (x, y + h), (x - 10.0, y + h + 20.0), &mut m);
    assert_eq!(m.window_list[0].rect(), (110.0, 140.0, 360.0, 290.0));
    // 右上角：宽增、y 减、高增。
    let (x, y, w, h) = m.window_list[0].rect();
    resize(0, MDIResizeHandle::TOP_RIGHT, (x + w, y), (x + w + 15.0, y - 15.0), &mut m);
    assert_eq!(m.window_list[0].rect(), (110.0, 125.0, 375.0, 305.0));

    // 最小尺寸夹紧：左边缘拖到超过右边界。
    let (x, y, w, h) = m.window_list[0].rect();
    resize(0, MDIResizeHandle::LEFT, (x, y + 100.0), (x + w + 200.0, y + 100.0), &mut m);
    assert_eq!(m.window_list[0].width, 200.0);
    assert_eq!(m.window_list[0].x, x + (w - 200.0));
    // 上边缘拖到超过下边界。
    let (x, y, w, h) = m.window_list[0].rect();
    resize(0, MDIResizeHandle::TOP, (x + 100.0, y), (x + 100.0, y + h + 200.0), &mut m);
    assert_eq!(m.window_list[0].height, 200.0);
    assert_eq!(m.window_list[0].y, y + (h - 200.0));
    // 指针移出容器：不再更新该边。
    let before = m.window_list[0].rect();
    let (x, y, w, h) = before;
    resize(0, MDIResizeHandle::RIGHT, (x + w, y + 50.0), (900.0, y + 50.0), &mut m);
    assert_eq!(m.window_list[0].rect(), before);
    let (x, y, w, h) = before;
    resize(0, MDIResizeHandle::BOTTOM, (x + 50.0, y + h), (x + 50.0, 700.0), &mut m);
    assert_eq!(m.window_list[0].rect(), before);
    // 最大化窗口不可缩放。
    m.window_list[0].maximize(800.0, 600.0);
    resize(0, MDIResizeHandle::BOTTOM_RIGHT, (800.0, 600.0), (500.0, 400.0), &mut m);
    assert_eq!(m.window_list[0].rect(), (0.0, 0.0, 800.0, 600.0));
}

#[test]
fn mdi_snap_aligns_edges_with_padding() {
    let mut m = MDIManager::new(800.0, 600.0);
    m.tile_padding = 10.0;
    m.snap_distance = 16.0;
    m.adopt(win("A", 100.0, 100.0, 200.0, 150.0));
    m.adopt(win("B", 305.0 + 10.0 - 3.0, 200.0, 150.0, 100.0));
    // B 左边缘在 A 右边缘 + padding 附近，拖动后应吸附到 A 右 + pad = 310。
    drag(1, (350.0, 210.0), (351.0, 210.0), &mut m);
    assert_eq!(m.window_list[1].x, 310.0);
    // 远离时不吸附。
    drag(1, (351.0, 210.0), (500.0, 300.0), &mut m);
    assert!((m.window_list[1].x - 459.0).abs() < 1e-3);
    // snap_distance <= 1 视为关闭吸附。
    m.snap_distance = 1.0;
    let before_x = m.window_list[1].x;
    drag(1, (500.0, 300.0), (500.0, 300.0), &mut m);
    assert_eq!(m.window_list[1].x, before_x);
}

#[test]
fn mdi_focus_z_order_and_remove_adjusts_indices() {
    let mut m = MDIManager::new(800.0, 600.0);
    m.adopt(win("A", 0.0, 0.0, 200.0, 150.0));
    m.adopt(win("B", 50.0, 50.0, 200.0, 150.0));
    m.adopt(win("C", 100.0, 100.0, 200.0, 150.0));
    assert_eq!(m.z_order(), &[0, 1, 2]);
    assert_eq!(m.active_window(), Some(2));
    assert!(m.window_list[2].has_focus);
    assert!(!m.window_list[0].has_focus);
    // 点击 A 顶部区域 -> A 置顶且焦点转移。
    let (idx, hit) = m.hit_test(100.0, 10.0).unwrap();
    assert_eq!(idx, 0);
    assert_eq!(hit, MDIWindowHit::TitleBar);
    assert!(m.bring_to_front(0));
    assert_eq!(m.z_order(), &[1, 2, 0]);
    assert_eq!(m.active_window(), Some(0));
    assert!(m.window_list[0].has_focus);
    assert!(!m.window_list[1].has_focus && !m.window_list[2].has_focus);
    // 点击重叠区域命中当前最上层（C 在 B 上方，A 最顶，此处命中 B/C 区域）。
    let (idx, _) = m.hit_test(180.0, 180.0).unwrap();
    assert_eq!(idx, 2);
    assert!(!m.bring_to_front(9));
    // 删除 B 后索引重排：C(2)->1，A(0)->0。
    let removed = m.remove(1).unwrap();
    assert_eq!(removed.title, "B");
    assert_eq!(m.window_list.len(), 2);
    assert_eq!(m.z_order(), &[1, 0]);
    assert_eq!(m.window_list[0].title, "A");
    assert_eq!(m.window_list[1].title, "C");
    assert_eq!(m.active_window(), Some(0));
    assert_eq!(m.get_open_window_list(), vec![0, 1]);
    m.remove_all();
    assert!(m.window_list.is_empty());
    assert_eq!(m.active_window(), None);
    assert!(m.z_order().is_empty());
}

#[test]
fn mdi_minimize_tile_tray_and_restore_state() {
    let mut m = MDIManager::new(800.0, 600.0);
    m.tile_padding = 10.0;
    m.tile_minimize_width = 200.0;
    m.min_tile_padding = 5.0;
    assert_eq!(m.min_tiles_per_row(), 3);
    m.adopt(win("A", 40.0, 30.0, 300.0, 200.0));
    m.adopt(win("B", 80.0, 80.0, 300.0, 200.0));
    m.adopt(win("C", 120.0, 130.0, 300.0, 200.0));
    // 逐个最小化：从左到右排列在底部（y = 600 - (20 + 5) = 575）。
    m.minimize_window(0);
    assert_eq!(m.window_list[0].rect(), (5.0, 575.0, 200.0, 20.0));
    assert!(m.window_list[0].minimized);
    assert_eq!(m.get_open_window_list(), vec![1, 2]);
    assert_eq!(m.window_list[0].hit_test(10.0, 10.0), MDIWindowHit::TitleBar);
    m.minimize_window(1);
    assert_eq!(m.window_list[1].rect(), (210.0, 575.0, 200.0, 20.0));
    // 还原 A：恢复最小化前的位置和尺寸。
    m.restore_window(0);
    assert!(!m.window_list[0].minimized);
    assert_eq!(m.window_list[0].rect(), (40.0, 30.0, 300.0, 200.0));
    // 最小化 C 后重新排列 B、C 两个托盘。
    m.minimize_window(2);
    assert_eq!(m.window_list[1].x, 5.0);
    assert_eq!(m.window_list[2].x, 210.0);
    assert_eq!(m.window_list[2].y, 575.0);
    // 显示全部窗口：恢复所有最小化窗口。
    m.show_all_windows();
    assert!(m.window_list.iter().all(|w| !w.minimized));
    // 最大化后最小化，再还原应回到最大化。
    m.maximize_restore_window(0);
    assert!(m.window_list[0].maximized);
    assert_eq!(m.window_list[0].rect(), (0.0, 0.0, 800.0, 600.0));
    m.minimize_window(0);
    assert_eq!((m.window_list[0].x, m.window_list[0].y), (5.0, 575.0));
    m.restore_window(0);
    assert!(m.window_list[0].maximized);
    assert_eq!(m.window_list[0].rect(), (0.0, 0.0, 800.0, 600.0));
    // 再次还原回到普通矩形。
    m.maximize_restore_window(0);
    assert!(!m.window_list[0].maximized);
    assert_eq!(m.window_list[0].rect(), (40.0, 30.0, 300.0, 200.0));
}

#[test]
fn mdi_add_position_manage_dedup_and_container_resize() {
    let mut m = MDIManager::new(820.0, 360.0);
    m.adopt(win("W1", 30.0, 30.0, 400.0, 200.0));
    m.adopt(win("W2", 450.0, 30.0, 250.0, 300.0));
    // add 使用 idx*30 阶梯，超出容器回退到 (40, 40)。
    let i3 = m.add(win("W3", 0.0, 0.0, 350.0, 200.0));
    assert_eq!(i3, 2);
    assert_eq!(m.window_list[2].rect(), (60.0, 60.0, 350.0, 200.0));
    assert_eq!(m.window_list[2].rect().0, 60.0);
    let i4 = m.add(win("W4", 0.0, 0.0, 500.0, 300.0));
    assert_eq!(m.window_list[i4].x, 90.0);
    assert_eq!(m.window_list[i4].y, 40.0);
    // add_center：容器/2 - 尺寸。
    let ic = m.add_center(win("Centered", 0.0, 0.0, 200.0, 100.0));
    assert_eq!(m.window_list[ic].rect(), (210.0, 80.0, 200.0, 100.0));
    // manage 按标题去重。
    let before = m.window_list.len();
    m.manage(win("W1", 0.0, 0.0, 100.0, 100.0));
    assert_eq!(m.window_list.len(), before);
    m.manage(win("Managed", 5.0, 5.0, 100.0, 100.0));
    assert_eq!(m.window_list.len(), before + 1);
    assert!(m.window_list.iter().any(|w| w.title == "Managed"));
    // 缩放容器：非最小化窗口被夹回容器内，最小化窗口重新排托盘。
    m.window_list[0].minimized = true;
    m.retile_minimized();
    let mut m = m.resize_container(500.0, 300.0);
    assert_eq!(m.container_width, 500.0);
    for w in &m.window_list {
        if w.minimized {
            assert!(w.x + w.width <= 500.0 + 1e-3);
            assert!((w.y + w.height - 300.0 + 5.0).abs() < 1e-3);
        } else {
            assert!(w.x >= 0.0 && w.y >= 0.0, "{} at {},{}", w.title, w.x, w.y);
            assert!(w.x + w.width <= 500.0 + 1e-3, "{} right {}", w.title, w.x + w.width);
            assert!(w.y + w.height <= 300.0 + 1e-3, "{} bottom {}", w.title, w.y + w.height);
        }
    }
}

#[test]
fn mdi_tile_cascade_and_show_all_layout() {
    let mut m = MDIManager::new(820.0, 360.0);
    m.adopt(win("A", 10.0, 10.0, 200.0, 150.0));
    m.adopt(win("B", 20.0, 20.0, 200.0, 150.0));
    m.adopt(win("C", 30.0, 30.0, 200.0, 150.0));
    let items = m.tile(false, 10.0);
    assert_eq!(items.len(), 3);
    assert_eq!(m.window_list[0].rect(), (0.0, 0.0, 405.0, 175.0));
    assert_eq!(m.window_list[1].rect(), (415.0, 0.0, 405.0, 175.0));
    assert_eq!(m.window_list[2].rect(), (0.0, 185.0, 405.0, 175.0));
    // 填充可用空间时，末行单独窗口拉满整行。
    let filled = m.tile_items(true, 10.0);
    assert_eq!(filled[2].width_to, 820.0);
    assert_eq!(filled[2].move_to, (0.0, 185.0));
    // 平铺后最后一个窗口位于最上层并拥有焦点。
    assert_eq!(m.z_order(), &[0, 1, 2]);
    // 单窗口平铺 -> 最大化。
    let mut single = MDIManager::new(820.0, 360.0);
    single.adopt(win("Solo", 10.0, 10.0, 200.0, 150.0));
    single.tile(false, 10.0);
    assert!(single.window_list[0].maximized);
    assert_eq!(single.window_list[0].rect(), (0.0, 0.0, 820.0, 360.0));
    // 层叠：容器一半大小、20/40 阶梯。
    let mut casc = MDIManager::new(820.0, 360.0);
    casc.adopt(win("A", 0.0, 0.0, 200.0, 150.0));
    casc.adopt(win("B", 0.0, 0.0, 200.0, 150.0));
    casc.adopt(win("C", 0.0, 0.0, 200.0, 150.0));
    casc.cascade();
    assert_eq!(casc.window_list[0].rect(), (0.0, 0.0, 410.0, 180.0));
    assert_eq!(casc.window_list[1].rect(), (20.0, 40.0, 410.0, 180.0));
    assert_eq!(casc.window_list[2].rect(), (40.0, 80.0, 410.0, 180.0));
    // 平铺时只排列未最小化窗口；Show All 恢复所有。
    casc.minimize_window(1);
    let items = casc.tile(false, 0.0);
    assert_eq!(items.len(), 2);
    assert!(casc.window_list[1].minimized);
    casc.show_all_windows();
    assert!(casc.window_list.iter().all(|w| !w.minimized));
    // resize_window 只放大到容器 60%。
    let mut r = MDIManager::new(1000.0, 800.0);
    r.adopt(win("Small", 0.0, 0.0, 200.0, 150.0));
    r.resize_window(0);
    assert!((r.window_list[0].width - 600.0).abs() < 1e-3);
    assert!((r.window_list[0].height - 480.0).abs() < 1e-3);
    r.resize_window(0);
    assert!((r.window_list[0].width - 600.0).abs() < 1e-3);
}
