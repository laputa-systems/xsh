//! The resolved import graph of some entry modules below one root, for tooling
//! that needs the files a program loads. The loader decides every edge, so a
//! graph and a run cannot disagree about what an import names.

use super::{
    BTreeMap, Diagnostic, DiagnosticCode, DiagnosticRenderer, FxHashSet, ImportResolution, Label, ModuleLoader,
    ModuleSearch, Path, SourceMap, entry_import_path, runtime_import_diagnostics, sort_diagnostics_by_source,
    workspace_source_name,
};
use crate::sema::check::{IMPORTED_CLI_MAIN, unknown_import};
use crate::symbol::SymbolOwner;
use crate::syntax::arena::{ArenaProgramBuilder, ArenaStmtKind};
use std::io::{self, Read};
use std::path::{Component, PathBuf};

/// Every file the entries load, sorted by path.
#[derive(Clone, Debug, Eq, PartialEq, deser::Serialize)]
pub struct ModuleGraph {
    pub entries: Vec<String>,
    pub modules: Vec<ModuleGraphNode>,
}

/// One file, as its slash path below the root, and its `use` statements in source order.
#[derive(Clone, Debug, Eq, PartialEq, deser::Serialize)]
pub struct ModuleGraphNode {
    pub path: String,
    pub imports: Vec<ModuleGraphImport>,
}

#[derive(Clone, Debug, Eq, PartialEq, deser::Serialize)]
pub struct ModuleGraphImport {
    pub name: String,
    #[deser(flatten)]
    pub target: ModuleGraphTarget,
}

#[derive(Clone, Debug, Eq, PartialEq, deser::Serialize)]
#[deser(tag = "resolution", rename_all = "lowercase")]
pub enum ModuleGraphTarget {
    /// A module of the running executable, with no source file.
    Standard,
    /// A `stdlib.NAME` library whose source the executable carries.
    Library { library: String },
    /// The file the search found, as its slash path below the root.
    File { path: String },
}

/// Resolves `entries`, slash paths below `root`, and everything they import.
/// The search is beside the importer and then `root`: neither
/// `XSH_MODULE_PATH` nor a project configuration takes part. The error is the
/// rendered report of every import that a run would refuse to load.
pub fn resolve_module_graph(root: &Path, entries: &[String]) -> Result<ModuleGraph, String> {
    let root = match root.canonicalize() {
        Ok(path) if path.is_dir() => path,
        Ok(_) => return Err(format!("module root `{}` is not a directory\n", root.display())),
        Err(error) => return Err(format!("cannot read module root `{}`: {error}\n", root.display())),
    };
    SymbolOwner::new().with_current(|| resolve_below(&root, entries))
}

/// Confined source acquisition for the graph only. Canonicalization supplies a
/// name and permits contained aliases; it is not authority to read the file.
/// All source bytes come from a descriptor opened below the held root.
pub(super) struct GraphSourceRoot {
    path: PathBuf,
    anchor: xsh_root::Root,
}

impl GraphSourceRoot {
    fn open(root: &Path) -> io::Result<Self> {
        Ok(Self { path: root.to_owned(), anchor: xsh_root::Root::open(root)? })
    }

    pub(super) fn read(&self, path: &Path) -> io::Result<Vec<u8>> {
        let observed = path.canonicalize()?;
        let relative = observed.strip_prefix(&self.path).map_err(|_| {
            io::Error::new(io::ErrorKind::PermissionDenied, format!("module is outside the module root: `{}`", observed.display()))
        })?;
        if relative.as_os_str().is_empty() {
            return Err(io::ErrorKind::IsADirectory.into());
        }
        let mut options = xsh_root::OpenOptions::new();
        options.read(true).non_blocking(true);
        let mut file = self.anchor.open_with(relative, &options)?;
        let metadata = file.metadata()?;
        if !metadata.is_file() {
            return Err(io::Error::new(io::ErrorKind::InvalidData, "not a regular source file"));
        }
        let mut bytes = Vec::new();
        file.read_to_end(&mut bytes)?;
        Ok(bytes)
    }
}

fn resolve_below(root: &Path, entries: &[String]) -> Result<ModuleGraph, String> {
    let source_root = GraphSourceRoot::open(root)
        .map_err(|error| format!("cannot open module root `{}`: {error}\n", root.display()))?;
    let mut sources = SourceMap::new();
    let mut arena = ArenaProgramBuilder::with_token_capacity(4096);
    let mut loader = ModuleLoader::new(&mut sources, &mut arena);
    loader.search = ModuleSearch::RootBound(&source_root);
    let mut pending = Vec::with_capacity(entries.len());
    for entry in entries {
        if !is_relative_slash_path(entry) {
            return Err(format!("entry `{entry}` is not a plain slash path below the module root\n"));
        }
        let path = root.join(entry);
        let bytes = source_root.read(&path).map_err(|error| format!("cannot read entry `{entry}`: {error}\n"))?;
        let key = loader.load(entry_import_path(&path), bytes, vec![root.to_path_buf()]);
        pending.push((entry.clone(), key));
    }
    let modules = loader.finish();

    let mut diagnostics = Vec::new();
    let mut loaded = FxHashSet::default();
    for (_, key) in &pending {
        let module = &modules[key];
        if !module.diagnostics.is_empty() {
            diagnostics.extend(module.diagnostics.iter().cloned());
        } else if loaded.insert(key.clone()) {
            runtime_import_diagnostics(&module.imports, &modules, &mut loaded, &mut diagnostics);
        }
    }

    // A module reached through a symbolic link keeps each path that names it.
    let mut nodes = BTreeMap::new();
    let root_name = workspace_source_name(root);
    while let Some((path, key)) = pending.pop() {
        let module = &modules[&key];
        if nodes.contains_key(&path) || !module.diagnostics.is_empty() {
            continue;
        }
        let mut imports = Vec::with_capacity(module.imports.len());
        for import in &module.imports {
            let target = match &import.resolution {
                ImportResolution::Standard => ModuleGraphTarget::Standard,
                ImportResolution::Missing(candidates) => {
                    diagnostics.push(unknown_import(&import.path, Some(candidates), import.span));
                    continue;
                }
                // Reported with the diagnostics of loading.
                ImportResolution::ReadError(_) => continue,
                ImportResolution::Found(target, found) => {
                    if let Some(library) = crate::stdlib::library_by_key(target) {
                        ModuleGraphTarget::Library { library: library.name.to_string() }
                    } else if let Some(path) = Path::new(found).strip_prefix(&root_name).ok().and_then(Path::to_str) {
                        diagnostics.extend(
                            arena.statement_ids(modules[target].statements)
                                .into_iter()
                                .map(|statement| arena.ast_arena().stmt(statement))
                                .filter(|statement| matches!(statement.kind, ArenaStmtKind::CliMain(_)))
                                .map(|statement| {
                                    Diagnostic::error(IMPORTED_CLI_MAIN)
                                        .with_code(DiagnosticCode::CheckCliEntry)
                                        .with_label(Label::primary(statement.span, IMPORTED_CLI_MAIN))
                                }),
                        );
                        pending.push((path.to_string(), target.clone()));
                        ModuleGraphTarget::File { path: path.to_string() }
                    } else {
                        diagnostics.push(
                            Diagnostic::error("module is outside the module root")
                                .with_code(DiagnosticCode::ParseModuleRead)
                                .with_label(Label::primary(import.span, format!("this names `{found}`"))),
                        );
                        continue;
                    }
                }
            };
            let name = import.path.iter().map(|name| name.as_str().to_string()).collect::<Vec<_>>().join(".");
            imports.push(ModuleGraphImport { name, target });
        }
        nodes.insert(path, imports);
    }

    if !diagnostics.is_empty() {
        sort_diagnostics_by_source(&mut diagnostics);
        diagnostics.dedup();
        return Err(DiagnosticRenderer::new().render(&diagnostics, &sources));
    }
    Ok(ModuleGraph {
        entries: entries.to_vec(),
        modules: nodes.into_iter().map(|(path, imports)| ModuleGraphNode { path, imports }).collect(),
    })
}

/// Whether `path` is already spelled as the graph spells a module path.
fn is_relative_slash_path(path: &str) -> bool {
    !path.is_empty()
        && path.split('/').eq(Path::new(path).components().map(|part| match part {
            Component::Normal(name) => name.to_str().unwrap_or(""),
            _ => "",
        }))
        && !path.split('/').any(str::is_empty)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::modules::api_spec;
    use std::fs;

    /// The classification is the registry's: a module or library added to it is
    /// covered here with no list to edit.
    #[test]
    fn every_registered_module_and_library_is_classified() {
        let root = tempfile::tempdir().unwrap();
        let standard = api_spec().module_names().map(|name| (name.to_string(), ModuleGraphTarget::Standard));
        let libraries = crate::stdlib::library_names()
            .map(|name| (format!("stdlib.{name}"), ModuleGraphTarget::Library { library: name.to_string() }));
        let expected = standard.chain(libraries)
            .map(|(name, target)| ModuleGraphImport { name, target })
            .collect::<Vec<_>>();
        assert!(expected.iter().any(|import| import.target == ModuleGraphTarget::Standard));
        assert!(expected.iter().any(|import| matches!(import.target, ModuleGraphTarget::Library { .. })));
        let source = expected.iter().map(|import| format!("use {}\n", import.name)).collect::<String>();
        fs::write(root.path().join("all.xsh"), source).unwrap();

        let graph = resolve_module_graph(root.path(), &["all.xsh".to_string()]).unwrap();
        assert_eq!(graph.modules, [ModuleGraphNode { path: "all.xsh".to_string(), imports: expected }]);
    }

    #[test]
    fn graph_source_admission_precedes_read() {
        let directory = tempfile::tempdir().unwrap();
        let root = directory.path().join("root");
        let outside = directory.path().join("outside");
        fs::create_dir(&root).unwrap();
        fs::create_dir(&outside).unwrap();
        fs::write(root.join("inside.xsh"), b"inside sentinel").unwrap();
        fs::write(outside.join("source.xsh"), b"outside sentinel").unwrap();
        std::os::unix::fs::symlink("inside.xsh", root.join("inside-alias.xsh")).unwrap();
        std::os::unix::fs::symlink("../outside/source.xsh", root.join("outside-alias.xsh")).unwrap();

        let reader = GraphSourceRoot::open(&root.canonicalize().unwrap()).unwrap();
        assert_eq!(reader.read(&root.join("inside-alias.xsh")).unwrap(), b"inside sentinel");
        let refused = reader.read(&root.join("outside-alias.xsh")).unwrap_err();
        assert_eq!(refused.kind(), io::ErrorKind::PermissionDenied);
        assert!(refused.to_string().contains("module is outside the module root"));
        assert!(!refused.to_string().contains("outside sentinel"));
    }

    #[test]
    fn an_entry_is_a_plain_path_below_the_root() {
        for path in ["main.xsh", "mcp/client.xsh"] {
            assert!(is_relative_slash_path(path), "{path}");
        }
        for path in ["", "/main.xsh", "./main.xsh", "../main.xsh", "a/../main.xsh", "a//main.xsh", "a/./main.xsh", "a/"] {
            assert!(!is_relative_slash_path(path), "{path}");
        }
    }
}
