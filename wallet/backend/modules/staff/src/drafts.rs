// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Changes with signatures (STF-030 to STF-038).

use kit_flow::{Boundary, Moment};
use std::sync::Arc;

use kit_contract::{Admitted, Declared, EntityRef, PersonalText};
use kit_db::{At, Cause, Context, RowId, Tx};
use kit_errors::GeneralError;
use kit_ids::{Instant, PartyId, StaffChangeId, StaffId};
use kit_money::Money;
use proofs::{Effect, Hash, StaffContent, StaffKind, Word};

use crate::changes::tell;
use crate::common::{answer, digest_of, said};
use crate::fault::Fault;
use crate::module::{Core, asking, id, staff_row, standing};
use crate::persons::next_page;
use crate::queries::{
    KeyByCredential, ListChangesPage, Object, OpenChange, Prepare, Sign, SignData, Withdraw,
};
use crate::settings::Rules;
use crate::signin::counted;
use crate::views::signatures;
use crate::webauthn::{decode, genuine, signed, signed_at};
use crate::{
    GetChangeRequest, GetChangeResponse, ListChangesRequest, ListChangesResponse,
    ObjectChangeRequest, ObjectChangeResponse, Outside, PrepareChangeRequest,
    PrepareChangeResponse, SignChangeRequest, SignChangeResponse, StaffChangeApproved,
    StaffChangeClass, StaffChangeEffect, StaffChangeKind, StaffChangeObjected, StaffChangePrepared,
    StaffChangeState, StaffError, StaffEvent, StaffSignature, WithdrawChangeRequest,
    WithdrawChangeResponse, op,
};

/// What is to be signed.
pub(crate) struct Draft<'a> {
    pub(crate) id: StaffChangeId,
    pub(crate) module: &'a str,
    pub(crate) kind: StaffChangeKind,
    pub(crate) op: &'a str,
    pub(crate) reference: &'a str,
    pub(crate) content: &'a [u8],
    pub(crate) effect: StaffChangeEffect,
    /// The class that the module asks for; the listed one is the floor.
    pub(crate) class: i16,
    pub(crate) money: Option<Money>,
    pub(crate) to: Option<&'a EntityRef>,
    pub(crate) by: StaffId,
    pub(crate) subject: Option<StaffId>,
    pub(crate) reason: &'a PersonalText,
}

/// The bytes that the signatures of a draft cover.
fn signed_content(draft: &Draft<'_>, from: At, until: At) -> Result<Vec<u8>, Fault> {
    let at = |time: At| {
        let millis = u64::try_from(time.0.unix_millis()).map_err(|_| Fault::Damaged)?;
        proofs::Instant::from_millis(millis).map_err(|_| Fault::Damaged)
    };
    let kind = StaffKind::read(draft.kind.code()).map_err(|_| Fault::Damaged)?;
    let effect = Effect::read(draft.effect.code()).map_err(|_| Fault::Damaged)?;
    let (amount, currency, to) = match draft.money {
        Some(money) => {
            let units = u64::try_from(money.minor_units()).ok();
            let amount = units.and_then(|units| proofs::Amount::new(units).ok());
            let currency = proofs::Currency::read(money.currency().code()).ok();
            let to = draft.to.map(|to| proofs::Text::read(to.as_str()));
            let to = to.transpose().map_err(|_| Fault::invalid("to"))?;
            let amount = amount.ok_or(Fault::invalid("amount"))?;
            (Some(amount), currency, to)
        }
        None if draft.to.is_none() => (None, None, None),
        None => return Err(Fault::invalid("to")),
    };
    let content = StaffContent {
        kind,
        op: Word::read(draft.op).map_err(|_| Fault::invalid("op"))?,
        reference: Word::read(draft.reference).map_err(|_| Fault::invalid("ref"))?,
        digest: Hash::of(draft.content),
        effect,
        amount,
        currency,
        to,
        not_before: at(from)?,
        expires: at(until)?,
    };
    let text = content.write().map_err(|_| Fault::invalid("content"))?;
    Ok(text.into_bytes())
}

/// The parties that a reference and a receiver name, whose own records these are (STF-015).
fn parties(reference: &str, to: Option<&EntityRef>) -> Vec<RowId> {
    // `pty_` and the 26 characters of an ID.
    let texts = core::iter::once(reference).chain(to.map(EntityRef::as_str));
    let found = texts.flat_map(|text| {
        let starts = text.match_indices("pty_");
        starts.filter_map(|(at, _)| PartyId::parse(text.get(at..at.saturating_add(30))?).ok())
    });
    found.map(|party| RowId::new(party.to_bytes())).collect()
}

/// The number of a class, as the database holds it.
fn class_number(class: StaffChangeClass) -> i16 {
    match class {
        StaffChangeClass::S1 => 1,
        StaffChangeClass::S2 => 2,
        StaffChangeClass::S3 => 3,
        StaffChangeClass::S4 => 4,
    }
}

/// The open change of an operation and reference whose life has not passed.
pub(crate) async fn open_change(
    tx: &mut Tx<'_>,
    op: &str,
    reference: &str,
) -> Result<Option<(RowId, At, At)>, Fault> {
    let open = tx.optional::<OpenChange>((op, reference)).await?;
    Ok(open
        .filter(|row| row.3)
        .map(|(change, from, until, _)| (change, from, until)))
}

impl<O: Outside + 'static> Core<O> {
    /// Opens the change of a draft, or finds the open one of the same content.
    pub(crate) async fn open_draft(
        &self,
        tx: &mut Tx<'_>,
        rules: &Rules,
        draft: Draft<'_>,
    ) -> Result<StaffChangeId, Fault> {
        let now = self.clock.now();
        let open = open_change(tx, draft.op, draft.reference).await?;
        let (from, until) = if let Some((_, from, until)) = open {
            (from, until)
        } else {
            let life = i64::from(rules.set.change_life).saturating_mul(1000);
            let until = Instant::from_unix_millis(now.unix_millis().saturating_add(life));
            (At(now), At(until.map_err(|_| Fault::Damaged)?))
        };
        let signed = signed_content(&draft, from, until)?;
        let row = RowId::new(draft.id.to_bytes());
        let reason = self.seal_reason(row, draft.reason)?;
        let what = [draft.module, draft.kind.code(), draft.op, draft.reference];
        let currency = draft.money.map(|money| money.currency().code().to_owned());
        let named = parties(draft.reference, draft.to);
        let params = (
            row,
            what.as_slice(),
            draft.content,
            signed.as_slice(),
            draft.effect.code(),
            draft.class,
            draft.money.map(Money::minor_units),
            currency.as_deref(),
            draft.to.map(EntityRef::as_str),
            staff_row(draft.by),
            from,
            until,
            reason.as_slice(),
            draft.subject.map(staff_row),
            named.as_slice(),
        );
        let (word, change) = tx
            .optional::<Prepare>(params)
            .await?
            .ok_or(Fault::Damaged)?;
        if !["new", "changed", "same"].contains(&word.as_str()) {
            answer(&word)?;
        }
        let change = id(change.ok_or(Fault::Damaged)?, StaffChangeId::from_bytes)?;
        if word != "same" {
            let view = self.change_view(tx, change, None).await?;
            let event = StaffEvent::ChangePrepared(StaffChangePrepared {
                change_id: change,
                kind: view.kind,
                change_class: view.change_class,
                digest: view.digest,
                person_ids: vec![view.prepared_by],
            });
            tell(tx, change, event).await?;
        }
        Ok(change)
    }
}

impl<O: Outside + 'static> Core<O> {
    pub(crate) async fn prepare_change(
        &self,
        tx: &mut Tx<'_>,
        admitted: &Admitted<op::PrepareChange>,
        request: &PrepareChangeRequest,
    ) -> Result<PrepareChangeResponse, Fault> {
        let module = admitted.principal().calling_module();
        let module = module
            .ok_or(Fault::General(GeneralError::NotAllowed))?
            .name();
        let rules = self.rules(tx).await?;
        rules.fresh()?;
        // Rights of staff are changed only through the operations of this module.
        let own =
            request.op.as_str().starts_with("staff.") || request.kind == StaffChangeKind::Access;
        if own && module != "staff" {
            return Err(StaffError::StaffRightMissing.into());
        }
        // A reference is no address that somebody could follow (STF-037).
        let reference = request.r#ref.as_str().to_ascii_lowercase();
        if reference.contains('/') || reference.contains("www.") {
            return Err(Fault::invalid("ref"));
        }
        let content = decode(&request.content).ok_or(Fault::invalid("content"))?;
        if digest_of(&content)? != request.digest {
            return Err(StaffError::ChangeDiffers.into());
        }
        if request.amount.is_some_and(|money| money.minor_units() <= 0) {
            return Err(Fault::invalid("amount"));
        }
        standing(tx, &[request.prepared_by], None).await?;
        let draft = Draft {
            id: StaffChangeId::new(&*self.clock, &*self.random),
            module,
            kind: request.kind,
            op: request.op.as_str(),
            reference: request.r#ref.as_str(),
            content: &content,
            effect: request.effect,
            class: class_number(request.change_class),
            money: request.amount,
            to: request.to.as_ref(),
            by: request.prepared_by,
            subject: None,
            reason: &request.reason,
        };
        let change = self.open_draft(tx, &rules, draft).await?;
        Ok(PrepareChangeResponse {
            change: self.change_view(tx, change, None).await?,
        })
    }

    /// The signature of a key of this person over exactly the content of the change.
    async fn proven(
        &self,
        tx: &mut Tx<'_>,
        rules: &Rules,
        (who, content): (StaffId, &StaffContent),
        signature: &StaffSignature,
    ) -> Result<(RowId, [Vec<u8>; 4], &'static str), Fault> {
        let refused = || Fault::from(StaffError::KeyNotAccepted);
        let nonce = decode(&signature.nonce).and_then(|n| <[u8; 32]>::try_from(n).ok());
        let nonce = nonce.ok_or_else(refused)?;
        let challenge = content.challenge(&nonce).map_err(|_| Fault::Damaged)?;
        let credential = decode(&signature.credential_id).ok_or_else(refused)?;
        let found = tx.optional::<KeyByCredential>((&credential,)).await?;
        let (key, person, public, model, thumbprint) = found.ok_or_else(refused)?;
        let stopped = self.outside.stopped().ok_or_else(Fault::unanswered)?;
        let barred = person != staff_row(who)
            || !rules.set.models.contains(&model)
            || stopped.iter().any(|stop| stop.as_slice() == thumbprint);
        if barred {
            return Err(refused());
        }
        if !signed(signature, &challenge.write(), &public, &self.trust) {
            if genuine(signature, &public, &self.trust) {
                return Err(StaffError::ChangeDiffers.into());
            }
            return Err(refused());
        }
        // A counter that does not rise tells of a copy of the key or of a repeat.
        if !counted(tx, key, signature).await? {
            return Err(refused());
        }
        let console = signed_at(signature, &challenge.write(), &self.trust.console);
        let parts = [
            &signature.authenticator_data,
            &signature.client_data_json,
            &signature.signature,
        ]
        .map(|part| decode(part).unwrap_or_default());
        let [data, client, proof] = parts;
        let origin = if console { "console" } else { "portal" };
        Ok((key, [nonce.to_vec(), data, client, proof], origin))
    }

    pub(crate) async fn sign_change(
        &self,
        tx: &mut Tx<'_>,
        admitted: &Admitted<op::SignChange>,
        request: &SignChangeRequest,
    ) -> Result<SignChangeResponse, Fault> {
        let (who, _) = asking(admitted)?;
        let rules = self.rules(tx).await?;
        rules.open("staff.SignChange")?;
        rules.fresh()?;
        standing(tx, &[who], None).await?;
        let row = RowId::new(request.change_id.to_bytes());
        let found = tx.optional::<SignData>((row,)).await?;
        let (bytes, class) = found.ok_or(Fault::General(GeneralError::NotFound))?;
        self.watch(class)?;
        let content = StaffContent::read(&bytes).map_err(|_| Fault::Damaged)?;
        let (key, [nonce, data, client, proof], origin) = self
            .proven(tx, &rules, (who, &content), &request.signature)
            .await?;
        let hash = Hash::of(&bytes);
        let wait = i64::from(rules.set.loosen_wait).saturating_mul(3600);
        let params = (
            row,
            staff_row(who),
            key,
            hash.as_bytes().as_slice(),
            origin,
            nonce.as_slice(),
            data.as_slice(),
            client.as_slice(),
            proof.as_slice(),
            wait,
        );
        let (word, state) = tx.optional::<Sign>(params).await?.ok_or(Fault::Damaged)?;
        answer(&word)?;
        let change = self.change_view(tx, request.change_id, None).await?;
        if state.as_deref() == Some("approved") {
            let persons = change.signatures.iter().map(|s| s.person_id);
            let event = StaffEvent::ChangeApproved(StaffChangeApproved {
                change_id: change.id,
                kind: change.kind,
                change_class: change.change_class,
                digest: change.digest.clone(),
                person_ids: persons.collect(),
            });
            tell(tx, change.id, event).await?;
        }
        Ok(SignChangeResponse { change })
    }

    /// A person at the own work, checked against the settings and the state of the person.
    pub(crate) async fn own_work<P: Declared>(
        &self,
        tx: &mut Tx<'_>,
        who: StaffId,
    ) -> Result<(), Fault> {
        let rules = self.rules(tx).await?;
        rules.open(P::OPERATION.full_name)?;
        standing(tx, &[who], None).await?;
        Ok(())
    }

    /// Stopping works also while the settings are old.
    pub(crate) async fn object_change(
        &self,
        tx: &mut Tx<'_>,
        admitted: &Admitted<op::ObjectChange>,
        request: &ObjectChangeRequest,
    ) -> Result<ObjectChangeResponse, Fault> {
        let (who, _) = asking(admitted)?;
        self.own_work::<op::ObjectChange>(tx, who).await?;
        let row = RowId::new(request.change_id.to_bytes());
        let word = said(tx.optional::<Object>((row, staff_row(who))).await?)?;
        answer(&word)?;
        let change = self.change_view(tx, request.change_id, None).await?;
        let event = StaffEvent::ChangeObjected(StaffChangeObjected {
            change_id: change.id,
            kind: change.kind,
            change_class: change.change_class,
            digest: change.digest.clone(),
            person_ids: vec![who],
        });
        tell(tx, change.id, event).await?;
        Ok(ObjectChangeResponse { change })
    }

    pub(crate) async fn withdraw_change(
        &self,
        tx: &mut Tx<'_>,
        admitted: &Admitted<op::WithdrawChange>,
        request: &WithdrawChangeRequest,
    ) -> Result<WithdrawChangeResponse, Fault> {
        let (who, _) = asking(admitted)?;
        self.own_work::<op::WithdrawChange>(tx, who).await?;
        let row = RowId::new(request.change_id.to_bytes());
        let word = said(tx.optional::<Withdraw>((row, staff_row(who))).await?)?;
        answer(&word)?;
        Ok(WithdrawChangeResponse {
            change: self.change_view(tx, request.change_id, None).await?,
        })
    }

    pub(crate) async fn list_changes(
        self: Arc<Self>,
        ctx: &mut Context,
        admitted: &Admitted<op::ListChanges>,
        request: ListChangesRequest,
    ) -> Result<ListChangesResponse, Fault> {
        let size = i64::from(request.page_size.unwrap_or(50).clamp(1, 100));
        let after = match &request.page_token {
            Some(token) => StaffChangeId::parse(token.as_str())
                .map_err(|_| Fault::invalid("page_token"))?
                .to_bytes(),
            None => [0; 16],
        };
        // As for one change: a part of the system sees all, a person those of the own work.
        let viewer = match admitted.principal().calling_module() {
            Some(_) => None,
            None => Some(asking(admitted)?.0),
        };
        let core = Arc::clone(&self);
        self.boundaries.step_boundary(Boundary::new(
            "staff.drafts",
            "list_changes 1",
            Moment::BeforeChange,
        ));
        ctx.transaction_boxed(Cause::operation("staff.ListChanges"), move |tx| {
            let (core, request) = (Arc::clone(&core), request.clone());
            Box::pin(async move {
                if let Some(who) = viewer {
                    core.own_work::<op::ListChanges>(tx, who).await?;
                }
                let params = (
                    RowId::new(after),
                    request.state.map(StaffChangeState::code),
                    request.kind.map(StaffChangeKind::code),
                    viewer.map(staff_row),
                    size.saturating_add(1),
                );
                let mut rows = tx.all::<ListChangesPage>(params).await?;
                let next = next_page(&mut rows, size, |row| {
                    id(row.0, StaffChangeId::from_bytes).map(|change| change.to_string())
                })?;
                let ids: Vec<RowId> = rows.iter().map(|row| row.0).collect();
                let all = signatures(tx, &ids).await?;
                let changes = rows.into_iter().map(|row| {
                    let own = all.iter().filter(|(change, _)| *change == row.0);
                    let own = own.map(|(_, signature)| signature.clone()).collect();
                    core.built(row, own)
                });
                Ok::<_, Fault>(ListChangesResponse {
                    changes: changes.collect::<Result<_, _>>()?,
                    next_page_token: next,
                    as_of: core.clock.now(),
                })
            })
        })
        .await
    }

    pub(crate) async fn get_change(
        self: Arc<Self>,
        ctx: &mut Context,
        admitted: &Admitted<op::GetChange>,
        request: GetChangeRequest,
    ) -> Result<GetChangeResponse, Fault> {
        // A part of the system reads any change; a person only those of the own work.
        let viewer = match admitted.principal().calling_module() {
            Some(_) => None,
            None => Some(asking(admitted)?.0),
        };
        let core = Arc::clone(&self);
        let change = request.change_id;
        self.boundaries.step_boundary(Boundary::new(
            "staff.drafts",
            "get_change 1",
            Moment::BeforeChange,
        ));
        ctx.transaction_boxed(Cause::operation("staff.GetChange"), move |tx| {
            let core = Arc::clone(&core);
            Box::pin(async move {
                if let Some(who) = viewer {
                    core.own_work::<op::GetChange>(tx, who).await?;
                }
                Ok::<_, Fault>(GetChangeResponse {
                    change: core.change_view(tx, change, viewer).await?,
                })
            })
        })
        .await
    }
}
