// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Who asks, for one call over the network. A module counts only with the program of its
//! certificate; a person only with a pass that this part has checked itself (`ARC-087`).

use std::sync::Arc;
use std::time::Duration;

use kit_contract::{Approved, Call, Caller, Channel, Code, Module, Operation, Principal, UuidText};
use kit_errors::GeneralError;
use kit_ids::{ApprovalId, Instant};
use kit_request::{
    EdgePart, LIST_OPERATIONS, Part, PassFault, Passed, Peer, Received, deadline, follows_at_edge,
    registered, relays, staff_signatures,
};

use crate::ground::{Asked, Audit, Showing};

/// The time of a call whose caller names none.
pub(crate) const DEFAULT_TIME: Duration = Duration::from_secs(10);

/// What the headers of a call say.
#[derive(Clone, Copy, Default)]
pub(crate) struct Headers<'a> {
    pub(crate) module: Option<&'a str>,
    pub(crate) purpose: Option<&'a str>,
    pub(crate) pass: Option<&'a str>,
    pub(crate) signatures: Option<&'a str>,
    pub(crate) assertion: Option<&'a str>,
    pub(crate) key: Option<&'a str>,
    pub(crate) timeout: Option<&'a str>,
    /// Keyed hash of the customer's network address, from a program at the edge.
    pub(crate) network: Option<&'a str>,
    /// The ID of an approval granted on another phone (identity.md §4.7).
    pub(crate) approval: Option<&'a str>,
}

/// A call that may be carried out.
pub(crate) struct Admission {
    pub(crate) module: Option<Module>,
    pub(crate) call: Call,
    pub(crate) passed: Option<Arc<Passed>>,
    /// The job of a part that fetches the signed lists: no person, no purpose, no record.
    pub(crate) follows: bool,
}

/// Why it may not.
#[derive(Clone, Copy)]
pub(crate) enum Denied {
    Call(GeneralError),
    Pass(PassFault),
}

impl From<GeneralError> for Denied {
    fn from(error: GeneralError) -> Self {
        Self::Call(error)
    }
}

impl From<PassFault> for Denied {
    fn from(fault: PassFault) -> Self {
        Self::Pass(fault)
    }
}

fn named(peer: &Peer, headers: Headers<'_>) -> Result<Option<(Module, Principal)>, Denied> {
    let refused = GeneralError::NotAllowed;
    let Some(claimed) = headers.module else {
        return Ok(None);
    };
    let mut modules = Module::ALL.iter().copied();
    let module = modules.find(|m| m.name() == claimed).ok_or(refused)?;
    let purpose = headers.purpose.ok_or(refused)?;
    Ok(Some((module, peer.module(module, purpose)?)))
}

/// The principal of a checked pass, with what the request layer hands on beside it.
fn principal_of(
    passed: &Passed,
    operation: &'static Operation,
    caller: Option<(Module, Principal)>,
    (rights, permissions, approval): (Vec<Code>, Vec<Code>, Option<Approved>),
    headers: Headers<'_>,
    now: Instant,
) -> Result<Principal, Denied> {
    let staff = passed.role() == Caller::Staff;
    let signed = match headers.signatures {
        None => None,
        Some(header) if staff => Some(staff_signatures(header, operation, now)?),
        Some(_) => return Err(PassFault::Signatures.into()),
    };
    let principal = match caller {
        // Below the pass of a person of the staff a module acts only by a line of the register
        // and with both signatures, which the module that is called checks itself. The
        // permissions are those of the lists that this program has checked (`STF-020`).
        Some(_) if staff => {
            if signed.is_none() || !registered(passed.operation(), operation.full_name) {
                return Err(GeneralError::NotAllowed.into());
            }
            passed.staff(permissions, now)?
        }
        None if staff => passed.staff(permissions, now)?,
        Some((_, module)) => passed.on_behalf(module, rights, now)?,
        None => passed.confirmed(rights, approval, now)?,
    };
    Ok(match signed {
        Some(both) => principal.with_staff_signatures(both),
        None => principal,
    })
}

/// The sign-in of staff starts before there is anybody to pass: the portal brings these two
/// without a pass, as their caller `public` says (staff.md). No other operation is added here
/// without its line in a document.
const PUBLIC_FROM_PORTAL: [&str; 2] = ["staff.BeginSignIn", "staff.FinishSignIn"];

/// The one operation that the program of the addresses for messages from outside calls (module
/// map §4). It serves no person and runs no module: the message goes in as what the gate itself
/// has heard, and the signature of its sender is checked there.
const FROM_OUTSIDE: &str = "connector.ReceiveCallback";

/// The admission of a message from outside, and of nothing else that this program might ask.
fn from_outside(
    peer: Peer,
    operation: &'static Operation,
    headers: Headers<'_>,
    now: Instant,
) -> Result<Admission, Denied> {
    let refused = GeneralError::NotAllowed;
    if operation.full_name != FROM_OUTSIDE || peer.follows_only() {
        return Err(refused.into());
    }
    let principal = Principal::module(peer.cell(), Module::Connectors, FROM_OUTSIDE);
    let wanted = headers.timeout.and_then(|v| v.parse().ok());
    let until = deadline(wanted.map(Duration::from_millis), DEFAULT_TIME, now);
    let mut call = Call::new(principal.ok_or(refused)?, until);
    if let Some(key) = headers.key {
        let field = "idempotency_key";
        let invalid = |_| GeneralError::InvalidRequest { field };
        call = call.with_key(UuidText::parse(key).map_err(invalid)?);
    }
    Ok(Admission {
        module: None,
        call,
        passed: None,
        follows: false,
    })
}

/// The admission of such a call, which learns nothing of who asks.
fn public(
    peer: Peer,
    operation: &'static Operation,
    headers: Headers<'_>,
    now: Instant,
) -> Result<Admission, Denied> {
    let open = operation
        .access
        .iter()
        .any(|access| access.caller == Caller::Public);
    if !open || peer.follows_only() || peer.part() != Part::Edge(EdgePart::Portal) {
        return Err(GeneralError::NotAllowed.into());
    }
    let principal = Principal::public(peer.cell(), Channel::Ops);
    let wanted = headers.timeout.and_then(|v| v.parse().ok());
    let until = deadline(wanted.map(Duration::from_millis), DEFAULT_TIME, now);
    let mut call = Call::new(principal, until);
    if let Some(network) = kit_request::network(&peer, headers.network)? {
        call = call.with_network(network);
    }
    if let Some(key) = headers.key {
        let field = "idempotency_key";
        let invalid = |_| GeneralError::InvalidRequest { field };
        call = call.with_key(UuidText::parse(key).map_err(invalid)?);
    }
    Ok(Admission {
        module: None,
        call,
        passed: None,
        follows: false,
    })
}

/// The evidence of the approval that the own request of a person shows.
async fn shown<A: Audit>(
    audit: &A,
    passed: &Passed,
    operation: &'static Operation,
    headers: Headers<'_>,
    content: &[u8],
) -> Result<Option<Approved>, Denied> {
    let field = "approval_id";
    let invalid = |_| GeneralError::InvalidRequest { field };
    let named = headers.approval.map(ApprovalId::parse);
    let showing = Showing {
        content,
        key: headers.key,
        named: named.transpose().map_err(invalid)?,
    };
    Ok(audit.approval(passed, operation, &showing).await)
}

/// Whether this module may bring this pass: a pass that the operation names only if it is one of
/// the own operations of the module.
fn brings(module: Module, passed: &Passed, operation: &'static Operation) -> bool {
    let named = operation.named_passes().next().is_some();
    let package = passed.operation().split_once('.');
    !named || package.is_some_and(|(package, _)| package == module.package())
}

pub(crate) async fn admit<A: Audit>(
    audit: &A,
    asked: &Asked,
    operation: &'static Operation,
    peer: Peer,
    headers: Headers<'_>,
    content: &[u8],
    now: Instant,
) -> Result<Admission, Denied> {
    let refused = GeneralError::NotAllowed;
    let bare = headers.module.is_none() && headers.pass.is_none() && headers.signatures.is_none();
    if bare && LIST_OPERATIONS.contains(&operation.full_name) {
        return follower(peer, operation, now);
    }
    if peer.follows_only() {
        return Err(refused.into());
    }
    if peer.part() == Part::Edge(EdgePart::Callback) {
        let clean = bare && headers.assertion.is_none() && headers.approval.is_none();
        return if clean && headers.network.is_none() {
            from_outside(peer, operation, headers, now)
        } else {
            Err(refused.into())
        };
    }
    if bare && headers.assertion.is_none() && PUBLIC_FROM_PORTAL.contains(&operation.full_name) {
        return public(peer, operation, headers, now);
    }
    let caller = named(&peer, headers)?;
    let module = caller.as_ref().map(|(module, _)| *module);
    let (principal, passed) = match headers.pass {
        // Staff signatures count only beside the pass of a person of the staff.
        None if headers.signatures.is_some() => return Err(PassFault::Signatures.into()),
        None => {
            let (module, principal) = caller.ok_or(refused)?;
            if !asks_as_itself(module, operation.full_name) {
                return Err(refused.into());
            }
            (principal, None)
        }
        Some(pass) => {
            // Without a module, a program of the edge brings a person, or a service hands one on
            // by the table: then only for the operation that the pass itself names, and never
            // with signatures of staff.
            let edge = matches!(peer.part(), Part::Edge(_));
            let handed = caller.is_none() && !edge;
            if handed && (!relays(peer.part(), operation.full_name) || headers.signatures.is_some())
            {
                return Err(refused.into());
            }
            let received = Received {
                pass: pass.as_bytes(),
                operation,
                content,
                edge: None,
                assertion: headers.assertion,
            };
            let passed = audit.pass(asked, &received, now).await?;
            if handed && passed.operation() != operation.full_name {
                return Err(refused.into());
            }
            let rights = match passed.acting_for() {
                None => Vec::new(),
                Some(_) => audit.rights(&passed, operation).await.ok_or(refused)?,
            };
            // A named pass is brought by the module of its operation and by nobody else.
            if let Some((module, _)) = &caller
                && !brings(*module, &passed, operation)
            {
                return Err(refused.into());
            }
            let approval = if caller.is_none() && passed.role() != Caller::Staff {
                shown(audit, &passed, operation, headers, content).await?
            } else {
                None
            };
            let held = (rights, audit.staff_rights(&passed, operation), approval);
            let principal = principal_of(&passed, operation, caller, held, headers, now)?;
            (principal, Some(Arc::new(passed)))
        }
    };
    let wanted = headers.timeout.and_then(|v| v.parse().ok());
    let until = deadline(wanted.map(Duration::from_millis), DEFAULT_TIME, now);
    let mut call = Call::new(principal, until);
    if let Some(network) = kit_request::network(&peer, headers.network)? {
        call = call.with_network(network);
    }
    if let Some(key) = headers.key {
        let field = "idempotency_key";
        let invalid = |_| GeneralError::InvalidRequest { field };
        call = call.with_key(UuidText::parse(key).map_err(invalid)?);
    }
    if let Some(approval) = headers.approval {
        // Only beside the own pass of a person.
        let person = passed
            .as_ref()
            .is_some_and(|pass| pass.role() != Caller::Staff);
        if !person {
            return Err(refused.into());
        }
        let field = "approval_id";
        let invalid = |_| GeneralError::InvalidRequest { field };
        call = call.with_approval(ApprovalId::parse(approval).map_err(invalid)?);
    }
    Ok(Admission {
        module,
        call,
        passed,
        follows: false,
    })
}

/// What `operations` asks as itself; everything else it does below the pass of a person of the
/// staff: the decision of `risk` on such an action (risk.md §4.1), and the signed releases,
/// which every part follows (configuration.md §6, `CFG-011`). Both change nothing.
const OPERATIONS_AS_ITSELF: [&str; 2] = ["risk.Decide", "config.WatchSnapshots"];

fn asks_as_itself(module: Module, operation: &str) -> bool {
    module != Module::Operations || OPERATIONS_AS_ITSELF.contains(&operation)
}

/// A program of the cell that asks the lists of the module that runs here: the answer is what
/// the owner has signed, and the handler gives nothing beside it.
fn follower(peer: Peer, operation: &'static Operation, now: Instant) -> Result<Admission, Denied> {
    let refused = GeneralError::NotAllowed;
    let package = operation
        .full_name
        .split_once('.')
        .map(|(package, _)| package);
    let mut modules = Module::ALL.iter().copied();
    let owner = modules.find(|module| Some(module.package()) == package);
    if let Part::Edge(edge) = peer.part()
        && !owner.is_some_and(|owner| follows_at_edge(edge, owner))
    {
        return Err(refused.into());
    }
    let principal = owner.and_then(|owner| {
        let cell = peer.cell();
        Principal::module(cell, owner, operation.full_name)
    });
    Ok(Admission {
        module: None,
        call: Call::new(principal.ok_or(refused)?, deadline(None, DEFAULT_TIME, now)),
        passed: None,
        follows: true,
    })
}

#[cfg(test)]
#[path = "../../request/tests/support/mod.rs"]
mod support;

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use super::support::{CONTENT, NOW, Signer, World, at, op, staff_signature};
    use super::*;
    use kit_contract::{Access, Approval, Caller, Effect};

    const BY_STAFF: &[Access] = &[Access::new(Caller::Staff, &[Approval::Session])];
    static CONFIRM: Operation = op("identity.ConfirmPerson", Effect::Acts, BY_STAFF);
    static REVIEW: Operation = op("identity.GetEvidence", Effect::Reads, BY_STAFF);

    // Verifies: ARC-004, ARC-087.
    #[test]
    fn operations_as_itself_asks_only_the_decision_of_risk_and_the_releases() {
        let open = |name: &&&str| asks_as_itself(Module::Operations, name);
        let all = Module::ALL.iter().flat_map(|module| module.purposes());
        let found: Vec<_> = all.filter(open).copied().collect();
        assert_eq!(found.len(), OPERATIONS_AS_ITSELF.len(), "{found:?}");
        for name in OPERATIONS_AS_ITSELF {
            assert!(found.contains(&name), "{name}");
        }
        assert!(asks_as_itself(Module::Movement, "risk.DecideCase"));
    }

    // Verifies: ARC-087, PRF-008.
    #[test]
    fn a_module_acts_below_a_pass_of_staff_only_with_both_signatures_and_a_line() {
        let world = World::new();
        let browser = Signer::new();
        let pass = world.staff_pass("ops.ApproveAction", &browser, NOW, 1);
        let checked = |operation: &'static Operation| {
            let setup = world.setup("identity");
            let checker = kit_request::Checker {
                setup: &setup,
                keys: &world.keys,
                registers: &world,
            };
            let received = Received {
                pass: pass.as_bytes(),
                operation,
                content: CONTENT,
                edge: None,
                assertion: None,
            };
            checker.check(&received, at(NOW))
        };
        let module = || {
            let purpose = "ops.ApproveAction";
            let principal = Principal::module(world.cell, Module::Operations, purpose);
            Some((Module::Operations, principal.unwrap()))
        };
        let later = NOW + 60_000;
        let one = |credential| staff_signature("identity.ConfirmPerson", b"all", credential, later);
        let both = format!("{},{}", one(1), one(2));
        let headers = |signatures| Headers {
            signatures,
            ..Headers::default()
        };
        let passed = checked(&CONFIRM).unwrap();
        let of = |caller, signatures| {
            let signatures = headers(signatures);
            principal_of(
                &passed,
                &CONFIRM,
                caller,
                (Vec::new(), Vec::new(), None),
                signatures,
                at(NOW),
            )
        };
        let below = of(module(), Some(&both)).ok().unwrap();
        assert_eq!(below.caller(), Caller::Staff);
        assert_eq!(below.staff_signatures().len(), 2);
        assert!(below.browser_key().is_some());
        let direct = of(None, Some(&both)).ok().unwrap();
        assert_eq!(direct.staff_signatures().len(), 2);
        let alone = one(1);
        for signatures in [None, Some(alone.as_str())] {
            assert!(of(module(), signatures).is_err(), "{signatures:?}");
        }
        // A read without a line of the register: the pass belongs to it, the module does not.
        if let Ok(read) = checked(&REVIEW) {
            let signed = headers(None);
            let found = principal_of(
                &read,
                &REVIEW,
                module(),
                (Vec::new(), Vec::new(), None),
                signed,
                at(NOW),
            );
            assert!(found.is_err());
        }
    }

    struct Cert(Vec<String>);

    impl kit_request::Certificate for Cert {
        fn names(&self) -> &[String] {
            &self.0
        }
        fn not_before(&self) -> Instant {
            at(NOW)
        }
        fn not_after(&self) -> Instant {
            at(NOW + 3_600_000)
        }
    }

    /// The program of the edge as the part `connector` sees it.
    fn edge(edge: EdgePart) -> Peer {
        let home = kit_request::Home {
            cell: World::new().cell,
            env: proofs::Env::Test,
            part: Part::home(Module::Connectors).unwrap(),
        };
        let certificate = Cert(vec![home.identity(Part::Edge(edge))]);
        kit_request::admit(&certificate, home, at(NOW)).unwrap()
    }

    struct Nobody;

    impl Audit for Nobody {
        async fn record(&self, _: &Asked, _: crate::ground::Told) -> bool {
            core::future::ready(false).await
        }
    }

    // Verifies: ARC-004, CNX-030.
    #[tokio::test]
    async fn a_message_from_outside_goes_in_by_its_one_door_and_by_no_other() {
        const TO_GATE: &[Access] = &[Access::modules(&[Module::Connectors], &[])];
        static RECEIVE: Operation = op("connector.ReceiveCallback", Effect::Acts, TO_GATE);
        static DELIVER: Operation = op("connector.Deliver", Effect::Acts, TO_GATE);
        static LISTS: Operation = op("identity.WatchEnded", Effect::Reads, TO_GATE);
        let asked = Asked {
            principal: String::new(),
            hash: [0; 32],
            trace: [0; 16],
            deadline: kit_db::Deadline::after(DEFAULT_TIME),
            passed: None,
            used: Arc::default(),
        };
        let ask = |operation: &'static Operation, headers: Headers<'static>| {
            let peer = edge(EdgePart::Callback);
            admit(&Nobody, &asked, operation, peer, headers, b"{}", at(NOW))
        };
        let plain = Headers {
            key: Some("01890a5d-ac96-774b-bcce-b302099a8057"),
            ..Headers::default()
        };
        let taken = ask(&RECEIVE, plain).await.ok().unwrap();
        let principal = taken.call.principal();
        assert_eq!(principal.calling_module(), Some(Module::Connectors));
        assert_eq!(principal.purpose(), Some("connector.ReceiveCallback"));
        assert!(principal.party().is_none() && taken.passed.is_none());
        assert!(taken.call.key().is_some());
        for operation in [&DELIVER, &LISTS] {
            assert!(
                ask(operation, plain).await.is_err(),
                "{}",
                operation.full_name
            );
        }
        // It speaks for no module, person, staff or network.
        for more in [
            Headers {
                module: Some("connectors"),
                purpose: Some("connector.Deliver"),
                ..plain
            },
            Headers {
                pass: Some("pass"),
                ..plain
            },
            Headers {
                signatures: Some("a,b"),
                ..plain
            },
            Headers {
                assertion: Some("a"),
                ..plain
            },
            Headers {
                network: Some("a"),
                ..plain
            },
            Headers {
                approval: Some("a"),
                ..plain
            },
        ] {
            assert!(ask(&RECEIVE, more).await.is_err());
        }
    }
}
