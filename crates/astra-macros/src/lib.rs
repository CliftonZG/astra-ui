//! Procedural macros for Astra UI (`#[component]`).

use proc_macro::TokenStream;

/// Marks a Rust function as an Astra UI component.
///
/// With `hot-reload`, a component registers its file when first rendered under
/// a `HotReload` guard. Use `#[component(live = pane.host.live)]` for explicit
/// per-host source management instead.
///
/// # Example
///
/// ```ignore
/// use astra::prelude::*;
///
/// #[component]
/// fn Counter() -> impl View {
///     VStack::new(16.0).push(Text::new("Hello Astra"))
/// }
/// ```
#[proc_macro_attribute]
pub fn component(_attr: TokenStream, item: TokenStream) -> TokenStream {
    #[cfg(feature = "hot-reload")]
    {
        use quote::ToTokens;
        let mut function = syn::parse_macro_input!(item as syn::ItemFn);
        let receiver = if _attr.is_empty() {
            let Some(path) = proc_macro::Span::call_site().local_file() else {
                return function.into_token_stream().into();
            };
            let Ok(path) = path.canonicalize() else {
                return function.into_token_stream().into();
            };
            let path = path.to_string_lossy();
            let name = function.sig.ident.to_string();
            syn::parse_quote!(::astra::devtools::HotReload::component_named(#path, include_str!(#path), #name))
        } else {
            let args = syn::parse_macro_input!(_attr as syn::MetaNameValue);
            if !args.path.is_ident("live") {
                return syn::Error::new_spanned(args.path, "expected live = ...")
                    .into_compile_error()
                    .into();
            }
            args.value
        };
        if let Err(error) = astra_devtools::instrument_component(&mut function, &receiver) {
            return error.into_compile_error().into();
        }
        function.into_token_stream().into()
    }
    #[cfg(not(feature = "hot-reload"))]
    item
}
