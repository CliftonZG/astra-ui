//! Essential cross-platform app capability ports (OCP + Strategy) needed by
//! real iOS, Android, macOS, and Windows apps:
//! - [`SecureVaultPort`]: Keychain / Android Keystore / Windows Credential Locker
//! - [`BiometricAuthPort`]: Face ID / Touch ID / BiometricPrompt / Windows Hello
//! - [`ShareSheetPort`]: Native OS Share Sheet (`UIActivityViewController`, `ACTION_SEND`, `NSSharingServicePicker`)
//! - [`ConnectivityPort`]: Online/offline, Wi-Fi/Cellular/Ethernet, and metered network state
//! - [`LifecycleDeepLinkPort`]: Foreground/background lifecycle + Universal Links / App Links

use super::os_apis::OsApiError;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// OCP Strategy port for OS-backed encrypted secret storage
/// (macOS/iOS Keychain, Android Keystore, Windows DPAPI / Credential Locker).
pub trait SecureVaultPort {
    fn set_secret(&mut self, service: &str, key: &str, value: &[u8]) -> Result<(), OsApiError>;
    fn get_secret(&self, service: &str, key: &str) -> Result<Option<Vec<u8>>, OsApiError>;
    fn delete_secret(&mut self, service: &str, key: &str) -> Result<bool, OsApiError>;
}

/// Hardware biometric modality available on the host device.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum BiometricKind {
    #[default]
    None,
    Fingerprint,
    Face,
    Iris,
    PasscodeFallback,
}

/// OCP Strategy port for Face ID / Touch ID / Android BiometricPrompt / Windows Hello.
pub trait BiometricAuthPort {
    fn biometric_kind(&self) -> BiometricKind;
    fn is_available(&self) -> bool;
    fn authenticate(&mut self, reason: &str) -> Result<bool, OsApiError>;
}

/// Payload passed to the OS native share sheet.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum SharePayload {
    Text { title: Option<String>, text: String },
    Url { title: Option<String>, url: String },
    Files { title: Option<String>, paths: Vec<String> },
}

/// OCP Strategy port for invoking the native OS share sheet.
pub trait ShareSheetPort {
    fn share(&mut self, payload: &SharePayload) -> Result<(), OsApiError>;
}

/// Active network transport type.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum NetworkTransport {
    #[default]
    Offline,
    Wifi,
    Cellular,
    Ethernet,
    Other,
}

/// Current device network reachability snapshot.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct NetworkStatus {
    pub online: bool,
    pub transport: NetworkTransport,
    pub metered: bool,
}

/// OCP Strategy port for querying OS network reachability and metered status.
pub trait ConnectivityPort {
    fn network_status(&self) -> NetworkStatus;
}

/// Application foreground/background execution state.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum AppLifecycleState {
    #[default]
    ForegroundActive,
    ForegroundInactive,
    Background,
    Suspended,
}

/// OCP Strategy port for app lifecycle state and incoming deep links / Universal Links.
pub trait LifecycleDeepLinkPort {
    fn lifecycle_state(&self) -> AppLifecycleState;
    fn consume_pending_deep_links(&mut self) -> Vec<String>;
    fn registered_schemes(&self) -> Vec<String>;
}

/// Deterministic in-memory implementation of all five app capability ports for
/// cross-platform development and unit testing.
#[derive(Debug, Clone)]
pub struct MockAppCapabilities {
    secrets: BTreeMap<(String, String), Vec<u8>>,
    pub biometric: BiometricKind,
    pub biometric_succeeds: bool,
    pub auth_prompts: Vec<String>,
    pub shared_items: Vec<SharePayload>,
    pub network: NetworkStatus,
    pub lifecycle: AppLifecycleState,
    pub pending_deep_links: Vec<String>,
    pub url_schemes: Vec<String>,
}

impl Default for MockAppCapabilities {
    fn default() -> Self {
        Self {
            secrets: BTreeMap::new(),
            biometric: BiometricKind::Fingerprint,
            biometric_succeeds: true,
            auth_prompts: Vec::new(),
            shared_items: Vec::new(),
            network: NetworkStatus {
                online: true,
                transport: NetworkTransport::Wifi,
                metered: false,
            },
            lifecycle: AppLifecycleState::ForegroundActive,
            pending_deep_links: Vec::new(),
            url_schemes: vec!["astra".into()],
        }
    }
}

impl SecureVaultPort for MockAppCapabilities {
    fn set_secret(&mut self, service: &str, key: &str, value: &[u8]) -> Result<(), OsApiError> {
        if service.is_empty() || key.is_empty() {
            return Err(OsApiError::InvalidArgument(
                "service and key must be non-empty".into(),
            ));
        }
        self.secrets
            .insert((service.to_string(), key.to_string()), value.to_vec());
        Ok(())
    }

    fn get_secret(&self, service: &str, key: &str) -> Result<Option<Vec<u8>>, OsApiError> {
        Ok(self
            .secrets
            .get(&(service.to_string(), key.to_string()))
            .cloned())
    }

    fn delete_secret(&mut self, service: &str, key: &str) -> Result<bool, OsApiError> {
        Ok(self
            .secrets
            .remove(&(service.to_string(), key.to_string()))
            .is_some())
    }
}

impl BiometricAuthPort for MockAppCapabilities {
    fn biometric_kind(&self) -> BiometricKind {
        self.biometric
    }

    fn is_available(&self) -> bool {
        self.biometric != BiometricKind::None
    }

    fn authenticate(&mut self, reason: &str) -> Result<bool, OsApiError> {
        if !self.is_available() {
            return Err(OsApiError::Unsupported("biometrics unavailable".into()));
        }
        self.auth_prompts.push(reason.to_string());
        Ok(self.biometric_succeeds)
    }
}

impl ShareSheetPort for MockAppCapabilities {
    fn share(&mut self, payload: &SharePayload) -> Result<(), OsApiError> {
        self.shared_items.push(payload.clone());
        Ok(())
    }
}

impl ConnectivityPort for MockAppCapabilities {
    fn network_status(&self) -> NetworkStatus {
        self.network
    }
}

impl LifecycleDeepLinkPort for MockAppCapabilities {
    fn lifecycle_state(&self) -> AppLifecycleState {
        self.lifecycle
    }

    fn consume_pending_deep_links(&mut self) -> Vec<String> {
        std::mem::take(&mut self.pending_deep_links)
    }

    fn registered_schemes(&self) -> Vec<String> {
        self.url_schemes.clone()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mock_app_capabilities_covers_vault_biometrics_share_network_and_deeplinks() {
        let mut cap = MockAppCapabilities::default();

        cap.set_secret("astra.bank", "refresh_token", b"tok_123").unwrap();
        assert_eq!(
            cap.get_secret("astra.bank", "refresh_token").unwrap(),
            Some(b"tok_123".to_vec())
        );
        assert!(cap.delete_secret("astra.bank", "refresh_token").unwrap());

        assert!(cap.is_available());
        assert!(cap.authenticate("Unlock Vault").unwrap());
        assert_eq!(cap.auth_prompts, vec!["Unlock Vault"]);

        cap.share(&SharePayload::Url {
            title: Some("Astra UI".into()),
            url: "https://example.com".into(),
        })
        .unwrap();
        assert_eq!(cap.shared_items.len(), 1);

        assert!(cap.network_status().online);
        assert_eq!(cap.lifecycle_state(), AppLifecycleState::ForegroundActive);

        cap.pending_deep_links.push("astra://alarm/wake_7am".into());
        assert_eq!(
            cap.consume_pending_deep_links(),
            vec!["astra://alarm/wake_7am"]
        );
        assert!(cap.consume_pending_deep_links().is_empty());
    }
}
