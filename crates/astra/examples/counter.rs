use astra::prelude::*;

#[component]
fn counter(count: CxSignal<i32>) -> impl View {
    col![16.;
        text("My Counter").font_size(28.).bold(),
        txt!("Count: {}", count.get()).font_size(20.),
        button("Increment").style(ButtonStyle::Primary).on_click(move || count.update(|n| *n += 1)),
    ]
    .pad(24.)
    .fill_width()
}

fn main() {
    let count = signal(0);
    let mut app = AstraApp::new(ThemeTokens::dark(), StyleSheet::default());
    let bounds = Constraints {
        max_width: 800.,
        max_height: 600.,
    };
    let frame = app.reconcile_and_render(counter(count), bounds);
    let cached = app
        .refresh(bounds)
        .expect("mount the counter before refreshing it");
    assert_eq!((cached.layouts_recomputed, cached.nodes_repainted), (0, 0));

    println!("Astra UI Counter mounted!");
    println!("Frame 1: {frame:?}");
    println!("Frame 2 (cached): {cached:?}");
}
