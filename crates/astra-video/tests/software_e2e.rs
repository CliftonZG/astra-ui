//! End-to-end integration test proving:
//! `VideoPlayer` / `MockVideoBackend` -> `submit_video_frame` -> `DrawCommand::VideoSurface`
//! -> `astra-render-software` `RgbaCanvas` renders non-empty pixels.

use astra_render::{DisplayList, Rect, VideoFit, VideoPixelFormat};
use astra_render_software::{remove_cached_video_surface, RgbaCanvas};
use astra_video::{MockVideoBackend, MockVideoConfig, VideoController, VideoPlayer, VideoSource};

#[test]
fn video_player_mock_backend_renders_non_empty_pixels_on_software_canvas() {
    let bg = [12, 14, 18, 255];

    for format in [VideoPixelFormat::Rgba8, VideoPixelFormat::Nv12] {
        let cfg = MockVideoConfig {
            width: 32,
            height: 16,
            fps: 30,
            duration_ms: 1_000,
            format,
        };
        let backend = MockVideoBackend::new(cfg);
        let mut player = VideoPlayer::new(VideoController::new(backend));
        player.set_fit(VideoFit::Contain);
        player.open(&VideoSource::Procedural).expect("open");
        player.play().expect("play");

        // Tick submits the decoded frame to `astra_render::submit_video_frame`.
        assert!(player.tick(), "expected mock backend to submit a frame for {format:?}");

        let mut dl = DisplayList::new();
        dl.push(player.draw_command(Rect::new(4.0, 4.0, 56.0, 40.0)));

        let mut canvas = RgbaCanvas::new(64, 48, bg);
        canvas.render(&dl, 1.0);

        let non_bg_pixels = canvas
            .pixels
            .as_chunks::<4>()
            .0
            .iter()
            .filter(|px| **px != bg)
            .count();
        assert!(
            non_bg_pixels > 0,
            "expected non-empty rendered video pixels for {format:?}"
        );

        // Outside the video rect stays untouched background.
        assert_eq!(canvas.pixel(0, 0), bg);
        assert_eq!(canvas.pixel(63, 47), bg);

        let _ = remove_cached_video_surface(player.surface_id());
    }
}
