//! Safe-Rust application security and reverse-engineering resistance primitives.
//!
//! All APIs obey `#![forbid(unsafe_code)]`:
//! - [`SecretBytes`] / [`SecretString`]: redacted `Debug` + deterministic zero-on-`Drop`.
//! - [`deobf_xor`]: lightweight compile-time/runtime string masking to keep literals out of
//!   plaintext `strings(1)` dumps (deterrent only; never replaces server-side secrets).
//! - [`ct_eq`]: constant-time byte slice equality to avoid timing side-channels.
//! - [`sha256`] / [`sha256_hex`]: pure-Rust FIPS 180-4 SHA-256 for integrity verification.
//! - [`inspect_runtime_environment`]: safe-Rust anti-debug / preload-injection heuristics.

use std::fmt;
use std::hint::black_box;

/// Secret byte buffer that redacts `Debug` output and wipes memory on `Drop`.
#[derive(Clone, PartialEq, Eq)]
pub struct SecretBytes {
    buf: Vec<u8>,
}

impl SecretBytes {
    #[must_use]
    pub fn new(bytes: impl Into<Vec<u8>>) -> Self {
        Self { buf: bytes.into() }
    }

    #[must_use]
    pub fn expose(&self) -> &[u8] {
        &self.buf
    }

    #[must_use]
    pub fn len(&self) -> usize {
        self.buf.len()
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.buf.is_empty()
    }

    #[must_use]
    pub fn ct_eq(&self, other: &[u8]) -> bool {
        ct_eq(&self.buf, other)
    }
}

impl fmt::Debug for SecretBytes {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("[REDACTED]")
    }
}

impl Drop for SecretBytes {
    fn drop(&mut self) {
        wipe_bytes(&mut self.buf);
    }
}

/// Secret UTF-8 string wrapper that redacts `Debug` output and wipes memory on `Drop`.
#[derive(Clone, PartialEq, Eq)]
pub struct SecretString {
    inner: SecretBytes,
}

impl SecretString {
    #[must_use]
    pub fn new(s: impl Into<String>) -> Self {
        Self {
            inner: SecretBytes::new(s.into().into_bytes()),
        }
    }

    #[must_use]
    pub fn expose(&self) -> &str {
        std::str::from_utf8(self.inner.expose()).unwrap_or("")
    }

    #[must_use]
    pub fn ct_eq(&self, other: &str) -> bool {
        self.inner.ct_eq(other.as_bytes())
    }
}

impl fmt::Debug for SecretString {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("[REDACTED]")
    }
}

/// Overwrites every byte in `buf` with `0` and uses [`black_box`] to discourage dead-store removal.
pub fn wipe_bytes(buf: &mut [u8]) {
    for b in buf.iter_mut() {
        *b = 0;
        black_box(&*b);
    }
    black_box(buf);
}

/// Constant-time equality comparison for tokens, digests, and license keys.
#[must_use]
pub fn ct_eq(a: &[u8], b: &[u8]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    let mut diff = 0u8;
    for (&x, &y) in a.iter().zip(b.iter()) {
        diff |= x ^ y;
    }
    black_box(diff) == 0
}

/// Encodes plaintext bytes with a repeating keystream derived from `key` (deterrent against `strings`).
#[must_use]
pub fn xor_mask(input: &[u8], key: &[u8]) -> Vec<u8> {
    if key.is_empty() {
        return input.to_vec();
    }
    input
        .iter()
        .enumerate()
        .map(|(i, &b)| b ^ key[i % key.len()] ^ ((i.wrapping_mul(37)) as u8))
        .collect()
}

/// Decodes bytes masked with [`xor_mask`] into a [`SecretBytes`] that wipes itself on `Drop`.
#[must_use]
pub fn deobf_xor(masked: &[u8], key: &[u8]) -> SecretBytes {
    SecretBytes::new(xor_mask(masked, key))
}

/// Decodes masked UTF-8 bytes into a [`SecretString`] that wipes itself on `Drop`.
#[must_use]
pub fn deobf_xor_string(masked: &[u8], key: &[u8]) -> Option<SecretString> {
    let raw = xor_mask(masked, key);
    let s = String::from_utf8(raw).ok()?;
    Some(SecretString::new(s))
}

/// Runtime integrity/anti-analysis observations gathered using safe OS interfaces.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SecurityReport {
    /// True when Linux `/proc/self/status` reports a non-zero `TracerPid`.
    pub tracer_attached: bool,
    /// Suspicious dynamic-linker or instrumentation environment variables detected.
    pub suspicious_env_keys: Vec<String>,
}

impl SecurityReport {
    /// Returns `true` if no tracer or suspicious injection environment variables were detected.
    #[must_use]
    pub fn is_clean(&self) -> bool {
        !self.tracer_attached && self.suspicious_env_keys.is_empty()
    }
}

const SUSPICIOUS_ENV_VARS: &[&str] = &[
    "LD_PRELOAD",
    "LD_DEBUG",
    "DYLD_INSERT_LIBRARIES",
    "DYLD_FRAMEWORK_PATH",
    "FRIDA_SCRIPT",
];

/// Inspects the current process for attached debuggers or dynamic-linker preload injection.
#[must_use]
pub fn inspect_runtime_environment() -> SecurityReport {
    let tracer_attached = detect_linux_tracer();
    let suspicious_env_keys = SUSPICIOUS_ENV_VARS
        .iter()
        .filter(|name| std::env::var_os(name).is_some_and(|v| !v.is_empty()))
        .map(|name| (*name).to_owned())
        .collect();
    SecurityReport {
        tracer_attached,
        suspicious_env_keys,
    }
}

fn detect_linux_tracer() -> bool {
    #[cfg(target_os = "linux")]
    {
        let Ok(status) = std::fs::read_to_string("/proc/self/status") else {
            return false;
        };
        parse_tracer_pid(&status).is_some_and(|pid| pid != 0)
    }
    #[cfg(not(target_os = "linux"))]
    {
        false
    }
}

/// Parses the numeric `TracerPid:` value from Linux `/proc/self/status` contents.
#[must_use]
pub fn parse_tracer_pid(proc_status: &str) -> Option<u32> {
    for line in proc_status.lines() {
        if let Some(rest) = line.strip_prefix("TracerPid:") {
            return rest.trim().parse::<u32>().ok();
        }
    }
    None
}

const SHA256_K: [u32; 64] = [
    0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4, 0xab1c5ed5,
    0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe, 0x9bdc06a7, 0xc19bf174,
    0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f, 0x4a7484aa, 0x5cb0a9dc, 0x76f988da,
    0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7, 0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967,
    0x27b70a85, 0x2e1b2138, 0x4d2c6dfc, 0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85,
    0xa2bfe8a1, 0xa81a664b, 0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070,
    0x19a4c116, 0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3,
    0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7, 0xc67178f2,
];

/// Pure-Rust FIPS 180-4 SHA-256 digest for integrity seals and asset verification.
#[must_use]
pub fn sha256(data: &[u8]) -> [u8; 32] {
    let mut h: [u32; 8] = [
        0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a,
        0x510e527f, 0x9b05688c, 0x1f83d9ab, 0x5be0cd19,
    ];
    let bit_len = (data.len() as u64).wrapping_mul(8);
    let mut msg = data.to_vec();
    msg.push(0x80);
    while (msg.len() % 64) != 56 {
        msg.push(0);
    }
    msg.extend_from_slice(&bit_len.to_be_bytes());

    for chunk in msg.as_chunks::<64>().0 {
        let mut w = [0u32; 64];
        for (i, word) in chunk.as_chunks::<4>().0.iter().enumerate() {
            w[i] = u32::from_be_bytes(*word);
        }
        for i in 16..64 {
            let s0 = w[i - 15].rotate_right(7) ^ w[i - 15].rotate_right(18) ^ (w[i - 15] >> 3);
            let s1 = w[i - 2].rotate_right(17) ^ w[i - 2].rotate_right(19) ^ (w[i - 2] >> 10);
            w[i] = w[i - 16]
                .wrapping_add(s0)
                .wrapping_add(w[i - 7])
                .wrapping_add(s1);
        }
        let [mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut hh] = h;
        for i in 0..64 {
            let s1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
            let ch = (e & f) ^ ((!e) & g);
            let t1 = hh
                .wrapping_add(s1)
                .wrapping_add(ch)
                .wrapping_add(SHA256_K[i])
                .wrapping_add(w[i]);
            let s0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
            let maj = (a & b) ^ (a & c) ^ (b & c);
            let t2 = s0.wrapping_add(maj);
            hh = g;
            g = f;
            f = e;
            e = d.wrapping_add(t1);
            d = c;
            c = b;
            b = a;
            a = t1.wrapping_add(t2);
        }
        h = [
            h[0].wrapping_add(a),
            h[1].wrapping_add(b),
            h[2].wrapping_add(c),
            h[3].wrapping_add(d),
            h[4].wrapping_add(e),
            h[5].wrapping_add(f),
            h[6].wrapping_add(g),
            h[7].wrapping_add(hh),
        ];
    }

    let mut out = [0u8; 32];
    for (i, word) in h.iter().enumerate() {
        out[i * 4..(i + 1) * 4].copy_from_slice(&word.to_be_bytes());
    }
    out
}

/// Lowercase hexadecimal SHA-256 digest.
#[must_use]
pub fn sha256_hex(data: &[u8]) -> String {
    let digest = sha256(data);
    let mut s = String::with_capacity(64);
    for b in digest {
        let _ = fmt::Write::write_fmt(&mut s, format_args!("{b:02x}"));
    }
    s
}

/// Verifies `data` against an expected lowercase hex SHA-256 digest in constant time.
#[must_use]
pub fn verify_sha256_hex(data: &[u8], expected_hex: &str) -> bool {
    let actual = sha256_hex(data);
    ct_eq(actual.as_bytes(), expected_hex.trim().to_ascii_lowercase().as_bytes())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn secret_redacts_debug_and_wipes() {
        let s = SecretString::new("top-secret-token");
        assert_eq!(format!("{s:?}"), "[REDACTED]");
        assert!(s.ct_eq("top-secret-token"));
        assert!(!s.ct_eq("top-secret-tokeN"));
        let mut raw = b"sensitive".to_vec();
        wipe_bytes(&mut raw);
        assert!(raw.iter().all(|&b| b == 0));
    }

    #[test]
    fn xor_mask_round_trips_and_hides_plaintext() {
        let key = b"astra-key";
        let plain = b"https://api.example.com/license";
        let masked = xor_mask(plain, key);
        assert_ne!(&masked, plain);
        let decoded = deobf_xor_string(&masked, key).unwrap();
        assert!(decoded.ct_eq("https://api.example.com/license"));
    }

    #[test]
    fn parse_tracer_pid_handles_clean_and_attached() {
        assert_eq!(parse_tracer_pid("Name:\tapp\nTracerPid:\t0\nUid:\t1000"), Some(0));
        assert_eq!(parse_tracer_pid("Name:\tapp\nTracerPid:\t4219\nUid:\t1000"), Some(4219));
        assert_eq!(parse_tracer_pid("Name:\tapp\n"), None);
    }

    #[test]
    fn sha256_matches_fips_180_4_vectors() {
        assert_eq!(
            sha256_hex(b""),
            "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
        );
        assert_eq!(
            sha256_hex(b"abc"),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
        assert!(verify_sha256_hex(
            b"abc",
            "BA7816BF8F01CFEA414140DE5DAE2223B00361A396177A9CB410FF61F20015AD"
        ));
        assert!(!verify_sha256_hex(b"abd", "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"));
    }
}
