//! The project files of the Yomi scripting language for tools: reads `yomi.toml` and workspaces, resolves the dependencies
//! (`[dependencies]`, `yomi.lock`) and collects the modules, for the compiler of `yomi-core`.
//!
//! ```no_run
//! use std::path::Path;
//! use yomi_resolver::{deps, modules, project};
//!
//! let file = project::find(Path::new("game")).expect("yomi.toml");
//! let (project, issues, text) = project::load(&file);
//! for i in &issues {
//!     let (line, col) = i.line_col(&text);
//!     eprintln!("{line}:{col}: {} {:?}", i.code, i.args);
//! }
//! let project = project.expect("no errors");
//! let loaded = deps::resolve(&project, &deps::Options::default()).expect("dependencies");
//! let mut files = modules::collect_dir(&project.root).expect("modules");
//! loaded.extend(&mut files).expect("names and uses");
//!
//! let options = project::with_packages(project::options_with(&loaded.dialects), &loaded);
//! let result = yomi_core::compile(&modules::sources(&files), &yomi_core::Registry::new(), &options);
//! let result = project.lints.apply_result(result, Some(&loaded));
//! # let _ = result;
//! ```
//!
//! Problems are codes with arguments ([`project::Issue`]), without texts. Nothing is kept for the process and nothing is
//! printed. `yomi.lock` and taken git dependencies are written by [`deps::resolve`] only.

#![cfg_attr(not(test), warn(clippy::disallowed_methods))]
#![forbid(unsafe_code)]

pub mod deps;
#[doc(hidden)]
pub mod files;
pub mod modules;
pub mod project;
pub mod workspace;
