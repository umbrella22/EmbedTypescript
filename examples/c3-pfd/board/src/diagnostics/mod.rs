//! Desktop framebuffer oracle and firmware-only timing probes.
#[cfg(target_os = "none")]
mod profile;
#[cfg(not(target_os = "none"))]
pub(crate) mod reference;

#[cfg(target_os = "none")]
#[derive(Clone, Copy, Default)]
#[repr(C)]
pub(crate) struct Sample {
    pub(crate) build: u32,
    pub(crate) render: u32,
    pub(crate) io: u32,
    pub(crate) px: u32,
    pub(crate) flush: u32,
    pub(crate) loop_us: u32,
}
