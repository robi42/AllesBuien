//! Where a request may go: Buienradar over HTTPS, or the configured address.
//!
//! Most requests go to an address this app holds. Two kinds go where an answer
//! says: the radar's metadata names each frame's address, and any answer may be
//! a redirect. Followed unread, either could have this machine send requests to
//! itself, to its local network, or to anybody at all, the viewer's coordinates
//! included when it is the rain request that is forwarded.
//!
//! So both are held to one rule. Buienradar's domain, its subdomains included,
//! is allowed over HTTPS on the standard port. It is the domain rather than a
//! list of hosts, because which host serves a frame or answers for the rain is
//! Buienradar's to move, and HTTPS is what makes the name worth trusting: a name
//! that resolves to a private address reaches a server without Buienradar's
//! certificate, and the request is never sent. The other place allowed is the
//! configured address's own scheme, host and port, so an override that points at
//! a local stub reaches that stub and, like the shipped address, Buienradar.

use reqwest::{Url, redirect::Policy};

const BUIENRADAR: &str = "buienradar.nl";

/// A redirect that left the places a client may go.
#[derive(Debug, thiserror::Error)]
#[error("the redirect leads away from Buienradar")]
struct ForeignRedirect;

/// The places one client may send a request.
#[derive(Debug, Clone, Default)]
pub struct Destinations {
    configured: Option<Url>,
}

impl Destinations {
    /// Buienradar and nothing else, for a client whose address has no override.
    #[must_use]
    pub fn buienradar() -> Self {
        Self::default()
    }

    /// Buienradar, and the host `address` names. An address that does not parse
    /// adds nothing, and its requests fail on their own.
    #[must_use]
    pub fn configured(address: &str) -> Self {
        Self {
            configured: Url::parse(address).ok(),
        }
    }

    /// Whether a request may be sent to `address`; one that does not parse may not.
    #[must_use]
    pub fn allow(&self, address: &str) -> bool {
        Url::parse(address).is_ok_and(|url| self.allow_url(&url))
    }

    fn allow_url(&self, url: &Url) -> bool {
        is_buienradar(url)
            || self
                .configured
                .as_ref()
                .is_some_and(|configured| same_server(configured, url))
    }

    /// Follows a redirect only to a place a request may be sent, and otherwise
    /// fails the request. Reqwest's own limit of ten hops still applies, which a
    /// custom policy has to ask for.
    #[must_use]
    pub fn redirect_policy(&self) -> Policy {
        let destinations = self.clone();
        Policy::custom(move |attempt| {
            if destinations.allow_url(attempt.url()) {
                Policy::default().redirect(attempt)
            } else {
                attempt.error(ForeignRedirect)
            }
        })
    }
}

/// The URL parser has already lowercased the host and dropped a default port.
fn is_buienradar(url: &Url) -> bool {
    url.scheme() == "https"
        && url.port().is_none()
        && url
            .host_str()
            .and_then(|host| host.strip_suffix(BUIENRADAR))
            .is_some_and(|subdomain| subdomain.is_empty() || subdomain.ends_with('.'))
}

fn same_server(configured: &Url, url: &Url) -> bool {
    configured.has_host()
        && configured.scheme() == url.scheme()
        && configured.host_str() == url.host_str()
        && configured.port_or_known_default() == url.port_or_known_default()
}

#[cfg(test)]
mod tests {
    use super::Destinations;
    use crate::config::{DEFAULT_FEED_URL, DEFAULT_RADAR_URL, DEFAULT_RAINTEXT_URL};

    #[test]
    fn every_address_buienradar_answers_from_is_allowed() {
        // Given: the shipped addresses, and the two their redirects led to on
        // 12 December 2026.
        let destinations = Destinations::buienradar();

        // When / Then
        for address in [
            DEFAULT_FEED_URL,
            DEFAULT_RAINTEXT_URL,
            DEFAULT_RADAR_URL,
            "https://image-cdn.buienradar.nl/br-processing/image-api/frame.png",
            "https://gadgets.buienradar.nl/data/raintext/?lat=52.37&lon=4.84",
            "https://buienradar.nl/",
            "HTTPS://CDN.Buienradar.NL:443/icon.png",
        ] {
            assert!(destinations.allow(address), "{address}");
        }
    }

    #[test]
    fn everything_else_is_refused() {
        // Given
        let destinations = Destinations::configured(DEFAULT_RADAR_URL);

        // When / Then
        for address in [
            // The machine, its network, and a cloud host's metadata service.
            "http://127.0.0.1:8080/",
            "https://127.0.0.1/",
            "https://localhost/",
            "https://[::1]/",
            "https://192.168.1.1/",
            "http://169.254.169.254/latest/meta-data/",
            // Names that only look like Buienradar's.
            "https://evilbuienradar.nl/",
            "https://buienradar.nl.example/",
            "https://image.buienradar.nl@127.0.0.1/",
            "https://example.com/image.buienradar.nl",
            // Buienradar's name without the HTTPS that proves it, or on a port
            // it does not serve.
            "http://image.buienradar.nl/frame.png",
            "https://image.buienradar.nl:8443/frame.png",
            // No address at all.
            "file:///etc/passwd",
            "data:text/plain,buienradar.nl",
            "/frame.png",
            "",
        ] {
            assert!(!destinations.allow(address), "{address}");
        }
    }

    #[test]
    fn an_override_adds_its_own_server_and_no_other() {
        // Given: a local stub, as the endpoint overrides are for.
        let destinations = Destinations::configured("http://127.0.0.1:9000/2.0");

        // When / Then
        assert!(destinations.allow("http://127.0.0.1:9000/frame.png"));
        assert!(destinations.allow(DEFAULT_RADAR_URL));
        for address in [
            "http://127.0.0.1:9001/frame.png",
            "https://127.0.0.1:9000/frame.png",
            "http://127.0.0.2:9000/frame.png",
            "http://127.0.0.1/frame.png",
        ] {
            assert!(!destinations.allow(address), "{address}");
        }
    }

    #[test]
    fn an_override_without_a_host_adds_nothing() {
        // Given / When / Then
        for address in ["not a URL", "", "data:text/plain,stub"] {
            let destinations = Destinations::configured(address);
            assert!(!destinations.allow(address), "{address}");
            assert!(destinations.allow(DEFAULT_RADAR_URL), "{address}");
        }
    }
}
