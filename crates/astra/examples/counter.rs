use astra::prelude::*;
use astra_reactive::ReactiveRuntime;

#[component]
fn counter(count: i32) -> impl View {
    VStack::new(16.0)
        .push(Text::new("My Counter").font_size(28.0).bold())
        .push(Text::new(format!("Count: {count}")).font_size(20.0))
        .push(Button::new("Increment").style(ButtonStyle::Primary))
        .padding(24.0)
        .width_fill()
}

fn main() {
    let rt = ReactiveRuntime::new();
    let count = Signal::new(&rt, 0);
    count.update(|n| *n += 1);

    let mut app = AstraApp::new(ThemeTokens::dark(), StyleSheet::default());
    let frame = app.mount_and_render(
        counter(count.get()),
        Constraints {
            max_width: 800.0,
            max_height: 600.0,
        },
    );
    let cached = app.render_frame(
        1,
        Constraints {
            max_width: 800.0,
            max_height: 600.0,
        },
    );

    println!("Astra UI Counter mounted!");
    println!("Frame 1: {frame:?}");
    println!("Frame 2 (cached): {cached:?}");
}
