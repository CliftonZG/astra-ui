//! Procedural macros for Astra UI (`#[component]`).

use proc_macro::TokenStream;

/// Marks a Rust function as an Astra UI component.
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
    item
}
