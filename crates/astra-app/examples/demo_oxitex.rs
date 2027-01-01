//! Edit a LaTeX formula and switch between display and inline typesetting.
//! `cargo run -p astra-app --example demo_oxitex`

use astra::prelude::*;
use astra_app::{run_app, AppConfig};

const EXAMPLES: &[(&str, &str)] = &[
    ("Quadratic", r"x = \frac{-b \pm \sqrt{b^2 - 4ac}}{2a}"),
    (
        "Series",
        r"\sum_{n=1}^{\infty} \frac{1}{n^2} = \frac{\pi^2}{6}",
    ),
    (
        "Integral",
        r"\int_{-\infty}^{\infty} e^{-x^2}\,dx = \sqrt{\pi}",
    ),
    (
        "Matrix",
        r"R(t)=\begin{pmatrix}\cos t&-\sin t\\\sin t&\cos t\end{pmatrix}",
    ),
    ("Cases", r"|x|=\begin{cases}x&x\ge 0\\-x&x<0\end{cases}"),
];

fn diagnostic(source: &str, error: astra::math::Error) -> String {
    if let astra::math::Error::Parse(parse) = &error {
        if let Some(fix) = parse.diagnostic(source).fix() {
            return format!("{} — try {}", parse.kind, fix.replacement);
        }
        return parse.kind.to_string();
    }
    error.to_string()
}

fn main() {
    let source = signal(EXAMPLES[0].1.to_owned());
    let inline = signal(false);
    let size = signal(42.0_f32);
    let theme = ThemeTokens {
        background: Color::rgba(0.945, 0.955, 0.95, 1.0),
        foreground: Color::rgba(0.075, 0.145, 0.145, 1.0),
        accent: Color::rgba(0.015, 0.365, 0.295, 1.0),
        ..ThemeTokens::light()
    };
    let config = AppConfig::default()
        .title("Astra UI — OxiTeX")
        .size(820.0, 510.0)
        .min_size(660.0, 460.0)
        .theme(theme.clone());

    run_app(config, move || {
        let input = source.get();
        let formula = math(&input).font_size(size.get().round());
        let formula = if inline.get() {
            formula.inline()
        } else {
            formula.display()
        };
        let hint = formula
            .layout()
            .err()
            .map(|error| diagnostic(&input, error));
        let mut examples = row![10.0;];
        for &(name, tex) in EXAMPLES {
            let selected = input == tex;
            let style = if selected {
                ButtonStyle::Primary
            } else {
                ButtonStyle::Secondary
            };
            examples = examples.push(
                button(name)
                    .style(style)
                    .selected(selected)
                    .height(42.0)
                    .flex_grow(1.0)
                    .on_click(move || source.set(tex.to_owned())),
            );
        }

        col![20.0;
            row![12.0;
                math(r"\sum").font_size(21.0).size(42.0, 42.0)
                    .foreground(Color::WHITE).background(theme.accent).rounded(10.0)
                    .role(SemanticsRoleTag::Group).a11y_label(""),
                txt!("OxiTeX").font_size(25.0).bold().flex_grow(1.0),
                switch_bind("Inline style", inline).height(42.0),
                slider_bind(size, 18.0, 56.0).size(130.0, 40.0).a11y_label("Font size"),
                txt!("{:.0} px", size.get()).mono().width(48.0),
            ].align_items(CrossAlign::Center).fill_width(),
            formula.text_align(TextAlignMode::Center)
                .pad(18.0).rounded(12.0).background(theme.surface)
                .height(160.0).flex_grow(1.0).fill_width(),
            col![10.0;
                row![12.0;
                    txt!("LaTeX source").semibold(),
                    text(hint.unwrap_or_default()).font_size(13.0)
                        .foreground([0.61, 0.1, 0.06, 1.0]).ellipsis(),
                ].align_items(CrossAlign::Center).fill_width(),
                text_field_bind("Enter a formula", source).mono().text_size(16.0)
                    .a11y_label("LaTeX source").height(48.0).fill_width(),
            ].fill_width(),
            col![10.0; txt!("Examples").semibold(), examples.fill_width()].fill_width(),
        ]
        .pad(28.0)
        .fill_max_size()
    });
}
