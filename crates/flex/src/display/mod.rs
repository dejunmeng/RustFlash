//! Adapters from the Flex node tree to `rustflash-render` paint backends.
pub mod cpu;
pub mod gpu;
pub mod skin;

pub use cpu::{paint_cpu, paint_cpu_rgba, CpuTarget};
pub use gpu::paint_gpu_into;
