// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The store in memory and against a small server of the S3 form.

#![allow(clippy::unwrap_used, reason = "a test fails loudly")]
#![allow(clippy::arithmetic_side_effects, reason = "small numbers of a test")]
#![allow(clippy::indexing_slicing, reason = "a test fails loudly")]
#![allow(clippy::disallowed_methods, reason = "the server of a test")]

use std::collections::BTreeMap;
use std::net::SocketAddr;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use kit_files::{Access, Area, Fault, Files, Limits, Reference, S3, SealingKeys, Transport};
use kit_ids::SystemRandom;
use object_store::ObjectStoreExt as _;
use object_store::memory::InMemory;
use object_store::path::Path;
use rustls::pki_types::{PrivateKeyDer, ServerName};
use tokio::io::{AsyncRead, AsyncReadExt as _, AsyncWrite, AsyncWriteExt as _};
use tokio::net::TcpListener;
use tokio_rustls::TlsAcceptor;

const AREA: Area = Area {
    module: "sample",
    kind: "paper",
};

fn keys(ids: &[(u32, &str)]) -> SealingKeys {
    let lines = ids
        .iter()
        .map(|(id, byte)| format!("{id} {}\n", byte.repeat(32)));
    SealingKeys::parse(&lines.collect::<String>()).unwrap()
}

fn memory(store: &Arc<InMemory>, cell: &str, keys: SealingKeys) -> Files {
    let random = Arc::new(SystemRandom);
    Files::new(store.clone(), cell, keys, random, Limits::default())
}

fn path(reference: &Reference) -> Path {
    Path::from(format!("sample/paper/{}", reference.as_str()))
}

#[tokio::test]
async fn a_file_is_read_by_its_owner_alone_and_only_unchanged() {
    let store = Arc::new(InMemory::new());
    let files = memory(&store, "one", keys(&[(1, "0a")]));
    let first = files
        .put(AREA, b"anna", b"the paper of anna")
        .await
        .unwrap();
    let second = files.put(AREA, b"anna", b"another paper").await.unwrap();
    let get = async |reference: &Reference, bound: &[u8], area: Area| {
        files.get(area, reference, bound, 100).await
    };
    let read = get(&first, b"anna", AREA).await.unwrap();
    assert_eq!(read, b"the paper of anna");

    let sealed = store
        .get(&path(&first))
        .await
        .unwrap()
        .bytes()
        .await
        .unwrap();
    assert!(!sealed.windows(5).any(|part| part == b"paper"));

    assert_eq!(get(&first, b"bert", AREA).await, Err(Fault::NotFound));
    let other = Area {
        kind: "photo",
        ..AREA
    };
    let moved = Path::from(format!("sample/photo/{}", first.as_str()));
    store.put(&moved, sealed.clone().into()).await.unwrap();
    assert_eq!(get(&first, b"anna", other).await, Err(Fault::NotFound));
    let abroad = memory(&store, "two", keys(&[(1, "0a")]));
    let read = abroad.get(AREA, &first, b"anna", 100).await;
    assert_eq!(read, Err(Fault::NotFound));
    assert_eq!(
        files.get(AREA, &first, b"anna", 5).await,
        Err(Fault::NotFound)
    );

    store
        .put(&path(&second), sealed.clone().into())
        .await
        .unwrap();
    assert_eq!(get(&second, b"anna", AREA).await, Err(Fault::NotFound));
    for at in [0, 4, 20, 70, sealed.len() - 1] {
        let mut changed = sealed.to_vec();
        changed[at] ^= 1;
        store.put(&path(&first), changed.into()).await.unwrap();
        assert_eq!(
            get(&first, b"anna", AREA).await,
            Err(Fault::NotFound),
            "{at}"
        );
    }
    for length in [0, 3, 50, sealed.len() - 1] {
        let cut = sealed.slice(..length);
        store.put(&path(&first), cut.into()).await.unwrap();
        assert_eq!(get(&first, b"anna", AREA).await, Err(Fault::NotFound));
    }
    assert_eq!(files.refused(), 13);

    files.delete(AREA, &first).await.unwrap();
    files.delete(AREA, &first).await.unwrap();
    assert_eq!(get(&first, b"anna", AREA).await, Err(Fault::NotFound));
}

#[tokio::test]
async fn an_old_key_still_opens_and_the_newest_one_seals() {
    let store = Arc::new(InMemory::new());
    let old = memory(&store, "one", keys(&[(1, "0a")]));
    let reference = old.put(AREA, b"", b"old").await.unwrap();
    let both = memory(&store, "one", keys(&[(1, "0a"), (2, "0b")]));
    assert_eq!(both.get(AREA, &reference, b"", 10).await.unwrap(), b"old");
    let newer = both.put(AREA, b"", b"new").await.unwrap();
    assert_eq!(old.get(AREA, &newer, b"", 10).await, Err(Fault::NotFound));
    let new = memory(&store, "one", keys(&[(2, "0b")]));
    assert_eq!(new.get(AREA, &newer, b"", 10).await.unwrap(), b"new");
}

#[test]
fn a_reference_or_key_of_another_form_is_refused_and_nothing_secret_is_shown() {
    assert!(Reference::parse(&"0af9".repeat(8)).is_some());
    let digits = "0".repeat(31);
    for bad in [
        "",
        "../etc",
        &digits,
        &format!("{digits}A"),
        &format!("{digits}/"),
    ] {
        assert!(Reference::parse(bad).is_none(), "{bad}");
    }
    let key = "0a".repeat(32);
    for bad in [
        String::new(),
        format!("0 {key}"),
        format!("1 {key}\n1 {key}"),
        key.clone(),
    ] {
        assert!(SealingKeys::parse(&bad).is_err());
    }
    assert!(Access::parse("one").is_err());
    assert!(Access::parse("one\ntwo\nthree").is_err());
    let access = Access::parse("visible-id\nhidden-secret\n").unwrap();
    let reference = Reference::parse(&"0af9".repeat(8)).unwrap();
    let shown = format!("{access:?} {:?} {reference:?}", keys(&[(1, "0a")]));
    assert_eq!(shown, "Access(..) SealingKeys(..) Reference(..)");
}

/// How the server of a test behaves.
#[derive(Clone, Copy, PartialEq)]
enum Manner {
    Honest,
    /// States fewer bytes than the object has.
    States(usize),
    /// Sends for ever.
    Endless,
    Silent,
    /// Stores the file and answers a fault.
    Loses,
    /// Has lost the whole bucket.
    NoBucket,
}

#[derive(Clone)]
struct Server {
    objects: Arc<Mutex<BTreeMap<String, Vec<u8>>>>,
    manner: Arc<Mutex<Manner>>,
}

impl Server {
    async fn answer<S: AsyncRead + AsyncWrite + Unpin>(self, mut stream: S) -> Option<()> {
        let mut head = Vec::new();
        while !head.ends_with(b"\r\n\r\n") {
            head.push(stream.read_u8().await.ok()?);
        }
        let head = String::from_utf8(head).ok()?.to_ascii_lowercase();
        let mut words = head.split_ascii_whitespace();
        let (method, path) = (words.next()?.to_owned(), words.next()?.to_owned());
        let field = |name: &str| head.lines().find_map(|line| line.strip_prefix(name));
        let length = field("content-length: ").and_then(|n| n.parse().ok());
        let mut body = vec![0; length.unwrap_or(0)];
        stream.read_exact(&mut body).await.ok()?;
        // Only a signed request is served.
        let signed = field("authorization: ")?.starts_with("aws4-hmac-sha256 credential=id/");
        assert!(
            signed && field("host: ").is_some() && path.starts_with("/bucket/sample/"),
            "{head}"
        );
        let manner = *self.manner.lock().unwrap();
        let plain = |status: &str| format!("HTTP/1.1 {status}\r\ncontent-length: 0\r\n\r\n");
        let tags = "etag: \"1\"\r\nlast-modified: Fri, 01 Jan 2027 00:00:00 GMT\r\n";
        let (answer, content) = match (manner, &*method) {
            (Manner::Silent, _) => return std::future::pending().await,
            (Manner::NoBucket, _) => {
                let why = b"<Error><Code>NoSuchBucket</Code></Error>".to_vec();
                let length = why.len();
                let head = format!("HTTP/1.1 404 Not Found\r\ncontent-length: {length}\r\n\r\n");
                (head, why)
            }
            (Manner::Loses, "put") => {
                self.objects.lock().unwrap().insert(path, body);
                (plain("503 Service Unavailable"), Vec::new())
            }
            (Manner::Endless, "get") => {
                let start = format!("HTTP/1.1 200 OK\r\ncontent-length: 1000000000\r\n{tags}\r\n");
                stream.write_all(start.as_bytes()).await.ok()?;
                while stream.write_all(&[0; 4096]).await.is_ok() {}
                return None;
            }
            (_, "put") => {
                let mut objects = self.objects.lock().unwrap();
                if field("if-none-match: ") == Some("*") && objects.contains_key(&path) {
                    (plain("412 Precondition Failed"), Vec::new())
                } else {
                    objects.insert(path, body);
                    (
                        format!("HTTP/1.1 200 OK\r\ncontent-length: 0\r\n{tags}\r\n"),
                        Vec::new(),
                    )
                }
            }
            (_, "get") => match self.objects.lock().unwrap().get(&path) {
                Some(found) => {
                    let stated = match manner {
                        Manner::States(length) => length,
                        _ => found.len(),
                    };
                    let head = format!("content-length: {stated}\r\n{tags}");
                    (format!("HTTP/1.1 200 OK\r\n{head}\r\n"), found.clone())
                }
                None => (plain("404 Not Found"), Vec::new()),
            },
            _ => {
                self.objects.lock().unwrap().remove(&path);
                (plain("204 No Content"), Vec::new())
            }
        };
        stream.write_all(answer.as_bytes()).await.ok()?;
        stream.write_all(&content).await.ok()?;
        stream.shutdown().await.ok()
    }

    async fn start(tls: Option<TlsAcceptor>) -> (Self, SocketAddr) {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = listener.local_addr().unwrap();
        let server = Self {
            objects: Arc::default(),
            manner: Arc::new(Mutex::new(Manner::Honest)),
        };
        let serving = server.clone();
        tokio::spawn(async move {
            while let Ok((stream, _)) = listener.accept().await {
                let (server, tls) = (serving.clone(), tls.clone());
                tokio::spawn(async move {
                    match tls {
                        None => server.answer(stream).await,
                        Some(tls) => server.answer(tls.accept(stream).await.ok()?).await,
                    }
                });
            }
        });
        (server, address)
    }
}

fn signed(address: SocketAddr, transport: Transport) -> Files {
    let limits = Limits {
        deadline: Duration::from_secs(2),
        ..Limits::default()
    };
    let s3 = S3 {
        address,
        bucket: "bucket".to_owned(),
        region: "region".to_owned(),
        access: Access::parse("id\nsecret").unwrap(),
        transport,
    };
    let random = Arc::new(SystemRandom);
    let store = s3.store(limits).unwrap();
    Files::new(store, "one", keys(&[(1, "0a")]), random, limits)
}

#[tokio::test]
async fn signed_requests_put_get_and_delete_and_a_lying_or_silent_store_gives_nothing() {
    let (server, address) = Server::start(None).await;
    let files = signed(address, Transport::Loopback);
    let reference = files.put(AREA, b"anna", &[7; 500]).await.unwrap();
    let get = async || files.get(AREA, &reference, b"anna", 1000).await;
    assert_eq!(get().await.unwrap(), vec![7; 500]);
    let small = files.get(AREA, &reference, b"anna", 100).await;
    assert_eq!(small, Err(Fault::NotFound));

    let as_manner = |manner| *server.manner.lock().unwrap() = manner;
    as_manner(Manner::States(100));
    assert_eq!(get().await, Err(Fault::NotFound));
    as_manner(Manner::States(100_000));
    assert_eq!(get().await, Err(Fault::Unavailable));
    as_manner(Manner::Endless);
    assert_eq!(get().await, Err(Fault::NotFound));
    as_manner(Manner::Silent);
    assert_eq!(get().await, Err(Fault::Unavailable));
    let lost = files.delete(AREA, &reference).await;
    assert_eq!(lost, Err(Fault::Unavailable));

    // Without its bucket nothing is known of a file: it is neither absent nor deleted.
    as_manner(Manner::NoBucket);
    assert_eq!(get().await, Err(Fault::Unavailable));
    let lost = files.delete(AREA, &reference).await;
    assert_eq!(lost, Err(Fault::Unavailable));
    // A file whose storing was not confirmed does not stay behind unknown.
    as_manner(Manner::Loses);
    let unsure = files.put(AREA, b"anna", b"lost answer").await;
    assert_eq!(unsure, Err(Fault::Unavailable));
    assert_eq!(server.objects.lock().unwrap().len(), 1);

    as_manner(Manner::Honest);
    files.delete(AREA, &reference).await.unwrap();
    files.delete(AREA, &reference).await.unwrap();
    assert_eq!(get().await, Err(Fault::NotFound));
    assert!(server.objects.lock().unwrap().is_empty());
}

#[tokio::test]
async fn a_store_that_is_not_there_is_unavailable_and_not_empty() {
    let address = {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        listener.local_addr().unwrap()
    };
    let files = signed(address, Transport::Loopback);
    let reference = Reference::parse(&"0a".repeat(16)).unwrap();
    let read = files.get(AREA, &reference, b"", 10).await;
    assert_eq!(read, Err(Fault::Unavailable));
    assert_eq!(files.put(AREA, b"", b"x").await, Err(Fault::Unavailable));
    assert_eq!(files.refused(), 0);
}

#[tokio::test]
async fn https_trusts_the_certificate_of_the_file_and_no_other() {
    let certificate = || {
        let name = ServerName::from(std::net::IpAddr::from([127, 0, 0, 1]));
        let made = rcgen::generate_simple_self_signed([name.to_str().into_owned()]);
        made.unwrap()
    };
    let (own, other) = (certificate(), certificate());
    let key = PrivateKeyDer::Pkcs8(own.signing_key.serialize_der().into());
    let provider = Arc::new(rustls::crypto::aws_lc_rs::default_provider());
    let config = rustls::ServerConfig::builder_with_provider(provider)
        .with_safe_default_protocol_versions()
        .unwrap()
        .with_no_client_auth()
        .with_single_cert(vec![own.cert.der().clone()], key)
        .unwrap();
    let (_server, address) = Server::start(Some(TlsAcceptor::from(Arc::new(config)))).await;
    let files = signed(address, Transport::Tls(pem(own.cert.der())));
    let reference = files.put(AREA, b"", b"over tls").await.unwrap();
    assert_eq!(
        files.get(AREA, &reference, b"", 10).await.unwrap(),
        b"over tls"
    );
    let wrong = signed(address, Transport::Tls(pem(other.cert.der())));
    let read = wrong.get(AREA, &reference, b"", 10).await;
    assert_eq!(read, Err(Fault::Unavailable));
}

/// The PEM form of a certificate, as the file of the authority holds it.
fn pem(der: &[u8]) -> Vec<u8> {
    const SIGNS: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = "-----BEGIN CERTIFICATE-----\n".to_owned();
    for three in der.chunks(3) {
        let byte = |at: usize| u32::from(three.get(at).copied().unwrap_or(0));
        let bits = (byte(0) << 16) | (byte(1) << 8) | byte(2);
        for at in 0..4 {
            let six = usize::try_from((bits >> (18 - 6 * at)) & 63).unwrap();
            let padding = at > three.len();
            out.push(if padding { '=' } else { char::from(SIGNS[six]) });
        }
    }
    out.push_str("\n-----END CERTIFICATE-----\n");
    out.into_bytes()
}

// Verifies: SCR-162.
#[tokio::test]
async fn a_repeat_under_the_same_reference_never_destroys_the_stored_file() {
    let store = Arc::new(InMemory::new());
    let files = memory(&store, "cell", keys(&[(1, "0a")]));
    let reference = files.reference();
    let first = files.put_as(AREA, &reference, b"owner", b"first").await;
    assert_eq!(first, Ok(()));
    let second = files.put_as(AREA, &reference, b"owner", b"second").await;
    assert_eq!(second, Err(Fault::Unavailable));
    let read = files.get(AREA, &reference, b"owner", 64).await;
    assert_eq!(read.as_deref(), Ok(&b"first"[..]));
}
