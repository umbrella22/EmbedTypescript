//! Host-owned declarations: package export -> function -> versioned JSON operation.
//! An import describes an operation, never grants it. The host authorizes every call.
use crate::{services::valid, Result};
use serde_json::Value;
use std::{collections::BTreeMap, path::PathBuf};

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Operation {
    pub service: String,
    pub version: u16,
    pub optional: bool,
}

pub(crate) type Extensions = BTreeMap<String, BTreeMap<String, Operation>>;

pub(crate) fn register(
    package: &Value,
    modules: &BTreeMap<String, PathBuf>,
    extensions: &mut Extensions,
) -> Result<()> {
    let Some(exports) = package["embedts"].get("services") else {
        return Ok(());
    };
    let name = package["name"]
        .as_str()
        .ok_or("extension requires package name")?;
    for (path, functions) in exports
        .as_object()
        .ok_or("embedts.services must map exports to functions")?
    {
        let (specifier, file) = crate::workspace::export_specifier(name, path)
            .filter(|_| package["exports"].get(path).is_some())
            .and_then(|key| modules.get_key_value(&key))
            .ok_or_else(|| format!("extension {name} must name its own package export {path}"))?;
        if !crate::declaration(file) || specifier.starts_with("rust:") || specifier.starts_with('.')
        {
            return Err(format!(
                "extension {specifier} requires a named .d.ts export"
            ));
        }
        let mut operations = BTreeMap::new();
        for (function, value) in functions
            .as_object()
            .filter(|m| !m.is_empty())
            .ok_or("expected service functions")?
        {
            let invalid = || format!("invalid service contract: {specifier}::{function}");
            let fields = value.as_object().ok_or_else(invalid)?;
            if fields
                .keys()
                .any(|key| !matches!(key.as_str(), "service" | "version" | "optional"))
            {
                return Err(invalid());
            }
            let service = value["service"]
                .as_str()
                .filter(|s| valid(s))
                .ok_or_else(invalid)?;
            if embedts_device::Service::ALL
                .iter()
                .any(|s| s.name() == service)
                || matches!(
                    service,
                    "display"
                        | "display.waveform"
                        | "view"
                        | "view.unmount"
                        | "view.controls"
                        | "view.canvas"
                        | "view.widgets32"
                        | "storage"
                        | "system.supports"
                        | "app.string_arg"
                        | "app.rgb_arg"
                )
            {
                return Err(format!("reserved standard service {service}"));
            }
            let version = value["version"]
                .as_u64()
                .and_then(|v| u16::try_from(v).ok())
                .filter(|&v| v != 0)
                .ok_or_else(invalid)?;
            let optional = match value.get("optional") {
                None => false,
                Some(v) => v.as_bool().ok_or_else(invalid)?,
            };
            operations.insert(
                function.clone(),
                Operation {
                    service: service.to_owned(),
                    version,
                    optional,
                },
            );
        }
        if extensions.insert(specifier.clone(), operations).is_some() {
            return Err(format!("duplicate extension {specifier}"));
        }
    }
    Ok(())
}
