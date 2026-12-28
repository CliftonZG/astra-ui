//! Thinking/Reasoning accordion (DeepSeek-R1 / Claude Extended Thinking / Gemini
//! Thinking / Grok Think), inline citation pills + Sources rail, and Deep Research
//! multi-step progress card.

use crate::ui::{button, container, divider, hstack, text, vstack};
use astra_style_layout::{Color, ThemeTokens};
use astra_widgets::{ButtonStyle, View, ViewExt, ViewNode};

/// Single step inside a model's chain-of-thought / reasoning trace.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ThinkingStep {
    pub title: String,
    pub detail: String,
    pub elapsed_ms: u32,
}

/// Collapsible reasoning trace attached to an assistant message.
#[derive(Debug, Clone, Default)]
pub struct ReasoningTrace {
    pub summary: String,
    pub steps: Vec<ThinkingStep>,
    pub elapsed_ms: u32,
    pub is_streaming: bool,
    pub expanded: bool,
}

impl ReasoningTrace {
    #[must_use]
    pub fn header_label(&self) -> String {
        let secs = (self.elapsed_ms as f32) / 1000.0;
        if self.is_streaming {
            format!("Thinking... ({secs:.1}s)")
        } else {
            format!("Thought for {secs:.1}s")
        }
    }

    pub fn toggle(&mut self) {
        self.expanded = !self.expanded;
    }
}

/// Web or document source used to ground an assistant response.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CitationSource {
    pub index: usize,
    pub title: String,
    pub domain: String,
    pub url: String,
    pub snippet: String,
}

/// Status of a single step inside a Deep Research run (Gemini / ChatGPT / Grok).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ResearchStepStatus {
    Pending,
    Searching,
    Reading,
    Done,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResearchStep {
    pub label: String,
    pub status: ResearchStepStatus,
    pub sources_checked: usize,
}

/// Live Deep Research tracker state.
#[derive(Debug, Clone, Default)]
pub struct DeepResearchProgress {
    pub topic: String,
    pub steps: Vec<ResearchStep>,
    pub total_sites_read: usize,
    pub elapsed_secs: u32,
    pub ready_for_report: bool,
}

impl DeepResearchProgress {
    #[must_use]
    pub fn completion_ratio(&self) -> f32 {
        if self.steps.is_empty() {
            return 0.0;
        }
        let done = self
            .steps
            .iter()
            .filter(|s| s.status == ResearchStepStatus::Done)
            .count();
        done as f32 / self.steps.len() as f32
    }
}

/// Renders a DeepSeek / Claude / Gemini-style collapsible Thinking accordion.
#[must_use]
pub fn reasoning_accordion_view(trace: &ReasoningTrace, theme: &ThemeTokens) -> ViewNode {
    let chevron = if trace.expanded { "▾" } else { "▸" };
    let mut body = vstack(6.0).push(
        hstack(8.0)
            .push(text(chevron).font_size(12.0))
            .push(text(trace.header_label()).font_size(12.5))
            .push(text(&trace.summary).font_size(11.5)),
    );

    if trace.expanded {
        body = body.push(divider());
        for step in &trace.steps {
            let row = vstack(2.0)
                .push(text(format!("• {} ({}ms)", step.title, step.elapsed_ms)).font_size(12.0))
                .push(text(&step.detail).font_size(11.0));
            body = body.push(row);
        }
    }

    let mut next_id = 1u64;
    container(body)
        .pad(10.0)
        .rounded(10.0)
        .background(Color::rgba(theme.accent.r, theme.accent.g, theme.accent.b, 0.08))
        .into_node(&mut next_id)
}

/// Renders a compact inline citation pill (`[1] domain.com`).
#[must_use]
pub fn citation_pill_view(source: &CitationSource, theme: &ThemeTokens) -> ViewNode {
    let mut next_id = 1u64;
    container(text(format!("[{}] {}", source.index, source.domain)).font_size(11.0))
        .pad(4.0)
        .rounded(6.0)
        .background(theme.surface)
        .into_node(&mut next_id)
}

/// Renders the expandable Grounding Sources rail below or beside a message.
#[must_use]
pub fn sources_rail_view(sources: &[CitationSource], theme: &ThemeTokens) -> ViewNode {
    let mut col = vstack(6.0).push(text(format!("Sources ({})", sources.len())).font_size(12.0));
    let mut strip = hstack(8.0);
    for src in sources {
        let card = vstack(3.0)
            .push(text(format!("[{}] {}", src.index, src.domain)).font_size(11.0))
            .push(text(&src.title).font_size(12.0))
            .push(text(&src.snippet).font_size(10.5));
        strip = strip.push(
            container(card)
                .pad(8.0)
                .rounded(8.0)
                .background(theme.surface),
        );
    }
    col = col.push(strip);
    let mut next_id = 1u64;
    col.into_node(&mut next_id)
}

/// Renders a Gemini / ChatGPT / Grok Deep Research live progress card.
#[must_use]
pub fn deep_research_card_view(progress: &DeepResearchProgress, theme: &ThemeTokens) -> ViewNode {
    let pct = (progress.completion_ratio() * 100.0).round() as u32;
    let mut col = vstack(8.0)
        .push(
            hstack(8.0)
                .push(text(format!("Deep Research: {}", progress.topic)).font_size(14.0))
                .push(text(format!("{pct}% • {} sites • {}s", progress.total_sites_read, progress.elapsed_secs)).font_size(11.0)),
        )
        .push(divider());

    for step in &progress.steps {
        let badge = match step.status {
            ResearchStepStatus::Pending => "[ ]",
            ResearchStepStatus::Searching => "[~]",
            ResearchStepStatus::Reading => "[>]",
            ResearchStepStatus::Done => "[x]",
        };
        col = col.push(
            hstack(6.0)
                .push(text(badge).font_size(11.5))
                .push(text(&step.label).font_size(12.0))
                .push(text(format!("({} sources)", step.sources_checked)).font_size(11.0)),
        );
    }

    if progress.ready_for_report {
        col = col.push(button("Open Research Report").style(ButtonStyle::Primary));
    }

    let mut next_id = 1u64;
    container(col)
        .pad(12.0)
        .rounded(12.0)
        .background(theme.surface)
        .into_node(&mut next_id)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reasoning_citations_and_deep_research_views_render() {
        let theme = ThemeTokens::dark();
        let mut trace = ReasoningTrace {
            summary: "Comparing wgpu and Metal shaders".into(),
            steps: vec![ThinkingStep {
                title: "Inspect render pipeline".into(),
                detail: "Checked SDF shader uniforms".into(),
                elapsed_ms: 420,
            }],
            elapsed_ms: 4_200,
            is_streaming: false,
            expanded: false,
        };
        assert_eq!(trace.header_label(), "Thought for 4.2s");
        trace.toggle();
        assert!(trace.expanded);
        let _r = reasoning_accordion_view(&trace, &theme);

        let src = CitationSource {
            index: 1,
            title: "WebGPU Specification".into(),
            domain: "w3.org".into(),
            url: "https://www.w3.org/TR/webgpu/".into(),
            snippet: "Uniform buffer alignment rules".into(),
        };
        let _p = citation_pill_view(&src, &theme);
        let _rail = sources_rail_view(&[src], &theme);

        let prog = DeepResearchProgress {
            topic: "Cross-platform UI engines".into(),
            steps: vec![
                ResearchStep { label: "Gather benchmarks".into(), status: ResearchStepStatus::Done, sources_checked: 12 },
                ResearchStep { label: "Synthesize matrix".into(), status: ResearchStepStatus::Reading, sources_checked: 5 },
            ],
            total_sites_read: 17,
            elapsed_secs: 38,
            ready_for_report: true,
        };
        assert!((prog.completion_ratio() - 0.5).abs() < 1e-6);
        let _dr = deep_research_card_view(&prog, &theme);
    }
}
