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
