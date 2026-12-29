//! The `migrations` module: checking the file layout (`migrations` and `schema/vN`) and the versions.

use super::*;

pub(super) fn error(
    module: &str,
    line: u32,
    col: u32,
    code: DiagCode,
    args: Vec<(&'static str, DiagArg)>,
) -> Diagnostic {
    Diagnostic {
        module: module.to_string(),
        line,
        col,
        severity: Severity::Error,
        code,
        args,
    }
}

pub(super) fn version_arg(v: i64) -> Vec<(&'static str, DiagArg)> {
    vec![("version", DiagArg::Int(v))]
}

/// Reads the version `N` of a path of the form `schema/vN.schema.yomi`, or of the old form `schema/vN.yomi` (no leading
/// zeros, at least 1). The flag tells the old form.
fn path_version(path: &str) -> Option<(u32, bool)> {
    let rest = path.strip_prefix("schema/v")?;
    let (digits, legacy) = match rest.strip_suffix(".schema.yomi") {
        Some(d) => (d, false),
        None => (rest.strip_suffix(".yomi")?, true),
    };
    if digits.is_empty() || digits.starts_with('0') || !digits.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    Some((digits.parse().ok()?, legacy))
}

/// The module name of a frozen schema file in diagnostics (`schema/v2`).
pub(crate) fn schema_module(path: &str) -> &str {
    path.strip_suffix(".schema.yomi")
        .or_else(|| path.strip_suffix(".yomi"))
        .unwrap_or(path)
}

fn path_diag(module: &str, severity: Severity, code: DiagCode, path: &str) -> Diagnostic {
    Diagnostic {
        module: module.to_string(),
        line: 1,
        col: 1,
        severity,
        code,
        args: vec![("path", DiagArg::Str(path.to_string()))],
    }
}

/// The source of the save migration file among the options, after checking the paths of the files given with them.
fn migrations_source<'o>(
    options: &'o CompileOptions,
    package: &str,
    diags: &mut Vec<Diagnostic>,
) -> Option<&'o str> {
    let mut found: Option<&str> = None;
    let module = migrations_module(package);
    let module = module.as_str();
    for (full, src) in &options.migration_files {
        let (owner, path) = split_package(full, &options.migration_packages());
        if owner != package {
            continue;
        }
        let file = path.rsplit('/').next().unwrap_or(path);
        if path.contains('/') {
            diags.push(path_diag(
                module,
                Severity::Error,
                DiagCode::MisplacedMigrations,
                full,
            ));
            continue;
        }
        if found.is_some() {
            diags.push(path_diag(
                module,
                Severity::Error,
                DiagCode::DuplicateMigrations,
                full,
            ));
            continue;
        }
        if file == "migrations.yomi" {
            diags.push(path_diag(
                module,
                Severity::Error,
                DiagCode::LegacyMigrationFile,
                full,
            ));
        }
        found = Some(src);
    }
    found
}

/// Checks the `migrations` and frozen schema files of each package, and decides its schema version and its lowest
/// supported version. The root package comes first, then the packages in the order they were given.
pub(in crate::compile) fn check_structure(
    options: &CompileOptions,
    out: &mut Vec<Diagnostic>,
) -> Vec<MigrateInfo> {
    let mut diags: Vec<Diagnostic> = Vec::new();
    let mut infos = vec![check_into(options, "", &mut diags)];
    for info in &mut infos {
        info.packages = options.migration_packages();
        info.library.clone_from(&options.root_package);
    }
    let packages = options.migration_packages();
    for p in &packages {
        let mut info = check_into(options, p, &mut diags);
        info.packages.clone_from(&packages);
        infos.push(info);
    }
    // Frozen schema files in path order, then `migrations`; by position within each
    diags.sort_by(|a, b| {
        let key = |d: &Diagnostic| {
            (
                is_migrations_module(&d.module),
                d.module.clone(),
                d.line,
                d.col,
            )
        };
        key(a).cmp(&key(b))
    });
    out.append(&mut diags);
    infos
}

fn check_into(options: &CompileOptions, package: &str, diags: &mut Vec<Diagnostic>) -> MigrateInfo {
    let mig_module = migrations_module(package);
    let mig_module = mig_module.as_str();
    let mut info = MigrateInfo {
        package: package.to_string(),
        schema_version: 1,
        min_save_version: 1,
        ..MigrateInfo::default()
    };
    let (migrations, mut parse_diags) = match migrations_source(options, package, diags) {
        Some(src) => MigrationsDsl.read(src, mig_module, ""),
        None => Default::default(),
    };
    diags.append(&mut parse_diags);

    let mut seen: HashSet<i64> = HashSet::default();
    for b in &migrations.blocks {
        if b.version < 2 {
            diags.push(error(
                mig_module,
                b.pos.line,
                b.pos.col,
                DiagCode::InvalidMigrateVersion,
                version_arg(b.version),
            ));
        } else if !seen.insert(b.version) {
            diags.push(error(
                mig_module,
                b.pos.line,
                b.pos.col,
                DiagCode::DuplicateMigrate,
                version_arg(b.version),
            ));
        }
    }
    let current = seen.iter().copied().max().unwrap_or(1);
    let current_u32 = u32::try_from(current).unwrap_or(u32::MAX);
    info.schema_version = current_u32;

    let mut min = 1_i64;
    for (i, (v, pos)) in migrations.min_save_version.iter().enumerate() {
        let valid = i == 0 && !migrations.min_not_first && (1..=current).contains(v);
        if valid {
            min = *v;
        } else {
            diags.push(error(
                mig_module,
                pos.line,
                pos.col,
                DiagCode::InvalidMinSaveVersion,
                version_arg(*v),
            ));
        }
    }
    info.min_save_version = u32::try_from(min).unwrap_or(1);

    let mut frozen: BTreeMap<u32, SchemaFileAst> = BTreeMap::new();
    let mut versions: HashSet<u32> = HashSet::default();
    for (full, src) in &options.frozen_schemas {
        let (owner, path) = split_package(full, &options.migration_packages());
        if owner != package {
            continue;
        }
        let module = if package.is_empty() {
            schema_module(path).to_string()
        } else {
            format!("{package}::{}", schema_module(path))
        };
        let module = module.as_str();
        let path_ver = path_version(path);
        let invalid = |line: u32| {
            error(
                module,
                line,
                1,
                DiagCode::InvalidSchemaFile,
                vec![("path", DiagArg::Str(full.clone()))],
            )
        };
        let Some((path_ver, legacy)) = path_ver else {
            diags.push(invalid(1));
            continue;
        };
        if !versions.insert(path_ver) {
            diags.push(invalid(1));
            continue;
        }
        if legacy {
            diags.push(path_diag(
                module,
                Severity::Error,
                DiagCode::LegacyMigrationFile,
                path,
            ));
        }
        let (ast, mut d) = SchemaDsl.read(src, module, path);
        let header_failed = d.iter().any(|x| x.code == DiagCode::InvalidSchemaFile);
        diags.append(&mut d);
        if header_failed {
            continue;
        }
        if ast.version != Some(path_ver) {
            diags.push(invalid(1));
            continue;
        }
        let hash_ok = ast.declared_hash.as_deref() == Some(ast.computed_hash.as_str());
        frozen.insert(path_ver, ast);
        if !hash_ok {
            diags.push(error(
                module,
                1,
                1,
                DiagCode::SchemaHashMismatch,
                version_arg(i64::from(path_ver)),
            ));
        }
    }

    // The latest version's frozen schema is made at release time, so it may be missing
    for k in min..current {
        if !frozen.contains_key(&(k as u32)) {
            diags.push(error(
                mig_module,
                1,
                1,
                DiagCode::MissingFrozenSchema,
                version_arg(k),
            ));
        }
    }
    for k in (min + 1)..=current {
        if !seen.contains(&k) {
            diags.push(error(
                mig_module,
                1,
                1,
                DiagCode::MissingMigrate,
                version_arg(k),
            ));
        }
    }
    let newer: Vec<u32> = frozen
        .keys()
        .copied()
        .filter(|k| i64::from(*k) > current)
        .collect();
    for k in newer {
        diags.push(error(
            mig_module,
            1,
            1,
            DiagCode::MissingMigrate,
            version_arg(i64::from(k)),
        ));
    }
    info.migrations = migrations;
    info.frozen = frozen;
    info
}
