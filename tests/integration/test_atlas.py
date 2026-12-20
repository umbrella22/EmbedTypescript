"""Exercise the installed CLI and both native adapters without a checkout."""
import json
import os
from pathlib import Path
import shutil
import subprocess
import tempfile
import unittest

ROOT = Path(__file__).resolve().parents[2]
STATIC = ROOT / "tests/integration/static"


class Atlas(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.compiler = Path(os.environ.get("EMBEDTS_TEST_COMPILER", ROOT / "target/debug/embedts")).resolve()
        cls.triple = subprocess.check_output(["rustc", "--print", "host-tuple"], text=True).strip()

    def setUp(self):
        temp = tempfile.TemporaryDirectory(prefix="atlas-")
        self.addCleanup(temp.cleanup)
        self.root = Path(temp.name)
        self.cli = shutil.copy2(self.compiler, self.root / "embedts")
        shutil.copytree(ROOT / "packages/sdk", self.root / "sdk",
                        ignore=shutil.ignore_patterns("node_modules"))
        self.cmd(self.cli, "init", "room", "--template", "native")
        self.entry = "room/scripts/main.ts"
        self.decl = self.root / "room/.embedts-src/room/index.d.ts"
        self.pkg = self.decl.with_name("package.json")

    def cmd(self, *args, failure=None):
        p = subprocess.run(args, cwd=self.root, capture_output=True, text=True)
        if failure is None:
            self.assertEqual(p.returncode, 0, p.stderr)
        else:
            self.assertNotEqual(p.returncode, 0, p.stdout)
            self.assertIn(failure, p.stderr)
        return p.stdout

    def build(self, kind, path, failure=None):
        self.cmd(self.cli, "build", self.entry, "--mode", "static", "--native-services",
                 "--emit", kind, "--target", self.triple, "--out", path, "--locked", "--offline",
                 failure=failure)
        if failure:
            self.assertFalse((self.root / path).exists())
            return
        return json.loads(self.cmd(self.cli, "inspect", path))

    def compile_c(self, source, bundle, binary):
        self.cmd("cc", "-std=c11", "-Wall", "-Wextra", "-Werror", "-O2",
                 "-I", bundle, source, f"{bundle}/libembedts_app.a", "-o", binary)

    def test_template_contract_is_deterministic_and_stale_c_host_cannot_link(self):
        lock = self.cmd(self.cli, "contract", self.entry)
        self.assertNotIn(str(self.root), lock)
        (self.root / "lock.json").write_text(lock)
        report = self.build("staticlib", "lib")
        self.assertEqual(report["contract"], json.loads(lock))
        self.assertEqual(report["capabilities"]["core"], ["log"])
        host = "room/.embedts-src/host.c"
        self.compile_c(host, "lib", "sim")
        self.assertEqual(self.cmd("./sim"), "warm\n")
        self.cmd("cc", "-std=c11", "-Ilib", "-c", host, "-o", "old.o")
        text = self.decl.read_text().replace("valid: boolean; celsius: number", "celsius: number; valid: boolean")
        self.decl.write_text(text)
        self.assertEqual(self.cmd(self.cli, "contract", self.entry, "--against", "lock.json"), lock)
        self.decl.write_text(text.replace("celsius: number", "id: number; celsius: number"))
        self.cmd(self.cli, "contract", self.entry, "--against", "lock.json",
                 failure="native service room.sample changed")
        self.build("staticlib", "new")
        self.cmd("cc", "old.o", "new/libembedts_app.a", "-o", "stale", failure="embedts_ext_")
        # A new header without a corresponding field write must not read uninitialized memory.
        self.compile_c(host, "new", "incomplete")
        self.cmd("./incomplete", failure="room.sample invalid number")
        # Replacing the report/header with a different v1 bundle must not
        # pass inspection just because both revisions kept the version.
        files = self.root / "lib"
        contract = files / "contract.json"
        header = files / "embedts_services.h"
        shutil.copyfile(self.root / "new/contract.json", contract)
        self.cmd(self.cli, "inspect", "lib", failure="native contract digest mismatch")
        contract.write_text(lock)
        shutil.copyfile(self.root / "new/embedts_services.h", header)
        self.cmd(self.cli, "inspect", "lib", failure="native bindings digest mismatch")
        header.unlink()
        self.cmd(self.cli, "inspect", "lib", failure="missing native bindings")

    def test_service_result_preserves_native_contract_and_classifies_failures(self):
        lock = self.cmd(self.cli, "contract", self.entry)
        (self.root / self.entry).write_text("""
            import { sample, note } from "@example/room/sensor";
            import { serviceResult } from "@embedts/sdk/native";
            import { print } from "@embedts/sdk/system";
            export async function main(): Promise<void> {
              const r = await serviceResult(sample());
              const warm = (r.value?.celsius ?? 0) >= 25;
              const status = await serviceResult(note(warm));
              print(`${r.error?.kind ?? "ok"} ${warm} ${status.ok} ${status.error?.code ?? 0}`);
            }
        """)
        report = self.build("staticlib", "lib")
        self.assertEqual(report["contract"], json.loads(lock))
        self.assertEqual(report["capabilities"]["core"], ["log"])
        src = (self.root / "room/.embedts-src/host.c").read_text()
        for change, expected in [
            (src, "ok true true 0"),
            (src.replace("out->f_celsius = 26.5;", "out->f_celsius = 26.5; return -1;"), "host false true 0"),
            (src.replace("out->f_celsius = 26.5;", ""), "decode false true 0"),
            (src.replace("= warm;", "= warm; return -2;"), "ok true false 0"),
        ]:
            (self.root / "host.c").write_text(change)
            self.compile_c("host.c", "lib", "sim")
            self.assertEqual(self.cmd("./sim").strip(), expected)

    def test_native_only_rejects_lossy_types_and_alias_collisions(self):
        text = self.decl.read_text()
        for replacement in ["number[]", "string", "1 | 2", "{ count: number }"]:
            self.decl.write_text(text.replace("celsius: number", f"celsius: {replacement}"))
            (self.root / self.entry).write_text("""
                import { sample as query } from "@example/room/sensor";
                export async function main(): Promise<void> { await query(); }
            """)
            self.cmd(self.cli, "contract", self.entry, failure="unsupported result field celsius")
        self.decl.write_text(text)
        (self.root / self.entry).write_text("""
            import { sample, note } from "@example/room/sensor";
            export async function main(): Promise<void> { await sample(); await note(false); }
        """)
        package = json.loads(self.pkg.read_text())
        note = package["embedts"]["services"]["./sensor"]["note"]
        for service, error in [("room.sample", "inconsistent native signatures"),
                               ("room-sample", "native symbol collision")]:
            note["service"] = service
            self.pkg.write_text(json.dumps(package))
            self.cmd(self.cli, "contract", self.entry, failure=error)
        note.update(service="room.note", optional=True)
        self.pkg.write_text(json.dumps(package))
        self.build("staticlib", "unsupported", failure="optional services require --emit rust")
        self.assertEqual(self.build("rust", "optional")["capabilities"]["optional"], {"room.note": 1})

    def test_c_validates_status_and_boolean_wire_values(self):
        self.build("staticlib", "lib")
        host = (self.root / "room/.embedts-src/host.c").read_text()
        for source, error in [
            (host.replace("out->f_valid = 1;", "out->f_valid = 2;"), "room.sample invalid boolean"),
            (host.replace("out->f_valid = 1;", "out->f_valid = 0;"), "invalid sample"),
            (host.replace("return 0;", "return -7;"), "room.sample failed"),
        ]:
            (self.root / "broken.c").write_text(source)
            self.compile_c("broken.c", "lib", "broken")
            self.cmd("./broken", failure=error)

    def test_optional_denial_and_nonfinite_results_never_dispatch_a_write(self):
        package = json.loads(self.pkg.read_text())
        package["embedts"]["services"]["./sensor"]["note"]["optional"] = True
        self.pkg.write_text(json.dumps(package))
        project = self.root / "rust"
        shutil.copytree(STATIC / "rust", project, ignore=shutil.ignore_patterns("target", "app"))
        self.build("rust", "rust/app")
        (project / "src/main.rs").write_text("""
            use embedts_app::{instance::Instance, run, services, sdk, Value};
            use std::task::Poll;
            struct Host(f64);
            impl sdk::Host for Host {
                fn print(&self, _: &str) { panic!("unexpected print"); }
                fn now_ms(&self) -> u64 { unreachable!() }
                async fn sleep(&self, _: u32) -> sdk::Result<()> { unreachable!() }
                fn local_supports(&self,name:&str,v:u16) -> Option<bool> {
                    Some(name=="room.sample" && v==1)
                }
            }
            impl services::Host for Host {
                async fn call_room_sample_v1(&self) -> sdk::Result<services::Reply_room_sample_v1> {
                    Ok(services::Reply_room_sample_v1{f_celsius:self.0, f_valid:true})
                }
                async fn call_room_note_v1(&self,_:bool) -> sdk::Result<()> {
                    panic!("optional device is disabled")
                }
            }
            fn main() {
                for (value,expected) in [(f64::NAN,"room.sample invalid number"),
                                         (27.0,"missing service room.note v1")] {
                    let host=Host(value);
                    let mut app=Instance::default();
                    let Poll::Ready(Err(error))=app.start(run(&host,&Value::Null)) else { panic!() };
                    assert_eq!(error,expected);
                    app.stop();
                }
            }
        """)
        self.cmd("cargo", "run", "--quiet", "--manifest-path", "rust/Cargo.toml", "--locked", "--offline")

    def test_water_meter_json_free_calls_both_hosts_and_cancel(self):
        shutil.copytree(ROOT / "examples/water-meter", self.root / "water")
        (self.root / "water/embedts.workspace.json").write_text('{"sdk":"../sdk","packages":["port"]}')
        self.entry = "water/main.ts"
        project = self.root / "rust"
        shutil.copytree(STATIC / "rust", project, ignore=shutil.ignore_patterns("target", "app"))
        shutil.copyfile(self.root / "water/host.rs", project / "src/main.rs")
        report = self.build("rust", "rust/app")
        c = self.build("staticlib", "c")
        self.assertEqual(report["contract"], c["contract"])
        self.assertEqual(report["capabilities"]["requires"], {"water.read": 1, "water.enqueue": 1})
        self.assertNotIn("json", report["capabilities"]["core"])
        self.assertNotIn("request_json", (project / "app/src/app.rs").read_text())
        self.compile_c("water/host.c", "c", "meter")
        expected = "queued 12 L\nretry next wake\nqueued 8 L\n"
        self.assertEqual(self.cmd("./meter"), expected)
        cargo = ("cargo", "run", "--quiet", "--manifest-path", "rust/Cargo.toml",
                 "--locked", "--offline", "--features", "native-services")
        self.assertEqual(self.cmd(*cargo), expected)
        shutil.copyfile(STATIC / "meter-lifecycle.rs", project / "src/main.rs")
        self.assertIn("leased=false", self.cmd(*cargo))
        with (project / "app/src/services.rs").open("a") as binding:
            binding.write("// stale\n")
        self.cmd(self.cli, "inspect", "rust/app", failure="native bindings digest mismatch")
