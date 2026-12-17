//! Generated service trait and optional C link contract. No changes to the
//! dynamic dispatch table or the C lifecycle ABI. Only selected calls exist.
use crate::{
    contract::{Contracts, Output, Scalar, Signature},
    Result,
};
use std::fmt::Write;

impl Contracts {
    pub fn rust(&self) -> String {
        let mut code = String::from(include_str!("module/services.rs"));
        code.push('\n');
        let mut methods = String::from("pub trait Host: sdk::Host {\n");
        let mut policy = String::from(
            "pub fn declared(name: &str, version: u16) -> bool {\n    match (name,version) {\n",
        );
        for (service, sig) in &self.0 {
            let id = sig.ident(service);
            writeln!(policy, "        ({service:?},{}) => true,", sig.version).unwrap();
            if let Output::Record(fields) = &sig.output {
                writeln!(
                    code,
                    "#[derive(Clone,Copy,Debug)]\npub struct Reply_{id} {{"
                )
                .unwrap();
                for (k, v) in fields {
                    writeln!(code, "    pub f_{k}: {},", v.rust()).unwrap();
                }
                code.push_str("}\n");
            }
            if sig.optional {
                writeln!(methods,"    #[allow(unused_variables)]\n    {} {{ Err(\"{service} unavailable\".into()) }}",sig.method(&id)).unwrap();
            } else {
                writeln!(methods, "    {};", sig.method(&id)).unwrap();
            }
        }
        methods.push_str("}\n");
        policy.push_str("        _ => false,\n    }\n}\n");
        code + &methods + &policy
    }

    pub fn c(&self) -> Result<(String, String)> {
        let mut header = String::from(
            "#ifndef EMBEDTS_SERVICES_H\n#define EMBEDTS_SERVICES_H\n#include <stdint.h>\n#ifdef __cplusplus\nextern \"C\" {\n#endif\n\
            /* Provide each function at link time. Return 0 and fill the complete\n\
             * reply, or return nonzero on failure. Boolean values are 0 or 1.\n\
             * Borrowed out pointers expire on return. No blocking, reentry or unwind. */\n");
        let mut adapter =
            String::from("#[allow(non_snake_case)]\nimpl crate::services::Host for Host {\n");
        for (service, sig) in &self.0 {
            if sig.optional {
                return Err(format!("C native service {service} requires a link-time implementation; optional services require --emit rust"));
            }
            sig.c_binding(service, &mut header, &mut adapter);
        }
        header.push_str("#ifdef __cplusplus\n}\n#endif\n#endif\n");
        adapter.push_str("}\n");
        Ok((header, adapter))
    }
}

impl Signature {
    fn arg(index: usize, name: &str) -> String {
        // Prefix and index keep keywords safe and distinguish escaped names.
        if name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_') {
            format!("a{index}_{name}")
        } else {
            format!("a{index}")
        }
    }
    fn method(&self, id: &str) -> String {
        let mut method = format!("async fn call_{id}(&self");
        for (i, (name, ty)) in self.args.iter().enumerate() {
            write!(method, ", {}: {}", Self::arg(i, name), ty.rust()).unwrap();
        }
        let result = match self.output {
            Output::Void => "()".to_owned(),
            Output::Scalar(ty) => ty.rust().to_owned(),
            Output::Record(_) => format!("crate::services::Reply_{id}"),
        };
        format!("{method}) -> sdk::Result<{result}>")
    }

    fn c_binding(&self, service: &str, header: &mut String, adapter: &mut String) {
        let id = self.ident(service);
        // Stamp the actual linker symbol, not just a comment in the header.
        // A stale implementation compiled with the old contract must not link.
        let symbol = crate::app::digest(
            format!("embedts-native-v1:{service}:{}", self.describe()).as_bytes(),
        );
        let mut proto = format!("int32_t embedts_call_{id}(void *context");
        let mut decl = String::from("fn invoke(context: Context");
        let mut call = String::from("invoke(self.context");
        for (i, (name, ty)) in self.args.iter().enumerate() {
            let arg = Self::arg(i, name);
            write!(proto, ", {} {arg}", ty.c()).unwrap();
            write!(decl, ", a{i}: {}", ty.wire()).unwrap();
            write!(call, ", {arg}.into()").unwrap();
        }
        writeln!(adapter, "    {} {{", self.method(&id)).unwrap();
        let fields = match &self.output {
            Output::Void => Vec::new(),
            Output::Scalar(ty) => vec![("value".to_owned(), *ty)],
            Output::Record(fields) => fields.iter().map(|(k, v)| (format!("f_{k}"), *v)).collect(),
        };
        if !fields.is_empty() {
            writeln!(header, "typedef struct embedts_reply_{id} {{").unwrap();
            adapter.push_str("        #[repr(C)] struct Reply {\n");
            let mut init = String::from("        let mut out = Reply {");
            for (k, ty) in &fields {
                writeln!(header, "    {} {k};", ty.c()).unwrap();
                writeln!(adapter, "            {k}: {},", ty.wire()).unwrap();
                write!(
                    init,
                    " {k}: {},",
                    if *ty == Scalar::Boolean {
                        "2"
                    } else {
                        "f64::NAN"
                    }
                )
                .unwrap();
            }
            writeln!(header, "}} embedts_reply_{id};").unwrap();
            writeln!(adapter, "        }}\n{init} }};").unwrap();
            write!(proto, ", embedts_reply_{id} *out").unwrap();
            decl.push_str(", out: *mut Reply");
            call.push_str(", &mut out");
        }
        writeln!(
            header,
            "#define embedts_call_{id} embedts_ext_{symbol}\n{proto});"
        )
        .unwrap();
        writeln!(adapter,"        unsafe extern \"C\" {{ #[link_name=\"embedts_ext_{symbol}\"] {decl}) -> i32; }}").unwrap();
        writeln!(
            adapter,
            "        if unsafe {{ {call}) }} != 0 {{ return Err(\"{service} failed\".into()); }}"
        )
        .unwrap();
        for (k, ty) in &fields {
            let expr = match ty {
                Scalar::Boolean => format!("match out.{k} {{ 0 => false, 1 => true, _ => return Err(\"{service} invalid boolean\".into()) }}"),
                // The shared AOT boundary rejects non-finite replies for both
                // Rust and C. An unwritten numeric output stays NaN.
                Scalar::Number => format!("out.{k}"),
            };
            writeln!(adapter, "        let {k} = {expr};").unwrap();
        }
        let result = match self.output {
            Output::Void => "()".to_owned(),
            Output::Scalar(_) => "value".to_owned(),
            Output::Record(_) => format!(
                "crate::services::Reply_{id} {{ {} }}",
                fields
                    .iter()
                    .map(|(k, _)| k.as_str())
                    .collect::<Vec<_>>()
                    .join(", ")
            ),
        };
        writeln!(adapter, "        Ok({result})\n    }}").unwrap();
    }
}

impl Scalar {
    fn c(self) -> &'static str {
        match self {
            Self::Number => "double",
            Self::Boolean => "uint8_t",
        }
    }
    fn wire(self) -> &'static str {
        match self {
            Self::Number => "f64",
            Self::Boolean => "u8",
        }
    }
}
