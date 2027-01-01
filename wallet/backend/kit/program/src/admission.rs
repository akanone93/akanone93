// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Who asks, for one call over the network. A module counts only with the program of its
//! certificate; a person only with a pass that this part has checked itself (`ARC-087`).

use std::sync::Arc;
use std::time::Duration;

use kit_contract::{
    Approved, Call, Caller, Channel, Code, Module, Operation, PersonalText, Principal, STOPPING,
    StaffSigned, UuidText, Value,
};
use kit_errors::GeneralError;
use kit_ids::{ApprovalId, Instant};
use kit_request::{
    EdgePart, LIST_OPERATIONS, Part, PassFault, Passed, Peer, Received, deadline, follows_at_edge,
    from_base64, registered, relays, staff_signatures,
};

use crate::ground::{Asked, Audit, Showing};
use crate::staffed::{Asks, Signers, alone, classes};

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
    /// What a person of the staff has written as the reason, in base64url.
    pub(crate) reason: Option<&'a str>,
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

/// The longest reason.
const LONGEST_REASON: usize = 2000;

/// The reason of a call of the staff: what came beside the request, or its own member for it.
/// It goes to the audit trail (`Approval::Reason`) and opens nothing.
fn reason_of(headers: Headers<'_>, content: &[u8]) -> Result<Option<PersonalText>, Denied> {
    let field = "reason";
    let invalid = GeneralError::InvalidRequest { field };
    let given = match headers.reason {
        Some(header) if header.len() > LONGEST_REASON => return Err(invalid.into()),
        Some(header) => {
            let bytes = from_base64(header).ok_or(invalid)?;
            Some(String::from_utf8(bytes).map_err(|_| invalid)?)
        }
        None => {
            let request: Option<Value> = serde_json::from_slice(content).ok();
            let member = |name| Some(request.as_ref()?.get(name)?.as_str()?.to_owned());
            member("reason").or_else(|| member("reasonCode"))
        }
    };
    Ok(given
        .filter(|text| !text.trim().is_empty())
        .map(PersonalText::new))
}

/// What a person of the staff brings beside the pass, checked.
struct ByStaff {
    /// The permissions of the lists that this program has checked (`STF-020`).
    permissions: Vec<Code>,
    signed: Vec<StaffSigned>,
    signers: Signers,
    reason: Option<PersonalText>,
}

impl ByStaff {
    /// Reads and checks it. Signatures of a module that checks them itself are handed on also
    /// where they are not those of this request; they then count as nobody's here.
    fn of<A: Audit>(
        audit: &A,
        passed: &mut Passed,
        operation: &'static Operation,
        headers: Headers<'_>,
        (content, now): (&[u8], Instant),
    ) -> Result<Self, Denied> {
        let signed = match headers.signatures {
            None => Vec::new(),
            Some(header) => staff_signatures(header, operation, now)?,
        };
        let signers = match passed.staff_person() {
            Some(who) if !signed.is_empty() => audit.signers(&Asks {
                who,
                operation,
                request: content,
                signed: &signed,
                now: u64::try_from(now.unix_millis()).unwrap_or(u64::MAX),
            }),
            _ => Signers::Nobody,
        };
        if let (Some(one), false) = (signed.first(), signers == Signers::Nobody) {
            passed.sign(operation, &one.content)?;
        }
        Ok(Self {
            permissions: audit.staff_rights(passed, operation),
            signed,
            signers,
            reason: reason_of(headers, content)?,
        })
    }

    /// The person of the pass, with the second one where there is one.
    fn person(
        self,
        passed: &Passed,
        operation: &'static Operation,
        now: Instant,
    ) -> Result<Principal, Denied> {
        let name = operation.full_name;
        let signs = alone(name) && !STOPPING.contains(&name);
        if signs && self.signers == Signers::Nobody {
            return Err(GeneralError::ApprovalRequired.into());
        }
        let second = match self.signers {
            Signers::Two(other) => Some(other),
            Signers::Nobody | Signers::Alone => None,
        };
        let principal = passed.staff(self.permissions, second, self.reason, now)?;
        Ok(match <[StaffSigned; 2]>::try_from(self.signed) {
            Ok(both) => principal.with_staff_signatures(both),
            Err(_) => principal,
        })
    }

    /// Who acts below the pass of a person of the staff (`ARC-087`, `OPS-031`). Reading needs
    /// the permissions of the person. A change needs its line in the register and, unless it
    /// only stops, the signatures of its class. What the document lets this module call itself
    /// keeps the module as its caller, with the operation of the person.
    fn below(
        self,
        passed: &Passed,
        operation: &'static Operation,
        (module, principal): (Module, Principal),
        now: Instant,
    ) -> Result<Principal, Denied> {
        let refused = GeneralError::NotAllowed;
        let (pass, called) = (passed.operation(), operation.full_name);
        if operation.changes() && !registered(pass, called) {
            return Err(refused.into());
        }
        let mut access = operation.access.iter();
        if access.any(|one| one.modules.contains(&module)) {
            return Ok(principal.under(pass).ok_or(refused)?);
        }
        let enough = match self.signers {
            Signers::Two(_) => classes(called).is_some(),
            Signers::Alone => alone(called),
            // Where another direction of it needs signatures, its module demands them.
            Signers::Nobody => STOPPING.contains(&called),
        };
        if operation.changes() && !enough {
            return Err(refused.into());
        }
        self.person(passed, operation, now)
    }
}

/// The principal of a checked pass, with what the request layer hands on beside it.
fn principal_of(
    passed: &Passed,
    operation: &'static Operation,
    caller: Option<(Module, Principal)>,
    (rights, approval): (Vec<Code>, Option<Approved>),
    staff: Option<ByStaff>,
    now: Instant,
) -> Result<Principal, Denied> {
    match (staff, caller) {
        (Some(staff), caller) => match caller {
            Some(module) => staff.below(passed, operation, module, now),
            None => staff.person(passed, operation, now),
        },
        (None, Some((_, module))) => Ok(passed.on_behalf(module, rights, now)?),
        (None, None) => Ok(passed.confirmed(rights, approval, now)?),
    }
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

/// The ID of an approval, which comes only beside the own pass of a person.
fn own_approval(passed: Option<&Passed>, approval: &str) -> Result<ApprovalId, Denied> {
    if passed.is_none_or(|pass| pass.role() == Caller::Staff) {
        return Err(GeneralError::NotAllowed.into());
    }
    let field = "approval_id";
    let invalid = |_| GeneralError::InvalidRequest { field };
    Ok(ApprovalId::parse(approval).map_err(invalid)?)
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
        None if headers.signatures.is_some() || headers.reason.is_some() => {
            return Err(PassFault::Signatures.into());
        }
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
            let mut passed = audit.pass(asked, &received, now).await?;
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
            let staff = if passed.role() == Caller::Staff {
                let own = (content, now);
                Some(ByStaff::of(audit, &mut passed, operation, headers, own)?)
            } else if headers.signatures.is_some() || headers.reason.is_some() {
                return Err(PassFault::Signatures.into());
            } else {
                None
            };
            let held = (rights, approval);
            let principal = principal_of(&passed, operation, caller, held, staff, now)?;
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
        call = call.with_approval(own_approval(passed.as_deref(), approval)?);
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

    /// An audit whose lists say this of every signature.
    struct Says(Signers);

    impl Audit for Says {
        async fn record(&self, _: &Asked, _: crate::ground::Told) -> bool {
            core::future::ready(false).await
        }

        fn staff_rights(&self, _: &Passed, _: &'static Operation) -> Vec<Code> {
            vec![Code::parse("wallet.ops.action.approve").unwrap()]
        }

        fn signers(&self, asks: &Asks<'_>) -> Signers {
            assert_eq!(asks.request, CONTENT);
            self.0
        }
    }

    const BY_MODULES: &[Access] = &[Access::modules(&[Module::Operations], &[])];
    static CANCEL: Operation = op("movement.Cancel", Effect::Acts, BY_STAFF);
    static BLOCK: Operation = op("identity.BlockAccess", Effect::Acts, BY_STAFF);
    static LINK: Operation = op("risk.LinkCases", Effect::Writes, BY_STAFF);
    static OPEN: Operation = op("staff.PrepareChange", Effect::Writes, BY_MODULES);

    /// What becomes of a call with this pass in `part`: below `operations` or of the person.
    fn outcome(
        (pass, called, below): (&str, Module, bool),
        operation: &'static Operation,
        signers: Signers,
        (signed, reason): (usize, Option<&str>),
    ) -> Option<Principal> {
        let world = World::new();
        let browser = Signer::new();
        let text = world.staff_pass(pass, &browser, NOW, 1);
        let setup = world.setup(&Part::home(called).unwrap().name());
        let checker = kit_request::Checker {
            setup: &setup,
            keys: &world.keys,
            registers: &world,
        };
        let received = Received {
            pass: text.as_bytes(),
            operation,
            content: CONTENT,
            edge: None,
            assertion: None,
        };
        let mut passed = checker.check(&received, at(NOW)).ok()?;
        let name = operation.full_name;
        let signatures = (1..3).map(|n| staff_signature(name, b"all", n, NOW + 60_000));
        let signatures: Vec<String> = signatures.take(signed).collect();
        let signatures = signatures.join(",");
        let headers = Headers {
            signatures: Some(signatures.as_str()).filter(|all| !all.is_empty()),
            reason,
            ..Headers::default()
        };
        let own = (CONTENT, at(NOW));
        let staff = ByStaff::of(&Says(signers), &mut passed, operation, headers, own).ok()?;
        let module = Principal::module(world.cell, Module::Operations, "ops.ApproveAction");
        let carrier = module.filter(|_| below).map(|m| (Module::Operations, m));
        let none = (Vec::new(), None);
        principal_of(&passed, operation, carrier, none, Some(staff), at(NOW)).ok()
    }

    fn other() -> kit_ids::StaffId {
        kit_ids::StaffId::parse("stf_01jv000000e00800000000000c").unwrap()
    }

    // Verifies: ARC-087, PRF-008, STF-030.
    #[test]
    fn the_second_person_is_whom_the_lists_find_and_never_who_is_named() {
        let of = |below, signers, signed| {
            let pass = if below {
                "ops.ApproveAction"
            } else {
                CONFIRM.full_name
            };
            let way = (pass, Module::Identity, below);
            outcome(way, &CONFIRM, signers, (signed, None))
        };
        for below in [true, false] {
            let found = of(below, Signers::Two(other()), 2).unwrap();
            assert_eq!(found.caller(), Caller::Staff);
            assert_eq!(found.staff_signatures().len(), 2);
            assert!(found.browser_key().is_some());
            let signed = found.evidence().signed().unwrap().clone();
            assert_eq!(signed.second(), Some(other()));
            assert!(signed.holds("wallet.ops.action.approve"));
        }
        // Signatures that the lists do not confirm go to the module, which finds no second
        // person; without any the lists are not asked. Below another operation nothing goes on.
        for (signed, lists) in [(0, Signers::Two(other())), (2, Signers::Nobody)] {
            let found = of(false, lists, signed).unwrap();
            assert_eq!(found.evidence().signed().unwrap().second(), None);
            assert_eq!(found.staff_signatures().len(), signed);
            assert!(of(true, lists, signed).is_none());
        }
    }

    // Verifies: ARC-087, OPS-031, OPS-036.
    #[test]
    fn below_staff_a_change_needs_its_line_its_class_and_its_signatures() {
        let below = |operation, called| {
            move |signers, signed| {
                let way = ("ops.PrepareAction", called, true);
                outcome(way, operation, signers, (signed, None))
            }
        };
        // One signature for the class S1, none for what only stops.
        let cancel = below(&CANCEL, Module::Movement);
        assert!(cancel(Signers::Nobody, 0).is_none());
        assert!(cancel(Signers::Nobody, 1).is_none());
        assert!(cancel(Signers::Alone, 1).is_some());
        assert!(below(&BLOCK, Module::Identity)(Signers::Nobody, 0).is_some());
        // A change without a line, whatever was signed.
        assert!(below(&LINK, Module::Risk)(Signers::Two(other()), 2).is_none());
        // What only modules may call keeps its caller, with the operation of the person.
        let opened = below(&OPEN, Module::Staff)(Signers::Nobody, 0).unwrap();
        assert_eq!(opened.calling_module(), Some(Module::Operations));
        assert_eq!(opened.pass_operation(), Some("ops.PrepareAction"));
        // A read needs the permissions of the person and nothing else.
        let read = below(&REVIEW, Module::Identity)(Signers::Nobody, 0).unwrap();
        assert!(read.evidence().signed().is_some());
        // The person alone is held to the class too.
        let way = ("movement.Cancel", Module::Movement, false);
        assert!(outcome(way, &CANCEL, Signers::Nobody, (1, None)).is_none());
    }

    // Verifies: STF-030, REC-010.
    #[test]
    fn the_reason_is_what_came_beside_the_request_or_its_own_member() {
        let of = |content: &[u8], reason| {
            let headers = Headers {
                reason,
                ..Headers::default()
            };
            reason_of(headers, content).ok()
        };
        let is = |found: Option<Option<PersonalText>>, text: Option<&str>| {
            found == Some(text.map(|text| PersonalText::new(text.to_owned())))
        };
        let words = "d3JvbmcgcGVyc29u";
        let own = br#"{"reason":"lost","reasonCode":"code"}"#;
        assert!(is(of(b"{}", Some(words)), Some("wrong person")));
        assert!(is(of(own, Some(words)), Some("wrong person")));
        assert!(is(of(own, None), Some("lost")));
        assert!(is(of(br#"{"reasonCode":"code"}"#, None), Some("code")));
        assert!(is(of(br#"{"reason":" "}"#, None), None));
        assert!(is(of(b"x", None), None));
        for broken in ["%", "_w", &"A".repeat(2004)] {
            assert!(of(own, Some(broken)).is_none(), "{broken}");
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
