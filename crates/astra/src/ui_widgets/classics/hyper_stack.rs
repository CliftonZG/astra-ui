//! HyperCard-inspired **Stacks, Cards & Shared Backgrounds**.
//!
//! A [`HyperStack`] models an interactive lesson, guided lab, diagnostic wizard, or
//! multi-screen prototype as a deck of named [`CardSpec`]s sharing persistent
//! [`BackgroundSpec`] layers (chrome, persistent fields, navigation bar) with
//! single-call navigation (`go`, `go_next`, `go_prev`, `go_back`, `follow_link`).

use crate::ui::{button, container, divider, hstack, text, vstack};
use astra_style_layout::ThemeTokens;
use astra_widgets::{ButtonStyle, VStack, ViewExt};
use std::collections::BTreeMap;

/// Shared background layer inherited by any card referencing its `id`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BackgroundSpec {
    pub id: String,
    pub header: String,
    pub footer: String,
    /// Persistent key-value fields visible across all cards using this background.
    pub shared_fields: BTreeMap<String, String>,
}

impl BackgroundSpec {
    #[must_use]
    pub fn new(id: impl Into<String>, header: impl Into<String>, footer: impl Into<String>) -> Self {
        Self {
            id: id.into(),
            header: header.into(),
            footer: footer.into(),
            shared_fields: BTreeMap::new(),
        }
    }

    #[must_use]
    pub fn with_field(mut self, key: impl Into<String>, value: impl Into<String>) -> Self {
        self.shared_fields.insert(key.into(), value.into());
        self
    }
}

/// One card inside a [`HyperStack`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CardSpec {
    pub id: String,
    pub title: String,
    pub body: String,
    pub background: Option<String>,
    /// Card-local fields (override matching keys on the card's background).
    pub fields: BTreeMap<String, String>,
    /// Named navigation links (`button_label -> target_card_id`).
    pub links: BTreeMap<String, String>,
}

impl CardSpec {
    #[must_use]
    pub fn new(id: impl Into<String>, title: impl Into<String>, body: impl Into<String>) -> Self {
        Self {
            id: id.into(),
            title: title.into(),
            body: body.into(),
            background: None,
            fields: BTreeMap::new(),
            links: BTreeMap::new(),
        }
    }

    #[must_use]
    pub fn with_background(mut self, bg_id: impl Into<String>) -> Self {
        self.background = Some(bg_id.into());
        self
    }

    #[must_use]
    pub fn with_field(mut self, key: impl Into<String>, value: impl Into<String>) -> Self {
        self.fields.insert(key.into(), value.into());
        self
    }

    #[must_use]
    pub fn with_link(mut self, label: impl Into<String>, target_card_id: impl Into<String>) -> Self {
        self.links.insert(label.into(), target_card_id.into());
        self
    }
}

/// Interactive HyperCard stack with shared backgrounds and back/forward history.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct HyperStack {
    pub title: String,
    pub backgrounds: BTreeMap<String, BackgroundSpec>,
    pub cards: Vec<CardSpec>,
    current: usize,
    back_history: Vec<usize>,
    forward_history: Vec<usize>,
}

impl HyperStack {
    #[must_use]
    pub fn new(title: impl Into<String>) -> Self {
        Self {
            title: title.into(),
            ..Self::default()
        }
    }

    #[must_use]
    pub fn with_background(mut self, bg: BackgroundSpec) -> Self {
        self.backgrounds.insert(bg.id.clone(), bg);
        self
    }

    #[must_use]
    pub fn with_card(mut self, card: CardSpec) -> Self {
        self.cards.push(card);
        self
    }

    #[must_use]
    pub fn current_index(&self) -> usize {
        self.current
    }

    #[must_use]
    pub fn current_card(&self) -> Option<&CardSpec> {
        self.cards.get(self.current)
    }

    #[must_use]
    pub fn current_background(&self) -> Option<&BackgroundSpec> {
        let bg_id = self.current_card()?.background.as_deref()?;
        self.backgrounds.get(bg_id)
    }

    /// Resolves a field value on the active card, falling back to its shared background.
    #[must_use]
    pub fn field(&self, key: &str) -> Option<&str> {
        let card = self.current_card()?;
        if let Some(val) = card.fields.get(key) {
            return Some(val.as_str());
        }
        self.current_background()?
            .shared_fields
            .get(key)
            .map(String::as_str)
    }

    /// Navigates to the card with `card_id`, pushing the previous card onto back history.
    pub fn go(&mut self, card_id: &str) -> bool {
        let Some(idx) = self.cards.iter().position(|c| c.id == card_id) else {
            return false;
        };
        if idx != self.current {
            self.back_history.push(self.current);
            self.forward_history.clear();
            self.current = idx;
        }
        true
    }

    /// Follows a named link on the active card.
    pub fn follow_link(&mut self, link_label: &str) -> bool {
        let Some(target) = self
            .current_card()
            .and_then(|c| c.links.get(link_label))
            .cloned()
        else {
            return false;
        };
        self.go(&target)
    }

    /// Advances to the next card in deck order.
    pub fn go_next(&mut self) -> bool {
        if self.current + 1 < self.cards.len() {
            self.back_history.push(self.current);
            self.forward_history.clear();
            self.current += 1;
            true
        } else {
            false
        }
    }

    /// Moves to the previous card in deck order.
    pub fn go_prev(&mut self) -> bool {
        if self.current > 0 {
            self.back_history.push(self.current);
            self.forward_history.clear();
            self.current -= 1;
            true
        } else {
            false
        }
    }

    /// Navigates back along visit history.
    pub fn go_back(&mut self) -> bool {
        if let Some(prev) = self.back_history.pop() {
            self.forward_history.push(self.current);
            self.current = prev;
            true
        } else {
            false
        }
    }

    /// Navigates forward along visit history.
    pub fn go_forward(&mut self) -> bool {
        if let Some(next) = self.forward_history.pop() {
            self.back_history.push(self.current);
            self.current = next;
            true
        } else {
            false
        }
    }

    #[must_use]
    pub fn can_go_back(&self) -> bool {
        !self.back_history.is_empty()
    }

    #[must_use]
    pub fn can_go_forward(&self) -> bool {
        !self.forward_history.is_empty()
    }
}

/// Renders the active card of a [`HyperStack`] together with its shared [`BackgroundSpec`]
/// chrome, inherited fields, card links, and prev/next navigation bar.
#[must_use]
pub fn render_hyper_stack(
    stack: &HyperStack,
    theme: &ThemeTokens,
    on_go: impl Fn(String) + Clone + 'static,
) -> VStack {
    let mut root = vstack(10.0);

    if let Some(bg) = stack.current_background() {
        root = root.push(
            container(text(bg.header.clone()).font_size(12.0))
                .background(theme.surface)
                .rounded(6.0)
                .pad(8.0),
        );
    }

    if let Some(card) = stack.current_card() {
        root = root
            .push(text(card.title.clone()).font_size(20.0))
            .push(text(card.body.clone()).font_size(14.0));

        // Merged background + card fields
        let mut merged = BTreeMap::new();
        if let Some(bg) = stack.current_background() {
            for (k, v) in &bg.shared_fields {
                merged.insert(k.clone(), v.clone());
            }
        }
        for (k, v) in &card.fields {
            merged.insert(k.clone(), v.clone());
        }
        for (k, v) in merged {
            root = root.push(text(format!("{k}: {v}")).font_size(12.0));
        }

        if !card.links.is_empty() {
            let mut link_row = hstack(8.0);
            for (label, target) in &card.links {
                let cb = on_go.clone();
                let tgt = target.clone();
                link_row = link_row.push(
                    button(label.clone())
                        .style(ButtonStyle::Primary)
                        .on_click(move || cb(tgt.clone())),
                );
            }
            root = root.push(link_row);
        }
    }

    root = root.push(divider());
    let mut nav_bar = hstack(8.0);
    nav_bar = nav_bar.push(
        text(format!(
            "{} — Card {}/{}",
            stack.title,
            stack.current_index().saturating_add(1).min(stack.cards.len()),
            stack.cards.len()
        ))
        .font_size(12.0),
    );
    if let Some(bg) = stack.current_background() {
        nav_bar = nav_bar.push(text(bg.footer.clone()).font_size(11.0));
    }
    root.push(nav_bar)
}

#[cfg(test)]
mod tests {
    use super::*;
    use astra_widgets::View;

    #[test]
    fn hyper_stack_inherits_background_fields_and_tracks_history() {
        let mut stack = HyperStack::new("Physics Lab")
            .with_background(
                BackgroundSpec::new("lab", "Module 1: Optics", "Press Next to continue")
                    .with_field("unit", "nm")
                    .with_field("author", "Lab Team"),
            )
            .with_card(
                CardSpec::new("intro", "Snell's Law", "Light bends across media.")
                    .with_background("lab")
                    .with_link("Try Prism", "prism"),
            )
            .with_card(
                CardSpec::new("prism", "Dispersion", "Refractive index depends on wavelength.")
                    .with_background("lab")
                    .with_field("unit", "THz"),
            );

        assert_eq!(stack.field("unit"), Some("nm"));
        assert_eq!(stack.field("author"), Some("Lab Team"));
        assert!(stack.follow_link("Try Prism"));
        assert_eq!(stack.current_card().unwrap().id, "prism");
        assert_eq!(stack.field("unit"), Some("THz")); // card override
        assert_eq!(stack.field("author"), Some("Lab Team")); // still inherited

        assert!(stack.go_back());
        assert_eq!(stack.current_card().unwrap().id, "intro");
        assert!(stack.go_forward());
        assert_eq!(stack.current_card().unwrap().id, "prism");
    }

    #[test]
    fn render_hyper_stack_builds_valid_view_tree() {
        let stack = HyperStack::new("Demo")
            .with_card(CardSpec::new("c1", "Card 1", "Body").with_link("Next", "c1"));
        let view = render_hyper_stack(&stack, &ThemeTokens::dark(), |_| {});
        let mut next_id = 1_u64;
        let node = view.into_node(&mut next_id);
        assert!(!node.children.is_empty());
    }
}
