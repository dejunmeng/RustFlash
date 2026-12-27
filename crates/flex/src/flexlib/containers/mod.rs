//! flexlib.containers

pub mod accordion;
pub mod advanced_form;
pub mod convertible_tree_list;
pub mod docker;
pub mod flow;
pub mod mdi;
pub mod pop_up_tool_bar;
pub mod super_tab;
pub mod window_shade;

pub use accordion::{HAccordion, VAccordion};
pub use advanced_form::{
    AdvancedForm, FieldKind, FieldValue, FormField, ValidatorState, DEFAULT_MODEL_TYPE,
    DEFAULT_UNDO_HISTORY_SIZE, RESET_SNAPSHOT_KEY,
};
pub use convertible_tree_list::ConvertibleTreeList;
pub use docker::Docker;
pub use flow::{FlowBox, FlowContainer};
pub use mdi::{MDICanvas, MDIWindow, MDIWindowHit};
pub use pop_up_tool_bar::PopUpToolBar;
pub use super_tab::{SuperTab, SuperTabNavigator};
pub use window_shade::{WindowShade, DEFAULT_HEADER_HEIGHT};

/// Legacy 包路径别名：flexlib.containers.accordionClasses.*
#[allow(non_snake_case)]
pub mod accordionClasses {
    pub use super::super::controls::AccordionHeaderLocation;
    pub use super::super::controls::CanvasButtonAccordionHeader;
}
/// Legacy 包路径别名：flexlib.containers.utilityClasses.*
#[allow(non_snake_case)]
pub mod utilityClasses {
    pub use crate::flexlib::layout::AdobeFlowLayout;
    pub use crate::flexlib::layout::FlowLayout;
}
