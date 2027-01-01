// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! One message of an external system. It is answered with 200 only by the word of the part
//! `connector`, which says so when the message is stored; in every other case the sender
//! repeats it.

use std::fmt::Write as _;
use std::sync::Arc;

use aws_lc_rs::digest::{SHA256, digest};
use hyper::{HeaderMap, Method};
use kit_wire::base64;
use kit_wire::public::{Arrived, Handler, Reply};
use kit_wire::seal::seal;
use serde_json::{Value, json};

use crate::paths::{Path, Paths};

/// What the seal for the connector program is for.
pub(crate) const FOR_PROGRAM: &[u8] = b"wallet callback";
/// What the seal for the watch is for.
pub(crate) const FOR_WATCH: &[u8] = b"wallet callback original";
/// The most bytes of a message. Sealed and written as text it still fits one call between parts.
pub(crate) const MOST: usize = 720 * 1024;
/// The most bytes of the values of all registered headers together.
const MOST_HEADERS: usize = 8_192;
/// The longest text of one sealed part; a multiple of four, so that each part stands for
/// itself.
const PART: usize = 60_000;

/// A message on its way to the part `connector`.
pub(crate) struct Handed {
    /// The body of `connector.ReceiveCallback`.
    pub(crate) request: Value,
}

/// The part `connector`.
pub(crate) trait Onward: Send + Sync + 'static {
    /// Its answer for the sender; nothing if it gave none.
    fn hand(&self, handed: Handed) -> impl Future<Output = Option<Reply>> + Send;
}

/// The store of originals that only the watch can read.
pub(crate) trait Originals: Send + Sync + 'static {
    /// Keeps an original, sealed for the watch, under the hash of the message. True only when
    /// it is kept for good.
    fn keep(&self, hash: &str, sealed: Vec<u8>) -> impl Future<Output = bool> + Send;
}

/// The handler of the program.
pub(crate) struct Taker<N, O> {
    /// The addresses.
    pub(crate) paths: Arc<Paths>,
    /// The public key of the watch for originals.
    pub(crate) watch: [u8; 32],
    /// Where a message goes.
    pub(crate) onward: N,
    /// Where its original goes before.
    pub(crate) originals: O,
}

fn hash(bytes: &[u8]) -> String {
    let hash = digest(&SHA256, bytes);
    hash.as_ref().iter().fold(String::new(), |mut hex, byte| {
        let _ = write!(hex, "{byte:02x}");
        hex
    })
}

/// The registered headers with their values. One that is no text or too long makes the message
/// one that nobody can prove.
fn registered(path: &Path, headers: &HeaderMap) -> Option<Vec<(String, String)>> {
    let mut all = Vec::new();
    for name in &path.headers {
        for value in headers.get_all(name) {
            all.push((name.clone(), value.to_str().ok()?.to_owned()));
        }
    }
    let sizes = all.iter().map(|(name, value)| [name.len(), value.len()]);
    let size = sizes.flatten().fold(0_usize, usize::saturating_add);
    (size <= MOST_HEADERS && all.len() <= path.headers.len().saturating_mul(2)).then_some(all)
}

/// The message as one text of bytes: the length of the head in four bytes, the head as JSON, and
/// then the exact bytes of the content.
fn frame(head: &Value, body: &[u8]) -> Option<Vec<u8>> {
    let head = head.to_string().into_bytes();
    let length = u32::try_from(head.len()).ok()?.to_be_bytes();
    Some([&length[..], &head, body].concat())
}

/// What a seal is bound to: the address, the message and its time.
fn bound(path: &str, hash: &str, at: &str) -> Vec<u8> {
    format!("{path}\n{hash}\n{at}").into_bytes()
}

impl<N: Onward, O: Originals> Taker<N, O> {
    async fn take(&self, arrived: Arrived) -> Option<Reply> {
        let code = arrived.path.strip_prefix("/c/")?;
        let path = self.paths.get(code)?;
        let Some(headers) = registered(path, &arrived.headers) else {
            return Some(Reply::plain(401));
        };
        let media = arrived.headers.get("content-type");
        let media = media
            .and_then(|m| m.to_str().ok())
            .filter(|m| m.len() <= 100);
        let (hash, at) = (hash(&arrived.body), arrived.at.to_string());
        let head = json!({
            "media_type": media.unwrap_or_default(),
            "headers": headers,
            "received_at": at,
        });
        let (raw, place) = (frame(&head, &arrived.body)?, bound(code, &hash, &at));
        let original = seal(&self.watch, FOR_WATCH, &place, &raw);
        let sealed = seal(&path.program, FOR_PROGRAM, &place, &raw);
        let (Some(original), Some(sealed)) = (original, sealed) else {
            return Some(Reply::plain(503));
        };
        // Nothing is handed on whose original is not kept (`CNX-040`).
        if !self.originals.keep(&hash, original).await {
            return Some(Reply::plain(503));
        }
        let sealed = base64::write(&sealed);
        let parts: Vec<&str> = sealed
            .as_bytes()
            .chunks(PART)
            .map(|part| core::str::from_utf8(part).unwrap_or_default())
            .collect();
        let request = json!({
            "callback_path": code,
            "sender_address": arrived.from.to_string(),
            "sealed_parts": parts,
            "raw_hash": hash,
            "received_at": at,
        });
        let answer = self.onward.hand(Handed { request }).await;
        Some(answer.unwrap_or_else(|| Reply::plain(503)))
    }
}

impl<N: Onward, O: Originals> Handler for Taker<N, O> {
    fn most(&self, method: &Method, path: &str) -> Option<usize> {
        let known = path
            .strip_prefix("/c/")
            .and_then(|code| self.paths.get(code));
        (method == Method::POST && known.is_some()).then_some(MOST)
    }

    async fn answer(&self, arrived: Arrived) -> Reply {
        let taken = self.take(arrived).await;
        taken.unwrap_or_else(|| Reply::plain(404))
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, reason = "a test fails loudly")]

    use std::sync::Mutex;
    use std::sync::atomic::{AtomicBool, Ordering};

    use kit_wire::seal::open;
    use rustls::crypto::aws_lc_rs::hpke::DH_KEM_X25519_HKDF_SHA256_AES_256;
    use rustls::crypto::hpke::Hpke as _;

    use super::*;

    const PATH: &str = "aaaaaaaaaaaaaaaaaaaaaa";

    #[derive(Default)]
    struct World {
        kept: Mutex<Vec<(String, Vec<u8>)>>,
        handed: Mutex<Vec<Value>>,
        full: AtomicBool,
        silent: AtomicBool,
    }

    impl Onward for Arc<World> {
        fn hand(&self, handed: Handed) -> impl Future<Output = Option<Reply>> + Send {
            assert!(
                !self.kept.lock().unwrap().is_empty(),
                "the original comes first"
            );
            self.handed.lock().unwrap().push(handed.request);
            let answer = (!self.silent.load(Ordering::SeqCst)).then(|| Reply::plain(200));
            core::future::ready(answer)
        }
    }

    impl Originals for Arc<World> {
        fn keep(&self, hash: &str, sealed: Vec<u8>) -> impl Future<Output = bool> + Send {
            self.kept.lock().unwrap().push((hash.to_owned(), sealed));
            core::future::ready(!self.full.load(Ordering::SeqCst))
        }
    }

    type Stage = (
        Taker<Arc<World>, Arc<World>>,
        Arc<World>,
        [u8; 32],
        [u8; 32],
    );

    fn stage() -> Stage {
        let pair = || {
            let pair = DH_KEM_X25519_HKDF_SHA256_AES_256.generate_key_pair();
            let (public, private) = pair.unwrap();
            let private: [u8; 32] = private.secret_bytes().try_into().unwrap();
            (<[u8; 32]>::try_from(public.0).unwrap(), private)
        };
        let ((program, program_secret), (watch, watch_secret)) = (pair(), pair());
        let program = program.iter().fold(String::new(), |mut hex, byte| {
            let _ = write!(hex, "{byte:02x}");
            hex
        });
        let paths = Paths::read(&format!("{PATH} {program} x-time,x-signature")).unwrap();
        let world = Arc::new(World::default());
        let taker = Taker {
            paths: Arc::new(paths),
            watch,
            onward: world.clone(),
            originals: world.clone(),
        };
        (taker, world, program_secret, watch_secret)
    }

    fn message(path: &str, headers: &[(&'static str, &str)]) -> Arrived {
        let mut all = HeaderMap::new();
        for (name, value) in headers {
            all.append(*name, value.parse().unwrap());
        }
        Arrived {
            from: "192.0.2.7".parse().unwrap(),
            at: kit_ids::Instant::from_unix_millis(1_800_000_000_000).unwrap(),
            method: Method::POST,
            path: format!("/c/{path}"),
            query: None,
            headers: all,
            body: b"{\"name\":\"SECRET-PERSON\"}".as_slice().into(),
        }
    }

    // Verifies: CNX-040.
    #[tokio::test]
    async fn a_message_is_kept_for_the_watch_then_handed_on_and_opens_only_for_its_program() {
        let (taker, world, program, watch) = stage();
        let sent = [("x-time", "1"), ("cookie", "SECRET-COOKIE")];
        assert_eq!(taker.answer(message(PATH, &sent)).await.status, 200);
        let handed = world.handed.lock().unwrap().pop().unwrap();
        let (hash, original) = world.kept.lock().unwrap().pop().unwrap();
        assert!(!handed.to_string().contains("SECRET"));
        assert_eq!(handed.get("raw_hash").unwrap(), hash.as_str());
        assert_eq!(handed.get("sender_address").unwrap(), "192.0.2.7");
        let at = handed.get("received_at").unwrap().as_str().unwrap();
        let place = bound(PATH, &hash, at);
        let raw = open(&watch, FOR_WATCH, &place, &original).unwrap();
        let text = String::from_utf8(raw).unwrap();
        // Only what was registered is taken over.
        assert!(text.contains("x-time") && !text.contains("SECRET-COOKIE"));
        assert!(text.ends_with("{\"name\":\"SECRET-PERSON\"}"));
        // The program cannot open the original of the watch, nor the message of another address.
        assert!(open(&program, FOR_WATCH, &place, &original).is_none());
        assert!(open(&watch, FOR_WATCH, &bound("other", &hash, at), &original).is_none());
    }

    #[tokio::test]
    async fn what_is_not_kept_or_not_answered_is_never_acknowledged() {
        let (taker, world, ..) = stage();
        world.silent.store(true, Ordering::SeqCst);
        assert_eq!(taker.answer(message(PATH, &[])).await.status, 503);
        world.handed.lock().unwrap().clear();
        world.full.store(true, Ordering::SeqCst);
        assert_eq!(taker.answer(message(PATH, &[])).await.status, 503);
        assert!(world.handed.lock().unwrap().is_empty());
    }

    #[tokio::test]
    async fn another_address_method_or_header_reaches_nobody() {
        let (taker, world, ..) = stage();
        assert_eq!(taker.most(&Method::POST, &format!("/c/{PATH}")), Some(MOST));
        for (method, path) in [
            (Method::GET, format!("/c/{PATH}")),
            (Method::POST, format!("/{PATH}")),
            (Method::POST, format!("/c/{PATH}/")),
            (Method::POST, "/c/bbbbbbbbbbbbbbbbbbbbbb".to_owned()),
        ] {
            assert_eq!(taker.most(&method, &path), None, "{method} {path}");
        }
        assert_eq!(taker.answer(message("other", &[])).await.status, 404);
        let long = "a".repeat(MOST_HEADERS);
        assert_eq!(
            taker
                .answer(message(PATH, &[("x-time", &long)]))
                .await
                .status,
            401
        );
        let many = [("x-time", "1"); 5];
        assert_eq!(taker.answer(message(PATH, &many)).await.status, 401);
        assert!(world.kept.lock().unwrap().is_empty());
    }

    #[test]
    fn the_largest_message_fits_one_call_between_parts() {
        assert_eq!(PART % 4, 0);
        let most = (MOST + 2 * MOST_HEADERS).div_ceil(3) * 4 + 4_096;
        assert!(most <= kit_wire::call::MOST_REQUEST, "{most}");
    }
}
