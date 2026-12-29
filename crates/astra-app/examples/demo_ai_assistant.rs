//! Live Demo: Gemini / ChatGPT / Claude / Grok / DeepSeek / Hermes AI Assistant GUI.
//!
//! Features branching `< 1 / 2 >` conversation switching, collapsible Thinking trace,
//! Agent Tool-Call & Approval cards, Split-Screen Artifacts/Canvas panel, and live
//! animated Voice Live Orb.
//!
//! Run with:
//! `cargo run -p astra-app --example demo_ai_assistant`

use astra::prelude::*;
use astra::ui_widgets::draw_ctx::DrawCtx;
use astra_app::{run_app, AppConfig};
use astra_style_layout::ThemeTokens;
use std::cell::RefCell;
use std::rc::Rc;

fn seed_chat() -> (ConversationTree, MessageId, ReasoningTrace, ArtifactDoc) {
    let mut tree = ConversationTree::new("Astra UI Architecture");
    let u1 = tree.append(
        None,
        MessageRole::User,
        None,
        vec![MessagePart::Text("Design a cross-platform GPU UI framework in Rust.".into())],
        StreamPhase::Complete { total_tokens: 11, elapsed_ms: 0 },
    );
    let a1 = tree.append(
        Some(u1),
        MessageRole::Assistant,
        Some("Gemini Pro".into()),
        vec![
            MessagePart::Text("Draft 1: Use retained Flexbox layout + wgpu SDF shaders + OCP OS ports.".into()),
            MessagePart::ArtifactRef { artifact_id: "arch".into(), title: "Astra Spec".into(), version: 1 },
        ],
        StreamPhase::Complete { total_tokens: 48, elapsed_ms: 920 },
    );
    let a2 = tree
        .create_sibling_branch(
            a1,
            vec![
                MessagePart::Text("Draft 2 (Regenerated): Add Block-Tree editor, Obsidian Graph View, and Particles.".into()),
                MessagePart::ArtifactRef { artifact_id: "arch".into(), title: "Astra Spec".into(), version: 2 },
            ],
            StreamPhase::Complete { total_tokens: 56, elapsed_ms: 810 },
        )
        .unwrap();

    let trace = ReasoningTrace {
        summary: "Evaluated retained vs immediate mode & shader batching".into(),
        steps: vec![
            ThinkingStep { title: "Check layout engine".into(), detail: "Taffy-style Flexbox + lazy virtualization".into(), elapsed_ms: 340 },
            ThinkingStep { title: "Check OS drivers".into(), detail: "OCP OsServiceRegistry across 4 OS families".into(), elapsed_ms: 510 },
        ],
        elapsed_ms: 2_800,
        is_streaming: false,
        expanded: true,
    };

    let mut artifact = ArtifactDoc::new("arch", "Astra Spec", ArtifactKind::MarkdownDoc, "# Astra v1\nRetained UI");
    artifact.push_version("# Astra v2\nRetained UI + Knowledge Graph + Particles + IDE");
    artifact.add_comment(1, 2, "Clifton", "Looks crisp — ship it!");

    (tree, a2, trace, artifact)
}

fn main() {
    let (tree, leaf_id, trace, artifact) = seed_chat();
    let tree = Rc::new(RefCell::new(tree));
    let trace = Rc::new(RefCell::new(trace));
    let artifact = Rc::new(RefCell::new(artifact));
    let voice = Rc::new(RefCell::new(VoiceLiveState {
        phase: VoicePhase::Speaking,
        input_level: 0.12,
        output_level: 0.72,
        live_caption: "Voice Live mode active — click Pulse to animate the audio orb.".into(),
        ..VoiceLiveState::default()
    }));
    let reg = Rc::new(MessagePartRegistry::default());
    let prompt = signal("Compare wgpu vs Metal backend performance".to_owned());
    let temperature = signal(0.7_f32);
    let show_thinking = signal(true);
    let tick = signal(0_u64);

    let cfg = AppConfig::default()
        .title("Astra UI — AI Assistant & Agentic Chat Suite")
        .size(1460.0, 740.0);

    run_app(cfg, move || {
        let _ = tick.get();
        let theme = ThemeTokens::dark();

        let v_draw = Rc::clone(&voice);
        let orb = canvas_view("ai_voice_orb_live", 180.0, 140.0, move |rect, dl| {
            let mut ctx = DrawCtx::new(rect, dl, None);
            paint_voice_orb(&mut ctx, &v_draw.borrow(), &ThemeTokens::dark());
        });

        let controls = HStack::new(8.0)
            .push(button("< Prev Branch").style(ButtonStyle::Secondary).on_click({
                let tree = Rc::clone(&tree);
                move || {
                    tree.borrow_mut().switch_sibling(leaf_id, -1);
                    tick.update(|n| *n += 1);
                }
            }))
            .push(button("Next Branch >").style(ButtonStyle::Secondary).on_click({
                let tree = Rc::clone(&tree);
                move || {
                    tree.borrow_mut().switch_sibling(leaf_id, 1);
                    tick.update(|n| *n += 1);
                }
            }))
            .push(button("Toggle Thinking").style(ButtonStyle::Ghost).on_click({
                let trace = Rc::clone(&trace);
                move || {
                    trace.borrow_mut().toggle();
                    tick.update(|n| *n += 1);
                }
            }))
            .push(button("Pulse Voice Orb").style(ButtonStyle::Primary).on_click({
                let voice = Rc::clone(&voice);
                move || {
                    voice.borrow_mut().tick(0.25, 0.2, 0.85);
                    tick.update(|n| *n += 1);
                }
            }));

        let sidebar = chat_sidebar_view(
            &["Astra UI".into(), "Hermes Agent".into()],
            &[SidebarChatEntry {
                id: "c1".into(),
                title: "Astra UI Architecture".into(),
                folder: Some("Astra UI".into()),
                pinned: true,
                active: true,
            }],
            &theme,
        );

        let tool_card = tool_call_card_view(
            &ToolCallCard {
                id: "t1".into(),
                tool_name: "cargo_test".into(),
                summary: "Verified 288 unit tests".into(),
                arguments_json: "{\"crate\":\"astra\"}".into(),
                output_preview: "288 passed; 0 failed".into(),
                status: ToolCallStatus::Succeeded,
                duration_ms: 1320,
                expanded: false,
            },
            &theme,
        );

        let mut composer = ComposerState::default();
        composer.set_draft(prompt.get());
        let thinking_on = show_thinking.get();
        trace.borrow_mut().expanded = thinking_on;
        let temp_val = temperature.get();

        let center = VStack::new(10.0)
            .push(controls)
            .push(
                HStack::new(12.0)
                    .push(switch_bind("Show Thinking", show_thinking))
                    .push(txt!("Temp: {:.2}", temp_val).font_size(11.5).muted())
                    .push(slider_bind(temperature, 0.0, 2.0).width(140.0)),
            )
            .push(reasoning_accordion_view(&trace.borrow(), &theme))
            .push(tool_card)
            .push(chat_thread_view(&tree.borrow(), &reg, &theme))
            .push(chat_composer_view(&composer, &theme))
            .push(text_field_bind("Edit live prompt draft...", prompt).fill_width());

        let right = VStack::new(10.0)
            .push(artifact_panel_view(&artifact.borrow(), &theme))
            .push(HStack::new(10.0).push(orb).push(voice_live_hud_view(&voice.borrow(), &theme)));

        HStack::new(14.0)
            .push(sidebar)
            .push(center)
            .push(right)
            .pad(14.0)
    });
}
