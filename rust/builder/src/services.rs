//! Launcher contracts are negotiated before starting a USB transaction.
use crate::{s31, Result};
use serde_json::Value;
use std::collections::BTreeMap;

#[derive(Default)]
pub(crate) struct Services {
    pub required: BTreeMap<String, u16>,
    pub optional: BTreeMap<String, u16>,
}
fn valid(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 64
        && name
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"._-".contains(&b))
}
impl Services {
    pub fn parse(launcher: &Value) -> Result<Self> {
        let mut services = Self::default();
        for (field, map) in [
            ("requires", &mut services.required),
            ("optional", &mut services.optional),
        ] {
            if let Some(entries) = launcher.get(field) {
                for (key, v) in entries
                    .as_object()
                    .ok_or_else(|| format!("{field} must be a service map"))?
                {
                    if !valid(key) {
                        return Err(format!("invalid {field} service {key:?}"));
                    }
                    let version = v
                        .as_f64()
                        .filter(|n| (1.0..=65535.0).contains(n) && n.fract() == 0.0)
                        .ok_or_else(|| format!("invalid {field} version for {key}"))?;
                    map.insert(key.clone(), version as u16);
                }
            }
        }
        for name in services.required.keys() {
            if services.optional.contains_key(name) {
                return Err(format!(
                    "service {name} cannot be both required and optional"
                ));
            }
        }
        Ok(services)
    }
    // Even an app without service dependencies must verify the host ABI before begin.
    pub fn probes(&self) -> impl Iterator<Item = &str> {
        let mut names = self
            .required
            .keys()
            .chain(self.optional.keys())
            .map(String::as_str);
        core::iter::once(names.next().unwrap_or("display")).chain(names)
    }
    pub fn negotiate(&self, name: &str, reply: &str) -> Result<()> {
        let prefix = format!("@ok ts-capabilities {} {name}=", s31::ABI_VERSION);
        let available = reply
            .strip_prefix(&prefix)
            .and_then(|v| v.parse::<u16>().ok())
            .ok_or_else(|| {
                format!(
                    "expected S31 ABI {} capability reply, got: {reply}",
                    s31::ABI_VERSION
                )
            })?;
        if let Some(&version) = self.required.get(name) {
            if available < version {
                return Err(format!(
                    "device missing service {name} v{version}; update firmware before uploading"
                ));
            }
        }
        Ok(())
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    #[test]
    fn required_and_optional_before_upload() {
        for bad in [
            json!({"requires":[]}),
            json!({"requires":{"a":1},"optional":{"a":1}}),
            json!({"requires":{"a":0}}),
            json!({"optional":{"a":65536}}),
            json!({"requires":{"a":1.1}}),
            json!({"optional":{" ":1}}),
        ] {
            assert!(Services::parse(&bad).is_err());
        }
        assert_eq!(
            Services::default().probes().collect::<Vec<_>>(),
            ["display"]
        );
        let legacy = "@err bad command: ts-capabilities sample";
        let s = Services::parse(&json!({"requires":{"sensor.motion":2},"optional":{"future":2}}))
            .unwrap();
        assert!(s
            .negotiate("future", "@ok ts-capabilities 4 future=0")
            .is_ok());
        for bad in [
            legacy,
            "@ok ts-capabilities 3 sensor.motion=2",
            "@ok ts-capabilities 4 sensor.motion=1",
            "@ok ts-capabilities 4 sensor.motion=2 sensor.motion=3",
            "@err busy",
        ] {
            assert!(s.negotiate("sensor.motion", bad).is_err());
        }
        assert!(s
            .negotiate("sensor.motion", "@ok ts-capabilities 4 sensor.motion=2")
            .is_ok());
        assert!(Services::parse(&json!({"optional":{"future":1}}))
            .unwrap()
            .negotiate("future", legacy)
            .is_err());
    }
}
