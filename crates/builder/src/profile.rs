//! Targets select a linker and a delivery contract. SDK packages never name boards.
use crate::{aot, s31, BuildOptions, Result, TargetInstall};
use serde_json::{json, Value};

pub const HOST_ABI: u32 = embedts_device::abi::VERSION;

#[derive(Clone, Copy, Debug, Default)]
pub enum AppTarget {
    #[default]
    S31,
}

impl AppTarget {
    pub(crate) fn link(
        self,
        lowered: &aot::Lowered,
        options: &BuildOptions,
        install: TargetInstall,
    ) -> Result<Vec<u8>> {
        match self {
            Self::S31 => s31::link(lowered, options, install),
        }
    }
    pub(crate) fn name(self) -> &'static str {
        match self {
            Self::S31 => "s31",
        }
    }
    pub(crate) fn identity(self) -> Value {
        match self {
            Self::S31 => json!({
                "id": self.name(), "cpu":"riscv32imafc", "rust_target":s31::RUST_TARGET,
                "abi":HOST_ABI, "delivery":"etapp", "extension":format!(".{}", crate::app::NATIVE_APP_EXTENSION)
            }),
        }
    }
}

/// A dynamic profile pin is a real restriction, not a default CPU for static builds.
#[derive(Clone, Copy)]
pub(crate) enum Delivery {
    Dynamic(AppTarget),
    Preview,
    Static,
    NativeStatic,
}
impl Delivery {
    pub fn validate(self, config: &Value) -> Result<()> {
        let Some(pin) = config.get("profile") else {
            return Ok(());
        };
        match self {
            Self::Preview if pin.as_str() == Some(AppTarget::default().name()) => Ok(()),
            Self::Preview => Err(format!("unknown preview source profile: {pin}")),
            Self::Dynamic(target) if pin.as_str() == Some(target.name()) => Ok(()),
            Self::Dynamic(target) => Err(format!(
                "target profile mismatch: requested {pin}, selected {}",
                target.name()
            )),
            Self::Static | Self::NativeStatic => Err(format!(
                "target profile mismatch: remove the dynamic profile {pin} for static delivery"
            )),
        }
    }
}
