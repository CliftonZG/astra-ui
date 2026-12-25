//! System preferences, custom window chrome, drag-and-drop payloads, and notification ports.

use crate::window::SafeAreaInsets;
use serde::{Deserialize, Serialize};

/// OS-level accessibility and appearance preferences mirrored to the UI layer.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct SystemPreferences {
    pub reduce_transparency: bool,
    pub reduce_motion: bool,
    pub high_contrast: bool,
    pub font_scale: f32,
    pub dark_mode: bool,
}

impl Default for SystemPreferences {
    fn default() -> Self {
        Self {
            reduce_transparency: false,
            reduce_motion: false,
            high_contrast: false,
            font_scale: 1.0,
            dark_mode: false,
        }
    }
}

impl SystemPreferences {
    /// Returns `font_scale` clamped to a safe rendering range (`0.5..=4.0`),
    /// defaulting to `1.0` for non-finite values.
    pub fn clamped_font_scale(&self) -> f32 {
        if self.font_scale.is_finite() {
            self.font_scale.clamp(0.5, 4.0)
        } else {
            1.0
        }
    }
}

/// Configuration describing custom titlebar geometry and window control insets.
#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
pub struct WindowChrome {
    pub custom_titlebar: bool,
    pub titlebar_height: f32,
    pub traffic_light_insets: SafeAreaInsets,
    pub drag_region_height: f32,
}

impl WindowChrome {
    /// Returns the effective top inset reserved for custom titlebar chrome.
    pub fn content_top_inset(&self) -> f32 {
        if self.custom_titlebar {
            self.titlebar_height.max(self.traffic_light_insets.top)
        } else {
            0.0
        }
    }
}

/// Cross-platform payload carried by drag-and-drop operations.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum DragDropPayload {
    Text(String),
    Files(Vec<String>),
    Uri(String),
    Custom { mime_type: String, bytes: Vec<u8> },
}

/// Declarative native notification request.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct NotificationRequest {
    pub id: String,
    pub title: String,
    pub body: String,
    pub silent: bool,
}

/// OCP port for native OS notification dispatch.
pub trait NotificationPort {
    fn is_permitted(&self) -> bool;
    fn show(&mut self, request: &NotificationRequest) -> bool;
    fn dismiss(&mut self, id: &str);
}

#[cfg(test)]
mod tests {
    use super::*;

    struct MockNotifications {
        permitted: bool,
        shown: Vec<NotificationRequest>,
        dismissed: Vec<String>,
    }

    impl NotificationPort for MockNotifications {
        fn is_permitted(&self) -> bool {
            self.permitted
        }

        fn show(&mut self, request: &NotificationRequest) -> bool {
            if !self.permitted {
                return false;
            }
            self.shown.push(request.clone());
            true
        }

        fn dismiss(&mut self, id: &str) {
            self.dismissed.push(id.to_owned());
        }
    }

    #[test]
    fn system_preferences_defaults_and_clamps_font_scale() {
        let mut prefs = SystemPreferences::default();
        assert_eq!(prefs.font_scale, 1.0);
        assert!(!prefs.dark_mode);
        assert!(!prefs.reduce_motion);
        assert!(!prefs.reduce_transparency);
        assert!(!prefs.high_contrast);

        prefs.font_scale = 0.1;
        assert_eq!(prefs.clamped_font_scale(), 0.5);
        prefs.font_scale = 9.0;
        assert_eq!(prefs.clamped_font_scale(), 4.0);
        prefs.font_scale = f32::NAN;
        assert_eq!(prefs.clamped_font_scale(), 1.0);
    }

    #[test]
    fn window_chrome_computes_top_inset_when_custom_titlebar_enabled() {
        let mut chrome = WindowChrome {
            custom_titlebar: false,
            titlebar_height: 32.0,
            traffic_light_insets: SafeAreaInsets {
                top: 28.0,
                right: 0.0,
                bottom: 0.0,
                left: 72.0,
            },
            drag_region_height: 32.0,
        };
        assert_eq!(chrome.content_top_inset(), 0.0);

        chrome.custom_titlebar = true;
        assert_eq!(chrome.content_top_inset(), 32.0);
        chrome.traffic_light_insets.top = 40.0;
        assert_eq!(chrome.content_top_inset(), 40.0);
    }

    #[test]
    fn drag_drop_payload_round_trips_serde() {
        let payloads = vec![
            DragDropPayload::Text("hello".into()),
            DragDropPayload::Files(vec!["a.png".into(), "b.txt".into()]),
            DragDropPayload::Uri("https://example.com".into()),
            DragDropPayload::Custom {
                mime_type: "application/octet-stream".into(),
                bytes: vec![1, 2, 3],
            },
        ];
        let json = serde_json::to_string(&payloads).unwrap();
        let decoded: Vec<DragDropPayload> = serde_json::from_str(&json).unwrap();
        assert_eq!(decoded, payloads);
    }

    #[test]
    fn notification_port_respects_permission_and_dismiss() {
        let req = NotificationRequest {
            id: "n1".into(),
            title: "Build done".into(),
            body: "All checks passed".into(),
            silent: false,
        };
        let mut port = MockNotifications {
            permitted: false,
            shown: Vec::new(),
            dismissed: Vec::new(),
        };
        assert!(!port.is_permitted());
        assert!(!port.show(&req));

        port.permitted = true;
        assert!(port.show(&req));
        assert_eq!(port.shown.len(), 1);
        port.dismiss("n1");
        assert_eq!(port.dismissed, vec!["n1"]);
    }
}
