//! Fixed-size little-endian replies from the ABI 4 input service.
use super::{Context, Host, Result, u32_value};
use alloc::string::String;

pub struct Input([u32; 24]);
impl Input {
    pub fn decode(motion: bool, bytes: &[u8]) -> Result<Self> {
        if bytes.len() != if motion { 96 } else { 32 } {
            return Err("invalid device reply length".into());
        }
        let mut words = [0; 24];
        for (dst, src) in words.iter_mut().zip(bytes.chunks_exact(4)) {
            *dst = u32::from_le_bytes(src.try_into().unwrap());
        }
        if words[2] > 1 || words[12] & !0x17 != 0 {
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
pub async fn read<H: Host>(sdk: &Context<'_, H>, motion: bool, timeout: f64) -> Result<Input> {
    sdk.host.request_input(motion, u32_value(timeout)?).await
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
    let args = serde_json::to_string(&(service, version)).map_err(|error| error.to_string())?;
    super::decode_boolean(&sdk.host.request_json("system.supports", &args).await?)
}
