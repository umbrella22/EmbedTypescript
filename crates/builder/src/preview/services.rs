//! Deterministic responses from a local fixture, never a hardware transport.
//! Validate the tape before START. Neither payloads nor errors enter telemetry.
use crate::{call, pipe, sdk::Result};
use serde_json::{Value, json};
use std::collections::{BTreeMap, VecDeque};

struct Step {
    name: String,
    args: Value,
    result: Result<Value>,
}

pub struct Tape {
    available: BTreeMap<String, u16>,
    declared: BTreeMap<String, u16>,
    steps: VecDeque<Step>,
    events: Vec<Value>,
    mismatch: bool,
}

impl Tape {
    pub fn parse(input: Option<Value>) -> Result<Self> {
        let mut tape = Self {
            available: BTreeMap::new(),
            declared: serde_json::from_str(include_str!("declared.json"))
                .map_err(|e| e.to_string())?,
            steps: VecDeque::new(),
            events: Vec::new(),
            mismatch: false,
        };
        let Some(Value::Array(rows)) = input else {
            return if input.is_none() {
                Ok(tape)
            } else {
                Err("expected services array".into())
            };
        };
        if rows.len() > 512 {
            return Err("at most 512 service calls per fixture".into());
        }
        for (i, mut row) in rows.into_iter().enumerate() {
            let invalid = || format!("invalid service fixture at index {i}");
            let obj = row.as_object_mut().ok_or_else(invalid)?;
            let name = obj
                .remove("name")
                .and_then(|v| v.as_str().map(str::to_owned))
                .ok_or_else(invalid)?;
            let version = obj
                .remove("version")
                .and_then(|v| v.as_u64())
                .and_then(|v| u16::try_from(v).ok())
                .ok_or_else(invalid)?;
            if tape.declared.get(&name) != Some(&version) {
                return Err(format!("undeclared service or wrong version at index {i}"));
            }
            let args = obj
                .remove("args")
                .filter(Value::is_array)
                .ok_or_else(invalid)?;
            let result = match (obj.remove("ok"), obj.remove("error")) {
                (Some(v), None) => Ok(v),
                (None, Some(Value::String(s))) => Err(s),
                _ => return Err(invalid()),
            };
            if !obj.is_empty() {
                return Err(invalid());
            }
            tape.available.insert(name.clone(), version);
            tape.steps.push_back(Step { name, args, result });
        }
        Ok(tape)
    }

    pub fn supports(&self, name: &str, version: u16) -> bool {
        self.available.get(name) == Some(&version)
    }

    pub fn request(&mut self, name: &str, args: &str, ms: u64, live: bool) -> Result<Value> {
        // Unrelated storage/raw requests retain the default host error and
        // cannot consume or invalidate a scripted extension response.
        if !self.declared.contains_key(name) {
            return Err("no service channel".into());
        }
        let index = self.events.len();
        let Some(next) = self.steps.front().filter(|s| {
            s.name == name && serde_json::from_str::<Value>(args).is_ok_and(|v| v == s.args)
        }) else {
            self.mismatch = true;
            return Err(format!(
                "service order or arguments differ at index {index}"
            ));
        };
        let version = self.available[&next.name];
        let result = self.steps.pop_front().unwrap().result;
        let status = if result.is_ok() { "ok" } else { "error" };
        self.events
            .push(json!({"name":name,"version":version,"ms":ms,"status":status}));
        if live {
            call(
                pipe::SERVICE,
                format!("#{index} {name}@{version} {status} virtual_ms={ms}").as_bytes(),
            )?;
        }
        result
    }

    pub fn check(&self, done: bool) -> Result<()> {
        if self.mismatch {
            return Err("service order or arguments differ".into());
        }
        if done && !self.steps.is_empty() {
            return Err(format!("{} unused service responses", self.steps.len()));
        }
        Ok(())
    }

    pub fn report(&self, meta: &mut Value) {
        if !self.available.is_empty() {
            meta["services"] = json!(self.events);
            meta["unused_services"] = json!(self.steps.len());
        }
    }
}
