// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The approval of another phone, from the door to the module: a listener that answers as
//! `identity` does, and a module that acts only with the evidence of the request layer.

use std::collections::BTreeMap;
use std::num::NonZeroU32;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use kit_contract::{
    Access, Approval, Assurance, Body, Call, Caller, Door, Effect, Halted, Module, Operation, Value,
};
use kit_errors::GeneralError;
use kit_flow::Boundaries;
use kit_ids::{SystemClock, SystemRandom};
use kit_program::approved::{Approvals, Identity, Marked};
use kit_program::client::Target;
use kit_program::ground::{Asked, Audit, Persons, Told};
use kit_program::server::{Served, serve};
use kit_program::tls::FolderSource;
use kit_request::{Part, Purposes, Rule};
use kit_telemetry::Buffer;
use tokio::net::TcpListener;

use crate::attack::{Cell, Sent};
use crate::authority::NOW;

const APPROVAL: &str = "apr_01jv000000e00800000000000j";
const OTHER: &str = "pty_01jv000000e00800000000000g";

const ASKERS: &[Access] = &[Access::modules(&[Module::Business], &[Approval::None])];
static IDENTITY: &[Operation] = &[Operation {
    name: "VerifyApproval",
    full_name: "identity.VerifyApproval",
    effect: Effect::Acts,
    access: ASKERS,
    permissions: &[],
    feature: "",
    assurance: Assurance::Al0,
    steps: &[],
    acts: &[],
    confirmation: "",
    part: "",
    takes_id: true,
}];

/// The answer of `identity` for one approval of `content` of one person: used once, and the
/// same key gets the same answer.
struct Fake {
    party: String,
    content: &'static str,
    used: Mutex<BTreeMap<String, String>>,
    /// Answers for somebody else.
    lies: AtomicBool,
}

struct Listener(Arc<Fake>);

impl Door for Listener {
    fn operations(&self) -> &'static [Operation] {
        IDENTITY
    }

    async fn call(&self, call: &Call, _: &str, request: Body) -> Result<Body, Halted> {
        assert_eq!(call.principal().caller(), Caller::System);
        let asked = request.into_value();
        let member = |name| asked.get(name).and_then(Value::as_str).unwrap_or_default();
        let fake = &self.0;
        let holds = member("approvalId") == APPROVAL
            && member("partyId") == fake.party
            && member("content") == fake.content
            && member("operation") == "business.SetOptions"
            && member("level") == "IDENTITY_LEVEL_APPROVE";
        let key = member("actionKey").to_owned();
        let mut used = fake.used.lock().unwrap();
        let first = used
            .entry(APPROVAL.to_owned())
            .or_insert_with(|| key.clone());
        if !holds || *first != key {
            return Err(GeneralError::ApprovalRequired.into());
        }
        let party = if fake.lies.load(Ordering::SeqCst) {
            OTHER
        } else {
            &fake.party
        };
        Ok(Body::new(serde_json::json!({
            "approvalId": APPROVAL, "partyId": party, "methods": [],
            "level": "IDENTITY_LEVEL_APPROVE", "evidenceHash": "00",
        })))
    }
}

struct Unrecorded;

impl Audit for Unrecorded {
    async fn record(&self, _: &Asked, _: Told) -> bool {
        true
    }

    async fn read(
        &self,
        _: &Asked,
        _: &kit_contract::Principal,
        _: &'static Operation,
        _: u64,
    ) -> bool {
        true
    }
}

/// A change that a person confirms.
static CONFIRMED: &[Access] = &[
    Access::new(Caller::Customer, &[Approval::Approve]),
    Access::new(Caller::Business, &[Approval::Approve]),
];
static MARKED: &[Operation] = &[Operation {
    name: "SetOptions",
    full_name: "business.SetOptions",
    effect: Effect::Writes,
    access: CONFIRMED,
    permissions: &[],
    feature: "",
    assurance: Assurance::Al0,
    steps: &[],
    acts: &["change"],
    confirmation: "",
    part: "",
    takes_id: false,
}];

/// Acts only where the request layer has given the evidence.
struct Acting;

impl Door for Acting {
    fn operations(&self) -> &'static [Operation] {
        MARKED
    }

    async fn call(&self, call: &Call, _: &str, _: Body) -> Result<Body, Halted> {
        match call.principal().evidence().approval() {
            Some(approved) => Ok(Body::new(
                serde_json::json!({ "approval": approved.id().to_string() }),
            )),
            None => Err(GeneralError::ApprovalRequired.into()),
        }
    }
}

fn source(cell: &Cell, part: Part, folder: &str) -> Arc<FolderSource> {
    let own = cell
        .authority
        .issue(&[&cell.home(part).identity(part)], NOW);
    let folder = cell.folder.join(folder);
    Arc::new(FolderSource::new(cell.authority.folder(&folder, &own)))
}

async fn listen<D, F>(cell: &Cell, part: Part, service: &'static str, door: F) -> Target
where
    D: Door + 'static,
    F: Fn(Asked) -> D + Send + Sync + 'static,
{
    let served = Served {
        home: cell.home(part),
        service,
        operations: IDENTITY,
        shared: &[],
        door,
        audit: Unrecorded,
        source: source(cell, part, "identity-fake"),
        time: Arc::new(SystemClock),
        random: Arc::new(SystemRandom),
        sink: Arc::new(Buffer::new(64)),
        purposes: Some(Arc::new(purposes())),
        intake: None,
        relay: None,
    };
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    tokio::spawn(async move {
        let never = std::future::pending();
        serve(served, listener, never, Duration::ZERO)
            .await
            .unwrap();
    });
    Target {
        part,
        address,
        service,
        boundaries: Boundaries::default(),
    }
}

/// `identity` is of the vault: a call without a person needs its registered purpose.
fn purposes() -> Purposes {
    let rule = Rule {
        caller: Module::Business,
        operation: "identity.VerifyApproval",
        purpose: "business.SetOptions",
        fields: ["approvalId", "partyId", "level"]
            .map(str::to_owned)
            .to_vec(),
        per_minute: 100,
    };
    Purposes::new(vec![rule], NonZeroU32::MIN).unwrap()
}

/// The content is the ID of the request.
fn content(request: &Value) -> Option<(Vec<u8>, &'static str)> {
    let id = request.get("id")?.as_str()?;
    Some((id.as_bytes().to_vec(), "change"))
}

// Verifies: ARC-036, IDN-094, IDN-070.
#[tokio::test(flavor = "multi_thread")]
async fn an_approval_named_in_the_header_counts_only_after_identity_has_checked_it() {
    let cell = Cell::new("approvals").await;
    let fake = Arc::new(Fake {
        party: cell.world.party.to_string(),
        // Base64 of `one`, the ID in the body.
        content: "b25l",
        used: Mutex::default(),
        lies: AtomicBool::new(false),
    });
    let identity = Part::home(Module::Identity).unwrap();
    let acting = Part::home(Module::Business).unwrap();
    let door = fake.clone();
    let target = listen(&cell, identity, "wallet.v1.IdentityService", move |_| {
        Listener(door.clone())
    })
    .await;
    let approvals = Approvals {
        marked: vec![Marked {
            operation: "business.SetOptions",
            content,
        }],
        identity: Identity {
            home: cell.home(acting),
            target,
            source: source(&cell, acting, "asker"),
            time: Arc::new(SystemClock),
        },
    };
    let persons = Persons {
        setup: cell.world.setup(&acting.name()),
        keys: cell.world.keys.clone(),
        rights: None,
        approvals: Some(Arc::new(approvals)),
    };
    let server = cell.acting(acting, persons, MARKED, |_| Acting).await;
    let send = async |approval: Option<&str>, key: u32, body: &str| {
        let pass = cell.pass(|make| {
            make.op = "business.SetOptions";
            make.content = body.as_bytes().to_vec().leak();
        });
        let sent = Sent {
            body,
            key,
            approval,
            ..Sent::add(&pass)
        };
        let sent = Sent {
            operation: "SetOptions",
            ..sent
        };
        cell.send_stale(&server, sent).await.unwrap()
    };
    let body = r#"{"id":"one"}"#;
    // Nothing shown, another approval, another content.
    assert_ne!(send(None, 1, body).await.0, 200);
    let other = "apr_01jv000000e00800000000000g";
    assert_ne!(send(Some(other), 1, body).await.0, 200);
    assert_ne!(send(Some(APPROVAL), 1, r#"{"id":"two"}"#).await.0, 200);
    // An answer about another person is no evidence.
    fake.lies.store(true, Ordering::SeqCst);
    assert_ne!(send(Some(APPROVAL), 1, body).await.0, 200);
    fake.lies.store(false, Ordering::SeqCst);
    let (status, answer) = send(Some(APPROVAL), 1, body).await;
    assert_eq!(status, 200, "{answer}");
    assert!(answer.contains(APPROVAL));
    // The same request again is the same use; another intention does not use it twice.
    assert_eq!(send(Some(APPROVAL), 1, body).await.0, 200);
    assert_ne!(send(Some(APPROVAL), 2, body).await.0, 200);
}
