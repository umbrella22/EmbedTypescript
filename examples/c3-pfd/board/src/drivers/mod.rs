#[cfg(target_os = "none")]
pub(crate) mod esp;
#[cfg(feature = "tsx")]
pub(crate) mod sensors;

#[cfg(not(target_os = "none"))]
pub(crate) fn now() -> u32 {
    static START: std::sync::OnceLock<std::time::Instant> = std::sync::OnceLock::new();
    START
        .get_or_init(std::time::Instant::now)
        .elapsed()
        .as_micros() as u32
}
#[cfg(target_os = "none")]
pub(crate) use esp::now;
