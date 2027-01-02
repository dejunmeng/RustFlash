//! mx.containers：基础容器与表单容器（含 Accordion / DividedBox / Grid / TabNavigator）。

pub mod accordion;
pub mod canvas;
pub mod divided_box;
pub mod form;
pub mod grid;
pub mod hbox;
pub mod panel;
pub mod tab_navigator;
pub mod tile;
pub mod vbox;

pub use accordion::{Accordion, AccordionHeader};
pub use canvas::Canvas;
pub use divided_box::{BoxDivider, DividedBox, HDividedBox, VDividedBox};
pub use form::{
    ApplicationControlBar, ControlBar, FlexBox, Form, FormHeading, FormItem, TitleWindow,
    ViewStack,
};
pub use grid::{Grid, GridItem, GridRow};
pub use hbox::HBox;
pub use panel::Panel;
pub use tab_navigator::TabNavigator;
pub use tile::Tile;
pub use vbox::VBox;
