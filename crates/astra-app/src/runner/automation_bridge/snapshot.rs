use super::{AstraApp, RefMap, SnapshotElement};
use astra_platform::SemanticsRole;
use std::collections::BTreeMap;

fn actions_for_role(role: SemanticsRole, disabled: bool, has_hit_target: bool) -> Vec<String> {
    if disabled {
        return Vec::new();
    }
    let mut actions = Vec::new();
    match role {
        SemanticsRole::Button | SemanticsRole::Tab | SemanticsRole::Link => {
            actions.push("click".into());
            actions.push("hover".into());
        }
        SemanticsRole::Checkbox | SemanticsRole::Switch => {
            actions.push("click".into());
            actions.push("toggle".into());
            actions.push("hover".into());
        }
        SemanticsRole::TextField => {
            actions.push("click".into());
            actions.push("type".into());
            actions.push("focus".into());
        }
        SemanticsRole::Slider | SemanticsRole::Splitter => {
            actions.push("click".into());
            actions.push("hover".into());
        }
        _ if has_hit_target => {
            actions.push("click".into());
            actions.push("hover".into());
        }
        _ => {}
    }
    actions
}

fn role_name(role: SemanticsRole) -> String {
    match role {
        SemanticsRole::Window => "window",
        SemanticsRole::Group => "group",
        SemanticsRole::Text => "text",
        SemanticsRole::Button => "button",
        SemanticsRole::TextField => "textbox",
        SemanticsRole::Checkbox => "checkbox",
        SemanticsRole::Switch => "switch",
        SemanticsRole::Slider => "slider",
        SemanticsRole::List => "list",
        SemanticsRole::ListItem => "listitem",
        SemanticsRole::Link => "link",
        SemanticsRole::Dialog => "dialog",
        SemanticsRole::Splitter => "splitter",
        SemanticsRole::Tab => "tab",
        SemanticsRole::TabList => "tablist",
    }
    .to_owned()
}

fn sanitize_label(raw: &str) -> String {
    if (raw.starts_with("V,") || raw.starts_with("H,")) && raw.split(',').count() >= 6 {
        "scroll".to_owned()
    } else {
        raw.to_owned()
    }
}

pub(crate) fn build_snapshot(
    astra: &AstraApp,
    viewport: (f32, f32),
    filter: Option<&str>,
    interactive_only: bool,
) -> (Vec<SnapshotElement>, RefMap) {
    let filter_lc = filter.map(|s| s.to_ascii_lowercase());
    let hovered_id = astra.hit_targets.hovered_id();
    let mut elements = Vec::new();
    let mut ref_map = BTreeMap::new();
    let mut next_ref = 1usize;

    for (&id, node) in astra.semantics.iter() {
        let bounds = node
            .bounds
            .map(|[x, y, w, h]| [x as f32, y as f32, w as f32, h as f32])
            .or_else(|| astra.layout.rect(id).map(|r| [r.x, r.y, r.width, r.height]))
            .unwrap_or([0.0, 0.0, 0.0, 0.0]);
        let has_hit = astra.hit_targets.target_by_id(id).is_some();
        let actions = actions_for_role(node.role, node.state.disabled, has_hit);
        if interactive_only && actions.is_empty() {
            continue;
        }
        let role = role_name(node.role);
        let label = sanitize_label(&node.label);
        if let Some(ref f) = filter_lc {
            let match_label = label.to_ascii_lowercase().contains(f);
            let match_role = role.contains(f);
            if !match_label && !match_role {
                continue;
            }
        }
        let [x, y, w, h] = bounds;
        let clipped = x < -1.0 || y < -1.0 || x + w > viewport.0 + 1.0 || y + h > viewport.1 + 1.0;
        let ref_id = format!("e{next_ref}");
        next_ref += 1;
        ref_map.insert(ref_id.clone(), (id, bounds));
        elements.push(SnapshotElement {
            ref_id,
            id,
            role,
            label,
            bounds,
            focused: node.state.focused,
            selected: node.state.selected.unwrap_or(false),
            checked: node.state.checked,
            disabled: node.state.disabled,
            hovered: hovered_id == Some(id),
            clipped,
            actions,
        });
    }
    (elements, ref_map)
}
