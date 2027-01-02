# Widget Suites & Visual Metaphor Packs

Astra ships a lean core widget library (always available without feature flags) plus **24 opt-in domain widget suites** behind Cargo features.

`astra` defaults to `full`. `astra-app` leaves the facade's default features off so apps compile only what they use; opt into suites on your direct `astra` dependency:

```toml
[dependencies]
astra-app = { path = "crates/astra-app" }
# Omit `features` for just the core widgets & visual metaphor packs.
astra = { path = "crates/astra", default-features = false, features = ["spreadsheet", "trading"] }
```

## Core Visual Metaphor Packs (Always Enabled)

| Module | Preview | Highlights & Demo Command |
| --- | --- | --- |
| `studio_hardware` | <img src="assets/studio_hardware.png" width="240" alt="Studio Hardware" /> | Motorized faders, stereo LED & analog VU meters, 7-seg, flip-clock, MPC pads, DIP bank, pitch/mod wheels<br/>`cargo run -p astra-app --example demo_studio_hardware` |
| `tactile_controls` | <img src="assets/tactile_controls.png" width="240" alt="Tactile Controls" /> | Knurled jog wheel, notched rotary selector, combination tumbler drum, slide/hold confirm, guarded switch<br/>`cargo run -p astra-app --example demo_tactile_controls` |
| `desk_instruments` | <img src="assets/desk_instruments.png" width="240" alt="Desk Instruments" /> | Chronograph watch face, 24h radial sleep ring, Nixie vacuum tubes, 5×7 LED marquee, liquid thermometer<br/>`cargo run -p astra-app --example demo_desk_instruments` |
| `cockpit_telemetry` | <img src="assets/cockpit_telemetry.png" width="240" alt="Cockpit Telemetry" /> | Artificial horizon / attitude indicator, scrolling compass tape, arc tachometer, phosphor radar scope<br/>`cargo run -p astra-app --example demo_cockpit_telemetry` |
| `retro_hud` | <img src="assets/retro_hud.png" width="240" alt="Retro HUD" /> | Cassette tape deck with spoked reels, CRT oscilloscope / XY Lissajous, 8-way arcade stick, tactical HUD bar<br/>`cargo run -p astra-app --example demo_retro_hud` |
| `creative_optical` | <img src="assets/creative_optical.png" width="240" alt="Creative Optical" /> | Modular synth patchbay, cubic-bezier easing editor, 360° HSV hue wheel & SV picker, camera aperture iris<br/>`cargo run -p astra-app --example demo_creative_optical` |
| `paper_editorial` | <img src="assets/paper_editorial.png" width="240" alt="Paper Editorial" /> | Cover-Flow strip, draggable corkboard sticky notes, perforated boarding pass, two-page book spread<br/>`cargo run -p astra-app --example demo_paper_editorial` |
| `transit_wayfinding` | <img src="assets/transit_wayfinding.png" width="240" alt="Transit Wayfinding" /> | Metro schematic line map, cinema seat-map selector, Solari departure board & elevator call panel<br/>`cargo run -p astra-app --example demo_transit_wayfinding` |
| `energy_scada` | <img src="assets/energy_scada.png" width="240" alt="Energy SCADA" /> | Solar/battery/home/grid power-flow diagram, P&ID valve & tank mimic, bench multimeter & 8-bit register<br/>`cargo run -p astra-app --example demo_energy_scada` |
| `smart_appliances` | <img src="assets/smart_appliances.png" width="240" alt="Smart Appliances" /> | Nest-style smart thermostat, Braun Time-Timer focus wedge, Kelvin light dimmer & postal weigh scale<br/>`cargo run -p astra-app --example demo_smart_appliances` |
| `music_sequencer` | <img src="assets/music_sequencer.png" width="240" alt="Music Sequencer" /> | TR-808 16-step drum sequencer, spinning vinyl turntable & tonearm, guitar fretboard & waterfall spectrogram<br/>`cargo run -p astra-app --example demo_music_sequencer` |
| `commerce_chance` | <img src="assets/commerce_chance.png" width="240" alt="Commerce & Chance" /> | Physical EMV/CVV payment card flip, pointer-erased scratch-off foil card, rolling odometer & prize wheel<br/>`cargo run -p astra-app --example demo_commerce_chance` |
| `platform_widgets` | <img src="assets/platform_widgets.png" width="240" alt="Platform OS Widgets" /> | Composable native Light/Dark `View` widgets: iOS Toggle/Segmented/Inset Group/Liquid Glass Sheet/Alert; Android M3 Switch/Filter Chips/FAB/Snackbar/Nav Bar; macOS Header/Sidebar/Disclosure/Popover; Windows 11 Fluent Switch/InfoBar/NavView/Expander<br/>`cargo run -p astra-app --example demo_platform_widgets` |
| `dials` | <img src="assets/dials.png" width="240" alt="Analog Dials" /> | Dual-scale industrial analog dial indicator & RC-20 style rotary music knobs<br/>`cargo run -p astra-app --example demo_dials` |
| `audio_recorder` | <img src="assets/audio_recorder.png" width="240" alt="Audio Recorder" /> | Live microphone capture service, rolling waveform display, peak meter & transport controls<br/>`cargo run -p astra-app --example demo_audio_recorder` |
| `visual_metaphors` | <img src="assets/visual_metaphors.png" width="240" alt="Visual Metaphors" /> | Curtain before/after reveal, visual stepper, graphic EQ / charts & swipeable card deck<br/>`cargo run -p astra-app --example demo_visual_metaphors` |
| `rich_surfaces` / `osk` | <img src="assets/rich_surfaces.png" width="118" alt="Rich Surfaces" /> <img src="assets/osk_devtools.png" width="118" alt="OSK Devtools" /> | Oklab conic gradients, squircles, Liquid Glass & on-screen keyboard / frame-budget HUD<br/>`cargo run -p astra-app --example rich_surfaces` · `demo_osk_devtools` |

## Domain Widget Suites (Opt-In Cargo Features)

Enable any of the 24 suites below. For just the [formula widget](COOKBOOK.md#16-typeset-a-latex-formula), use `features = ["math"]` with `default-features = false`. The `knowledge` suite includes it. The `astra-app` examples enable the full catalog through a development dependency.

| Feature | Preview | Scope & Demo Command (`--features full --example <name>`) |
| --- | --- | --- |
| `ai-chat` | <img src="assets/ai_assistant.png" width="240" alt="AI Assistant" /> | Streaming chat, reasoning accordions, tool calls, inline diffs, voice orb, artifact shell<br/>`demo_ai_assistant` |
| `creative-studio` & `ide` | <img src="assets/creative_ide.png" width="240" alt="Creative IDE" /> | DAW mixer, piano roll, Figma inspector/layers, code editor, minimap, LSP, Git & debugger<br/>`demo_creative_ide` |
| `trading` | <img src="assets/trading.png" width="240" alt="Trading" /> | OHLCV candlesticks (SMA/VWAP + crosshair), L2 DOM ladder, depth chart, order ticket & PnL blotter<br/>`demo_trading` |
| `spreadsheet` | <img src="assets/spreadsheet.png" width="240" alt="Spreadsheet" /> | Formula engine (`SUM`/`AVG`/`IF`), dependency recalc, drag-fill, pivot summary, CSV export<br/>`demo_spreadsheet` |
| `video-nle` | <img src="assets/video_nle.png" width="240" alt="Video NLE" /> | Multi-track timeline, razor split, ripple trim/delete, magnetic snap, color wheels, RGB parade<br/>`demo_video_nle` |
| `terminal` | <img src="assets/terminal.png" width="240" alt="Terminal" /> | VT100/ANSI TrueColor cell grid, split-pane tmux multiplexer, Warp command blocks, search<br/>`demo_terminal` |
| `productivity` | <img src="assets/productivity.png" width="240" alt="Productivity" /> | 3-pane Mail reader, Week Time-Grid Calendar (overlap lanes + 15m snap), Miller-column Finder<br/>`demo_productivity` |
| `observability` | <img src="assets/observability.png" width="240" alt="Observability" /> | Distributed trace waterfall (critical path), CPU flamegraph (zoom/search), structured logs<br/>`demo_observability` |
| `sql-studio` | <img src="assets/sql_studio.png" width="240" alt="SQL Studio" /> | Interactive ER schema diagram, `EXPLAIN ANALYZE` plan tree, SQL result grid & JSONB inspector<br/>`demo_sql_studio` |
| `network-workbench` | <img src="assets/network_workbench.png" width="240" alt="Network Workbench" /> | HTTP/gRPC request builder, DNS/TCP/TLS/TTFB timing waterfall, Wireshark hex/ASCII inspector<br/>`demo_network_workbench` |
| `cad-pcb` | <img src="assets/cad_pcb.png" width="240" alt="CAD PCB" /> | Cubic Bezier vector pen (grid/ortho snap, dimension callouts), multi-layer PCB & ratsnest<br/>`demo_cad_pcb` |
| `gantt` | <img src="assets/gantt.png" width="240" alt="Gantt" /> | Dependency-linked Gantt timeline (critical path, cascade shift), milestones, capacity heatmap<br/>`demo_gantt` |
| `telemetry` | <img src="assets/telemetry.png" width="240" alt="Telemetry" /> | Multi-channel phosphor sweep waveforms (ECG/SpO2), avionics PFD artificial horizon, radial gauges<br/>`demo_telemetry` |
| `sci-viz` | <img src="assets/sci_finance_viz.png" width="118" alt="Sci Finance" /> <img src="assets/geo_map.png" width="118" alt="Geo Map" /> <img src="assets/blueprint_lab.png" width="118" alt="Blueprint Lab" /> | Scientific plots, finance charts, geospatial map, blueprint canvas & lab controls<br/>`demo_sci_finance_viz` · `demo_geo_map` · `demo_blueprint_lab` |
| `knowledge` | <img src="assets/knowledge_graph.png" width="240" alt="Knowledge Graph" /> | Block editor, slash commands, Notion-style DB views, Obsidian graph, inline and display math, flashcards<br/>`demo_knowledge_graph` |
| `math` (also in `knowledge`) | <img src="assets/oxitex.png" width="240" alt="OxiTeX editor typesetting the quadratic formula" /> | Live formula editing, inline and display styles, diagnostics, and five examples<br/>`demo_oxitex` |
| `whiteboard` | <img src="assets/whiteboard.png" width="240" alt="Whiteboard" /> | Infinite canvas, rough shapes, freehand ink, connectors & snap guides<br/>`demo_whiteboard` |
| `viewport-3d` | <img src="assets/viewport_3d.png" width="240" alt="Viewport 3D" /> | Optional `astra-3d` GPU viewport, orbit camera & gizmo hit-testing<br/>`demo_viewport_3d` |
| `particles` | <img src="assets/particles_fx.png" width="240" alt="Particles FX" /> | 2D particle emitters, force fields, glow halos, shockwaves, trails & screen shake<br/>`demo_particles_fx` |
| `media-fx` | <img src="assets/overlay_shaders_media.png" width="240" alt="Overlay Shaders Media" /> | Custom WGSL shaders, SVG/media viewers & HUD overlays<br/>`demo_overlay_shaders_media` |
| `classics` | <img src="assets/classics_flash.png" width="240" alt="Classics Flash" /> | HyperCard stacks, Morphic halos, ZUI, Pie menus, Patch graph & Tangle reactive docs<br/>`demo_classics_flash` |
| `porting` | <img src="assets/system_clock.png" width="240" alt="System Clock" /> | macOS / iOS / Windows / Android platform strategies, keymaps & symbol maps<br/>`demo_system_clock` |
| `swiftui-compat` & `compose-compat` | — | SwiftUI-style and Jetpack Compose-style layout, gesture, animation, navigation & state adapters |
