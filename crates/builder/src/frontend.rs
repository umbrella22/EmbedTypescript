use crate::{subset, workspace::Workspace, Result};
use serde_json::json;
use std::{path::Path, sync::Arc};
use tsrs_ast::Diagnostic;
use tsrs_compiler::{new_cached_fs_compiler_host, new_program, Context, Program, ProgramOptions};
use tsrs_core::{Tristate, P};
use tsrs_tsoptions::ParseConfigHost;
use tsrs_vfs::{bundled::embed as bundled, osvfs, FS};

struct ConfigHost {
    fs: Arc<dyn FS>,
    cwd: String,
}
impl ParseConfigHost for ConfigHost {
    fn fs(&self) -> &dyn FS {
        &*self.fs
    }
    fn get_current_directory(&self) -> &str {
        &self.cwd
    }
}

struct ProgramGuard(&'static Program);
impl Drop for ProgramGuard {
    fn drop(&mut self) {
        // SAFETY: this is a fresh non-incremental program. All handles, AST pointers
        // and diagnostics are local to program_in_region and are dropped before us.
        unsafe { tsrs_compiler::free_unshared_program(self.0) };
    }
}

pub(crate) fn location(file: &tsrs_ast::SourceFile, pos: u32) -> String {
    let starts = file.ecma_line_map();
    let line_index = starts.partition_point(|&start| start <= pos) - 1;
    let line = line_index + 1;
    let column = file.text()[starts[line_index] as usize..pos as usize]
        .encode_utf16()
        .count()
        + 1;
    format!("{}:{line}:{column}", file.file_name())
}

fn diagnostic(d: P<Diagnostic>) -> String {
    let at = d
        .file()
        .map(|file| {
            d.pos()
                .map(|pos| location(&file, pos))
                .unwrap_or_else(|| file.file_name().to_string())
        })
        .unwrap_or_else(|| "TypeScript".to_string());
    let mut message = d.localize();
    for child in d.message_chain() {
        message.push_str(&format!("\n  {}", diagnostic_message(*child)));
    }
    format!("{at}: TS{}: {message}", d.code())
}

fn diagnostic_message(d: P<Diagnostic>) -> String {
    let mut message = d.localize();
    for child in d.message_chain() {
        message.push_str(&format!("\n  {}", diagnostic_message(*child)));
    }
    message
}

pub(crate) fn lower(
    workspace: &Workspace,
    input: &Path,
    temporary: &Path,
    sources: Option<&mut Vec<std::path::PathBuf>>,
) -> Result<crate::aot::Lowered> {
    with_program(
        workspace,
        input,
        temporary,
        |program, ctx, mut diagnostics| {
            let file = program
                .get_source_file(&input.to_string_lossy())
                .ok_or("cannot read TypeScript entry")?;
            subset::check_directives(file, &mut diagnostics);
            if !diagnostics.is_empty() {
                return Err(diagnostics.join("\n"));
            }
            // Copy owned paths before the compiler arena is released. Never
            // scan neighboring projects or watch tsrs's bundled virtual files.
            if let Some(sources) = sources {
                sources.extend(
                    program
                        .source_files()
                        .iter()
                        .map(|file| std::path::PathBuf::from(file.file_name()))
                        .filter(|path| path.is_file()),
                );
            }
            let mut checker = program.get_type_checker_for_file(ctx, file);
            crate::aot::lower(file, &mut checker, workspace, program)
        },
    )
}

fn with_program<T>(
    workspace: &Workspace,
    input: &Path,
    temporary: &Path,
    consume: impl FnOnce(&'static Program, &Context, Vec<String>) -> Result<T>,
) -> Result<T> {
    let region = tsrs_core::arena::Region::new(1 << 20);
    let result = {
        let _scope = region.enter();
        program_in_region(workspace, input, temporary, consume)
    };
    drop(region);
    result
}

fn program_in_region<T>(
    workspace: &Workspace,
    input: &Path,
    temporary: &Path,
    consume: impl FnOnce(&'static Program, &Context, Vec<String>) -> Result<T>,
) -> Result<T> {
    let config = temporary.join("tsconfig.json");
    let paths: serde_json::Map<String, serde_json::Value> = workspace
        .modules
        .iter()
        .map(|(name, file)| (name.clone(), json!([file])))
        .collect();
    let mut files = workspace.sdk_files.clone();
    files.push(input.to_path_buf());
    std::fs::write(
        &config,
        serde_json::to_vec(&json!({
            "extends": workspace.root.join("tsconfig.base.json"),
            "compilerOptions": {"noEmit": true, "jsx": "preserve", "paths": paths},
            "files": files
        }))
        .map_err(|e| e.to_string())?,
    )
    .map_err(|e| e.to_string())?;
    let fs: Arc<dyn FS> = Arc::new(bundled::wrap_fs(osvfs::fs()));
    let cwd = workspace.root.to_string_lossy().into_owned();
    let host = ConfigHost {
        fs: fs.clone(),
        cwd: cwd.clone(),
    };
    let (config, errors) = tsrs_tsoptions::get_parsed_command_line_of_config_file(
        &config.to_string_lossy(),
        None,
        None,
        &host,
        None,
    );
    if !errors.is_empty() {
        return Err(errors
            .into_iter()
            .map(diagnostic)
            .collect::<Vec<_>>()
            .join("\n"));
    }
    let compiler_host =
        new_cached_fs_compiler_host(&cwd, fs, &bundled::lib_path(), None, None, None);
    let mut options = ProgramOptions::new(
        P::new(config.ok_or("cannot parse compilation project")?),
        compiler_host,
    );
    options.single_threaded = Tristate::True;
    let ctx = Context::default();
    let guard = ProgramGuard(new_program(&ctx, options).map_err(|error| error.to_string())?);
    let program = guard.0;
    let mut diagnostics = program.get_config_file_parsing_diagnostics().to_vec();
    diagnostics.extend(program.get_program_diagnostics());
    diagnostics.extend(program.get_global_diagnostics(&ctx));
    diagnostics.extend(program.get_syntactic_diagnostics(&ctx, None));
    diagnostics.extend(program.get_semantic_diagnostics(&ctx, None));
    consume(
        program,
        &ctx,
        diagnostics.into_iter().map(diagnostic).collect(),
    )
}
