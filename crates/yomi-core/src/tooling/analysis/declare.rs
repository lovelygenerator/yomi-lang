//! Collecting declarations (puts the top-level names of a module into the symbol table).

use super::*;
use crate::syntax::ast::VisScope;

pub(super) fn source_lines(source: &str) -> Vec<&str> {
    let source = source.strip_prefix('\u{feff}').unwrap_or(source);
    source
        .split('\n')
        .map(|l| l.strip_suffix('\r').unwrap_or(l))
        .collect()
}

/// The top-level names of a module (name to symbol index).
#[derive(Default)]
pub(super) struct Tops {
    pub(super) labels: HashMap<String, usize>,
    pub(super) fns: HashMap<String, usize>,
    pub(super) vars: HashMap<String, usize>,
    pub(super) identities: HashMap<String, usize>,
    pub(super) types: HashMap<String, usize>,
    pub(super) variants: HashMap<String, usize>,
    /// Type name and field name to symbol.
    pub(super) fields: HashMap<(String, String), usize>,
    pub(super) traits: HashMap<String, usize>,
    /// Trait name and method name to symbol.
    pub(super) methods: HashMap<(String, String), usize>,
    /// Type name (without type arguments) and name to the `fn` of an inherent `impl` called as `Type::name(…)`.
    pub(super) assoc_fns: HashMap<(String, String), usize>,
}

/// A method as one line (`fn name(self, n: int) -> str`).
fn method_text(m: &MethodAst) -> String {
    let ret = m
        .ret
        .as_ref()
        .map(|t| format!(" -> {}", ty_text(t)))
        .unwrap_or_default();
    let mut ps = Vec::new();
    if m.has_self {
        ps.push(
            if m.self_mut.is_some() {
                "&mut self"
            } else {
                "self"
            }
            .to_string(),
        );
    }
    if !m.params.is_empty() {
        ps.push(params_text(&m.params));
    }
    format!("fn {}({}){ret}", m.name, ps.join(", "))
}

/// The name of an `impl` (`impl Describe for Item`).
pub(super) fn impl_name(d: &ImplDecl) -> String {
    format!(
        "impl{} {} for {}",
        crate::syntax::canon::type_params(&d.type_params),
        d.trait_name.strip_prefix("self::").unwrap_or(&d.trait_name),
        crate::syntax::canon::ty(&d.target)
    )
}

pub(super) fn chars(s: &str) -> u32 {
    s.chars().count() as u32
}

pub(super) fn span_of(pos: Pos, name: &str) -> Span {
    Span {
        line: pos.line,
        col: pos.col,
        len: chars(name),
    }
}

pub(super) fn ty_text(t: &TyName) -> String {
    if t.args.is_empty() {
        t.name.clone()
    } else {
        let args: Vec<String> = t.args.iter().map(ty_text).collect();
        format!("{}<{}>", t.name, args.join(", "))
    }
}

pub(super) fn params_text(params: &[Param]) -> String {
    params
        .iter()
        .map(|p| {
            let m = if p.mut_ref.is_some() { "&mut " } else { "" };
            format!("{}: {m}{}", p.name, ty_text(&p.ty))
        })
        .collect::<Vec<_>>()
        .join(", ")
}

pub(super) fn signature(keyword: &str, d: &LabelDecl) -> String {
    let ret = d
        .ret
        .as_ref()
        .map(|t| format!(" -> {}", ty_text(t)))
        .unwrap_or_default();
    let tps = crate::syntax::canon::type_params(&d.type_params);
    format!("{keyword} {}{tps}({}){ret}", d.name, params_text(&d.params))
}

/// The `#[deprecated]` of a declaration (`container` is the trait or `impl` of a member).
fn deprecation(
    ast: &Module,
    name: &str,
    container: Option<&str>,
) -> Option<crate::syntax::ast::Deprecation> {
    use crate::syntax::ast::AttrTarget;
    // `impl<T> Pool<T>` keeps its members under `Pool`
    let owner = container.map(|c| {
        let c = c.rsplit(' ').next().unwrap_or(c);
        c.split('<').next().unwrap_or(c)
    });
    ast.attrs
        .iter()
        .find(|a| match (&a.target, owner) {
            (AttrTarget::Item(n), None) => n == name,
            (AttrTarget::Member(o, n), Some(c)) => n == name && o == c,
            _ => false,
        })
        .and_then(|a| a.deprecated.clone())
}

/// Adds top-level declarations to the symbol table.
pub(super) fn declare(out: &mut Analysis, module: &str, ast: &Module, _lines: &[&str]) -> Tops {
    let mut tops = Tops::default();
    let add = |out: &mut Analysis,
               kind: SymbolKind,
               name: &str,
               pos: Pos,
               detail: String,
               container: Option<String>| {
        // A public declaration says `pub` in its description, as written (a label of a script DSL file is public without
        // it); tools do not offer private ones to other modules
        let private = container.is_none() && ast.privates.iter().any(|(n, _)| n == name);
        let scope = if container.is_none() {
            ast.scopes
                .iter()
                .find(|(n, _, _)| n == name)
                .map(|(_, s, _)| s)
        } else {
            None
        };
        let detail = if let Some(scope) = scope {
            format!("{} {detail}", scope.text())
        } else if container.is_none() && !private && kind != SymbolKind::Label {
            format!("pub {detail}")
        } else {
            detail
        };
        let visible_in = scope.map(|s| visible_area(module, s));
        let deprecated = deprecation(ast, name, container.as_deref());
        out.symbols.push(Symbol {
            kind,
            name: name.to_string(),
            module: module.to_string(),
            span: span_of(pos, name),
            detail,
            container,
            private,
            visible_in,
            deprecated,
        });
        out.symbols.len() - 1
    };
    for d in &ast.identities {
        let id = add(
            out,
            SymbolKind::Identity,
            &d.name,
            d.pos,
            format!("identity {} = \"{}\"", d.name, d.display),
            None,
        );
        tops.identities.insert(d.name.clone(), id);
    }
    for v in &ast.vars {
        let kw = if v.persistent {
            "persistent var"
        } else {
            "var"
        };
        let id = add(
            out,
            SymbolKind::Var,
            &v.name,
            v.pos,
            format!("{kw} {}: {}", v.name, ty_text(&v.ty)),
            None,
        );
        tops.vars.insert(v.name.clone(), id);
    }
    for c in &ast.consts {
        let detail = match &c.ty {
            Some(t) => format!("const {}: {}", c.name, ty_text(t)),
            None => format!("const {}", c.name),
        };
        let id = add(out, SymbolKind::Var, &c.name, c.pos, detail, None);
        tops.vars.insert(c.name.clone(), id);
    }
    for t in &ast.types {
        match &t.kind {
            TypeDeclKind::Struct(fields) => {
                let id = add(
                    out,
                    SymbolKind::Struct,
                    &t.name,
                    t.pos,
                    format!(
                        "struct {}{}",
                        t.name,
                        crate::syntax::canon::type_params(&t.type_params)
                    ),
                    None,
                );
                tops.types.insert(t.name.clone(), id);
                for (fname, fpos, fty) in fields {
                    let private = t.private_fields.iter().any(|(n, _)| n == fname);
                    let scope = t
                        .field_scopes
                        .iter()
                        .find(|(n, _, _)| n == fname)
                        .map(|(_, s, _)| s);
                    let vis = match scope {
                        Some(scope) => format!("{} ", scope.text()),
                        None if private => String::new(),
                        None => "pub ".to_string(),
                    };
                    let fid = add(
                        out,
                        SymbolKind::Field,
                        fname,
                        *fpos,
                        format!("{vis}{fname}: {}", ty_text(fty)),
                        Some(t.name.clone()),
                    );
                    out.symbols[fid].private = private;
                    out.symbols[fid].visible_in = scope.map(|s| visible_area(module, s));
                    tops.fields.insert((t.name.clone(), fname.clone()), fid);
                }
            }
            TypeDeclKind::Enum(variants) => {
                let id = add(
                    out,
                    SymbolKind::Enum,
                    &t.name,
                    t.pos,
                    format!(
                        "enum {}{}",
                        t.name,
                        crate::syntax::canon::type_params(&t.type_params)
                    ),
                    None,
                );
                tops.types.insert(t.name.clone(), id);
                for v in variants {
                    let args: Vec<String> = v.args.iter().map(ty_text).collect();
                    let detail = if args.is_empty() {
                        format!("{}::{}", t.name, v.name)
                    } else {
                        format!("{}::{}({})", t.name, v.name, args.join(", "))
                    };
                    let vid = add(
                        out,
                        SymbolKind::Variant,
                        &v.name,
                        v.pos,
                        detail,
                        Some(t.name.clone()),
                    );
                    tops.variants.insert(v.name.clone(), vid);
                }
            }
        }
    }
    for t in &ast.traits {
        let id = add(
            out,
            SymbolKind::Trait,
            &t.name,
            t.pos,
            format!("trait {}", t.name),
            None,
        );
        tops.traits.insert(t.name.clone(), id);
        for m in &t.methods {
            let mid = add(
                out,
                SymbolKind::Method,
                &m.name,
                m.pos,
                method_text(m),
                Some(t.name.clone()),
            );
            tops.methods.insert((t.name.clone(), m.name.clone()), mid);
        }
    }
    for d in &ast.impls {
        let name = impl_name(d);
        // A delegating `impl` says where it passes the methods on (`impl Describe for W by self.inner`)
        let detail = match &d.by {
            Some((field, _)) => format!("{name} by self.{field}"),
            None => name.clone(),
        };
        out.symbols.push(Symbol {
            kind: SymbolKind::Impl,
            name: name.clone(),
            module: module.to_string(),
            span: span_of(d.pos, "impl"),
            detail,
            container: None,
            private: false,
            visible_in: None,
            deprecated: None,
        });
        for m in &d.methods {
            add(
                out,
                SymbolKind::Method,
                &m.name,
                m.pos,
                method_text(m),
                Some(name.clone()),
            );
        }
    }
    for d in &ast.inherent_impls {
        let name = format!(
            "impl{} {}",
            crate::syntax::canon::type_params(&d.type_params),
            crate::syntax::canon::ty(&d.target)
        );
        out.symbols.push(Symbol {
            kind: SymbolKind::Impl,
            name: name.clone(),
            module: module.to_string(),
            span: span_of(d.pos, "impl"),
            detail: name.clone(),
            container: None,
            private: false,
            visible_in: None,
            deprecated: None,
        });
        for f in &d.fns {
            let mut body = ast.fns[f.body].clone();
            body.name = f.name.clone();
            let (kind, detail) = if f.has_self {
                let m = crate::syntax::ast::MethodAst {
                    name: f.name.clone(),
                    pos: f.pos,
                    has_self: true,
                    type_params: body.type_params.clone(),
                    self_mut: body.params[0].mut_ref,
                    self_mutable: body.params[0].mutable,
                    params: body.params[1..].to_vec(),
                    ret: body.ret.clone(),
                    body: None,
                    is_const: false,
                };
                (SymbolKind::Method, method_text(&m))
            } else {
                (SymbolKind::Fn, signature("fn", &body))
            };
            let detail = match (&f.scope, f.private) {
                (Some(scope), _) => format!("{} {detail}", scope.text()),
                (None, Some(_)) => detail,
                (None, None) => format!("pub {detail}"),
            };
            let id = add(out, kind, &f.name, f.pos, detail, Some(name.clone()));
            out.symbols[id].private = f.private.is_some();
            out.symbols[id].visible_in = f.scope.as_ref().map(|s| visible_area(module, s));
            if kind == SymbolKind::Fn {
                let target = crate::syntax::canon::ty(&d.target);
                let base = target.split('<').next().unwrap_or_default().to_string();
                tops.assoc_fns.insert((base, f.name.clone()), id);
            }
        }
    }
    for l in &ast.labels {
        let id = add(
            out,
            SymbolKind::Label,
            &l.name,
            l.pos,
            signature("label", l),
            None,
        );
        tops.labels.insert(l.name.clone(), id);
    }
    // The bodies of methods are `fn`s with names that are not identifiers (their symbols are the methods)
    for f in ast.fns.iter().filter(|f| !f.name.contains('.')) {
        let id = add(
            out,
            SymbolKind::Fn,
            &f.name,
            f.pos,
            signature("fn", f),
            None,
        );
        tops.fns.insert(f.name.clone(), id);
    }
    tops
}

/// The module path inside which a declaration of `module` written with `pub(…)` can be used (`""` for the whole
/// program: `pub(crate)`, and `pub(super)` of a top-level module).
fn visible_area(module: &str, scope: &VisScope) -> String {
    let parent = |m: &str| {
        m.rsplit_once("::")
            .map_or(String::new(), |(p, _)| p.to_string())
    };
    match scope {
        VisScope::Crate => String::new(),
        VisScope::SelfModule => module.to_string(),
        VisScope::Super => parent(module),
        VisScope::In(path) => {
            let mut area = String::new();
            for (i, seg) in path.iter().enumerate() {
                match seg.as_str() {
                    "crate" if i == 0 => area.clear(),
                    "self" if i == 0 => area = module.to_string(),
                    "super" => area = parent(if i == 0 { module } else { &area }),
                    _ if area.is_empty() => area = seg.clone(),
                    _ => area = format!("{area}::{seg}"),
                }
            }
            area
        }
    }
}
