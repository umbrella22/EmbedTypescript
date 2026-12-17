//! Collect host requirements independently of delivery and transport.
use crate::{extensions::Operation, Result};
use serde_json::Value;
use std::collections::BTreeMap;

#[derive(Default)]
pub(crate) struct Services {
    pub required: BTreeMap<String, u16>,
    pub optional: BTreeMap<String, u16>,
}
pub(crate) fn valid(name: &str) -> bool {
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

    pub fn merge(&mut self, deps: &Dependencies) -> Result<()> {
        for name in &deps.standard {
            if !self.optional.contains_key(name) {
                self.required.entry(name.clone()).or_insert(1);
            }
        }
        for (name, op) in &deps.extensions {
            let (selected, other) = if op.optional {
                (&mut self.optional, &self.required)
            } else {
                (&mut self.required, &self.optional)
            };
            if other.contains_key(name)
                || *selected.entry(name.clone()).or_insert(op.version) != op.version
            {
                return Err(format!(
                    "launcher conflicts with extension service {name} v{}",
                    op.version
                ));
            }
        }
        Ok(())
    }
}

#[derive(Default)]
pub(crate) struct Dependencies {
    /// Core callbacks are not versioned launcher services.
    pub core: std::collections::BTreeSet<&'static str>,
    pub standard: std::collections::BTreeSet<String>,
    pub extensions: BTreeMap<String, Operation>,
    pub native: crate::contract::Contracts,
}
impl Dependencies {
    pub fn extension(&mut self, op: Operation) -> Result<()> {
        let name = op.service.clone();
        if self
            .extensions
            .entry(name.clone())
            .or_insert_with(|| op.clone())
            != &op
        {
            return Err(format!("inconsistent extension contracts for {name}"));
        }
        Ok(())
    }
}
