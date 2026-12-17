use embedts_builder::{AppTarget, BuildOptions, Result, TargetInstall};
use std::{
    ffi::OsString,
    path::{Path, PathBuf},
    process::ExitCode,
};

const USAGE: &str = "\
usage:
  embedts init NEW_DIRECTORY [--id ID] [--template counter|headless|extension|native] [--sdk SDK_DIR]
  embedts inspect APP_DIRECTORY|IMAGE.etapp|STATIC_BUNDLE
  embedts contract INPUT.ts[x] [--against CONTRACT.json] [source options]
  embedts monitor --port PORT [--seconds N] [--transport mosaico-usb-v1]
  embedts dev INPUT.ts[x] --out NEW_DIRECTORY [--size WIDTHxHEIGHT] [--steps N]
                     [--input FIXTURE.json] [--locked] [--offline] [source options]
  embedts dev INPUT.ts[x] --scope [--port TCP_PORT] [--watch] [--inspector EXECUTABLE]
                     [--size WIDTHxHEIGHT]
                     [--input FIXTURE.json] [--locked] [--offline] [source options]
  embedts check INPUT.ts[x] [--target s31] [source options]
  embedts build INPUT.ts[x] --out OUTPUT.etapp [--target s31] [source options]
                     [--install-target] [--locked] [--offline]
  embedts build INPUT.ts[x] --mode static --target TRIPLE --emit staticlib|rust
                     [--out NEW_DIRECTORY] [--launcher PATH] [--native-services] [source options]
                     [--install-target] [--locked] [--offline]
  embedts app SOURCE [--target s31] [--out NEW_DIRECTORY] [source options]
                     [--port PORT [--transport mosaico-usb-v1] [--run] [--follow]] [--install-target] [--locked] [--offline]
  embedts doctor --target s31 [--install-target]
  embedts push APP_DIRECTORY --port PORT [--transport mosaico-usb-v1] [--run] [--follow]
  embedts --version

source options: [--sdk SDK_DIR] [--workspace WORKSPACE_DIR] [--rust-root DIR]
app requires --out, --port, or both. With --port alone the build output is temporary.";

fn value(args: &mut Vec<OsString>, flag: &str) -> Result<Option<OsString>> {
    let Some(position) = args.iter().position(|arg| arg == flag) else {
        return Ok(None);
    };
    args.remove(position);
    if position >= args.len()
        || args[position].to_string_lossy().starts_with("--")
        || args.iter().any(|arg| arg == flag)
    {
        return Err(format!("{flag} requires exactly one value"));
    }
    Ok(Some(args.remove(position)))
}

fn switch(args: &mut Vec<OsString>, flag: &str) -> bool {
    if let Some(position) = args.iter().position(|arg| arg == flag) {
        args.remove(position);
        true
    } else {
        false
    }
}

fn target_install(args: &mut Vec<OsString>) -> TargetInstall {
    if switch(args, "--install-target") {
        TargetInstall::Install
    } else {
        TargetInstall::Prompt
    }
}

struct DeviceOptions {
    port: Option<String>,
    run: bool,
    follow: bool,
}

impl DeviceOptions {
    fn parse(args: &mut Vec<OsString>) -> Result<Self> {
        let port = value(args, "--port")?
            .map(|arg| arg.into_string().map_err(|_| "USB port must be UTF-8"))
            .transpose()?;
        if port.is_some() && embedts_builder::TRANSPORTS.is_empty() {
            return Err("this compiler was built without USB deployment support".into());
        }
        if let Some(transport) = value(args, "--transport")? {
            if port.is_none() {
                return Err("--transport requires --port PORT".into());
            }
            if !transport
                .to_str()
                .is_some_and(|name| embedts_builder::TRANSPORTS.contains(&name))
            {
                return Err(format!(
                    "unknown transport: {}",
                    transport.to_string_lossy()
                ));
            }
        }
        let run = switch(args, "--run");
        let follow = switch(args, "--follow");
        if port.is_none() && (run || follow) {
            return Err("--run and --follow require --port".into());
        }
        Ok(Self { port, run, follow })
    }

    fn push(&self, app: &Path) -> Result<()> {
        let port = self.port.as_deref().ok_or("push requires --port PORT")?;
        #[cfg(feature = "mosaico-usb")]
        return embedts_builder::push_app(app, port, self.run, self.follow);
        #[cfg(not(feature = "mosaico-usb"))]
        {
            let _ = (app, port, self.run, self.follow);
            Err("this compiler was built without USB deployment support".into())
        }
    }
}

fn app_target(args: &mut Vec<OsString>) -> Result<AppTarget> {
    match value(args, "--target")?.as_deref().map(|arg| arg.to_str()) {
        None | Some(Some("s31")) => Ok(AppTarget::S31),
        Some(Some("etb")) => Err("EmbedTS bytecode is retired. Rebuild with --target s31".into()),
        _ => Err("unknown app target; use s31".into()),
    }
}

fn build_app(mut args: Vec<OsString>, mut options: BuildOptions) -> Result<()> {
    let target = app_target(&mut args)?;
    let install = target_install(&mut args);
    options.locked = switch(&mut args, "--locked");
    options.offline = switch(&mut args, "--offline");
    let out = value(&mut args, "--out")?.map(PathBuf::from);
    let device = DeviceOptions::parse(&mut args)?;
    let [source] = args.as_slice() else {
        return Err(USAGE.into());
    };
    let temporary;
    let output = match out {
        Some(path) => path,
        None if device.port.is_some() => {
            temporary = tempfile::tempdir().map_err(|e| e.to_string())?;
            temporary.path().join("app")
        }
        None => return Err("app requires --out, --port, or both".into()),
    };
    let package = embedts_builder::build_app_for_target_with_install(
        source, &output, &options, target, install,
    )?;
    println!("application -> {}", output.display());
    if device.port.is_some() {
        device.push(&package)?;
    }
    Ok(())
}

fn build_static(
    args: &mut Vec<OsString>,
    options: &BuildOptions,
    install: TargetInstall,
    output: Option<OsString>,
) -> Result<()> {
    use embedts_builder::{StaticEmit, StaticTarget};
    let target = value(args, "--target")?;
    let triple = target
        .as_deref()
        .and_then(|s| s.to_str())
        .ok_or("static builds require --target TRIPLE")?;
    let native = switch(args, "--native-services");
    let emit = match value(args, "--emit")?.as_deref().and_then(|s| s.to_str()) {
        Some("staticlib") if native => StaticEmit::NativeStaticlib,
        Some("rust") if native => StaticEmit::NativeRust,
        Some("staticlib") => StaticEmit::Staticlib,
        Some("rust") => StaticEmit::Rust,
        _ => return Err("static builds require --emit staticlib or rust".into()),
    };
    let launcher = value(args, "--launcher")?.map(PathBuf::from);
    let [_, input] = args.as_slice() else {
        return Err(USAGE.into());
    };
    let output = PathBuf::from(output.unwrap_or_else(|| "embedts-static".into()));
    embedts_builder::build_static(
        input,
        &output,
        options,
        StaticTarget {
            triple,
            emit,
            launcher: launcher.as_deref(),
            install,
        },
    )?;
    println!("static {triple} -> {}", output.display());
    Ok(())
}

fn run() -> Result<()> {
    let mut args: Vec<_> = std::env::args_os().skip(1).collect();
    if args.len() == 1 && args[0] == "--version" {
        println!("{}", embedts_builder::toolchain_identity());
        return Ok(());
    }
    if args.len() == 1 && matches!(args[0].to_str(), Some("--help" | "-h")) {
        println!("{USAGE}");
        return Ok(());
    }
    let mut options = BuildOptions {
        sdk: value(&mut args, "--sdk")?.map(PathBuf::from),
        workspace: value(&mut args, "--workspace")?.map(PathBuf::from),
        rust_root: value(&mut args, "--rust-root")?.map(PathBuf::from),
        ..Default::default()
    };
    let source_options =
        options.sdk.is_some() || options.workspace.is_some() || options.rust_root.is_some();
    let Some(command) = args.first().and_then(|arg| arg.to_str()) else {
        return Err(USAGE.into());
    };
    match command {
        "init" if options.workspace.is_none() && options.rust_root.is_none() => {
            let id = value(&mut args, "--id")?
                .map(|v| v.into_string().map_err(|_| "expected UTF-8 id"))
                .transpose()?;
            let template = value(&mut args, "--template")?.unwrap_or_else(|| "counter".into());
            let [_, out] = args.as_slice() else {
                return Err(USAGE.into());
            };
            if out.to_string_lossy().starts_with("--") {
                return Err(USAGE.into());
            }
            let entry = embedts_builder::init(
                Path::new(out),
                id.as_deref(),
                template.to_str().ok_or("invalid template")?,
                options.sdk.as_deref(),
            )?;
            println!("created and checked {}", entry.display());
        }
        "contract" => {
            let against = value(&mut args, "--against")?.map(PathBuf::from);
            let [_, input] = args.as_slice() else {
                return Err(USAGE.into());
            };
            println!(
                "{:#}",
                embedts_builder::contract(Path::new(input), &options, against.as_deref())?
            );
        }
        "inspect" if !source_options => {
            let [_, path] = args.as_slice() else {
                return Err(USAGE.into());
            };
            println!("{:#}", embedts_builder::inspect(Path::new(path))?);
        }
        "monitor" if !source_options => {
            let seconds = value(&mut args, "--seconds")?
                .map(|s| {
                    s.to_str()
                        .and_then(|v| v.parse::<u32>().ok())
                        .filter(|n| *n > 0)
                        .ok_or("--seconds must be positive")
                })
                .transpose()?;
            let device = DeviceOptions::parse(&mut args)?;
            if args.len() != 1 || device.run || device.follow {
                return Err(USAGE.into());
            }
            let port = device.port.ok_or("monitor requires --port PORT")?;
            #[cfg(feature = "mosaico-usb")]
            embedts_builder::monitor(&port, seconds)?;
            #[cfg(not(feature = "mosaico-usb"))]
            {
                let _ = (port, seconds);
                return Err("this compiler was built without USB deployment support".into());
            }
        }
        "dev" => {
            options.offline = switch(&mut args, "--offline");
            options.locked = switch(&mut args, "--locked");
            let input = value(&mut args, "--input")?.map(PathBuf::from);
            let size = value(&mut args, "--size")?.unwrap_or_else(|| "480x480".into());
            let (w, h) = size
                .to_str()
                .and_then(|s| s.split_once('x'))
                .ok_or("expected --size WIDTHxHEIGHT")?;
            let width = w.parse().map_err(|_| "invalid preview width")?;
            let height = h.parse().map_err(|_| "invalid preview height")?;
            if switch(&mut args, "--scope") {
                #[cfg(not(feature = "scope"))]
                return Err("this CLI was built without EmbedScope; build embedts-builder with --features scope".into());
                #[cfg(feature = "scope")]
                {
                    let watch = switch(&mut args, "--watch");
                    let inspector = value(&mut args, "--inspector")?.map(PathBuf::from);
                    let port = value(&mut args, "--port")?.unwrap_or_else(|| "9337".into());
                    let port = port
                        .to_str()
                        .and_then(|s| s.parse::<u16>().ok())
                        .ok_or("expected --port 0..65535")?;
                    let [_, entry] = args.as_slice() else {
                        return Err(USAGE.into());
                    };
                    // SAFETY: this command owns the process. No other command,
                    // signal handler or LVGL host is active.
                    return unsafe {
                        embedts_builder::simulate(
                            Path::new(entry),
                            &options,
                            [width, height],
                            input.as_deref(),
                            port,
                            watch,
                            inspector.as_deref(),
                        )
                    };
                }
            }
            let out =
                value(&mut args, "--out")?.ok_or("dev requires --out NEW_DIRECTORY or --scope")?;
            let steps = value(&mut args, "--steps")?.unwrap_or_else(|| "256".into());
            let [_, entry] = args.as_slice() else {
                return Err(USAGE.into());
            };
            embedts_builder::preview(
                Path::new(entry),
                Path::new(&out),
                &options,
                embedts_builder::Preview {
                    width,
                    height,
                    steps: steps
                        .to_str()
                        .and_then(|s| s.parse().ok())
                        .ok_or("invalid --steps")?,
                    input: input.as_deref(),
                },
            )?;
            println!(
                "desktop trace -> {}",
                Path::new(&out).join("index.html").display()
            );
        }
        "check" => {
            app_target(&mut args)?;
            let [_, input] = args.as_slice() else {
                return Err(USAGE.into());
            };
            let input = Path::new(input);
            embedts_builder::check_with_options(input, &options)?;
            println!("{}: checks passed", input.display());
        }
        "build" => {
            let mode = value(&mut args, "--mode")?;
            let install = target_install(&mut args);
            options.locked = switch(&mut args, "--locked");
            options.offline = switch(&mut args, "--offline");
            let output = value(&mut args, "--out")?;
            match mode.as_deref().map(|s| s.to_str()) {
                Some(Some("static")) => return build_static(&mut args, &options, install, output),
                None | Some(Some("dynamic")) => app_target(&mut args)?,
                _ => return Err("unknown mode; use static or dynamic".into()),
            };
            let output = output.ok_or(USAGE)?;
            let [_, input] = args.as_slice() else {
                return Err(USAGE.into());
            };
            let count = embedts_builder::build_with_install(input, &output, &options, install)?;
            println!("{count} bytes -> {}", Path::new(&output).display());
        }
        "app" => {
            args.remove(0);
            build_app(args, options)?;
        }
        "doctor" if !source_options => {
            let install = target_install(&mut args);
            let target = value(&mut args, "--target")?;
            if args.len() != 1
                || target.as_deref().and_then(|target| target.to_str()) != Some("s31")
            {
                return Err("usage: embedts doctor --target s31 [--install-target]".into());
            }
            let libdir = embedts_builder::check_s31_toolchain(install)?;
            println!("S31 Rust target ready at {}", libdir.display());
        }
        "push" if !source_options => {
            args.remove(0);
            let device = DeviceOptions::parse(&mut args)?;
            let [package] = args.as_slice() else {
                return Err(USAGE.into());
            };
            device.push(Path::new(package))?;
        }
        _ => return Err(USAGE.into()),
    }
    Ok(())
}

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("embedts: {error}");
            ExitCode::FAILURE
        }
    }
}
