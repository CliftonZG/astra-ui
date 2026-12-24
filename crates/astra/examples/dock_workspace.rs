//! A serializable, resizable dock workspace: a file-tree pane beside an editor pane, each with a
//! tab bar, wired to a layout that round-trips through JSON.
//!
//! Run with:
//! `cargo run -p astra --example dock_workspace`

use astra::prelude::*;

/// Builds the body for one tab, keyed by its title.
fn tab_body(tab: &String) -> impl View {
    col![6.0;
        text(tab.clone()).bold(),
        text(format!("// contents of {tab}")),
    ]
    .padding(8.0)
}

fn main() {
    let mut app = AstraApp::new(ThemeTokens::dark(), StyleSheet::default());
    let bounds = Constraints {
        max_width: 960.0,
        max_height: 600.0,
    };

    // 1. Build the docking model: a files pane and an editor pane split side by side.
    let (mut layout, _files) = DockLayout::new(vec![
        "README.md".to_string(),
        "main.rs".to_string(),
        "Cargo.toml".to_string(),
    ]);
    let editor = layout
        .split_with_tab(&"main.rs".to_string(), SplitAxis::Horizontal)
        .expect("split editor out");
    layout.add_tab(editor, "lib.rs".to_string());

    // 2. Render the dock. `tab_body` builds the active tab's content; titles name the tabs.
    let first = app.mount_and_render(
        dock(&layout, tab_body)
            .titles(|t| t.clone())
            .divider(DividerStyle {
                thickness: 1.0,
                handle: 8.0,
            })
            .size(960.0, 600.0),
        bounds,
    );

    // 3. Serialize the layout and restore it; the restored value is identical.
    let json = serde_json::to_string(&layout).expect("encode dock");
    let restored: DockLayout<String> = serde_json::from_str(&json).expect("decode dock");
    assert_eq!(restored, layout, "dock layout round-trips through JSON");

    // 4. Apply a model edit (activate a tab) the way a real update function would, then re-render.
    layout.activate(&"lib.rs".to_string());
    let second = app.mount_and_render(
        dock(&layout, tab_body)
            .titles(|t| t.clone())
            .size(960.0, 600.0),
        bounds,
    );

    println!(
        "Dock rendered {} panes; first frame painted {} nodes, re-render painted {}.",
        restored.panel_count(),
        first.nodes_repainted,
        second.nodes_repainted,
    );
    println!(
        "Serialized layout is {} bytes and round-trips losslessly.",
        json.len()
    );
}
