//! `ui/parts/`：主界面各区域的子部件。

pub mod images_part;
pub mod scripts_part;
pub mod sounds_part;
pub mod tabs_part;
pub mod backpack_part;
pub mod library_part;
pub mod sprite_info_part;
pub mod stage_part;
pub mod top_bar_part;
pub mod ui_part;

pub use images_part::{ImagesPart, ImagesPartShape};
pub use scripts_part::{ScriptsPart, ScriptsPartDraw};
pub use sounds_part::{SoundsPart, SoundsPartShape};
pub use tabs_part::{TabImage, TabsPart};
pub use backpack_part::{BackpackArrow, BackpackPart, BackpackShape, FULL_HEIGHT as BACKPACK_FULL_HEIGHT, CLOSED_HEIGHT as BACKPACK_CLOSED_HEIGHT};
pub use library_part::{LibraryPart, LibraryShape};
pub use sprite_info_part::{DirWheelDraw, SpriteInfoPart};
pub use stage_part::{StagePart, TOP_BAR_HEIGHT_EMBED_MODE, TOP_BAR_HEIGHT_NORMAL};
pub use top_bar_part::{TopBarButtonImage, TopBarPart, TopBarShape};
pub use ui_part::{PathCommand, UIPart, UIPartBounds, UIPartDraw};
