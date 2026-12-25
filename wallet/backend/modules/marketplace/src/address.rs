// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! What may stand in the allow-list of a web mini app (`MKT-012`): an origin of `https` with a
//! host name of lower-case ASCII labels, and nothing else.

/// Names that never leave the own network.
const INNER: [&str; 6] = ["arpa", "home", "internal", "lan", "local", "localhost"];

/// Whether the text is such an origin. A wildcard, an IP address, a port, user information, a
/// path, another scheme, an upper-case letter and every name that needs more than ASCII, also
/// in its `xn--` form, are refused.
pub(crate) fn is_origin(text: &str) -> bool {
    let Some(host) = text.strip_prefix("https://") else {
        return false;
    };
    if host.len() > 253 {
        return false;
    }
    let label = |label: &str| {
        let letters = label
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-');
        letters
            && (1..=63).contains(&label.len())
            && !label.starts_with('-')
            && !label.ends_with('-')
            && !label.starts_with("xn--")
    };
    let labels: Vec<&str> = host.split('.').collect();
    let last = labels.last().copied().unwrap_or_default();
    // The last label has letters only, so that no form of an IP address passes.
    labels.len() >= 2
        && labels.iter().all(|part| label(part))
        && last.len() >= 2
        && last.bytes().all(|b| b.is_ascii_lowercase())
        && !INNER.contains(&last)
}

#[cfg(test)]
mod tests {
    use super::is_origin;

    // Verifies: MKT-012.
    #[test]
    fn only_a_plain_origin_passes() {
        assert!(is_origin("https://shop.example"));
        assert!(is_origin("https://a-1.pay.example"));
        for bad in [
            "https://*.shop.example",
            "https://192.168.0.1",
            "https://0x7f.0.0.1",
            "https://2130706433",
            "https://[::1]",
            "https://shop.example:8443",
            "https://user@shop.example",
            "https://shop.example/path",
            "https://shop.example?x=1",
            "https://shop.example#a",
            "https://shop.example.",
            "http://shop.example",
            "wss://shop.example",
            "https://Shop.example",
            "HTTPS://shop.example",
            "https://shоp.example",
            "https://xn--shp-8cd.example",
            "https://shop%2eexample.com",
            "https://localhost",
            "https://printer.local",
            "https://-a.example",
            "https://a..example",
            "https://",
        ] {
            assert!(!is_origin(bad), "{bad}");
        }
    }
}
