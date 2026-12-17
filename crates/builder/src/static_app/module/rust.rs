
/// Check the versioned service policy before running any TypeScript side effects.
pub async fn run<H: AppHost>(host: &H, args: &Value) -> sdk::Result<()> {
    let ctx = sdk::Context { host, args };
    for &(name, version) in REQUIRED {
        if check_native(host, name, version)? {
            continue;
        }
        if !sdk::device::supports(&ctx, name.into(), version.into()).await? {
            return Err(alloc::format!("missing service {name} v{version}"));
        }
    }
    execute(host, args).await
}
