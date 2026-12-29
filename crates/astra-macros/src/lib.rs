//! Procedural macros for Astra UI (`#[component]`, `obf_str!`).

mod obf;

use proc_macro::{TokenStream, TokenTree};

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

/// Masks a string literal at compile time so the plaintext does not appear in `.rodata` / `strings(1)`.
///
/// Accepts either `obf_str!("secret")` (derives an 8-byte key per call site) or
/// `obf_str!("secret", "custom-key")`. Evaluates to a decoded `String` at runtime using
/// `std::hint::black_box` to discourage constant-folding the plaintext back into the binary.
///
/// Note: this is a safe-Rust reverse-engineering deterrent, not cryptographic protection.
/// Do not embed master API keys or private signing keys solely in client binaries.
///
/// # Example
///
/// ```
/// use astra_macros::obf_str;
///
/// let endpoint = obf_str!("https://api.example.com/status");
/// assert_eq!(endpoint, "https://api.example.com/status");
/// ```
#[proc_macro]
pub fn obf_str(input: TokenStream) -> TokenStream {
    let tokens: Vec<TokenTree> = input.into_iter().collect();
    if tokens.is_empty() {
        return compile_err("obf_str! requires a string literal");
    }
    let plain_bytes = match obf::parse_string_literal(&tokens[0].to_string()) {
        Ok(b) => b,
        Err(msg) => return compile_err(&format!("obf_str!: {msg}")),
    };
    let key_bytes: Vec<u8> = match tokens.len() {
        1 => obf::derive_key(&plain_bytes, &format!("{:?}", proc_macro::Span::call_site())).to_vec(),
        3 => {
            let is_comma = matches!(&tokens[1], TokenTree::Punct(p) if p.as_char() == ',');
            if !is_comma {
                return compile_err("obf_str!: expected comma between literal and key");
            }
            match obf::parse_string_literal(&tokens[2].to_string()) {
                Ok(k) if !k.is_empty() => k,
                Ok(_) => return compile_err("obf_str!: key must not be empty"),
                Err(msg) => return compile_err(&format!("obf_str! key: {msg}")),
            }
        }
        _ => return compile_err("obf_str!: expected obf_str!(\"text\") or obf_str!(\"text\", \"key\")"),
    };

    let masked = obf::mask_bytes(&plain_bytes, &key_bytes);
    let masked_len = masked.len();
    let masked_lit = obf::format_byte_array(&masked);
    let key_lit = obf::format_byte_array(&key_bytes);
    let expanded = format!(
        "{{ \
            let __masked: [u8; {masked_len}] = ::std::hint::black_box({masked_lit}); \
            let __key = ::std::hint::black_box({key_lit}); \
            let mut __out = ::std::vec::Vec::with_capacity(__masked.len()); \
            let mut __i = 0usize; \
            while __i < __masked.len() {{ \
                __out.push(__masked[__i] ^ __key[__i % __key.len()] ^ ((__i.wrapping_mul(37)) as u8)); \
                __i += 1; \
            }} \
            ::std::string::String::from_utf8(__out).expect(\"valid UTF-8 from obf_str!\") \
        }}"
    );
    expanded.parse().expect("valid generated token stream")
}

fn compile_err(msg: &str) -> TokenStream {
    let escaped = msg.replace('\\', "\\\\").replace('"', "\\\"");
    format!("::core::compile_error!(\"{escaped}\")")
        .parse()
        .expect("valid compile_error")
}
