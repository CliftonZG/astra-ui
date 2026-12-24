/// Per-file edits for `#[component(live = pane.live)]`. Ordinary builds use
/// the original Rust expressions and this type occupies no space.
#[derive(Default, Debug, PartialEq)]
pub struct LiveValues {
    #[cfg(feature = "hot-reload")]
    components: std::collections::BTreeMap<String, ComponentSlots>,
}

#[cfg(feature = "hot-reload")]
#[derive(Debug, PartialEq)]
enum Value {
    Number(f32),
    Text(String),
    Flag(bool),
}

/// Literal positions are local to one compiled function, never localization keys.
#[cfg(feature = "hot-reload")]
#[doc(hidden)]
#[derive(Default, Debug, PartialEq)]
pub struct ComponentSlots(Vec<Value>);

#[cfg(feature = "hot-reload")]
#[doc(hidden)]
impl LiveValues {
    pub(crate) fn changed_components(&self, next: &Self) -> Vec<String> {
        self.components
            .keys()
            .chain(next.components.keys())
            .filter(|name| self.components.get(*name) != next.components.get(*name))
            .cloned()
            .collect::<std::collections::BTreeSet<_>>()
            .into_iter()
            .collect()
    }

    // Resolve the component once, before building any rows.
    pub fn slots(&self, component: &str) -> &ComponentSlots {
        static EMPTY: ComponentSlots = ComponentSlots(Vec::new());
        self.components.get(component).unwrap_or(&EMPTY)
    }
}

#[cfg(feature = "hot-reload")]
impl ComponentSlots {
    pub fn number(&self, index: usize, default: f32) -> f32 {
        match self.0.get(index) {
            Some(Value::Number(value)) => *value,
            _ => default,
        }
    }

    pub fn text<'a>(&'a self, index: usize, default: &'a str) -> &'a str {
        match self.0.get(index) {
            Some(Value::Text(value)) => value,
            _ => default,
        }
    }

    pub fn flag(&self, index: usize, default: bool) -> bool {
        match self.0.get(index) {
            Some(Value::Flag(value)) => *value,
            _ => default,
        }
    }
}

#[cfg(feature = "hot-reload")]
pub mod source;
