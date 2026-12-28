//! Open/Closed (OCP) + Strategy layer for porting native macOS, iOS, Android,
//! and Windows system apps to Astra UI.
//!
//! - [`strategy`]: Open [`PlatformStrategy`] trait + built-in `MacOsStrategy`, `IOsStrategy`, `AndroidStrategy`, `WindowsStrategy`.
//! - [`symbols`]: Open [`SymbolResolver`] trait + [`CrossOsSymbolMap`] normalizing SF Symbols, Material Symbols, and Segoe Fluent Icons.
//! - [`adapters`]: [`PortingKit`], [`SystemPattern`] (`SettingsSection`, `MasterDetail`, `Dialog`), and open [`ForeignNodeAdapter`] registry.

pub mod adapters;
pub mod strategy;
pub mod symbols;

pub use adapters::{ForeignNode, ForeignNodeAdapter, PortingKit, SettingRow, SystemPattern};
pub use strategy::{
    builtin_strategy, AndroidStrategy, DialogButtonOrder, IOsStrategy, MacOsStrategy,
    NavChromeStyle, PlatformFamily, PlatformKeymap, PlatformMetrics, PlatformStrategy,
    ShortcutBinding, WindowsStrategy,
};
pub use symbols::{CrossOsSymbolMap, SymbolResolver};
