//! Project the checked, actually called service subset, not a second IDL.
use crate::{aot, profile::Delivery, BuildOptions, Result};
use serde_json::{json, Value};
use std::{collections::BTreeMap, path::Path};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Scalar {
    Number,
    Boolean,
}

impl Scalar {
    pub fn rust(self) -> &'static str {
        match self {
            Self::Number => "f64",
            Self::Boolean => "bool",
        }
    }
}

#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Output {
    Void,
    Scalar(Scalar),
    Record(BTreeMap<String, Scalar>),
}

#[derive(Debug, PartialEq, Eq)]
pub(crate) struct Signature {
    pub version: u16,
    pub optional: bool,
    pub args: Vec<(String, Scalar)>,
    pub output: Output,
}

impl Signature {
    // Do not emit arbitrary manifest text into identifiers. Reject ambiguous
    // spellings rather than silently routing two services to the same driver.
    pub fn ident(&self, service: &str) -> String {
        format!("{}_v{}", service.replace(['.', '-'], "_"), self.version)
    }
    pub fn describe(&self) -> Value {
        let args: Vec<_> = self
            .args
            .iter()
            .map(|(name, ty)| json!({"name":name,"type":ty.rust()}))
            .collect();
        let result = match &self.output {
            Output::Void => json!("void"),
            Output::Scalar(ty) => json!(ty.rust()),
            Output::Record(fields) => json!(fields
                .iter()
                .map(|(k, v)| (k, v.rust()))
                .collect::<BTreeMap<_, _>>()),
        };
        let mut value =
            json!({"version":self.version,"optional":self.optional,"args":args,"result":result});
        // Downstream builds may enable serde_json's preserve_order feature.
        // A feature union must not change our content-addressed C symbols.
        value.sort_all_objects();
        value
    }
}

#[derive(Default)]
pub(crate) struct Contracts(pub BTreeMap<String, Signature>);

impl Contracts {
    pub fn insert(&mut self, name: &str, sig: Signature) -> Result<()> {
        if let Some(prev) = self.0.get(name) {
            if prev != &sig {
                return Err(format!(
                    "inconsistent native signatures for {name} v{}: {} vs {}",
                    sig.version,
                    prev.describe(),
                    sig.describe()
                ));
            }
            return Ok(());
        }
        let id = sig.ident(name);
        if let Some((other, _)) = self.0.iter().find(|(k, v)| v.ident(k) == id) {
            return Err(format!(
                "native symbol collision: {name} and {other} map to {id}"
            ));
        }
        self.0.insert(name.to_owned(), sig);
        Ok(())
    }
    pub fn report(&self) -> Value {
        let services: BTreeMap<_, _> = self.0.iter().map(|(k, v)| (k, v.describe())).collect();
        json!({"format":"embedts-native-v1","services":services})
    }
}

/// Compare an exact application contract lock, not the capabilities of a running device.
pub fn contract(input: &Path, options: &BuildOptions, against: Option<&Path>) -> Result<Value> {
    let checked = aot::check(input, options, Delivery::NativeStatic)?;
    let current = checked.lowered.services.native.report();
    if let Some(path) = against {
        let old = crate::inspect::report(path)?;
        let expected = old["services"]
            .as_object()
            .filter(|_| old["format"] == current["format"])
            .ok_or("expected an embedts-native-v1 service contract")?;
        let actual = current["services"].as_object().unwrap();
        for (name, before) in expected {
            let after = actual
                .get(name)
                .ok_or_else(|| format!("removed native service {name}"))?;
            if before != after {
                return Err(format!(
                    "native service {name} changed: expected {before}, found {after}"
                ));
            }
        }
        if let Some(name) = actual.keys().find(|name| !expected.contains_key(*name)) {
            return Err(format!("added native service {name}"));
        }
    }
    Ok(current)
}
