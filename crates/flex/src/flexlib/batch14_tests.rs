//! 第14批（调度布局补全）单测。

use super::*;
use crate::flexlib::scheduling::scheduleClasses::layout::{
    AbstractEntryLayout, BackgroundLayoutItem, BestFitLayout, EntryLayoutItem,
    HorizontalLinesLayout, SimpleLayout, VerticalLinesLayout,
};

#[test]
fn entry_and_background_layout_items() {
    let it = EntryLayoutItem::new(3, 2, 5.0, 44.0, 80.0, 22.0);
    assert_eq!(it.entry_index, 3);
    assert_eq!(it.row, 2);
    assert_eq!((it.x, it.y), (5.0, 44.0));
    assert_eq!((it.width, it.height), (80.0, 22.0));
    assert_eq!(it.clone(), it);
    assert!(!format!("{:?}", it).is_empty());
    let d = EntryLayoutItem::default();
    assert_eq!(d, EntryLayoutItem::new(0, 0, 0.0, 0.0, 0.0, 0.0));

    let b = BackgroundLayoutItem::new(1, 22.0, 22.0);
    assert_eq!((b.row, b.y, b.height), (1, 22.0, 22.0));
    assert_eq!(b.clone(), b);
    assert_eq!(BackgroundLayoutItem::default(), BackgroundLayoutItem::new(0, 0.0, 0.0));
}

#[test]
fn abstract_entry_layout_sequential() {
    let mut al = AbstractEntryLayout::new(20.0);
    assert_eq!(al.row_height, 20.0);
    assert!(al.items.is_empty());
    let entries: Vec<String> = vec!["A".into(), "B".into(), "C".into()];
    let items = al.layout_entries(&entries);
    assert_eq!(items.len(), 3);
    assert_eq!(al.items.len(), 3);
    assert_eq!(items[0], EntryLayoutItem::new(0, 0, 0.0, 0.0, 80.0, 20.0));
    assert_eq!(items[1].row, 1);
    assert_eq!(items[1].y, 20.0);
    assert_eq!(items[2].row, 2);
    assert_eq!(items[2].y, 40.0);
    assert_eq!(items[2].height, 20.0);
    // 空输入
    let none = al.layout_entries(&[]);
    assert!(none.is_empty());
    assert!(al.items.is_empty());
    // 重复调用不累积
    let again = al.layout_entries(&entries[..2]);
    assert_eq!(again.len(), 2);
    assert_eq!(al.items.len(), 2);
    assert_eq!(AbstractEntryLayout::default().row_height, 22.0);
}

#[test]
fn best_fit_layout_reuses_wrapper() {
    let mut bf = BestFitLayout::new(24.0);
    assert_eq!(bf.wrapper.row_height, 24.0);
    let entries: Vec<String> = vec!["X".into(), "Y".into()];
    let items = bf.layout_entries(&entries);
    assert_eq!(items.len(), 2);
    assert_eq!(items[0].y, 0.0);
    assert_eq!(items[1].y, 24.0);
    assert_eq!(items[1].entry_index, 1);
    assert_eq!(bf.wrapper.items.len(), 2);
    assert_eq!(bf.wrapper.items[1], items[1]);
    let d = BestFitLayout::default();
    assert_eq!(d.wrapper.row_height, 22.0);
    assert_eq!(d.clone(), d);
}

#[test]
fn horizontal_and_vertical_line_layouts() {
    let hl = HorizontalLinesLayout::new(22.0, 4);
    assert_eq!(hl.row_height, 22.0);
    assert_eq!(hl.line_count, 4);
    assert_eq!(hl.line_positions(), vec![0.0, 22.0, 44.0, 66.0]);
    assert_eq!(HorizontalLinesLayout::default().line_positions(), Vec::<f32>::new());
    assert_eq!(HorizontalLinesLayout::new(10.0, 1).line_positions(), vec![0.0]);

    let vl = VerticalLinesLayout::new(3, 30.0);
    assert_eq!((vl.col_count, vl.width), (3, 30.0));
    assert_eq!(vl.line_positions(), vec![0.0, 30.0, 60.0]);
    assert_eq!(VerticalLinesLayout::default().line_positions(), Vec::<f32>::new());
    assert_eq!(VerticalLinesLayout::new(2, 12.0).line_positions(), vec![0.0, 12.0]);
}

#[test]
fn existing_layouts_still_available() {
    let mut sl = SimpleLayout::new(22.0);
    sl.rows = vec![vec!["a".into(), "b".into()]];
    let laid = sl.layout_items(&["1".into(), "2".into()]);
    assert_eq!(laid, vec![(0, 0.0), (0, 0.0)]);
    let mut bl = crate::flexlib::scheduling::scheduleClasses::layout::BackgroundLayout::new(30.0);
    bl.items = vec!["r".into()];
    assert_eq!(bl.item_y(0), 0.0);
    assert_eq!(bl.height(), 30.0);
}
