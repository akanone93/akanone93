// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The yes of the guardian of a child (`IDN-130`, identity.md §4.7): for every phone of the
//! child the guardian is asked over the keys of that phone, signs on the own phone, and the yes
//! is used once, in the change that gives the child the means.

use kit_contract::Code;
use kit_db::{At, Cause, Context, RowId, Tx};
use kit_flow::{Boundary, Moment};
use kit_ids::{ApprovalId, Instant, PartyId};
use pin::{PinApi, PinProofKind};
use proofs::{Binding, Channel, ConfirmedFor, Content, Reference, Word};

use crate::module::{Fault, Outside, SignIn, row};
use crate::newphone::facts;
use crate::queries::{AddApproval, AddEvidence, AddGuardianQuestion, AddQuestion, AddState};
use crate::queries::{GuardianAsked, GuardianOf, LockAccessAlone};
use crate::secrets::to_base64;
use crate::stops::Gives;
use crate::verify::{Claim, Stop, sha256};
use crate::{IdentityApprovalRequested, IdentityError, IdentityEvent, IdentityLevel};

/// The phone of a child, about which the guardian is asked.
#[derive(Clone, Copy)]
pub(crate) struct ChildPhone<'a> {
    pub(crate) model: &'a str,
    pub(crate) public: &'a [u8],
    pub(crate) approval: Option<&'a [u8]>,
}

/// A yes that holds now, ready to be used.
#[derive(Clone)]
pub(crate) struct Agreed {
    id: RowId,
    evidence: Vec<u8>,
    person_copy: Vec<u8>,
    watch_copy: Vec<u8>,
}

impl Agreed {
    /// The signature of the guardian, which the PIN service checks itself (`WLT-1432`).
    pub(crate) fn proof(&self) -> Result<pin::PinProof, Fault> {
        let proof = to_base64(&self.evidence).ok_or_else(Fault::damaged)?;
        Ok(pin::PinProof {
            kind: PinProofKind::Guardian,
            proof: Some(proof),
        })
    }

    /// Uses the yes for this phone; the database accepts it once, from the guardian only.
    pub(crate) async fn use_on(
        &self,
        tx: &mut Tx<'_>,
        operation: &'static str,
        phone: RowId,
    ) -> Result<(), Fault> {
        tx.run::<AddState>((self.id, "used")).await?;
        let device = uuid_text(phone);
        let hash = sha256(&self.evidence);
        let values = (
            self.id,
            operation,
            device.as_str(),
            None,
            vec!["approval_key".to_owned()],
            "approve",
            hash.as_slice(),
            self.person_copy.as_slice(),
            self.watch_copy.as_slice(),
        );
        tx.run::<AddEvidence>(values).await?;
        Ok(())
    }
}

fn uuid_text(id: RowId) -> String {
    let mut text = crate::secrets::hex(id.as_bytes());
    for at in [20, 16, 12, 8] {
        if text.is_char_boundary(at) {
            text.insert(at, '-');
        }
    }
    text
}

/// What the guardian signs: the keys of the phone, `for` the child, under this question.
fn content_of(child: PartyId, phone: ChildPhone<'_>, of: &Binding) -> Result<Content, Fault> {
    let wrong = || Fault::Refused(IdentityError::ProofInvalid);
    let key = |public| proofs::PersonKey::new(public).map_err(|_| wrong());
    let approval = phone.approval.map(key).transpose()?;
    let add = facts(phone.model, &key(phone.public)?, approval.as_ref())?;
    let confirmed = ConfirmedFor {
        facts: add,
        party: Word::read(&child.to_string()).map_err(|_| Fault::damaged())?,
    };
    proofs::content(&confirmed, of, Channel::App).map_err(|_| wrong())
}

/// The question that was asked last, and how it stands.
struct Asked {
    id: RowId,
    content: String,
    late: bool,
    state: String,
}

impl<P: PinApi<Store = kit_contract::NoStore>, O: Outside> SignIn<P, O> {
    /// The yes for this phone of a child; `None` for a person without a guardian. While there
    /// is no yes that holds now, the guardian is asked and the answer is `WLT-1432`.
    pub(crate) async fn guardian_yes(
        &self,
        ctx: &mut Context,
        (child, phone): (PartyId, ChildPhone<'_>),
        operation: &'static str,
    ) -> Result<Option<Agreed>, Fault> {
        let person = row(child.to_bytes());
        let found = ctx
            .read_boxed(|rx| {
                Box::pin(async move {
                    let found = rx.optional::<GuardianOf>((person,)).await;
                    found.map_err(Fault::from)
                })
            })
            .await?;
        let Some((guardian,)) = found else {
            return Ok(None);
        };
        let thumbprint = crate::completion::thumbprint(phone.public)?;
        let asked = last_asked(ctx, (person, guardian), &thumbprint).await?;
        let guardian = PartyId::from_bytes(*guardian.as_bytes()).map_err(|_| Fault::damaged())?;
        if let Some(asked) = asked.filter(|asked| !asked.late) {
            if asked.state == "granted"
                && let Some(agreed) = self
                    .still_holds(ctx, &asked, (child, phone, guardian))
                    .await?
            {
                return Ok(Some(agreed));
            }
            if asked.state == "open" {
                return Err(IdentityError::GuardianNeeded.into());
            }
        }
        self.ask_guardian(ctx, (child, phone, guardian), operation)
            .await?;
        Err(IdentityError::GuardianNeeded.into())
    }

    /// The stored signature, checked again as the guardian and the phones stand now.
    async fn still_holds(
        &self,
        ctx: &mut Context,
        asked: &Asked,
        (child, phone, guardian): (PartyId, ChildPhone<'_>, PartyId),
    ) -> Result<Option<Agreed>, Fault> {
        let text = asked.content.clone();
        let content = Content::read(text.as_bytes()).map_err(|_| Fault::damaged())?;
        let expected = content_of(child, phone, content.binding())?;
        if expected.write().map_err(|_| Fault::damaged())? != text
            || self.proof_time()? >= content.binding().until
        {
            return Ok(None);
        }
        let claim = Claim {
            party: guardian,
            operation: "identity.AnswerApproval".to_owned(),
            hash: sha256(text.as_bytes()),
            text,
            content,
            level: IdentityLevel::Approve,
        };
        let proofs = match self.stored_proofs(ctx, asked.id, &claim).await {
            Ok(proofs) => proofs,
            Err(Stop::Fault(fault)) => return Err(fault),
            Err(Stop::Wrong(_) | Stop::Blocked) => return Ok(None),
        };
        let Some(proof) = proofs.into_iter().find(|proof| proof.key.is_some()) else {
            return Ok(None);
        };
        self.may_give(ctx, (Some(guardian), None), Gives::NamedNewMeans)
            .await?;
        let id = asked.id;
        let person_copy = self.seal_for_person(guardian, id, &proof.bytes);
        let watch_copy = self.seal_for_watch(id, &proof.bytes);
        let (Some(person_copy), Some(watch_copy)) = (person_copy, watch_copy) else {
            return Err(Fault::damaged());
        };
        Ok(Some(Agreed {
            id,
            evidence: proof.bytes,
            person_copy,
            watch_copy,
        }))
    }

    /// Puts the question to the phones of the guardian, if the guardian may act. The questions
    /// about one child count, so that nobody can tire a guardian with them.
    async fn ask_guardian(
        &self,
        ctx: &mut Context,
        (child, phone, guardian): (PartyId, ChildPhone<'_>, PartyId),
        operation: &'static str,
    ) -> Result<(), Fault> {
        let pace = self
            .secrets
            .hash("guardian-question", &[&child.to_bytes()[..]]);
        let limit = self.settings.number_attempts;
        self.count(ctx, "number", &pace, limit).await?;
        let id = ApprovalId::new(&*self.clock, &*self.random);
        let lifetime = self.settings.request_seconds.clamp(3_600, 259_200);
        let millis = self.clock.now().unix_millis();
        let millis = millis.saturating_add(i64::from(lifetime).saturating_mul(1000));
        let until = Instant::from_unix_millis(millis).map_err(|_| Fault::damaged())?;
        let binding = Binding {
            reference: Reference::read(&id.to_string()).map_err(|_| Fault::damaged())?,
            until: u64::try_from(millis)
                .ok()
                .and_then(|millis| proofs::Instant::from_millis(millis).ok())
                .ok_or_else(Fault::damaged)?,
        };
        let text = content_of(child, phone, &binding)?;
        let text = text.write().map_err(|_| Fault::damaged())?;
        let thumbprint = crate::completion::thumbprint(phone.public)?;
        let lifetime = i32::try_from(lifetime).map_err(|_| Fault::damaged())?;
        let (approval, child, asked) = (
            row(id.to_bytes()),
            row(child.to_bytes()),
            row(guardian.to_bytes()),
        );
        let event = IdentityApprovalRequested {
            approval_id: id,
            party_id: guardian,
            subject: Code::parse("guardian").map_err(|_| Fault::damaged())?,
            expires_at: until,
        };
        let event = IdentityEvent::ApprovalRequested(event);
        self.boundaries.step_boundary(Boundary::new(
            "identity.guardian",
            "ask_guardian 1",
            Moment::BeforeChange,
        ));
        ctx.transaction_boxed(Cause::operation(operation), |tx| {
            let (text, thumbprint) = (text.as_str(), thumbprint.as_str());
            let (name, event) = (id.to_string(), &event);
            Box::pin(async move {
                let access = tx.lock::<LockAccessAlone>(&[asked]).await?;
                if access.first().is_none_or(|(state,)| state != "open") {
                    return Ok::<_, Fault>(());
                }
                let hash = sha256(text.as_bytes());
                let values = (
                    approval,
                    name.as_str(),
                    "request",
                    "guardian",
                    asked,
                    "approve",
                    Some(text),
                    hash.as_slice(),
                    None,
                    At(until),
                    lifetime,
                );
                let added = tx.optional::<AddApproval>(values).await?;
                added.ok_or_else(Fault::damaged)?;
                tx.run::<AddState>((approval, "open")).await?;
                let values = (approval, None, "app", None, None);
                tx.run::<AddQuestion>(values).await?;
                tx.run::<AddGuardianQuestion>((approval, child, thumbprint))
                    .await?;
                kit_events::write(tx, name.clone(), event).await?;
                Ok(())
            })
        })
        .await
    }
}

async fn last_asked(
    ctx: &mut Context,
    (child, guardian): (RowId, RowId),
    thumbprint: &str,
) -> Result<Option<Asked>, Fault> {
    let found = ctx
        .read_boxed(|rx| {
            Box::pin(async move {
                let values = (child, guardian, thumbprint);
                rx.optional::<GuardianAsked>(values)
                    .await
                    .map_err(Fault::from)
            })
        })
        .await?;
    let Some((id, content, late, state)) = found else {
        return Ok(None);
    };
    Ok(Some(Asked {
        id,
        content: content.ok_or_else(Fault::damaged)?,
        late,
        state,
    }))
}
