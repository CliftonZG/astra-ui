//! End to end: a devtools client drives a real `TestScene` over the loopback JSON-lines protocol.

use astra::prelude::*;
use astra::testing::TestScene;
use astra_devtools::{AutomationResponse, DevtoolsServer};
use std::io::{BufRead, BufReader, Write};
use std::net::TcpStream;
use std::thread::sleep;
use std::time::Duration;

fn ask(
    server: &DevtoolsServer,
    scene: &mut TestScene,
    client: &mut BufReader<TcpStream>,
    cmd: &str,
) -> AutomationResponse {
    writeln!(client.get_mut(), "{cmd}").expect("send");
    for _ in 0..400 {
        if server.poll(scene) > 0 {
            break;
        }
        sleep(Duration::from_millis(5));
    }
    let mut line = String::new();
    client.read_line(&mut line).expect("reply");
    serde_json::from_str(&line).expect("valid response")
}

#[test]
fn devtools_client_inspects_and_clicks_a_live_scene() {
    let mut scene = TestScene::new(Constraints {
        max_width: 320.0,
        max_height: 80.0,
    });
    scene.render(button("Save").on_click_id("save"));

    let server = DevtoolsServer::bind_loopback(0).expect("bind");
    let stream = TcpStream::connect(server.addr()).expect("connect");
    stream
        .set_read_timeout(Some(Duration::from_secs(5)))
        .expect("timeout");
    let mut client = BufReader::new(stream);

    let AutomationResponse::Nodes { nodes } = ask(
        &server,
        &mut scene,
        &mut client,
        r#"{"cmd":"query_nodes","filter":"Sav"}"#,
    ) else {
        panic!("expected nodes");
    };
    assert_eq!(nodes.len(), 1);
    assert_eq!(nodes[0].label, "Save");
    assert!(
        nodes[0].bounds[2] > 0.0,
        "bounds come from layout hit targets"
    );

    assert!(matches!(
        ask(
            &server,
            &mut scene,
            &mut client,
            r#"{"cmd":"click_label","label":"Save"}"#
        ),
        AutomationResponse::Ok { .. }
    ));
    assert!(matches!(
        ask(
            &server,
            &mut scene,
            &mut client,
            r#"{"cmd":"click_label","label":"Nope"}"#
        ),
        AutomationResponse::NotFound { .. }
    ));
    let AutomationResponse::Metrics {
        node_count,
        hit_target_count,
        ..
    } = ask(&server, &mut scene, &mut client, r#"{"cmd":"get_metrics"}"#)
    else {
        panic!("expected metrics");
    };
    assert!(node_count >= 1 && hit_target_count >= 1);
}

#[test]
fn devtools_supports_key_down_scroll_capture_screenshot_and_waker() {
    use astra::scroll::ScrollView;
    use astra::testing::ScreenshotCapture;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::sync::Arc;

    let mut scene = TestScene::new(Constraints {
        max_width: 240.0,
        max_height: 120.0,
    })
    .with_screenshot_handler(|dl, bounds, scale, _path| {
        Ok(ScreenshotCapture {
            width: (bounds.max_width * scale).round() as u32,
            height: (bounds.max_height * scale).round() as u32,
            pixel_hash: dl.commands.len() as u64,
        })
    });
    scene.render(
        VStack::new(4.0)
            .push(button("Run").on_click_id("run_cmd"))
            .push(
                ScrollView::vertical(220.0, 60.0, 240.0)
                    .scroll_id("out")
                    .push(text("log").size(220.0, 240.0)),
            ),
    );

    let wakes = Arc::new(AtomicUsize::new(0));
    let wakes_cb = Arc::clone(&wakes);
    let server = DevtoolsServer::bind_loopback_with_waker(0, move || {
        wakes_cb.fetch_add(1, Ordering::SeqCst);
    })
    .expect("bind");
    let stream = TcpStream::connect(server.addr()).expect("connect");
    stream
        .set_read_timeout(Some(Duration::from_secs(5)))
        .expect("timeout");
    let mut client = BufReader::new(stream);

    // KeyDown Tab focuses the button; Enter activates it with action name.
    assert!(matches!(
        ask(&server, &mut scene, &mut client, r#"{"cmd":"key_down","key":"Tab"}"#),
        AutomationResponse::Ok { .. }
    ));
    let AutomationResponse::Ok { message } =
        ask(&server, &mut scene, &mut client, r#"{"cmd":"key_down","key":"Enter"}"#)
    else {
        panic!("expected Ok on Enter");
    };
    assert!(message.contains("run_cmd"), "expected action in reply: {message}");

    // Scroll moves the ScrollView offset over loopback TCP.
    assert!(matches!(
        ask(
            &server,
            &mut scene,
            &mut client,
            r#"{"cmd":"scroll","x":40.0,"y":70.0,"dx":0.0,"dy":45.0}"#
        ),
        AutomationResponse::Ok { .. }
    ));
    assert!((scene.host.scroll_offset("out").1 - 45.0).abs() < 0.5);

    // CaptureScreenshot invokes the attached rasterizer callback.
    let AutomationResponse::Screenshot {
        width,
        height,
        pixel_hash,
        path,
    } = ask(
        &server,
        &mut scene,
        &mut client,
        r#"{"cmd":"capture_screenshot","path":"/tmp/test.png","scale":2.0}"#,
    )
    else {
        panic!("expected Screenshot response");
    };
    assert_eq!((width, height), (480, 240));
    assert!(pixel_hash > 0);
    assert_eq!(path.as_deref(), Some("/tmp/test.png"));
    assert!(wakes.load(Ordering::SeqCst) >= 1, "waker must have fired");
}
