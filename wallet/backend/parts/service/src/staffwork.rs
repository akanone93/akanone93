// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! What the module `operations` asks of the other parts for a person of the staff: who works in
//! which role, which records are closed, and the change that staff sign for an action
//! (operations.md §17). Everything goes with the pass of the person. This program checks no
//! signature for the module that acts: it hands on what `staff` has kept, and that module
//! compares it with its own request.

use std::collections::BTreeSet;

use kit_contract::shared::queue::QueueKind;
use kit_contract::{Base64, Code, Masked, Operation, Refused, UuidText, Value, Wire as _};
use kit_ids::{MovementId, PartyId, StaffChangeId, StaffId};
use kit_program::ask::{Called, NotDone, OnWork};
use kit_program::signed;
use kit_program::staffed::{SignedChange, StaffRights};
use operations::{ActFault, ActionCall, Criterion, Down, OpsMatch, OpsSearchKind, PeerFault};
use serde_json::{Map, json};

use crate::net::{
    FIND_BY_VALUE, GET_BY_REFERENCE, GET_CHANGE, GET_MASKED, GET_RATING, Net, OBJECT_CHANGE,
    PREPARE_CHANGE, WITHDRAW_CHANGE, step, text,
};

/// The classes of the factor of a public function that close a record (risk.md §18).
const PUBLIC_PERSONS: [&str; 2] = ["former", "present_or_related"];

/// The codes of a record that nobody has, in general and of a party.
const NOT_FOUND: u16 = 4;
const NO_PARTY: u16 = 1300;

/// The operation that decides an item of each kind of queue (operations.md §18).
const fn decides(kind: QueueKind) -> &'static str {
    match kind {
        QueueKind::IdentityReview => "onboarding.DecideApplication",
        QueueKind::RecoveryReview => "identity.DecideRecovery",
        QueueKind::WalletReview => "wallet.LiftRestriction",
        QueueKind::UnknownMovements => "movement.Resolve",
        QueueKind::Reconciliation => "settlement.ResolveException",
        QueueKind::Complaints => "support.AnswerComplaint",
        QueueKind::Disputes => "support.DecideDispute",
        QueueKind::LoanReview => "lending.DecideApplication",
        QueueKind::Hardship => "lending.DecideHardship",
        QueueKind::AgentReview => "agent.DecideApplication",
        QueueKind::MerchantReview => "merchant.DecideApplication",
        QueueKind::PartnerReview => "market.DecidePartner",
        QueueKind::PrivacyRequests => "consent.DecidePrivacyRequest",
        QueueKind::MigrationExceptions => "migration.DecideMatch",
        QueueKind::HeldMovements
        | QueueKind::AmlAlerts
        | QueueKind::ScreeningHits
        | QueueKind::FraudReports => "risk.DecideCase",
    }
}

/// The right that a kind needs beyond that of the operation: cases of money laundering and of
/// lists are open to their own officers alone (risk.md §10).
const fn besides(kind: QueueKind) -> Option<&'static str> {
    match kind {
        QueueKind::AmlAlerts => Some("wallet.risk.aml"),
        QueueKind::ScreeningHits => Some("wallet.risk.screening"),
        _ => None,
    }
}

/// An operation of another module by its full name, with the module that serves it.
fn declared(name: &str) -> Option<(Called, &'static Operation)> {
    kit_declared::SERVICES.iter().find_map(|service| {
        let mut all = service.operations.iter();
        let found = all.find(|operation| operation.full_name == name)?;
        let called = Called {
            name: found.full_name,
            of: service.module,
            acts: found.changes(),
        };
        Some((called, found))
    })
}

/// The kind of the content that staff sign for an operation (proofs.md §4). The portal names it
/// by the same rules.
fn kind_of(operation: &str) -> &'static str {
    let (package, name) = operation.split_once('.').unwrap_or((operation, ""));
    let stops = ["Lift", "Unblock", "Resume"];
    match package {
        "config" => "CONFIG",
        "pricing" => "POLICY",
        "migration" => "REBUILD",
        "settlement" if name != "ResolveException" => "BATCH",
        _ if name.starts_with("Reverse") => "REVERSAL",
        _ if stops.iter().any(|word| name.starts_with(word)) => "STOP_LIFT",
        _ => "RESOLUTION",
    }
}

/// How the record of a subject is read: the operation, the member that names it, and the
/// members of the answer that tell its state.
const RECORDS: &[(&str, &str, &str, &str)] = &[
    ("pty_", "party.GetMasked", "partyId", "party"),
    ("wal_", "wallet.Get", "walletId", "wallet"),
    ("crd_", "card.Get", "cardId", "card"),
    ("mov_", "movement.Get", "movementId", "details"),
    ("cas_", "risk.GetCase", "caseId", "case"),
    (
        "app_",
        "onboarding.GetApplication",
        "applicationId",
        "application",
    ),
    ("lon_", "lending.GetLoan", "loanId", "loan"),
    ("mer_", "merchant.GetMerchant", "merchantId", "merchant"),
    ("ptn_", "market.GetPartner", "partnerId", "partner"),
    ("biz_", "business.GetAccount", "accountId", "account"),
    ("stb_", "settlement.GetBatch", "batchId", "batch"),
    (
        "exc_",
        "settlement.GetException",
        "exceptionId",
        "exception",
    ),
    ("dsp_", "support.GetDispute", "disputeId", "dispute"),
    ("cmp_", "support.GetComplaint", "complaintId", "complaint"),
    ("grp_", "savings.GetGroup", "groupId", "group"),
    ("mig_", "migration.GetRun", "runId", "run"),
    ("cfg_", "config.GetVersion", "id", "release"),
];

/// Whether a member of a record tells its state. Times and balances do not: they move although
/// nobody has decided anything.
fn tells(name: &str) -> bool {
    let words = ["state", "status", "etag", "version", "level", "reason"];
    let name = name.to_lowercase();
    words.iter().any(|word| name.ends_with(word))
}

/// The members of a record that tell its state, in the order of their names.
fn state(record: &Value) -> Vec<(String, String)> {
    let mut found: Vec<(String, String)> = Vec::new();
    let inner = record.get("movement").unwrap_or(record);
    for (name, value) in inner.as_object().into_iter().flatten() {
        if tells(name) {
            found.push((name.clone(), value.to_string()));
        }
    }
    found.sort_unstable();
    found
}

/// The person whose record it is, where the record names one.
fn owner(record: &Value) -> Option<&str> {
    let names = ["partyId", "holderPartyId", "ownerPartyId"];
    names.iter().find_map(|name| record.get(*name)?.as_str())
}

/// The entities that the request names itself.
fn named(request: &Value) -> BTreeSet<&str> {
    let members = request.as_object().into_iter().flatten();
    let texts = members.filter_map(|(_, value)| value.as_str());
    texts
        .filter(|text| {
            let prefix = text.split_once('_').map(|(prefix, _)| prefix);
            prefix.is_some_and(|prefix| prefix.len() == 3) && Code::parse(text).is_ok()
        })
        .collect()
}

/// Whether the request is about the subject of the action. One that names entities names it;
/// otherwise staff would sign for another record than the page has shown.
fn about(request: &Value, subject: &str) -> bool {
    let named = named(request);
    named.is_empty() || named.contains(subject)
}

/// The operation of an action, without the word for its direction.
fn operation_of(action: &str) -> &str {
    action.split_once(':').map_or(action, |(name, _)| name)
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().fold(String::new(), |mut out, byte| {
        let _ = std::fmt::Write::write_fmt(&mut out, format_args!("{byte:02x}"));
        out
    })
}

const fn peer_fault(fault: &NotDone) -> PeerFault {
    match fault {
        NotDone::Refused(_) => PeerFault::Denied,
        NotDone::NotSent | NotDone::Unknown(_) => PeerFault::Down,
    }
}

/// The role of a person, from the own copy of the lists: the first of `wanted` that counts, and
/// else any.
pub(crate) fn role(
    staff: &StaffRights,
    person: StaffId,
    wanted: &[&str],
) -> Result<Option<Code>, Down> {
    let held = staff.place(person).ok_or(Down)?.roles;
    let fits = wanted.iter().copied().find(|role| held.contains(*role));
    let role = fits.or_else(|| held.first().map(String::as_str));
    role.map(|role| Code::parse(role).map_err(|_| Down))
        .transpose()
}

/// The branch or team of a person.
pub(crate) fn unit(staff: &StaffRights, person: StaffId) -> Result<Option<Code>, Down> {
    let unit = staff.place(person).ok_or(Down)?.unit;
    unit.map(|unit| Code::parse(&unit).map_err(|_| Down))
        .transpose()
}

/// The queues whose items somebody with these permissions may decide.
pub(crate) fn queues(rights: &[Code]) -> Vec<QueueKind> {
    let holds = |right: &str| rights.iter().any(|held| held.as_str() == right);
    let may = |kind: &QueueKind| {
        let decides = declared(decides(*kind));
        decides.is_some_and(|(_, operation)| operation.of_staff().any(holds))
            && besides(*kind).is_none_or(holds)
    };
    QueueKind::ALL.iter().copied().filter(may).collect()
}

/// Those of the parties that `risk` marks as persons of public interest. A party without a
/// rating has never been registered.
pub(crate) async fn protected(net: &Net, parties: &[PartyId]) -> Result<Vec<PartyId>, Down> {
    let mut found = Vec::new();
    for party in parties {
        let request = json!({ "partyId": party.to_string() });
        let answer = match net.read(GET_RATING, request).await {
            Ok(answer) => answer,
            Err(fault) if fault.is(NOT_FOUND) => continue,
            Err(_) => return Err(Down),
        };
        let rating = answer.get("rating").ok_or(Down)?;
        let factors = rating
            .get("factors")
            .and_then(Value::as_array)
            .ok_or(Down)?;
        let of_function = factors
            .iter()
            .find(|factor| text(factor, "factor").as_deref() == Some("public_function"));
        let class = of_function.and_then(|factor| text(factor, "class"));
        if PUBLIC_PERSONS.contains(&class.ok_or(Down)?.as_str()) {
            found.push(*party);
        }
    }
    Ok(found)
}

fn matched(party: &Value) -> Option<OpsMatch> {
    Some(OpsMatch {
        party_id: PartyId::parse(&text(party, "partyId")?).ok()?,
        masked_name: Masked::accept(json!(text(party, "displayName").unwrap_or_default())).ok()?,
        masked_phone: match text(party, "phone") {
            Some(phone) => Some(Masked::accept(json!(phone)).ok()?),
            None => None,
        },
    })
}

async fn party(net: &Net, id: &str) -> Result<Option<OpsMatch>, Down> {
    match net.read(GET_MASKED, json!({ "partyId": id })).await {
        Ok(answer) => {
            let party = answer.get("party").ok_or(Down)?;
            matched(party).map(Some).ok_or(Down)
        }
        Err(fault) if fault.is(NO_PARTY) => Ok(None),
        Err(_) => Err(Down),
    }
}

/// The records that have exactly this value.
pub(crate) async fn find(net: &Net, sought: Criterion<'_>) -> Result<Vec<OpsMatch>, Down> {
    let by = |kind: &str| {
        json!({ "kind": format!("PARTY_VALUE_KIND_{kind}"), "value": sought.value,
            "reasonCode": "staff_search" })
    };
    let request = match sought.kind {
        OpsSearchKind::PartyId => {
            return Ok(party(net, sought.value).await?.into_iter().collect());
        }
        OpsSearchKind::MovementReference => return sides(net, sought.value).await,
        OpsSearchKind::Phone => by("PHONE"),
        OpsSearchKind::IdentityNumber => by("IDENTITY_NUMBER"),
        // No module finds a person by these yet.
        OpsSearchKind::WalletNumber | OpsSearchKind::CardLastFour => return Err(Down),
    };
    let answer = net.read(FIND_BY_VALUE, request).await.map_err(|_| Down)?;
    let found = answer.get("matches").and_then(Value::as_array);
    let found = found.map_or(&[][..], Vec::as_slice);
    let most = usize::try_from(sought.limit).unwrap_or(1);
    let all = found.iter().take(most).map(matched);
    all.collect::<Option<_>>().ok_or(Down)
}

/// The persons on both sides of a movement.
async fn sides(net: &Net, reference: &str) -> Result<Vec<OpsMatch>, Down> {
    MovementId::parse(reference).map_err(|_| Down)?;
    let request = json!({ "reference": reference });
    let answer = match net.read(GET_BY_REFERENCE, request).await {
        Ok(answer) => answer,
        Err(fault) if fault.is(NOT_FOUND) => return Ok(Vec::new()),
        Err(_) => return Err(Down),
    };
    let movement = answer.get("details").and_then(|all| all.get("movement"));
    let movement = movement.ok_or(Down)?;
    let mut found: Vec<OpsMatch> = Vec::new();
    for side in ["source", "destination"] {
        let reference = movement.get(side).and_then(|side| text(side, "reference"));
        let Some(wallet) = reference.filter(|text| text.starts_with("wal_")) else {
            continue;
        };
        let (record, _) = record(net, &wallet).await.map_err(|_| Down)?.ok_or(Down)?;
        let Some(id) = owner(&record) else {
            continue;
        };
        if found.iter().all(|one| one.party_id.to_string() != id) {
            found.extend(party(net, id).await?);
        }
    }
    Ok(found)
}

/// The record of a subject with the members that tell its state; nothing for a subject whose
/// module has no operation that reads it.
async fn record(
    net: &Net,
    subject: &str,
) -> Result<Option<(Value, Vec<(String, String)>)>, NotDone> {
    let row = RECORDS
        .iter()
        .find(|(prefix, ..)| subject.starts_with(prefix));
    let Some((_, operation, member, main)) = row else {
        return Ok(None);
    };
    let (called, _) = declared(operation).ok_or(NotDone::NotSent)?;
    let mut request = Map::new();
    request.insert((*member).to_owned(), json!(subject));
    let answer = net.read(called, Value::Object(request)).await?;
    let found = answer.get(*main).cloned().ok_or(NotDone::Unknown(None))?;
    let mut all = state(&found);
    // The stops of a wallet stand beside it.
    if let Some(stops) = answer.get("restrictions") {
        all.push(("restrictions".to_owned(), stops.to_string()));
    }
    Ok(Some((found, all)))
}

/// What is known of the state of a subject, as bytes that are equal for an equal state. The
/// module that acts compares the version that its own request names besides.
pub(crate) async fn state_of(net: &Net, action: &str, subject: &str) -> Result<Vec<u8>, Down> {
    let found = record(net, subject).await.map_err(|_| Down)?;
    let state = found.map_or_else(Vec::new, |(_, state)| state);
    serde_json::to_vec(&(action, subject, state)).map_err(|_| Down)
}

/// The request of an action from its content, if it is about the subject.
fn request_of(call: &ActionCall<'_>, content: &[u8]) -> Option<Value> {
    let request = signed::request(operation_of(call.action), content)?;
    about(&request, call.subject).then_some(request)
}

/// Opens the change that staff sign for an action: its content is the request itself.
pub(crate) async fn prepare(
    net: &Net,
    person: StaffId,
    call: ActionCall<'_>,
) -> Result<StaffChangeId, PeerFault> {
    let refused = PeerFault::Denied;
    let content = call.content.map(Base64::as_str);
    let content = content.and_then(kit_request::from_base64).ok_or(refused)?;
    let request = request_of(&call, &content).ok_or(refused)?;
    // The record belongs to the customer whose page was open.
    let found = record(net, call.subject)
        .await
        .map_err(|fault| peer_fault(&fault))?;
    let other = found.as_ref().and_then(|(record, _)| owner(record));
    if let (Some(party), Some(owner)) = (call.party, other)
        && party.to_string() != owner
    {
        return Err(refused);
    }
    let operation = operation_of(call.action);
    let mut body = json!({
        "kind": format!("STAFF_CHANGE_KIND_{}", kind_of(operation)),
        "op": operation,
        "ref": call.subject,
        "digest": hex(&crate::operating::sha(&content)),
        "content": call.content.map(Base64::as_str),
        // What it does to the protections only its module knows: the strictest is said.
        "effect": "STAFF_CHANGE_EFFECT_LOOSENS",
        "changeClass": format!("STAFF_CHANGE_CLASS_S{}", call.class),
        "preparedBy": person.to_string(),
        "reason": call.reason,
    });
    if let (Some(body), Some(amount)) = (body.as_object_mut(), request.get("amount")) {
        body.insert("amount".to_owned(), amount.clone());
    }
    let key = step(&["ops.PrepareChange", call.key]).map_err(|fault| peer_fault(&fault))?;
    let answer = net
        .act(PREPARE_CHANGE, &key, body)
        .await
        .map_err(|fault| peer_fault(&fault))?;
    let change = answer.get("change").and_then(|change| text(change, "id"));
    StaffChangeId::parse(&change.ok_or(PeerFault::Down)?).map_err(|_| PeerFault::Down)
}

async fn change(net: &Net, id: &str) -> Result<SignedChange, NotDone> {
    let answer = net.read(GET_CHANGE, json!({ "changeId": id })).await?;
    SignedChange::read(&answer).ok_or(NotDone::Unknown(None))
}

/// Lets a change end: whoever has prepared it withdraws it, everybody else objects.
pub(crate) async fn end(net: &Net, person: StaffId, id: &str) -> Result<(), Down> {
    let found = change(net, id).await.map_err(|_| Down)?;
    let called = if found.prepared_by == person.to_string() {
        WITHDRAW_CHANGE
    } else {
        OBJECT_CHANGE
    };
    let key = step(&["ops.EndChange", id]).map_err(|_| Down)?;
    let done = net.act(called, &key, json!({ "changeId": id })).await;
    done.map(|_| ()).map_err(|_| Down)
}

/// Carries out an action in the module that owns it, with the signatures of its change. The
/// module compares them with this very request.
pub(crate) async fn act(net: &Net, call: ActionCall<'_>) -> Result<(), ActFault> {
    let not_allowed = || ActFault::Refused(Refused::from(kit_errors::GeneralError::NotAllowed));
    let (content, signatures) = match (call.class, call.change) {
        (0, _) => {
            let content = call.content.map(Base64::as_str);
            let content = content.and_then(kit_request::from_base64);
            (content.ok_or_else(not_allowed)?, String::new())
        }
        (_, Some(id)) => {
            let found = change(net, id).await.map_err(|_| ActFault::Lost)?;
            let fits = found.approved
                && found.operation == operation_of(call.action)
                && found.reference == call.subject;
            if !fits {
                return Err(not_allowed());
            }
            (found.content, found.signatures)
        }
        _ => return Err(not_allowed()),
    };
    let request = request_of(&call, &content).ok_or_else(not_allowed)?;
    let (called, _) = declared(operation_of(call.action)).ok_or_else(not_allowed)?;
    let key = key_of(&call).ok_or(ActFault::Lost)?;
    let work = OnWork::now().ok_or(ActFault::Lost)?;
    let work = work.because(call.reason).signed_by(&signatures);
    match work.during(net.act(called, &key, request)).await {
        Ok(_) => Ok(()),
        Err(NotDone::Refused(failure)) => Err(ActFault::Refused(Refused::from(failure))),
        Err(NotDone::NotSent | NotDone::Unknown(_)) => Err(ActFault::Lost),
    }
}

/// The key under which the owner sees an action: one for every repeat of it.
fn key_of(call: &ActionCall<'_>) -> Option<UuidText> {
    step(&["ops.Act", call.action, call.key]).ok()
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use kit_contract::Module;

    use super::*;

    /// The modules whose addresses the file of `operations` may name.
    const ASKED: &[Module] = &[Module::Staff, Module::Parties, Module::Risk];

    const PARTY: &str = "pty_01jv000000e00800000000000a";

    // Verifies: OPS-031, STF-062.
    #[test]
    fn every_action_record_and_queue_has_its_operation() {
        let known = operations::actions().map(|(action, _)| operation_of(action));
        let missing: Vec<&str> = known.filter(|name| declared(name).is_none()).collect();
        // `trust` alone asks for it (risk.md §6): prepared here it is refused.
        assert_eq!(missing, ["risk.KeepAmount"]);
        for (prefix, operation, member, _) in RECORDS {
            let (called, found) = declared(operation).unwrap();
            assert!(
                !called.acts && found.of_staff().next().is_some(),
                "{prefix} {member}"
            );
        }
        for kind in QueueKind::ALL {
            let (called, operation) = declared(decides(*kind)).unwrap();
            assert!(called.acts && operation.of_staff().next().is_some());
        }
        assert!(
            ASKED
                .iter()
                .all(|of| kit_request::may_call(Module::Operations, *of))
        );
    }

    // Verifies: OPS-031.
    #[test]
    fn a_request_about_another_record_is_never_that_of_the_action() {
        let about = |request: Value| about(&request, PARTY);
        assert!(about(
            json!({ "partyId": PARTY, "newNumber": "+999123456" })
        ));
        assert!(about(
            json!({ "aliasId": "pty_01jv000000e00800000000000b", "survivingId": PARTY })
        ));
        assert!(about(json!({ "name": "loans", "on": true })));
        assert!(!about(
            json!({ "partyId": "pty_01jv000000e00800000000000b" })
        ));
        assert!(!about(
            json!({ "walletId": "wal_01jv000000e00800000000000b" })
        ));
    }

    // Verifies: OPS-032.
    #[test]
    fn the_state_of_a_record_is_what_somebody_has_decided() {
        let before = json!({ "id": "x", "state": "A", "etag": "1", "dormantOn": "2027-01-02" });
        let moved = json!({ "id": "x", "state": "A", "etag": "1", "dormantOn": "2027-02-02" });
        let decided = json!({ "id": "x", "state": "B", "etag": "1", "dormantOn": "2027-01-02" });
        assert_eq!(state(&before), state(&moved));
        assert_ne!(state(&before), state(&decided));
        let inside = json!({ "movement": { "state": "HELD", "createdAt": "x" }, "history": [] });
        assert_eq!(
            state(&inside),
            [("state".to_owned(), "\"HELD\"".to_owned())]
        );
    }

    // Verifies: OPS-045, RSK-084.
    #[test]
    fn a_queue_belongs_to_whoever_may_decide_its_items() {
        let of = |rights: &[&str]| {
            let rights: Vec<Code> = rights.iter().map(|one| Code::parse(one).unwrap()).collect();
            queues(&rights)
        };
        assert!(of(&[]).is_empty() && of(&["wallet.party.view"]).is_empty());
        let fraud = of(&["wallet.risk.decide"]);
        assert!(fraud.contains(&QueueKind::HeldMovements));
        assert!(!fraud.contains(&QueueKind::AmlAlerts) && !fraud.contains(&QueueKind::Disputes));
        assert!(of(&["wallet.risk.aml"]).contains(&QueueKind::AmlAlerts));
    }

    // Verifies: STF-027, STF-062, OPS-031. Each class of an action is the one by which the door
    // of the acting module checks its signatures.
    #[test]
    fn every_action_has_the_class_of_the_signing_table() {
        use kit_contract::{SIGNING, SIGNING_ALONE, STOPPING};
        for (action, class) in operations::actions() {
            let name = operation_of(action);
            let two = SIGNING.iter().find(|row| row.0 == name);
            let fits = match class {
                0 => STOPPING.contains(&name),
                1 => SIGNING_ALONE.contains(&name),
                class => {
                    two.is_some_and(|row| i16::from(row.1) <= class && class <= i16::from(row.2))
                }
            };
            assert!(fits, "{action} {class} {two:?}");
        }
    }
}
