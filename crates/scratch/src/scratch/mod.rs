//! `scratch/` 目录：Scratch 2.0 运行时对象模型（ScratchObj/Sprite/Stage/
//! Costume/Sound/ScratchRuntime）。

pub mod costume;
pub mod obj;
pub mod runtime;
pub mod sound;

pub use costume::ScratchCostume;
pub use obj::{ListData, ObjRef, ScratchObj, SpriteData, StageData, Variable};
pub use crate::interpreter::Interpreter;
pub use sound::{ScratchSound, SoundEvent};
