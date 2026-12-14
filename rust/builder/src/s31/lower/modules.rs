//! Resolve relative application modules through the *checked* program. Each file
//! is initialized once in dependency order. Symbols (not spellings) link imports.
use super::{ast, Ast, Kind, Lower, ModifierFlags, SourceFile, P};
use crate::Result;
use std::{collections::HashSet, path::Path};

impl Lower<'_> {
    pub(super) fn declarations(&mut self, main: Ast) -> Result<()> {
        let file = self.file;
        let entry = Path::new(file.file_name());
        let root = entry
            .ancestors()
            .find(|p| p.join("launcher.json").is_file())
            .unwrap_or_else(|| entry.parent().unwrap());
        self.visit_module(
            self.file,
            main,
            root,
            &mut HashSet::new(),
            &mut HashSet::new(),
        )
    }

    fn visit_module(
        &mut self,
        file: P<SourceFile>,
        main: Ast,
        root: &Path,
        active: &mut HashSet<P<SourceFile>>,
        done: &mut HashSet<P<SourceFile>>,
    ) -> Result<()> {
        if done.contains(&file) {
            return Ok(());
        }
        active.insert(file);
        let statements = file.as_node().statements();
        for &node in statements
            .iter()
            .filter(|node| node.kind() == Kind::ImportDeclaration)
        {
            let declaration = node.as_import_declaration();
            let specifier = declaration.module_specifier();
            let library = self.workspace.sdk_libraries.get(specifier.text());
            if library.is_none()
                && !specifier.text().starts_with("./")
                && !specifier.text().starts_with("../")
            {
                self.import(node)?;
                continue;
            }
            let Some(clause) = declaration.import_clause() else {
                return Err(self.error(node, "requires named imports"));
            };
            let clause = clause.as_import_clause();
            let bindings = clause
                .named_bindings()
                .filter(|b| {
                    b.kind() == Kind::NamedImports
                        && clause.name().is_none()
                        && declaration.attributes().is_none()
                })
                .ok_or_else(|| self.error(node, "requires named imports"))?;
            let symbol = self.symbol(specifier)?;
            let dependency = symbol
                .declarations()
                .iter()
                .copied()
                .find_map(ast::get_source_file_of_node)
                .ok_or_else(|| self.error(node, "cannot resolve local module"))?;
            let path = Path::new(dependency.file_name());
            let boundary = library.map_or(root, |dir| dir.as_path());
            if path.extension().is_none_or(|e| e != "ts")
                || !path.canonicalize().is_ok_and(|p| {
                    p.starts_with(boundary)
                        && (library.is_none() || p == self.workspace.modules[specifier.text()])
                })
            {
                return Err(self.error(
                    node,
                    "relative import must be application TypeScript inside the source root",
                ));
            }
            if !done.contains(&dependency) {
                let mut diagnostics = Vec::new();
                crate::subset::check_directives(dependency, &mut diagnostics);
                if !diagnostics.is_empty() {
                    return Err(diagnostics.join("\n"));
                }
            }
            // Erased type-only edges must never execute an initializer.
            if clause.phase_modifier() == Kind::TypeKeyword
                || (!bindings.elements().is_empty()
                    && bindings
                        .elements()
                        .iter()
                        .all(|item| item.as_import_specifier().is_type_only()))
            {
                continue;
            }
            if dependency.file_name().ends_with(".d.ts") {
                return Err(self.error(
                    node,
                    "a runtime import requires TypeScript source, not a declaration file",
                ));
            }
            if active.contains(&dependency) {
                return Err(self.error(node, "cyclic application import"));
            }
            self.visit_module(dependency, main, boundary, active, done)?;
            for &item in bindings.elements() {
                let name = item.as_import_specifier().name();
                let alias = self.symbol(name)?;
                let target = self.checker.skip_alias(alias);
                self.aliases.insert(alias, target);
            }
        }
        for &node in statements {
            if node == main {
                continue;
            }
            if node.modifier_flags().intersects(ModifierFlags::Default) {
                return Err(self.error(node, "default exports are unsupported"));
            }
            match node.kind() {
                Kind::ImportDeclaration
                | Kind::InterfaceDeclaration
                | Kind::TypeAliasDeclaration => {}
                Kind::VariableStatement | Kind::FunctionDeclaration
                    if !node.modifier_flags().intersects(ModifierFlags::Ambient) =>
                {
                    self.statement(node)?
                }
                _ => {
                    return Err(self.error(
                        node,
                        concat!(
                            "only imports, type declarations, and initialized values ",
                            "or functions are supported at module scope"
                        ),
                    ))
                }
            }
        }
        active.remove(&file);
        done.insert(file);
        Ok(())
    }
}
