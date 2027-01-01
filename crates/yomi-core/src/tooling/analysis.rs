//! Analysis results of scripts (for editors and tools): a table of declarations (symbols) and how they are used (references).
//!
//! The syntax tree is not public. This parses the source of modules and returns only where names are declared and used.
//! Even for broken source, it builds results for the parts the parser could read. Positions are 1-based for both line and
//! column; columns and lengths are counted in characters (`char`).

use crate::prelude::*;

use crate::base::hash::HashMap;

use crate::syntax::ast::{
    AssignOp, ChoiceOpt, Expr, IdentRef, ImplDecl, LabelDecl, LabelRef, MethodAst, Module, Param,
    PathElem, Pattern, Pos, Stmt, StrPart, TyName, TypeDeclKind,
};
use crate::syntax::parser::{
    IdentMap, add_reexported_identities, parse_with_kind, scan_identities,
};

/// The kind of a symbol.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SymbolKind {
    /// A `label`.
    Label,
    /// A `fn`.
    Fn,
    /// A module variable (`var`, `save var`, `persistent var`) or a `const`.
    Var,
    /// An `identity`.
    Identity,
    /// A `struct`.
    Struct,
    /// An `enum`.
    Enum,
    /// A variant of an `enum`.
    Variant,
    /// A field of a `struct`.
    Field,
    /// A parameter of a label or function.
    Param,
    /// A name bound by `let`, `for` or `match`.
    Local,
    /// A `trait`.
    Trait,
    /// An `impl Trait for Type` (its name is that line).
    Impl,
    /// A method of a `trait` or `impl` (its container is the trait or the `impl`).
    Method,
}

/// A range in the source (within one line).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Span {
    /// Line (1-based).
    pub line: u32,
    /// Column (1-based, in characters).
    pub col: u32,
    /// Length (in characters).
    pub len: u32,
}

impl Span {
    /// Whether this contains the position (line, column).
    pub fn contains(&self, line: u32, col: u32) -> bool {
        self.line == line && col >= self.col && col <= self.col + self.len
    }
}

/// One declared name.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Symbol {
    /// Kind.
    pub kind: SymbolKind,
    /// Name.
    pub name: String,
    /// The module that has the declaration.
    pub module: String,
    /// The range of the declared name.
    pub span: Span,
    /// A one-line description of the declaration (such as `label start(n: int) -> str`).
    pub detail: String,
    /// The enclosing name (the type name for fields and variants, the trait or `impl` for methods, the label name for
    /// locals and parameters).
    pub container: Option<String>,
    /// Whether other modules cannot use it: a declaration, field or `fn` of an `impl` written without `pub`.
    pub private: bool,
    /// For a private one: the module path inside which it can still be used (its own module, the module that
    /// `pub(super)` or `pub(in path)` names, or `""` for `pub(crate)`). The modules under that path can use it too.
    pub visible_in: Option<String>,
    /// `#[deprecated]` on the declaration.
    pub deprecated: Option<crate::syntax::ast::Deprecation>,
}

impl Symbol {
    /// Whether `module` can use it (a public one, or a private one used inside the module path where it is visible).
    pub fn visible_from(&self, module: &str) -> bool {
        if !self.private {
            return true;
        }
        let area = self.visible_in.as_deref().unwrap_or(self.module.as_str());
        area.is_empty()
            || module == area
            || module
                .strip_prefix(area)
                .is_some_and(|rest| rest.starts_with("::"))
    }

    /// For a `fn`: the type of its last parameter as written in [`Symbol::detail`] (`fn name(a: T, b: U = 1) -> R` gives
    /// `U`, without the default). `None` when it has no parameters.
    pub fn last_param_type(&self) -> Option<&str> {
        let detail = self.detail.as_str();
        let open = detail.find('(')?;
        let mut depth = 0;
        let mut start = open + 1;
        for (i, c) in detail[open..].char_indices() {
            let at = open + i;
            match c {
                '>' if detail[..at].ends_with('-') => {}
                '(' | '<' | '[' => depth += 1,
                ')' | '>' | ']' => {
                    depth -= 1;
                    if depth == 0 && c == ')' {
                        let (_, ty) = detail[start..at].split_once(':')?;
                        let ty = ty.split(" = ").next().unwrap_or(ty).trim();
                        return (!ty.is_empty()).then_some(ty);
                    }
                }
                ',' if depth == 1 => start = at + 1,
                _ => {}
            }
        }
        None
    }
}

/// A position where a name is used.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Reference {
    /// The module where it is used.
    pub module: String,
    /// The range of the name.
    pub span: Span,
    /// The symbol it refers to (an index into [`Analysis::symbols`]).
    pub target: usize,
}

/// The result of analysis.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Analysis {
    /// Declared names (in module order, then declaration order).
    pub symbols: Vec<Symbol>,
    /// Positions where names are used. Only those that could be resolved.
    pub references: Vec<Reference>,
    /// Block arguments (`f(…) { … }`), outer ones before the ones inside them.
    pub blocks: Vec<BlockRegion>,
    /// Names that a module can write without a module name because a `use` brought them in (`use inner::f`,
    /// `use inner::*`, `use Color::Red`, and what `pub use` passes on from other modules).
    pub brought: Vec<Brought>,
    /// The modules that each module brings in with `use`, keyed `module::local` (`facade::inner` → `inner`), following
    /// the modules that pass them on.
    pub module_aliases: HashMap<String, String>,
}

impl Analysis {
    /// The module that `path` names in `module` (`story::ch1`, `facade::inner` through `pub use inner`): its full
    /// name, when it is one of the modules analyzed (`known`).
    pub fn module_of_path(
        &self,
        module: &str,
        path: &str,
        known: &dyn Fn(&str) -> bool,
    ) -> Option<String> {
        let mut words = path.split("::");
        let head = words.next()?;
        let mut cur = if head == "self" {
            module.to_string()
        } else if let Some(m) = self.module_aliases.get(&format!("{module}::{head}")) {
            m.clone()
        } else if known(head) {
            head.to_string()
        } else {
            return None;
        };
        for w in words {
            let next = format!("{cur}::{w}");
            cur = if known(&next) {
                next
            } else {
                self.module_aliases.get(&next)?.clone()
            };
        }
        known(&cur).then_some(cur)
    }
}

/// A name that a `use` brought into a module.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Brought {
    /// The module the `use` is written in.
    pub module: String,
    /// The name it is written by there (the alias of `as`, or the name of the item).
    pub name: String,
    /// The symbol it stands for (an index into [`Analysis::symbols`]).
    pub symbol: usize,
    /// The path of the `use` as written (`inner::f`, `inner::*`).
    pub origin: String,
    /// Written with `pub use` (or `pub(…) use`): the module passes the name on (`facade::f` for `pub use inner::f`).
    pub reexport: bool,
}

/// A block argument (`f(…) { … }`) and the call it is passed to. Whether it collects a `list` is decided by the type of the
/// parameter, which analysis does not look at.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BlockRegion {
    /// The module it is written in.
    pub module: String,
    /// The callee as written (`gfx::place`, `group`, the method name for the method form; empty for a call of a function
    /// value).
    pub callee: String,
    /// The line of `{` (from 1).
    pub line: u32,
    /// The column of `{` (from 1, in characters).
    pub col: u32,
    /// The line of the closing `}` (the same line when it is written on one line).
    pub end_line: u32,
}

impl BlockRegion {
    /// Whether the position (line and column from 1) is inside the braces.
    pub fn contains(&self, line: u32, col: u32) -> bool {
        if self.end_line == self.line {
            return line == self.line && col > self.col;
        }
        (line > self.line || (line == self.line && col > self.col)) && line < self.end_line
    }
}

impl Analysis {
    /// The symbol that the name at the position (a declaration itself, or a use) refers to.
    pub fn symbol_at(&self, module: &str, line: u32, col: u32) -> Option<usize> {
        let by_ref = self
            .references
            .iter()
            .find(|r| r.module == module && r.span.contains(line, col))
            .map(|r| r.target);
        by_ref.or_else(|| {
            self.symbols
                .iter()
                .position(|s| s.module == module && s.span.contains(line, col))
        })
    }

    /// The block arguments containing the position in the module, outermost first.
    pub fn blocks_at(&self, module: &str, line: u32, col: u32) -> Vec<&BlockRegion> {
        self.blocks
            .iter()
            .filter(|b| b.module == module && b.contains(line, col))
            .collect()
    }

    /// References to the symbol (declarations are not included).
    pub fn references_to(&self, symbol: usize) -> impl Iterator<Item = &Reference> {
        self.references.iter().filter(move |r| r.target == symbol)
    }
}

/// Analyzes the sources: the declarations, references and blocks of the modules, and for the save migration file and
/// frozen schemas, their declarations and the names they refer to (the symbols of a frozen schema have the module
/// `schema/vN`, with the schema's module path as their container).
pub fn analyze(sources: &[crate::compile::Source<'_>]) -> Analysis {
    use crate::compile::SourceKind;
    let modules: Vec<(&str, &str, bool)> = sources
        .iter()
        .filter(|s| s.kind.is_module() && s.kind != SourceKind::Dialect)
        .map(|s| (&*s.name, s.text, s.kind == SourceKind::Core))
        .collect();
    let mut out = analyze_modules(&modules);
    let schemas: Vec<(&str, &str)> = sources
        .iter()
        .filter(|s| s.kind == SourceKind::Schema)
        .map(|s| (crate::compile::migrate::schema_module(&s.name), s.text))
        .collect();
    let migrations = sources
        .iter()
        .find(|s| s.kind == SourceKind::Migrations)
        .map(|s| (crate::compile::migrate::MIGRATIONS_MODULE, s.text));
    migrations::analyze_migrations(&mut out, migrations, &schemas);
    out
}

/// `modules` are (name, source, whether a core language file).
fn analyze_modules(modules: &[(&str, &str, bool)]) -> Analysis {
    let mut idents = IdentMap::default();
    for (name, source, _) in modules {
        idents
            .entry((*name).to_string())
            .or_insert_with(|| scan_identities(source));
    }
    let named: Vec<(&str, &str)> = modules.iter().map(|(n, s, _)| (*n, *s)).collect();
    add_reexported_identities(&mut idents, &named);
    let mut out = Analysis::default();
    let mut parsed: Vec<(&str, Module, Vec<&str>, Tops)> = Vec::new();
    for (name, source, core) in modules {
        let (ast, _) = parse_with_kind(source, name, &idents, *core);
        let lines = source_lines(source);
        let tops = declare(&mut out, name, &ast, &lines);
        parsed.push((name, ast, lines, tops));
    }
    let all: HashMap<&str, &Tops> = parsed.iter().map(|(n, _, _, t)| (*n, t)).collect();
    let passed = passed_modules(
        &parsed
            .iter()
            .map(|(n, a, _, _)| (*n, a))
            .collect::<Vec<_>>(),
        &all,
    );
    for (name, ast, lines, tops) in &parsed {
        // `self::` reaches this module (`self::score`)
        let imports: HashMap<&str, &str> = ast
            .imports
            .iter()
            .map(|i| (i.local.as_str(), i.path.as_str()))
            .chain(core::iter::once(("self", *name)))
            .collect();
        let mut w = Walker {
            out: &mut out,
            module: name,
            lines,
            tops,
            all: &all,
            imports,
            passed: &passed,
            scopes: Vec::new(),
            current: String::new(),
            omit: Vec::new(),
        };
        w.module(ast);
    }
    let asts: Vec<(&str, &Module)> = parsed.iter().map(|(n, a, _, _)| (*n, a)).collect();
    out.brought = brought::brought(&out.symbols, &asts);
    out.module_aliases = passed;
    out
}

/// The modules each module brings in with `use` (with `pub` or not), keyed `module::local` (`facade::inner` →
/// `inner`), following modules that pass them on (`hub::inner` for `pub use facade::inner` in `hub`).
fn passed_modules(asts: &[(&str, &Module)], all: &HashMap<&str, &Tops>) -> HashMap<String, String> {
    let mut out: HashMap<String, String> = HashMap::default();
    loop {
        let mut changed = false;
        for (name, ast) in asts {
            for imp in &ast.imports {
                let key = format!("{name}::{}", imp.local);
                if out.contains_key(&key) || all.contains_key(key.as_str()) {
                    continue;
                }
                let path = match imp.path.strip_prefix("self::") {
                    Some(rest) => format!("{name}::{rest}"),
                    None => imp.path.clone(),
                };
                let target = if all.contains_key(path.as_str()) {
                    Some(path)
                } else {
                    out.get(&path).cloned()
                };
                if let Some(t) = target {
                    out.insert(key, t);
                    changed = true;
                }
            }
        }
        if !changed {
            return out;
        }
    }
}

mod brought;
mod declare;
mod migrations;
#[cfg(test)]
mod tests;
mod walk;

use declare::*;
use walk::*;
