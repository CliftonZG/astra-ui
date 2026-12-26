//! Interactive pointer and keyboard state transitions for native declarative controls:
//! `SegmentedControl`, `TabRow`, `RadioGroup`, and `Chip`.
//!
//! Keeps [`crate::events`] and [`crate::AstraApp`] lean while ensuring every painted control
//! responds immediately to both clicks and roving keyboard navigation.

use crate::events::EventOutcome;
use crate::AstraApp;

impl AstraApp {
    /// Applies control-specific primary click selection/toggling on `node_id` at `(x, y)`.
    /// Returns the refined action identifier when the click updated control state.
    pub(crate) fn handle_control_pointer_click(
        &mut self,
        node_id: u64,
        x: f32,
        y: f32,
        base_action: Option<String>,
    ) -> Option<String> {
        let rect = self.layout.rect(node_id)?;
        let is_rtl = self.layout.effective_rtl(node_id);
        let node = self.nodes.get_mut(&node_id)?;
        if node.modifiers.enabled == Some(false) {
            return None;
        }
        match node.kind.as_str() {
            "SegmentedControl" => {
                let raw = node.label.as_deref().unwrap_or("");
                let (_, segments) = astra_widgets::SegmentedControl::decode_label(raw);
                if segments.is_empty() || rect.width <= 0.0 {
                    return base_action;
                }
                let inner_x = rect.x + 2.0;
                let inner_w = (rect.width - 4.0).max(1.0);
                let frac = ((x - inner_x) / inner_w).clamp(0.0, 0.9999);
                let logical_frac = if is_rtl { 1.0 - frac } else { frac };
                let idx = (logical_frac * segments.len() as f32) as usize;
                let idx = idx.min(segments.len() - 1);
                node.label = Some(format!("{idx}\x1f{}", segments.join("\x1f")).into());
                self.render.mark_paint_dirty(node_id);
                Some(indexed_action(base_action, "segmented", node_id, idx))
            }
            "TabRow" => {
                let raw = node.label.as_deref().unwrap_or("");
                let (_, tabs) = astra_widgets::TabRow::decode_label(raw);
                if tabs.is_empty() || rect.width <= 0.0 {
                    return base_action;
                }
                let frac = ((x - rect.x) / rect.width.max(1.0)).clamp(0.0, 0.9999);
                let logical_frac = if is_rtl { 1.0 - frac } else { frac };
                let idx = (logical_frac * tabs.len() as f32) as usize;
                let idx = idx.min(tabs.len() - 1);
                node.label = Some(format!("{idx}\x1f{}", tabs.join("\x1f")).into());
                self.render.mark_paint_dirty(node_id);
                Some(indexed_action(base_action, "tab", node_id, idx))
            }
            "RadioGroup" => {
                let raw = node.label.as_deref().unwrap_or("");
                let (_, options) = astra_widgets::RadioGroup::decode_label(raw);
                if options.is_empty() || rect.height <= 0.0 {
                    return base_action;
                }
                let frac = ((y - rect.y) / rect.height.max(1.0)).clamp(0.0, 0.9999);
                let idx = (frac * options.len() as f32) as usize;
                let idx = idx.min(options.len() - 1);
                node.label = Some(format!("{idx}\x1f{}", options.join("\x1f")).into());
                self.render.mark_paint_dirty(node_id);
                Some(indexed_action(base_action, "radio", node_id, idx))
            }
            "Chip" => {
                let next = !node.modifiers.selected.unwrap_or(false);
                node.modifiers.selected = Some(next);
                self.render.mark_paint_dirty(node_id);
                Some(base_action.unwrap_or_else(|| format!("chip:{node_id}")))
            }
            _ => base_action,
        }
    }

    /// Handles roving keyboard navigation (`Arrow*`, `Home`, `End`, `Enter`/`Space`) for
    /// focused native controls.
    pub(crate) fn handle_control_key_down(
        &mut self,
        node_id: u64,
        key: &str,
    ) -> Option<EventOutcome> {
        let is_rtl = self.layout.effective_rtl(node_id);
        let node = self.nodes.get_mut(&node_id)?;
        if node.modifiers.enabled == Some(false) {
            return None;
        }
        let base_action = node.modifiers.on_click.clone();
        match node.kind.as_str() {
            "SegmentedControl" => {
                let raw = node.label.as_deref().unwrap_or("");
                let (cur, segments) = astra_widgets::SegmentedControl::decode_label(raw);
                let next = step_horizontal_index(key, cur, segments.len(), is_rtl)?;
                node.label = Some(format!("{next}\x1f{}", segments.join("\x1f")).into());
                self.render.mark_paint_dirty(node_id);
                Some(EventOutcome {
                    action: Some(indexed_action(base_action, "segmented", node_id, next)),
                    needs_redraw: true,
                    handled: true,
                })
            }
            "TabRow" => {
                let raw = node.label.as_deref().unwrap_or("");
                let (cur, tabs) = astra_widgets::TabRow::decode_label(raw);
                let next = step_horizontal_index(key, cur, tabs.len(), is_rtl)?;
                node.label = Some(format!("{next}\x1f{}", tabs.join("\x1f")).into());
                self.render.mark_paint_dirty(node_id);
                Some(EventOutcome {
                    action: Some(indexed_action(base_action, "tab", node_id, next)),
                    needs_redraw: true,
                    handled: true,
                })
            }
            "RadioGroup" => {
                let raw = node.label.as_deref().unwrap_or("");
                let (cur_opt, options) = astra_widgets::RadioGroup::decode_label(raw);
                let cur = cur_opt.unwrap_or(0);
                let next = step_vertical_index(key, cur, options.len())?;
                node.label = Some(format!("{next}\x1f{}", options.join("\x1f")).into());
                self.render.mark_paint_dirty(node_id);
                Some(EventOutcome {
                    action: Some(indexed_action(base_action, "radio", node_id, next)),
                    needs_redraw: true,
                    handled: true,
                })
            }
            "Chip" if key.eq_ignore_ascii_case("Enter") || key == " " || key.eq_ignore_ascii_case("Space") => {
                let next = !node.modifiers.selected.unwrap_or(false);
                node.modifiers.selected = Some(next);
                self.render.mark_paint_dirty(node_id);
                Some(EventOutcome {
                    action: Some(base_action.unwrap_or_else(|| format!("chip:{node_id}"))),
                    needs_redraw: true,
                    handled: true,
                })
            }
            _ => None,
        }
    }
}

fn indexed_action(base: Option<String>, prefix: &str, node_id: u64, idx: usize) -> String {
    match base {
        Some(b) => format!("{b}:{idx}"),
        None => format!("{prefix}:{node_id}:{idx}"),
    }
}

fn step_horizontal_index(key: &str, cur: usize, len: usize, rtl: bool) -> Option<usize> {
    if len == 0 {
        return None;
    }
    match key {
        "ArrowRight" => Some(if rtl {
            (cur + len - 1) % len
        } else {
            (cur + 1) % len
        }),
        "ArrowLeft" => Some(if rtl {
            (cur + 1) % len
        } else {
            (cur + len - 1) % len
        }),
        "Home" => Some(0),
        "End" => Some(len - 1),
        _ => None,
    }
}

fn step_vertical_index(key: &str, cur: usize, len: usize) -> Option<usize> {
    if len == 0 {
        return None;
    }
    match key {
        "ArrowDown" => Some((cur + 1) % len),
        "ArrowUp" => Some((cur + len - 1) % len),
        "Home" => Some(0),
        "End" => Some(len - 1),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::events::{KeyMods, UiEvent};
    use crate::{Constraints, StyleSheet, ThemeTokens};
    use crate::ui_widgets::extra_ui::filter_chip;
    use astra_widgets::{RadioGroup, SegmentedControl, TabItem, TabRow, VStack, View};

    #[test]
    fn segmented_radio_tab_and_chip_respond_to_clicks_and_keyboard() {
        let mut app = AstraApp::new(ThemeTokens::dark(), StyleSheet::default());
        let mut next_id = 1;
        let tree = VStack::new(8.0)
            .push(SegmentedControl::new(
                vec!["Day".into(), "Week".into(), "Month".into()],
                0,
            ))
            .push(RadioGroup::new(
                vec!["Alpha".into(), "Beta".into(), "Gamma".into()],
                Some(0),
            ))
            .push(TabRow::new(
                vec![TabItem::new("a", "Overview"), TabItem::new("b", "Logs")],
                0,
            ))
            .push(filter_chip("Active", false));
        app.mount_view_node(
            tree.into_node(&mut next_id),
            Constraints {
                max_width: 400.0,
                max_height: 400.0,
            },
        );

        let ids: Vec<(u64, String)> = app
            .nodes
            .iter()
            .map(|(id, n)| (*id, n.kind.to_string()))
            .collect();
        let find = |kind: &str| ids.iter().find(|(_, k)| k == kind).unwrap().0;

        let seg_id = find("SegmentedControl");
        let seg_r = app.layout.rect(seg_id).unwrap();
        // Click rightmost segment ("Month", index 2)
        let out = app.dispatch_event(UiEvent::PointerDown {
            x: seg_r.x + seg_r.width * 0.85,
            y: seg_r.y + seg_r.height * 0.5,
        });
        assert_eq!(out.action.as_deref(), Some(format!("segmented:{seg_id}:2").as_str()));
        let (sel, _) = SegmentedControl::decode_label(app.nodes.get(&seg_id).unwrap().label.as_deref().unwrap());
        assert_eq!(sel, 2);
        // ArrowRight wraps from 2 -> 0
        let kout = app.dispatch_event(UiEvent::KeyDown {
            key: "ArrowRight".into(),
            mods: KeyMods::default(),
        });
        assert_eq!(kout.action.as_deref(), Some(format!("segmented:{seg_id}:0").as_str()));

        let radio_id = find("RadioGroup");
        let radio_r = app.layout.rect(radio_id).unwrap();
        let rout = app.dispatch_event(UiEvent::PointerDown {
            x: radio_r.x + 20.0,
            y: radio_r.y + radio_r.height * 0.85,
        });
        assert_eq!(rout.action.as_deref(), Some(format!("radio:{radio_id}:2").as_str()));
        let kout = app.dispatch_event(UiEvent::KeyDown {
            key: "ArrowUp".into(),
            mods: KeyMods::default(),
        });
        assert_eq!(kout.action.as_deref(), Some(format!("radio:{radio_id}:1").as_str()));

        let tab_id = find("TabRow");
        let tab_r = app.layout.rect(tab_id).unwrap();
        let tout = app.dispatch_event(UiEvent::PointerDown {
            x: tab_r.x + tab_r.width * 0.75,
            y: tab_r.y + tab_r.height * 0.5,
        });
        assert_eq!(tout.action.as_deref(), Some(format!("tab:{tab_id}:1").as_str()));

        let chip_id = find("Chip");
        let chip_r = app.layout.rect(chip_id).unwrap();
        app.dispatch_event(UiEvent::PointerDown {
            x: chip_r.x + chip_r.width * 0.5,
            y: chip_r.y + chip_r.height * 0.5,
        });
        assert_eq!(app.nodes.get(&chip_id).unwrap().modifiers.selected, Some(true));
        app.dispatch_event(UiEvent::KeyDown {
            key: "Space".into(),
            mods: KeyMods::default(),
        });
        assert_eq!(app.nodes.get(&chip_id).unwrap().modifiers.selected, Some(false));
    }
}
