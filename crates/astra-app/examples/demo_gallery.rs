//! Master demo gallery launcher for Astra UI demos.
//!
//! Pre-build all demos once for instant launching:
//! `cargo build -p astra-app --examples`
//! Then run the gallery:
//! `cargo run -p astra-app --example demo_gallery`

use astra::prelude::*;
use astra_app::{run_app, AppConfig};
use std::process::{Child, Command};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Category {
    All,
    Creative,
    Productivity,
    Devtools,
    Platform,
}

impl Category {
    fn label(self) -> &'static str {
        match self {
            Self::All => "All",
            Self::Creative => "Creative & 3D",
            Self::Productivity => "AI & Productivity",
            Self::Devtools => "Devtools & Data",
            Self::Platform => "Platform & Input",
        }
    }
}

struct DemoEntry {
    name: &'static str,
    title: &'static str,
    description: &'static str,
    category: Category,
}

const DEMOS: &[DemoEntry] = &[
    DemoEntry {
        name: "demo_creative_ide",
        title: "Creative IDE",
        description: "Figma, Blender, DAW & IDE studio suite",
        category: Category::Creative,
    },
    DemoEntry {
        name: "demo_viewport_3d",
        title: "3D Viewport",
        description: "3D scene viewer & orbit camera",
        category: Category::Creative,
    },
    DemoEntry {
        name: "demo_particles_fx",
        title: "Particles & FX",
        description: "Particle emitter & visual effects engine",
        category: Category::Creative,
    },
    DemoEntry {
        name: "demo_whiteboard",
        title: "Infinite Whiteboard",
        description: "Rough sketch, ink & anchored connectors",
        category: Category::Creative,
    },
    DemoEntry {
        name: "demo_video_nle",
        title: "Video Editor (NLE)",
        description: "Timeline tracks, clips & transport controls",
        category: Category::Creative,
    },
    DemoEntry {
        name: "demo_cad_pcb",
        title: "CAD & PCB Layout",
        description: "Precision vector CAD & PCB viewer",
        category: Category::Creative,
    },
    DemoEntry {
        name: "demo_classics_flash",
        title: "Classics / Flash",
        description: "MovieClip, Pie/Marking menus & Scale9",
        category: Category::Creative,
    },
    DemoEntry {
        name: "rich_surfaces",
        title: "Rich Surfaces",
        description: "Oklab gradients & surface shaders",
        category: Category::Creative,
    },
    DemoEntry {
        name: "demo_ai_assistant",
        title: "AI Assistant",
        description: "Agentic chat & multi-model UI suite",
        category: Category::Productivity,
    },
    DemoEntry {
        name: "demo_knowledge_graph",
        title: "Knowledge Graph",
        description: "Force-directed note graph canvas",
        category: Category::Productivity,
    },
    DemoEntry {
        name: "demo_oxitex",
        title: "OxiTeX",
        description: "Edit LaTeX formulas with a live math preview",
        category: Category::Productivity,
    },
    DemoEntry {
        name: "demo_productivity",
        title: "Productivity Suite",
        description: "Notes, tasks, finder & comms UI",
        category: Category::Productivity,
    },
    DemoEntry {
        name: "demo_spreadsheet",
        title: "Spreadsheet",
        description: "Formula grid & cell evaluation",
        category: Category::Productivity,
    },
    DemoEntry {
        name: "demo_gantt",
        title: "Gantt Scheduler",
        description: "Resource timeline & dependencies",
        category: Category::Productivity,
    },
    DemoEntry {
        name: "demo_blueprint_lab",
        title: "Blueprint Lab",
        description: "Token-efficient Blueprint UI compiler",
        category: Category::Productivity,
    },
    DemoEntry {
        name: "demo_terminal",
        title: "Terminal Emulator",
        description: "ANSI terminal & multiplexer",
        category: Category::Devtools,
    },
    DemoEntry {
        name: "demo_sql_studio",
        title: "SQL Studio",
        description: "Database query & results workbench",
        category: Category::Devtools,
    },
    DemoEntry {
        name: "demo_observability",
        title: "Observability / APM",
        description: "Traces, spans & profiler views",
        category: Category::Devtools,
    },
    DemoEntry {
        name: "demo_network_workbench",
        title: "Network Workbench",
        description: "API client & packet inspector",
        category: Category::Devtools,
    },
    DemoEntry {
        name: "demo_telemetry",
        title: "Telemetry & Cluster",
        description: "Medical waveforms & instrument cluster",
        category: Category::Devtools,
    },
    DemoEntry {
        name: "demo_trading",
        title: "Trading Terminal",
        description: "Order book & live ticker layout",
        category: Category::Devtools,
    },
    DemoEntry {
        name: "demo_sci_finance_viz",
        title: "Sci & Finance Plots",
        description: "Scientific & financial plotting suite",
        category: Category::Devtools,
    },
    DemoEntry {
        name: "demo_geo_map",
        title: "Geo Map",
        description: "Interactive geographic map canvas",
        category: Category::Devtools,
    },
    DemoEntry {
        name: "banking_nav",
        title: "Banking NavStack",
        description: "Multi-step navigation stack & guards",
        category: Category::Platform,
    },
    DemoEntry {
        name: "demo_system_clock",
        title: "System Clock",
        description: "Cross-platform clock & alarm service",
        category: Category::Platform,
    },
    DemoEntry {
        name: "demo_overlay_shaders_media",
        title: "Overlays & Media",
        description: "Shaders, overlays & media demos",
        category: Category::Platform,
    },
    DemoEntry {
        name: "demo_osk_devtools",
        title: "OSK & Devtools",
        description: "On-screen keyboard & inspector tools",
        category: Category::Platform,
    },
    DemoEntry {
        name: "soft_keyboard",
        title: "Soft Keyboard",
        description: "Keyboard inset avoidance demo",
        category: Category::Platform,
    },
];

fn spawn_demo(name: &'static str) -> Result<Child, String> {
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            let bin_name = if cfg!(windows) {
                format!("{name}.exe")
            } else {
                name.to_owned()
            };
            let sibling = dir.join(bin_name);
            if sibling.is_file() {
                return Command::new(sibling)
                    .spawn()
                    .map_err(|e| format!("failed to launch {name}: {e}"));
            }
        }
    }
    Command::new("cargo")
        .args(["run", "-p", "astra-app", "--example", name])
        .spawn()
        .map_err(|e| format!("failed to run cargo for {name}: {e}"))
}

fn demo_row(
    demo: &'static DemoEntry,
    theme: &ThemeTokens,
    on_launch: impl FnMut() + 'static,
) -> impl View {
    container(
        row![12.0;
            col![2.0;
                txt!("{}", demo.title).font_size(14.0).semibold(),
                txt!("{}", demo.description).font_size(11.5).muted(),
            ]
            .flex_grow(1.0),
            txt!("{}", demo.category.label()).font_size(11.0).muted(),
            button(" Launch ")
                .style(ButtonStyle::Primary)
                .on_click(on_launch),
        ]
        .align_items(CrossAlign::Center)
        .fill_width(),
    )
    .pad_xy(14.0, 10.0)
    .rounded(theme.radius_md())
    .background(theme.surface)
    .border(1.0, theme.border())
    .fill_width()
}

fn main() {
    let query = signal(String::new());
    let selected_cat = signal(Category::All);
    let status = signal("Click Launch on any demo. Tip: pre-build with `cargo build -p astra-app --examples` for instant launches.".to_owned());
    let children = signal(Vec::<Child>::new());
    let theme = ThemeTokens::dark();

    let cfg = AppConfig::default()
        .title(format!(
            "Astra UI — Master Demo Gallery ({} Demos)",
            DEMOS.len()
        ))
        .size(900.0, 680.0);

    run_app(cfg, move || {
        let q = query.get().trim().to_ascii_lowercase();
        let active_cat = selected_cat.get();
        let mut cat_row = row![8.0;];
        for cat in [
            Category::All,
            Category::Creative,
            Category::Productivity,
            Category::Devtools,
            Category::Platform,
        ] {
            let style = if cat == active_cat {
                ButtonStyle::Primary
            } else {
                ButtonStyle::Secondary
            };
            cat_row = cat_row.push(
                button(cat.label())
                    .style(style)
                    .on_click(move || selected_cat.set(cat)),
            );
        }

        let mut list = col![8.0;];
        let mut shown = 0usize;
        for demo in DEMOS {
            if active_cat != Category::All && demo.category != active_cat {
                continue;
            }
            if !q.is_empty()
                && !demo.title.to_ascii_lowercase().contains(&q)
                && !demo.name.to_ascii_lowercase().contains(&q)
                && !demo.description.to_ascii_lowercase().contains(&q)
            {
                continue;
            }
            shown += 1;
            list = list.push(demo_row(demo, &theme, move || match spawn_demo(demo.name) {
                Ok(child) => {
                    let pid = child.id();
                    children.update(|v| v.push(child));
                    status.set(format!("Launched {} (pid {pid})", demo.name));
                }
                Err(err) => status.set(err),
            }));
        }

        let content_h = (shown as f32 * 64.0).max(480.0);
        let running_count = children.with(|v| v.len());
        let stop_all = button(format!(" Stop All ({running_count}) "))
            .disabled(running_count == 0)
            .on_click(move || {
                let mut killed = 0usize;
                children.update(|v| {
                    for mut child in v.drain(..) {
                        if child.kill().is_ok() {
                            killed += 1;
                        }
                        let _ = child.wait();
                    }
                });
                status.set(format!("Stopped {killed} demo process(es)."));
            });

        col![12.0;
            row![12.0;
                col![2.0;
                    txt!("Astra UI Master Demo Gallery").font_size(20.0).bold(),
                    txt!("Showing {shown} of {} new demos", DEMOS.len()).font_size(12.0).muted(),
                ]
                .flex_grow(1.0),
                stop_all,
            ]
            .align_items(CrossAlign::Center)
            .fill_width(),
            text_field_bind("Search demos...", query).fill_width(),
            cat_row,
            scroll_view(864.0, 480.0, content_h)
                .push(list.fill_width())
                .flex_grow(1.0)
                .fill_width(),
            txt!("{}", status.get()).font_size(11.5).muted(),
        ]
        .pad(18.0)
        .fill_max_size()
    });
}
