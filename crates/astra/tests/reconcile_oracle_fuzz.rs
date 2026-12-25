//! Deterministic oracle fuzzer for Astra's keyed reconciliation, layout caching, and hit-testing.
//!
//! Inspired by Dioxus's DOM oracle fuzzers: mutates a keyed widget list through 200 seeded
//! random operations and asserts on every frame that the incremental `TestScene` matches a
//! fresh full mount (geometry, hit targets, finite bounds, and zero stale keys).

use astra::prelude::*;
use astra::testing::TestScene;

struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        let mut x = self.0;
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        self.0 = x;
        x
    }

    fn range(&mut self, upper: usize) -> usize {
        if upper == 0 {
            0
        } else {
            (self.next() as usize) % upper
        }
    }
}

fn viewport() -> Constraints {
    Constraints {
        max_width: 480.0,
        max_height: 600.0,
    }
}

fn build_list(items: &[(String, String)]) -> impl View {
    let mut list = vstack(4.0);
    for (key, label) in items {
        list = list.push(
            text_field(label.clone())
                .key(key.clone())
                .size(180.0, 28.0)
                .on_click_id(key.clone()),
        );
    }
    list
}

#[test]
fn oracle_fuzz_keyed_list_matches_fresh_mount_across_200_mutations() {
    let mut rng = Rng(0xA574_0F02_CAFE_BABE);
    let mut items: Vec<(String, String)> = vec![
        ("k0".into(), "Item 0".into()),
        ("k1".into(), "Item 1".into()),
        ("k2".into(), "Item 2".into()),
    ];
    let mut next_key_id = 3usize;
    let mut inc = TestScene::new(viewport());
    let mut all_seen_keys: Vec<String> = items.iter().map(|(k, _)| k.clone()).collect();

    for step in 0..200 {
        match rng.range(5) {
            0 if items.len() < 12 => {
                // Insert at random index
                let key = format!("k{next_key_id}");
                let label = format!("Item {next_key_id}");
                next_key_id += 1;
                all_seen_keys.push(key.clone());
                let idx = rng.range(items.len() + 1);
                items.insert(idx, (key, label));
            }
            1 if !items.is_empty() => {
                // Remove random item
                let idx = rng.range(items.len());
                items.remove(idx);
            }
            2 if items.len() >= 2 => {
                // Swap two random items
                let a = rng.range(items.len());
                let b = rng.range(items.len());
                items.swap(a, b);
            }
            3 if !items.is_empty() => {
                // Mutate label of existing keyed item
                let idx = rng.range(items.len());
                items[idx].1 = format!("Updated-{step}");
            }
            4 if step % 37 == 0 => {
                // Occasional clear to stress empty-to-non-empty transitions
                items.clear();
            }
            _ => {}
        }

        inc.render(build_list(&items));
        let mut fresh = TestScene::new(viewport());
        fresh.render(build_list(&items));

        // Verify every live key matches fresh geometry and is finite.
        for (key, _) in &items {
            let inc_target = inc
                .host
                .hit_targets
                .target_by_action(key)
                .unwrap_or_else(|| panic!("step {step}: missing key {key} in incremental tree"));
            let fresh_target = fresh
                .host
                .hit_targets
                .target_by_action(key)
                .unwrap_or_else(|| panic!("step {step}: missing key {key} in fresh tree"));

            assert!(
                inc_target.rect.x.is_finite()
                    && inc_target.rect.y.is_finite()
                    && inc_target.rect.width.is_finite()
                    && inc_target.rect.height.is_finite(),
                "step {step}: non-finite rect for {key}: {:?}",
                inc_target.rect
            );
            assert!(
                (inc_target.rect.x - fresh_target.rect.x).abs() < 1e-3
                    && (inc_target.rect.y - fresh_target.rect.y).abs() < 1e-3
                    && (inc_target.rect.width - fresh_target.rect.width).abs() < 1e-3
                    && (inc_target.rect.height - fresh_target.rect.height).abs() < 1e-3,
                "step {step}: geometry drift for {key}: inc={:?} fresh={:?}",
                inc_target.rect,
                fresh_target.rect
            );
        }

        // Verify no removed key lingers in hit targets.
        for seen in &all_seen_keys {
            if !items.iter().any(|(k, _)| k == seen) {
                assert!(
                    inc.host.hit_targets.target_by_action(seen).is_none(),
                    "step {step}: stale key {seen} leaked in incremental hit_targets"
                );
            }
        }
    }
}

#[test]
fn oracle_fuzz_focused_key_survives_reorders_until_deleted() {
    let mut rng = Rng(0x1234_5678_9ABC_DEF0);
    let mut items: Vec<(String, String)> = (0..6)
        .map(|i| (format!("f{i}"), format!("Field {i}")))
        .collect();
    let mut scene = TestScene::new(viewport());
    scene.render(build_list(&items));

    let tracked_key = "f3".to_string();
    let tracked_id = scene
        .host
        .hit_targets
        .target_by_action(&tracked_key)
        .expect("tracked target")
        .id;
    scene.host.hit_targets.set_focus(Some(tracked_id));

    for _ in 0..40 {
        let a = rng.range(items.len());
        let b = rng.range(items.len());
        items.swap(a, b);
        let frame = scene.render(build_list(&items));
        let now_id = scene
            .host
            .hit_targets
            .target_by_action(&tracked_key)
            .expect("tracked key after reorder")
            .id;
        assert_eq!(now_id, tracked_id, "keyed node id must survive reorder");
        assert_eq!(
            frame.focused,
            Some(tracked_id),
            "focus must follow keyed node"
        );
    }

    items.retain(|(k, _)| k != &tracked_key);
    let after_delete = scene.render(build_list(&items));
    assert!(
        scene
            .host
            .hit_targets
            .target_by_action(&tracked_key)
            .is_none(),
        "deleted key must be removed from hit targets"
    );
    assert_ne!(
        after_delete.focused,
        Some(tracked_id),
        "focus must clear when keyed node is deleted"
    );
}
