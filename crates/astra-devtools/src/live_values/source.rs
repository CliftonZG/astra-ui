use super::{ComponentSlots, LiveValues, Value};
use crate::{LiveFile, ReloadIssue, ReloadLocation};
use quote::ToTokens;
use syn::visit_mut::{self, VisitMut};
use syn::{parse_quote, Expr, Item, ItemFn, Lit};

type ParseResult = Result<LiveValues, (ReloadIssue, Option<ReloadLocation>)>;

impl LiveValues {
    /// Compare a Rust file with its `include_str!` snapshot. Only literal changes
    /// in top-level `#[component]` functions can be applied in place.
    pub fn watch(
        path: impl Into<std::path::PathBuf>,
        compiled: &str,
        wake: impl Fn() + Send + 'static,
    ) -> Result<LiveFile<Self>, String> {
        let parse = source_parser(compiled);
        LiveFile::watch(
            path,
            move |source| parse(source).map_err(|(issue, _)| issue),
            wake,
        )
        .map_err(|error| error.to_string())
    }
}

/// Parsing stays on the watcher thread, including the compiled baseline.
pub(crate) fn source_parser(compiled: &str) -> impl Fn(&str) -> ParseResult + Send + 'static {
    let compiled = compiled.to_owned();
    let baseline = std::cell::OnceCell::new();
    move |source| {
        if source == compiled {
            return Ok(LiveValues::default());
        }
        baseline
            .get_or_init(|| Source::parse(&compiled))
            .as_ref()
            .map_err(Clone::clone)?
            .changes(source, &compiled)
    }
}

struct Source {
    structure: String,
    items: Vec<(Option<String>, String)>,
    literals: LiveValues,
}

fn syn_error_location(error: &syn::Error) -> Option<ReloadLocation> {
    let start = error.span().start();
    (start.line > 0).then_some(ReloadLocation {
        line: start.line,
        column: Some(start.column + 1),
        symbol: None,
    })
}

fn item_label(item: &Item) -> Option<String> {
    match item {
        Item::Fn(item) => Some(format!("fn {}", item.sig.ident)),
        Item::Struct(item) => Some(format!("struct {}", item.ident)),
        Item::Enum(item) => Some(format!("enum {}", item.ident)),
        Item::Trait(item) => Some(format!("trait {}", item.ident)),
        Item::Const(item) => Some(format!("const {}", item.ident)),
        Item::Static(item) => Some(format!("static {}", item.ident)),
        Item::Type(item) => Some(format!("type {}", item.ident)),
        Item::Mod(item) => Some(format!("mod {}", item.ident)),
        Item::Impl(item) => Some(format!("impl {}", item.self_ty.to_token_stream())),
        _ => None,
    }
}

fn find_item_line(source: &str, symbol: &str) -> Option<usize> {
    let (keyword, name) = symbol.split_once(' ')?;
    let needle = format!("{keyword} {name}");
    source.lines().enumerate().find_map(|(idx, line)| {
        let trimmed = line.trim_start();
        let after = trimmed.find(&needle).map(|pos| pos + needle.len())?;
        let boundary = trimmed[after..].chars().next();
        let is_word_boundary = boundary.is_none_or(|ch| !ch.is_alphanumeric() && ch != '_');
        let prefix = trimmed[..trimmed.find(&needle)?].trim();
        let valid_prefix = prefix.is_empty()
            || prefix.split_whitespace().all(|tok| {
                tok == "pub"
                    || tok.starts_with("pub(")
                    || tok == "async"
                    || tok == "const"
                    || tok == "unsafe"
            });
        (valid_prefix && is_word_boundary).then_some(idx + 1)
    })
}

fn structure_location(
    before: &[(Option<String>, String)],
    after: &[(Option<String>, String)],
    compiled_source: &str,
    edited_source: &str,
) -> Option<ReloadLocation> {
    let common = before.len().min(after.len());
    for index in 0..common {
        if before[index].1 != after[index].1 {
            let symbol = after[index].0.clone().or_else(|| before[index].0.clone());
            let line = symbol
                .as_deref()
                .and_then(|sym| find_item_line(edited_source, sym))
                .or_else(|| {
                    symbol
                        .as_deref()
                        .and_then(|sym| find_item_line(compiled_source, sym))
                })
                .unwrap_or(1);
            return Some(ReloadLocation {
                line,
                column: None,
                symbol,
            });
        }
    }
    let (symbol, search_source) = if after.len() > before.len() {
        (after[common].0.clone(), edited_source)
    } else if before.len() > after.len() {
        (before[common].0.clone(), compiled_source)
    } else {
        return None;
    };
    let line = symbol
        .as_deref()
        .and_then(|sym| find_item_line(search_source, sym))?;
    Some(ReloadLocation {
        line,
        column: None,
        symbol,
    })
}

impl Source {
    fn parse(source: &str) -> Result<Self, (ReloadIssue, Option<ReloadLocation>)> {
        let mut file = syn::parse_file(source).map_err(|error| {
            (
                ReloadIssue::InvalidSource(error.to_string()),
                syn_error_location(&error),
            )
        })?;
        let mut literals = LiveValues::default();
        for item in &mut file.items {
            let syn::Item::Fn(function) = item else {
                continue;
            };
            let enabled = function.attrs.iter().any(|attr| {
                attr.path()
                    .segments
                    .last()
                    .is_some_and(|s| s.ident == "component")
                    && (matches!(attr.meta, syn::Meta::Path(_))
                        || attr
                            .parse_args::<syn::MetaNameValue>()
                            .is_ok_and(|arg| arg.path.is_ident("live")))
            });
            if enabled {
                let name = function.sig.ident.to_string();
                let slots = Slots::visit(function, false).map_err(|error| {
                    (
                        ReloadIssue::InvalidSource(error.to_string()),
                        syn_error_location(&error),
                    )
                })?;
                if literals.components.insert(name.clone(), slots).is_some() {
                    let line = find_item_line(source, &format!("fn {name}")).unwrap_or(1);
                    return Err((
                        ReloadIssue::InvalidSource(format!("duplicate component name: {name}")),
                        Some(ReloadLocation {
                            line,
                            column: None,
                            symbol: Some(format!("fn {name}")),
                        }),
                    ));
                }
            }
        }
        let items = file
            .items
            .iter()
            .map(|item| (item_label(item), item.to_token_stream().to_string()))
            .collect();
        Ok(Self {
            structure: file.into_token_stream().to_string(),
            items,
            literals,
        })
    }

    fn changes(&self, source: &str, compiled_source: &str) -> ParseResult {
        let mut next = Self::parse(source)?;
        if self.structure != next.structure {
            let location = structure_location(&self.items, &next.items, compiled_source, source);
            return Err((ReloadIssue::RebuildRequired, location));
        }
        next.literals
            .components
            .retain(|name, slots| self.literals.components.get(name) != Some(slots));
        Ok(next.literals)
    }
}

/// Macro expansion and the source watcher must assign exactly the same slots.
pub fn instrument_component(function: &mut ItemFn, receiver: &Expr) -> syn::Result<()> {
    let slots = Slots::visit(function, true)?;
    if !slots.0.is_empty() {
        let name = function.sig.ident.to_string();
        function.block.stmts.insert(
            0,
            parse_quote! {
                let __astra_live_slots = __astra_live_values.slots(#name);
            },
        );
    }
    function.block.stmts.insert(
        0,
        parse_quote! {
            let __astra_live_values = &(#receiver);
        },
    );
    Ok(())
}

struct Slots {
    instrument: bool,
    values: ComponentSlots,
    error: Option<syn::Error>,
}

impl Slots {
    fn visit(function: &mut ItemFn, instrument: bool) -> syn::Result<ComponentSlots> {
        let mut slots = Self {
            instrument,
            values: ComponentSlots::default(),
            error: None,
        };
        slots.visit_block_mut(&mut function.block);
        slots.error.map_or(Ok(slots.values), Err)
    }

    fn literal(&mut self, expr: &mut Expr) {
        let Expr::Lit(literal) = expr else { return };
        let (method, value, placeholder): (_, _, Expr) = match &literal.lit {
            Lit::Float(n) if matches!(n.suffix(), "" | "f32") => {
                let Ok(number) = n.base10_parse::<f32>() else {
                    return;
                };
                if !number.is_finite() {
                    self.error = Some(syn::Error::new_spanned(n, "expected a finite f32"));
                    return;
                }
                ("number", Value::Number(number), parse_quote!(0.0))
            }
            Lit::Bool(b) => ("flag", Value::Flag(b.value), parse_quote!(false)),
            Lit::Str(s) => ("text", Value::Text(s.value()), parse_quote!("")),
            _ => return,
        };
        let index = self.values.0.len();
        self.values.0.push(value);
        *expr = if self.instrument {
            let method = quote::format_ident!("{method}");
            parse_quote!(__astra_live_slots.#method(#index, #expr))
        } else {
            placeholder
        };
    }
}

impl VisitMut for Slots {
    fn visit_local_mut(&mut self, local: &mut syn::Local) {
        visit_mut::visit_local_mut(self, local);
        if matches!(local.pat, syn::Pat::Ident(_)) {
            if let Some(init) = &mut local.init {
                self.literal(&mut init.expr);
            }
        }
    }

    fn visit_expr_call_mut(&mut self, call: &mut syn::ExprCall) {
        visit_mut::visit_expr_call_mut(self, call);
        let Expr::Path(path) = &*call.func else {
            return;
        };
        let Some(name) = path.path.segments.last() else {
            return;
        };
        let index = match name.ident.to_string().as_str() {
            "hstack" | "vstack" | "text" | "dot" => 0,
            "icon" => 1,
            _ => return,
        };
        if let Some(arg) = call.args.get_mut(index) {
            self.literal(arg);
        }
    }

    fn visit_expr_method_call_mut(&mut self, call: &mut syn::ExprMethodCall) {
        visit_mut::visit_expr_method_call_mut(self, call);
        if matches!(
            call.method.to_string().as_str(),
            "size" | "rounded" | "padding" | "pad_xy" | "font_size" | "text_size"
        ) {
            for arg in &mut call.args {
                self.literal(arg);
            }
        }
    }

    // Nested items and const blocks cannot borrow the component's state.
    fn visit_item_mut(&mut self, _: &mut syn::Item) {}
    fn visit_expr_const_mut(&mut self, _: &mut syn::ExprConst) {}
}

#[test]
fn ordinary_edits_are_atomic_and_reversible() {
    let code = r#"#[component(live = pane.live)] fn view() {
        let show = true;
        hstack(2.0).push(text("One").rounded(3.0).on_click_id("open").key("record"));
    }"#;
    let baseline = Source::parse(code).unwrap();
    let edit = code
        .replace("2.0", "4.0")
        .replace("One", "Two")
        .replace("true", "false");
    let values = baseline.changes(&edit, code).unwrap();
    let slots = values.slots("view");
    assert!(!slots.flag(0, true));
    assert_eq!(slots.number(1, 2.), 4.);
    assert_eq!(slots.text(2, "One"), "Two");
    assert_eq!(slots.number(3, 0.), 3.);
    assert_eq!(slots.number(4, 7.), 7.);
    assert!(baseline
        .changes(&edit.replace("4.0", "4.0f64"), code)
        .is_err());
    assert!(baseline
        .changes(&edit.replace("open", "delete"), code)
        .is_err());
    assert!(baseline
        .changes(&edit.replace("record", "other-record"), code)
        .is_err());
    assert!(baseline
        .changes(&edit.replace("4.0", "1e99"), code)
        .is_err());
    assert_eq!(
        baseline
            .changes(&format!("// saved\n{code}"), code)
            .unwrap(),
        LiveValues::default()
    );
}
