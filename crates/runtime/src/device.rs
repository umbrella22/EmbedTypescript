//! Fixed-size little-endian replies from the ABI 4 device service.
use super::{Context, Host, Result, u32_value};
use crate::device_wire::{Button, Command};
use alloc::string::String;

pub struct Reply([u32; 24]);
impl Reply {
    pub fn decode(command: Command, bytes: &[u8]) -> Result<Self> {
        if bytes.len() != command.reply_bytes() {
            return Err("invalid device reply length".into());
        }
        let mut words = [0; 24];
        for (dst, src) in words.iter_mut().zip(bytes.as_chunks::<4>().0) {
            *dst = u32::from_le_bytes(*src);
        }
        let invalid = match command {
            Command::Touch(_) | Command::Motion(_) => words[2] > 1 || words[12] & !0x17 != 0,
            Command::Battery => words[0] > 1 || words[4] > 1 || (words[0] != 0 && words[1] > 100),
            _ => words[0] > 1,
        };
        if invalid {
            return Err("invalid device reply flags".into());
        }
        Ok(Self(words))
    }
    pub fn unsigned(&self, i: usize) -> f64 {
        self.0[i].into()
    }
    pub fn signed(&self, i: usize) -> f64 {
        (self.0[i] as i32).into()
    }
    pub fn float(&self, i: usize) -> f64 {
        f32::from_bits(self.0[i]).into()
    }
    pub fn flag(&self, i: usize, mask: u32) -> bool {
        self.0[i] & mask != 0
    }
}
pub async fn read<H: Host>(sdk: &Context<'_, H>, motion: bool, timeout: f64) -> Result<Reply> {
    let ms = u32_value(timeout)?;
    sdk.host
        .request_device(if motion {
            Command::Motion(ms)
        } else {
            Command::Touch(ms)
        })
        .await
}
pub async fn battery<H: Host>(sdk: &Context<'_, H>) -> Result<Reply> {
    sdk.host.request_device(Command::Battery).await
}
pub async fn button<H: Host>(sdk: &Context<'_, H>, key: f64) -> Result<bool> {
    let key = Button::from_index(u32_value(key)?).ok_or("unknown logical button")?;
    Ok(sdk
        .host
        .request_device(Command::Button(key))
        .await?
        .flag(0, 1))
}
pub async fn tone<H: Host>(sdk: &Context<'_, H>, hz: f64, ms: f64) -> Result<bool> {
    let word = |n| u16::try_from(u32_value(n)?).map_err(|_| String::from("expected uint16"));
    let cmd = Command::Tone {
        hz: word(hz)?,
        ms: word(ms)?,
    };
    Ok(sdk.host.request_device(cmd).await?.flag(0, 1))
}
pub async fn feedback<H: Host>(sdk: &Context<'_, H>) -> Result<bool> {
    Ok(sdk.host.request_device(Command::Feedback).await?.flag(0, 1))
}
pub async fn supports<H: Host>(
    sdk: &Context<'_, H>,
    service: String,
    version: f64,
) -> Result<bool> {
    use alloc::string::ToString;
    let version = u32_value(version)?;
    if !(1..=65535).contains(&version) {
        return Err("invalid service version".into());
    }
    #[cfg(feature = "local-capabilities")]
    if let Some(available) = sdk.host.local_supports(&service, version as u16) {
        return Ok(available);
    }
    let args = serde_json::to_string(&(service, version)).map_err(|error| error.to_string())?;
    super::decode_boolean(&sdk.host.request_json("system.supports", &args).await?)
}
