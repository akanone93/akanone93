// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! `identity.VerifyApproval` (identity.md §4.7): every proof is checked here, the approval is
//! used once, and one answer covers every failed check (`IDN-072`).

use aws_lc_rs::digest::{SHA256, digest};
use kit_contract::{Admitted, Code, Halt, Module};
use kit_db::{At, Cause, Context, RowId, Tx};
use kit_errors::GeneralError;
use kit_flow::{Boundary, Moment};
use kit_ids::{ApprovalId, Instant, PartyId};
use pin::PinApi;
use proofs::{ActCode, Content, Word};

use crate::approval::RAISES_LIMIT;
use crate::module::{Fault, Outside, SignIn, row};
use crate::proof::Proof;
use crate::queries::UsedBy;
use crate::queries::{
    AddApproval, AddEvidence, AddProofOf, AddRefused, AddState, AnyLimited, ApprovalRow,
};
use crate::queries::{FindAccess, FindApproval, FindQuestion, LockAccessAlone};
use crate::secrets::base64;
use crate::stops::{Gives, OPEN_UNDER_OWN_STOP};
use crate::{IdentityError, IdentityLevel, IdentityMethod};
use crate::{VerifyApprovalRequest, VerifyApprovalResponse, op};

/// The most confirmations that one request brings.
const CONFIRMATIONS: usize = 3;

/// Why a confirmation was not taken. The reason of a failed check goes to the watch only.
pub(crate) enum Stop {
    Wrong(&'static str),
    /// Every proof is good, but the access is not open: said only then (`IDN-056`).
    Blocked,
    Fault(Fault),
}

impl<E: Into<Fault>> From<E> for Stop {
    fn from(error: E) -> Self {
        Self::Fault(error.into())
    }
}

/// What is confirmed, and for whom.
pub(crate) struct Claim {
    pub(crate) party: PartyId,
    pub(crate) operation: String,
    pub(crate) text: String,
    pub(crate) content: Content,
    pub(crate) hash: [u8; 32],
    pub(crate) level: IdentityLevel,
}

/// What is stored already: the answer of this same request, or an approval that waits.
enum Known {
    /// The access is not open: nothing is stored or answered, only the proofs are checked.
    Shut,
    Answered(VerifyApprovalResponse),
    Open(Option<RowId>),
}

enum Outcome {
    Used(VerifyApprovalResponse),
    More(Vec<Code>),
}

pub(crate) fn sha256(bytes: &[u8]) -> [u8; 32] {
    let mut out = [0_u8; 32];
    for (to, from) in out.iter_mut().zip(digest(&SHA256, bytes).as_ref()) {
        *to = *from;
    }
    out
}

/// Whether this act is one that a part may have confirmed; the others are the sign-in's own.
pub(crate) fn of_a_part(act: ActCode) -> bool {
    !matches!(
        act,
        ActCode::SignIn
            | ActCode::View
            | ActCode::PinNew
            | ActCode::PinAgain
            | ActCode::PinPresent
            | ActCode::PhoneAdd
    )
}

pub(crate) const fn level_code(level: IdentityLevel) -> &'static str {
    match level {
        IdentityLevel::Approve => "approve",
        IdentityLevel::ApprovePlus => "approve_plus",
    }
}

fn answer(
    id: RowId,
    claim: &Claim,
    methods: Vec<IdentityMethod>,
    hash: &[u8],
) -> Result<VerifyApprovalResponse, Fault> {
    let hex = crate::secrets::hex(hash);
    Ok(VerifyApprovalResponse {
        approval_id: ApprovalId::from_bytes(*id.as_bytes()).map_err(|_| Fault::damaged())?,
        party_id: claim.party,
        methods,
        level: claim.level,
        evidence_hash: kit_contract::Hash::parse(&hex).map_err(|_| Fault::damaged())?,
    })
}

/// The stored approval must be of exactly this claim; a used one answers only its own request.
fn standing_of(
    tx_row: Option<&ApprovalRow>,
    claim: &Claim,
    named: Option<ApprovalId>,
) -> Result<Option<RowId>, Stop> {
    let Some((id, kind, subject, party, level, _, hash, .., expired, state)) = tx_row else {
        let unprepared = Word::write(&claim.content.binding().reference).starts_with("apr_");
        if unprepared || named.is_some() {
            return Err(Stop::Wrong("approval"));
        }
        return Ok(None);
    };
    let fits = *party == row(claim.party.to_bytes())
        && (subject == "guardian") == (claim.content.act() == ActCode::PhoneAdd)
        && hash.as_slice() == claim.hash
        && level == level_code(claim.level)
        && named.is_none_or(|named| row(named.to_bytes()) == *id)
        && (kind == "payment"
            || *subject == claim.operation
            || claim.operation == "identity.AnswerApproval");
    if !fits {
        return Err(Stop::Wrong("approval"));
    }
    match state.as_str() {
        "cancelled" | "refused" => Err(Stop::Wrong("state")),
        "expired" => Err(IdentityError::ApprovalExpired.into()),
        "used" => Ok(Some(*id)),
        _ if *expired => Err(IdentityError::ApprovalExpired.into()),
        _ => Ok(Some(*id)),
    }
}

/// The stored answer of the same request, `WLT-1391` for every other.
async fn repeated(
    tx: &mut Tx<'_>,
    id: RowId,
    claim: &Claim,
    key: &str,
) -> Result<VerifyApprovalResponse, Stop> {
    let used = tx.optional::<UsedBy>((id,)).await?;
    let (operation, action, methods, _, hash) = used.ok_or_else(Fault::damaged)?;
    if operation != claim.operation || action != key {
        return Err(IdentityError::ApprovalUsed.into());
    }
    let methods = methods.iter().filter_map(|m| IdentityMethod::of(m));
    Ok(answer(id, claim, methods.collect(), &hash)?)
}

/// What the acting part asks to be checked, read from its request.
fn claim_of(module: Option<Module>, request: &VerifyApprovalRequest) -> Result<Claim, Stop> {
    let operation = request.operation.as_str().to_owned();
    let own = module.is_some_and(|module| {
        let rest = operation.strip_prefix(module.name());
        rest.is_some_and(|rest| rest.starts_with('.'))
    });
    if !own {
        return Err(Stop::Wrong("operation"));
    }
    let text = base64(request.content.as_str())
        .and_then(|bytes| String::from_utf8(bytes).ok())
        .ok_or(Stop::Wrong("content"))?;
    let content = Content::read(text.as_bytes()).map_err(|_| Stop::Wrong("content"))?;
    content
        .compare(text.as_bytes())
        .map_err(|_| Stop::Wrong("content"))?;
    let party = request.party_id;
    let other = content
        .for_party()
        .is_some_and(|named| Word::write(named) != party.to_string());
    // The one `phone_add` that is confirmed here is the yes of a guardian, for the child that
    // `for` names (`IDN-130`); the stored question is checked against it.
    let guardians =
        operation == "identity.AnswerApproval" && content.act() == ActCode::PhoneAdd && other;
    if !guardians && (!of_a_part(content.act()) || other) {
        return Err(Stop::Wrong("content"));
    }
    Ok(Claim {
        party,
        operation,
        hash: sha256(text.as_bytes()),
        text,
        content,
        level: request.level,
    })
}

impl<P: PinApi<Store = kit_contract::NoStore>, O: Outside> SignIn<P, O> {
    /// `identity.VerifyApproval`: checks the confirmation of one operation and uses its
    /// approval once.
    ///
    /// # Errors
    /// `WLT-0012` for every failed check, `WLT-1376` while one of two proofs is missing,
    /// `WLT-1391` for a used and `WLT-1392` for a late approval, and those of the PIN service.
    pub async fn verify_approval(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::VerifyApproval>,
        request: VerifyApprovalRequest,
    ) -> Result<VerifyApprovalResponse, Halt<IdentityError>> {
        let module = admitted.principal().calling_module();
        let party = request.party_id;
        let operation = request.operation.as_str().to_owned();
        let deadline = admitted.deadline();
        match self.verify(ctx, deadline, module, &request).await {
            Ok(Outcome::Used(response)) => Ok(response),
            Ok(Outcome::More(kinds)) => Err(IdentityError::MoreProofNeeded { kinds }.into()),
            Err(Stop::Blocked) => {
                let noted = self
                    .note_refusal(
                        ctx,
                        party,
                        (&operation, request.action_key.as_str()),
                        "access",
                    )
                    .await;
                noted.map_err(|fault| Halt::from(fault.refusal()))?;
                Err(IdentityError::AccessBlocked.into())
            }
            Err(Stop::Wrong(reason)) => {
                let noted = self
                    .note_refusal(
                        ctx,
                        party,
                        (&operation, request.action_key.as_str()),
                        reason,
                    )
                    .await;
                noted.map_err(|fault| Halt::from(fault.refusal()))?;
                Err(Halt::from(GeneralError::ApprovalRequired))
            }
            Err(Stop::Fault(Fault::Below(halted))) => Err(halted.into()),
            Err(Stop::Fault(fault)) => Err(Halt::from(fault.refusal())),
        }
    }

    /// Tells the watch which check has failed; nothing else changes.
    async fn note_refusal(
        &self,
        ctx: &mut Context,
        party: PartyId,
        (operation, action): (&str, &str),
        reason: &'static str,
    ) -> Result<(), Fault> {
        let person = row(party.to_bytes());
        // The same request refused for the same reason is one signal.
        let cause = [person.as_bytes(), action.as_bytes(), reason.as_bytes()];
        let once = self.secrets.hash("refused", &cause);
        self.boundaries.step_boundary(Boundary::new(
            "identity.verify",
            "note_refusal 1",
            Moment::BeforeChange,
        ));
        ctx.transaction_boxed(Cause::operation("identity.VerifyApproval"), |tx| {
            Box::pin(async move {
                let values = (person, operation, reason, &once[..]);
                tx.run::<AddRefused>(values).await?;
                Ok::<_, Fault>(())
            })
        })
        .await
    }

    /// The person may act, and what is stored for this reference fits.
    async fn known(
        &self,
        ctx: &mut Context,
        request: &VerifyApprovalRequest,
        claim: &Claim,
    ) -> Result<Known, Stop> {
        let key = request.action_key.as_str();
        let person = row(claim.party.to_bytes());
        let reference = Word::write(&claim.content.binding().reference);
        let (access, found) = ctx
            .read_boxed(|rx| {
                let reference = reference.as_str();
                Box::pin(async move {
                    let access = rx.optional::<FindAccess>((person,)).await?;
                    let found = rx.optional::<FindApproval>((reference,)).await?;
                    Ok::<_, Fault>((access, found))
                })
            })
            .await?;
        match access.map(|(state, ..)| state) {
            Some(state) if state == "open" => {}
            Some(_) => return Ok(Known::Shut),
            None => return Err(Stop::Wrong("access")),
        }
        let known = standing_of(found.as_ref(), claim, request.approval_id)?;
        let used = found.is_some_and(|found| found.10 == "used");
        let Some(id) = known.filter(|_| used) else {
            return Ok(Known::Open(known));
        };
        self.boundaries.step_boundary(Boundary::new(
            "identity.verify",
            "known 1",
            Moment::BeforeChange,
        ));
        let stored = ctx
            .transaction_boxed(Cause::operation("identity.VerifyApproval"), |tx| {
                Box::pin(async move { Ok::<_, Fault>(repeated(tx, id, claim, key).await) })
            })
            .await??;
        Ok(Known::Answered(stored))
    }

    async fn verify(
        &self,
        ctx: &mut Context,
        deadline: Instant,
        module: Option<Module>,
        request: &VerifyApprovalRequest,
    ) -> Result<Outcome, Stop> {
        let claim = claim_of(module, request)?;
        let (known, shut) = match self.known(ctx, request, &claim).await? {
            Known::Answered(stored) => {
                self.may_confirm(ctx, &claim).await?;
                return Ok(Outcome::Used(stored));
            }
            Known::Open(known) => (known, false),
            Known::Shut => (None, true),
        };
        let answering = claim.operation == "identity.AnswerApproval";
        let now = self.proof_time()?;
        if now >= claim.content.binding().until {
            return Err(IdentityError::ApprovalExpired.into());
        }
        if request.confirmations.len() > CONFIRMATIONS {
            return Err(Stop::Wrong("confirmation"));
        }
        let mut proofs = Vec::new();
        for confirmation in &request.confirmations {
            proofs.push(self.proof(ctx, deadline, &claim, confirmation).await?);
        }
        if shut {
            let none = proofs.is_empty();
            return Err(if none {
                Stop::Wrong("confirmation")
            } else {
                Stop::Blocked
            });
        }
        self.may_confirm(ctx, &claim).await?;
        if answering {
            let id = known.ok_or(Stop::Wrong("approval"))?;
            return self.keep_answer(ctx, id, &claim, proofs).await;
        }
        if let Some(id) = known {
            proofs.extend(self.stored_proofs(ctx, id, &claim).await?);
        }
        self.use_once(ctx, request, &claim, proofs).await
    }

    /// Asked once every proof holds, so that a stranger learns nothing about a stop.
    async fn may_confirm(&self, ctx: &mut Context, claim: &Claim) -> Result<(), Fault> {
        let open = OPEN_UNDER_OWN_STOP.contains(&claim.operation.as_str());
        let gives = if claim.operation == RAISES_LIMIT {
            Gives::NamedNewMeans
        } else if open {
            Gives::Access
        } else {
            Gives::Named
        };
        self.may_give(ctx, (Some(claim.party), None), gives).await
    }

    /// The signature of another phone, kept for the question that it answers.
    async fn keep_answer(
        &self,
        ctx: &mut Context,
        id: RowId,
        claim: &Claim,
        proofs: Vec<Proof>,
    ) -> Result<Outcome, Stop> {
        let [proof] = proofs.as_slice() else {
            return Err(Stop::Wrong("confirmation"));
        };
        let sealed = self
            .seal_for_person(claim.party, id, &proof.bytes)
            .ok_or_else(Fault::damaged)?;
        // Another person answers with a phone only.
        let device = proof.device.ok_or(Stop::Wrong("method"))?;
        self.boundaries.step_boundary(Boundary::new(
            "identity.verify",
            "keep_answer 1",
            Moment::BeforeChange,
        ));
        let asked = proof.key.is_some()
            && ctx
                .transaction_boxed(Cause::operation("identity.VerifyApproval"), |tx| {
                    let sealed = sealed.as_slice();
                    Box::pin(async move {
                        let question = tx.optional::<FindQuestion>((id,)).await?;
                        let asked = question
                            .is_some_and(|(asked,)| asked.is_none_or(|asked| asked == device));
                        if asked {
                            tx.run::<AddProofOf>((id, device, sealed)).await?;
                        }
                        Ok::<_, Fault>(asked)
                    })
                })
                .await?;
        if !asked {
            return Err(Stop::Wrong("question"));
        }
        let methods = vec![IdentityMethod::OtherPhone];
        let hash = sha256(&proof.bytes);
        Ok(Outcome::Used(answer(id, claim, methods, &hash)?))
    }

    /// Stores the evidence twice and uses the approval, or keeps the one proof of two.
    async fn use_once(
        &self,
        ctx: &mut Context,
        request: &VerifyApprovalRequest,
        claim: &Claim,
        mut proofs: Vec<Proof>,
    ) -> Result<Outcome, Stop> {
        proofs.sort_by(|a, b| a.key.cmp(&b.key));
        proofs.dedup_by(|a, b| a.key == b.key);
        if proofs.is_empty() {
            return Err(Stop::Wrong("confirmation"));
        }
        // A proof that waits for a second one is kept with its phone: refused before anything
        // is written.
        let waits = proofs.len() <= usize::from(claim.level == IdentityLevel::ApprovePlus);
        if waits && proofs.iter().any(|proof| proof.device.is_none()) {
            return Err(Stop::Wrong("method"));
        }
        let new = ApprovalId::new(&*self.clock, &*self.random);
        let reference = Word::write(&claim.content.binding().reference);
        let person = row(claim.party.to_bytes());
        // Money is never released with a phone that the platform rates below the level.
        let act = Word::write(&claim.content.act());
        let money = request.movement_id.is_some() || kit_contract::PAYMENTS.contains(&act.as_str());
        let devices: Vec<RowId> = proofs.iter().filter_map(|proof| proof.device).collect();
        self.boundaries.step_boundary(Boundary::new(
            "identity.verify",
            "use_once 1",
            Moment::BeforeChange,
        ));
        let outcome = ctx
            .transaction_boxed(Cause::operation("identity.VerifyApproval"), |tx| {
                let (proofs, reference) = (&proofs, reference.as_str());
                let devices = devices.as_slice();
                Box::pin(async move {
                    let done: Result<Outcome, Stop> = async {
                        if money && tx.optional::<AnyLimited>((devices,)).await?.is_some() {
                            return Err(Fault::General(GeneralError::AssuranceTooLow).into());
                        }
                        let access = tx.lock::<LockAccessAlone>(&[person]).await?;
                        if access.first().is_none_or(|(state,)| state != "open") {
                            return Err(Stop::Blocked);
                        }
                        let found = tx.optional::<FindApproval>((reference,)).await?;
                        let id = match standing_of(found.as_ref(), claim, request.approval_id)? {
                            Some(id) => id,
                            None => self.open_payment(tx, new, claim, reference).await?,
                        };
                        let state = found.as_ref().map_or("open", |found| found.10.as_str());
                        self.settle(tx, (id, state), request, claim, proofs).await
                    }
                    .await;
                    match done {
                        Err(Stop::Fault(fault)) => Err(fault),
                        other => Ok(other),
                    }
                })
            })
            .await??;
        Ok(outcome)
    }

    /// The approval of a payment begins with its first check.
    async fn open_payment(
        &self,
        tx: &mut Tx<'_>,
        new: ApprovalId,
        claim: &Claim,
        reference: &str,
    ) -> Result<RowId, Stop> {
        let until = i64::try_from(claim.content.binding().until.as_millis())
            .ok()
            .and_then(|millis| Instant::from_unix_millis(millis).ok())
            .ok_or_else(Fault::damaged)?;
        let lifetime = i32::try_from(self.settings.approval_seconds);
        let id = row(new.to_bytes());
        let values = (
            id,
            reference,
            "payment",
            claim.operation.as_str(),
            row(claim.party.to_bytes()),
            level_code(claim.level),
            None,
            claim.hash.as_slice(),
            None,
            At(until),
            lifetime.map_err(|_| Fault::damaged())?,
        );
        let added = tx.optional::<AddApproval>(values).await?;
        added.ok_or_else(Fault::damaged)?;
        tx.run::<AddState>((id, "open")).await?;
        Ok(id)
    }

    /// With the access held: the stored answer, the first of two proofs, or the use.
    async fn settle(
        &self,
        tx: &mut Tx<'_>,
        (id, state): (RowId, &str),
        request: &VerifyApprovalRequest,
        claim: &Claim,
        proofs: &[Proof],
    ) -> Result<Outcome, Stop> {
        let key = request.action_key.as_str();
        if state == "used" {
            return Ok(Outcome::Used(repeated(tx, id, claim, key).await?));
        }
        if proofs.len() <= usize::from(claim.level == IdentityLevel::ApprovePlus) {
            self.keep_first(tx, id, claim, proofs).await?;
            if state == "open" {
                tx.run::<AddState>((id, "partial")).await?;
            }
            return Ok(Outcome::More(missing(proofs)));
        }
        if state == "partial" {
            tx.run::<AddState>((id, "granted")).await?;
        }
        let evidence: Vec<&[u8]> = proofs.iter().map(|proof| proof.bytes.as_slice()).collect();
        let evidence = evidence.join(&b'\n');
        let hash = sha256(&evidence);
        // Without both copies the approval is not used (`IDN-077`).
        let kept = self.seal_for_person(claim.party, id, &evidence);
        let watched = self.seal_for_watch(id, &evidence);
        let (Some(kept), Some(watched)) = (kept, watched) else {
            return Err(Stop::Fault(Fault::damaged()));
        };
        let methods: Vec<IdentityMethod> = proofs.iter().map(|proof| proof.method).collect();
        tx.run::<AddState>((id, "used")).await?;
        let values = (
            id,
            claim.operation.as_str(),
            key,
            request.movement_id.map(|id| row(id.to_bytes())),
            methods.iter().map(|m| m.code().to_owned()).collect(),
            level_code(claim.level),
            hash.as_slice(),
            kept.as_slice(),
            watched.as_slice(),
        );
        tx.run::<AddEvidence>(values).await?;
        Ok(Outcome::Used(answer(id, claim, methods, &hash)?))
    }

    async fn keep_first(
        &self,
        tx: &mut Tx<'_>,
        id: RowId,
        claim: &Claim,
        proofs: &[Proof],
    ) -> Result<(), Fault> {
        // Only one proof is left here, or the level would be reached.
        for proof in proofs.iter().take(1) {
            let sealed = self.seal_for_person(claim.party, id, &proof.bytes);
            let sealed = sealed.ok_or_else(Fault::damaged)?;
            let device = proof.device.ok_or_else(Fault::damaged)?;
            tx.run::<AddProofOf>((id, device, &sealed)).await?;
        }
        Ok(())
    }
}

/// The kinds that would add a second proof to the one that is there.
fn missing(given: &[Proof]) -> Vec<Code> {
    let pin = given.iter().any(|proof| proof.key.is_none());
    let kinds = if pin {
        ["approval_key", "other_phone"]
    } else {
        ["pin", "other_phone"]
    };
    kinds
        .iter()
        .filter_map(|kind| Code::parse(kind).ok())
        .collect()
}
