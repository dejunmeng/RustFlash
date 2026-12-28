//! `sound/` 目录的 Rust 移植（采样播放、音符合成与 SoundBank 数据表）。
//!
//! 原版依赖 Flash `Sound`/`SoundChannel` 与 `soundbank/Instr_*` 嵌入的
//! 69 个 WAV 资源；本 crate：
//! - 完整移植 `ScratchSoundPlayer` 的 PCM16/8-bit/IMA-ADPCM 取样与线性插值；
//! - 完整移植 `NotePlayer2` 的音高步进、循环与 ADSR 包络合成；
//! - 移植 `SqueakSoundPlayer` 的位流差分解码；
//! - 移植 `SoundBank` 的乐器/鼓组映射表，但采样字节资源缺失，`Instr.samples`
//!   为空时用空字节数组（静音）代替；
//! - `MP3SoundPlayer` 依赖 MP3 解码器，暂未移植。

pub mod note_player2;
pub mod scratch_sound_player;
pub mod sound_bank;
pub mod sound_bank_data;
pub mod squeak_sound_player;

pub use note_player2::NotePlayer2;
pub use scratch_sound_player::{SampleMode, ScratchSoundPlayer};
pub use sound_bank::{DrumRecord, NoteRecord, SoundBank};
pub use squeak_sound_player::SqueakSoundPlayer;
