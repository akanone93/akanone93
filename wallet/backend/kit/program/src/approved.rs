// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The approval that a request names in `wallet-approval`, or carries in the field that its
//! declaration names (identity.md §4.7). The acting part says how the content is made
//! ([`Marked`]), the request layer makes it, and only the checked answer of
//! `identity.VerifyApproval` for exactly this claim makes evidence of it.

use std::fmt::Write as _;
use std::net::SocketAddr;
use std::sync::Arc;
use std::time::Duration;

use aws_lc_rs::digest::{SHA256, digest};
use kit_contract::{Approval, Approved, Caller, Code, Hash, Module, Operation, Strength, Value};
use kit_flow::{Boundaries, Boundary, Moment};
use kit_ids::{ApprovalId, PartyId, SessionId, SystemClock};
use kit_request::{Home, ListOwner, Part, Passed, to_base64url};

use crate::ask::intention;
use crate::client::{self, Request, Target};
use crate::ground::Showing;
use crate::tls::{CertificateSource, FolderSource, Time};

/// The longest wait for the answer of `identity`.
const ASK: Duration = Duration::from_secs(5);

/// Makes the content and names the act that the person confirms, from the request; nothing for
/// a request of which no content can be made.
pub type Content = fn(&Value) -> Option<(Vec<u8>, &'static str)>;

/// How the content of one operation with a mark is made (`ARC-036`).
#[derive(Clone, Copy)]
pub struct Marked {
    /// The operation with its package.
    pub operation: &'static str,
    /// The content of a request and the act.
    pub content: Content,
}

/// What the request shows.
#[derive(Clone, Copy)]
pub enum Shown<'a> {
    /// An approval that was granted on another phone.
    Approval(ApprovalId),
    /// Finished evidence or a sealed proof in the request.
    Confirmation(&'a Value),
}

/// What `identity` is asked to check and to use once.
pub struct Claim<'a> {
    /// The operation that acts.
    pub operation: &'a str,
    /// The idempotency key of the request, to which the use is bound.
    pub action_key: &'a str,
    /// The person of the pass.
    pub party: PartyId,
    /// The session of the pass, under which `identity` is asked.
    pub session: SessionId,
    /// The content as the acting part has computed it.
    pub content: &'a [u8],
    /// What the request shows for it.
    pub shown: Shown<'a>,
    /// How strong it must be.
    pub needs: Strength,
}

/// The answer of `identity` to a claim that holds.
#[derive(Clone, Copy)]
pub struct Verified {
    /// The approval that was used.
    pub approval: ApprovalId,
    /// Whose it is.
    pub party: PartyId,
    /// How strong it is.
    pub strength: Strength,
}

/// `identity.VerifyApproval`: one use, same content, same person, same session.
pub trait Confirming: Send + Sync {
    /// Nothing for a claim that does not hold or cannot be checked.
    fn verify(&self, claim: &Claim<'_>) -> impl Future<Output = Option<Verified>> + Send;
}

/// The evidence of a claim that `identity` has checked; nothing otherwise, also for an answer
/// about another approval or person, or one that is too weak.
pub async fn approved<I: Confirming>(
    identity: &I,
    claim: &Claim<'_>,
    act: Code,
) -> Option<Approved> {
    let found = identity.verify(claim).await?;
    let named = match claim.shown {
        Shown::Approval(id) => found.approval == id,
        Shown::Confirmation(_) => true,
    };
    let fits = named && found.party == claim.party;
    if !fits || found.strength < claim.needs {
        return None;
    }
    let mut hex = String::new();
    for byte in digest(&SHA256, claim.content).as_ref() {
        write!(hex, "{byte:02x}").ok()?;
    }
    let content = Hash::parse(&hex).ok()?;
    #[expect(
        clippy::disallowed_methods,
        reason = "the request layer, after the checked call of identity"
    )]
    let approved = Approved::proven(found.approval, found.strength, act, content);
    Some(approved)
}

/// The operations with a mark of one program and who checks their approvals.
pub struct Approvals {
    /// How the content of each is made.
    pub marked: Vec<Marked>,
    /// `identity`.
    pub identity: Identity,
}

impl Approvals {
    /// How a program checks the approvals of its operations with a mark: only with a declared
    /// content and the address of `identity`.
    pub(crate) fn of(
        home: Home,
        owners: &[(ListOwner, SocketAddr)],
        marked: &[Marked],
        source: &Arc<FolderSource>,
    ) -> Option<Arc<Self>> {
        let mut owners = owners.iter();
        let (_, address) = owners.find(|(owner, _)| *owner == ListOwner::Identity)?;
        (!marked.is_empty()).then_some(())?;
        Some(Arc::new(Self {
            marked: marked.to_vec(),
            identity: Identity {
                home,
                target: Identity::target(*address)?,
                source: source.clone(),
                time: Arc::new(SystemClock),
            },
        }))
    }

    /// The evidence that a request shows; nothing for an operation without a mark or without
    /// a declared content, for a request that shows nothing, and for every doubt.
    pub async fn evidence(
        &self,
        passed: &Passed,
        operation: &'static Operation,
        showing: &Showing<'_>,
    ) -> Option<Approved> {
        let marked = self.marked.iter();
        let marked = marked
            .copied()
            .find(|one| one.operation == operation.full_name)?;
        let needs = strength(operation, passed.role())?;
        let request: Value = serde_json::from_slice(showing.content).ok()?;
        let carried = Some(operation.confirmation)
            .filter(|field| !field.is_empty())
            .and_then(|field| request.get(field));
        let shown = match (showing.named, carried) {
            (Some(id), None) => Shown::Approval(id),
            (None, Some(one)) => Shown::Confirmation(one),
            // Two at once do not say which is meant.
            (Some(_), Some(_)) | (None, None) => return None,
        };
        let (content, act) = (marked.content)(&request)?;
        let claim = Claim {
            operation: operation.full_name,
            action_key: showing.key?,
            party: passed.party()?,
            session: passed.session()?,
            content: &content,
            shown,
            needs,
        };
        approved(&self.identity, &claim, Code::parse(act).ok()?).await
    }
}

/// The strength that the declaration asks of this caller; nothing for one without a mark.
fn strength(operation: &Operation, caller: Caller) -> Option<Strength> {
    let access = operation.access.iter().filter(|one| one.caller == caller);
    let needs: Vec<Approval> = access.flat_map(|one| one.needs.iter().copied()).collect();
    if needs.contains(&Approval::ApprovePlus) {
        Some(Strength::ApprovePlus)
    } else {
        needs
            .contains(&Approval::Approve)
            .then_some(Strength::Approve)
    }
}

/// `identity.VerifyApproval` of the program that holds `identity`.
pub struct Identity {
    /// This program.
    pub home: Home,
    /// Where `identity` listens.
    pub target: Target,
    /// The certificates of this program.
    pub source: Arc<dyn CertificateSource>,
    /// The clock.
    pub time: Time,
}

impl Identity {
    /// The part and service of `identity` at this address.
    #[must_use]
    pub fn target(address: SocketAddr) -> Option<Target> {
        Some(Target {
            part: Part::home(Module::Identity)?,
            address,
            service: "wallet.v1.IdentityService",
            boundaries: Boundaries::default(),
        })
    }
}

/// The base64 of the interface.
fn base64(bytes: &[u8]) -> String {
    let mut text = to_base64url(bytes).replace('-', "+").replace('_', "/");
    while !text.len().is_multiple_of(4) {
        text.push('=');
    }
    text
}

/// The request of `VerifyApproval` for a claim.
fn question(claim: &Claim<'_>) -> Value {
    let level = match claim.needs {
        Strength::Approve => "IDENTITY_LEVEL_APPROVE",
        Strength::ApprovePlus => "IDENTITY_LEVEL_APPROVE_PLUS",
    };
    let (field, shown) = match claim.shown {
        Shown::Approval(id) => ("approvalId", Value::String(id.to_string())),
        Shown::Confirmation(all @ Value::Array(_)) => ("confirmations", all.clone()),
        Shown::Confirmation(one) => ("confirmations", Value::Array(vec![one.clone()])),
    };
    let members = [
        ("operation", Value::String(claim.operation.to_owned())),
        ("actionKey", Value::String(claim.action_key.to_owned())),
        ("partyId", Value::String(claim.party.to_string())),
        ("content", Value::String(base64(claim.content))),
        ("level", Value::String(level.to_owned())),
        (field, shown),
    ];
    Value::Object(
        members
            .map(|(name, value)| (name.to_owned(), value))
            .into_iter()
            .collect(),
    )
}

fn verified(body: &[u8]) -> Option<Verified> {
    let answer: Value = serde_json::from_slice(body).ok()?;
    let text = |name: &str| answer.get(name)?.as_str();
    let strength = match text("level")? {
        "IDENTITY_LEVEL_APPROVE" => Strength::Approve,
        "IDENTITY_LEVEL_APPROVE_PLUS" => Strength::ApprovePlus,
        _ => return None,
    };
    Some(Verified {
        approval: ApprovalId::parse(text("approvalId")?).ok()?,
        party: PartyId::parse(text("partyId")?).ok()?,
        strength,
    })
}

impl Confirming for Identity {
    /// As the module of the operation itself: the register of calls has no line that would
    /// let the pass of the person go with it.
    async fn verify(&self, claim: &Claim<'_>) -> Option<Verified> {
        let package = claim.operation.split_once('.')?.0;
        let module = Module::ALL.iter().find(|one| one.package() == package)?;
        let key = intention(&["identity.VerifyApproval", claim.operation, claim.action_key])?;
        let body = serde_json::to_vec(&question(claim)).ok()?;
        let headers = [("wallet-key", key.as_str())];
        let request = Request {
            operation: "VerifyApproval",
            module: Some(*module),
            purpose: claim.operation,
            body: &body,
            time: ASK,
            headers: &headers,
        };
        let boundary = Boundary::new("program.Approval", "ask", Moment::BeforeSending);
        self.target.boundaries.step_boundary(boundary);
        let source = self.source.clone();
        let call = client::call(source, self.home, &self.target, request, self.time.clone());
        let answer = call.await.ok().filter(|answer| answer.status == 200)?;
        verified(&answer.body)
    }
}

#[cfg(test)]
mod tests {
    #![allow(
        clippy::unwrap_used,
        clippy::unused_async_trait_impl,
        reason = "a failed step stops the test; the fake awaits nothing"
    )]

    use std::sync::Mutex;

    use super::*;

    const PERSON: &str = "pty_01m8qedc00e008000000000001";
    const OTHER: &str = "pty_01m8qedc00e008000000000002";

    /// Holds one approval of `content` of one person in one session.
    struct Fake {
        approval: ApprovalId,
        used: Mutex<bool>,
    }

    impl Confirming for Fake {
        async fn verify(&self, claim: &Claim<'_>) -> Option<Verified> {
            let mut used = self.used.lock().ok()?;
            let holds = matches!(claim.shown, Shown::Approval(id) if id == self.approval)
                && claim.party == PartyId::parse(PERSON).ok()?
                && claim.content == b"pay 100";
            (holds && !std::mem::replace(&mut *used, true)).then_some(Verified {
                approval: self.approval,
                party: claim.party,
                strength: Strength::Approve,
            })
        }
    }

    // Verifies: IDN-094.
    #[tokio::test]
    async fn an_approval_counts_once_for_its_own_person_and_content() {
        let approval = ApprovalId::parse("apr_01m8qedc00e008000000000001").unwrap();
        let session = SessionId::parse("ses_01m8qedc00e008000000000001").unwrap();
        let fake = Fake {
            approval,
            used: Mutex::new(false),
        };
        let claim = |party: &str, content: &'static [u8]| Claim {
            operation: "card.Unfreeze",
            action_key: "01890000-0000-7000-8000-000000000001",
            party: PartyId::parse(party).unwrap(),
            session,
            content,
            shown: Shown::Approval(approval),
            needs: Strength::Approve,
        };
        let one = || Code::parse("change").unwrap();
        for wrong in [claim(OTHER, b"pay 100"), claim(PERSON, b"pay 900")] {
            assert!(approved(&fake, &wrong, one()).await.is_none());
        }
        let right = claim(PERSON, b"pay 100");
        let found = approved(&fake, &right, one()).await.unwrap();
        assert_eq!(found.id(), approval);
        assert!(approved(&fake, &right, one()).await.is_none());
        // Too weak for what the operation needs.
        *fake.used.lock().unwrap() = false;
        let more = Claim {
            needs: Strength::ApprovePlus,
            ..right
        };
        assert!(approved(&fake, &more, one()).await.is_none());
    }
}
