use super::{Ast, Lower};
use crate::Result;

use embedts_device::Service;

// Native capability names come from the same wire contract used by providers.
const OPERATIONS: &[(&str, &str, usize)] = &[
    ("readBattery", Service::Battery.name(), 0),
    ("getStringArg", "app.string_arg", 1),
    ("getRgbArg", "app.rgb_arg", 2),
    ("buttonPressed", Service::Button.name(), 1),
    ("tone", Service::Tone.name(), 2),
    ("feedback", Service::Feedback.name(), 0),
    ("listPhotos", "photos.list", 1),
    ("drawPhoto", "photos.draw", 6),
    ("removePhoto", "photos.remove", 2),
];

pub(super) fn operation(name: &str) -> Option<(&'static str, usize)> {
    OPERATIONS
        .iter()
        .find(|entry| entry.0 == name)
        .map(|&(_, op, arity)| (op, arity))
}

pub(super) fn requires_version(op: &str) -> bool {
    OPERATIONS.iter().any(|entry| entry.1 == op)
}

impl Lower<'_> {
    pub(super) fn battery(&mut self, node: Ast) -> Result<String> {
        let promise = self.checker.get_type_at_location(node);
        let ty = self.awaited(promise, node)?;
        let record = self.record(ty, node)?;
        Ok(format!("{{ let b=sdk::device::battery(sdk).await?; Record{record} {{ f_valid:b.flag(0,1),f_percent:b.unsigned(1),f_millivolts:b.unsigned(2),f_milliamps:b.signed(3),f_charging:b.flag(4,1) }} }}"))
    }
    pub(super) fn input(&mut self, node: Ast, motion: bool, timeout: &str) -> Result<String> {
        self.services.insert(
            if motion {
                Service::Motion.name()
            } else {
                Service::Touch.name()
            }
            .into(),
        );
        let promise = self.checker.get_type_at_location(node);
        let ty = self.awaited(promise, node)?;
        let record = self.record(ty, node)?;
        let mut fields = Vec::new();
        for (name, ty) in &self.records[record].fields {
            let expr = match (name.as_str(), ty.as_str()) {
                ("presses", "f64") => "unsigned(0)",
                ("releases", "f64") => "unsigned(1)",
                ("pressed", "bool") => "flag(2,1)",
                ("startX", "f64") => "signed(3)",
                ("startY", "f64") => "signed(4)",
                ("endX", "f64") => "signed(5)",
                ("endY", "f64") => "signed(6)",
                ("edgeMs", "f64") => "unsigned(7)",
                _ if !motion => return Err(self.error(node, "unsupported Touch field")),
                ("sequence", "f64") => "unsigned(8)",
                ("dropped", "f64") => "unsigned(9)",
                ("pending", "f64") => "unsigned(10)",
                ("sampleMs", "f64") => "unsigned(11)",
                ("accelValid", "bool") => "flag(12,1)",
                ("gyroValid", "bool") => "flag(12,2)",
                ("fresh", "bool") => "flag(12,4)",
                ("magValid", "bool") => "flag(12,16)",
                ("ax", "f64") => "signed(13)",
                ("ay", "f64") => "signed(14)",
                ("az", "f64") => "signed(15)",
                ("gx", "f64") => "signed(16)",
                ("gy", "f64") => "signed(17)",
                ("gz", "f64") => "signed(18)",
                ("mx", "f64") => "float(19)",
                ("my", "f64") => "float(20)",
                ("mz", "f64") => "float(21)",
                ("heapBytes", "f64") => "unsigned(22)",
                ("peakBytes", "f64") => "unsigned(23)",
                _ => return Err(self.error(node, "unsupported Motion field")),
            };
            fields.push(format!("f_{name}: input.{expr}"));
        }
        Ok(format!("{{ let input=sdk::device::read(sdk,{motion},{timeout}).await?; Record{record} {{ {} }} }}",fields.join(",")))
    }
}
