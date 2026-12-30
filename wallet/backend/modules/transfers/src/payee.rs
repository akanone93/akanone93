// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The operations on the payee list, the name check on its own, the switch of instant
//! payments, the evidence and what movement tells about a quote.

use kit_contract::{Admitted, Caller, DbStore, Store, Token};
use kit_db::{Cause, Context, Tx};
use kit_flow::{Boundary, Moment};
use kit_ids::{MovementId, PartyId, PayeeId, QuoteId};
use serde_json::{Value, json};

use crate::acting::Touches;
use crate::check::typed;
use crate::fault::{Fault, invalid, not_found};
use crate::module::TransferModule;
use crate::once::{Once, answer};
use crate::ports::Outside;
use crate::queries::{
    Complete, Evidence, LinkMovement, LinkOf, ListRows, PayPayee, PayeeById, RemoveRow, SavePayee,
    SetInstant,
};
use crate::receiver::Found;
use crate::records::{Payee, bytes, instant, result, uuid};
use crate::{
    AddPayeeRequest, AddPayeeResponse, CheckPayeeRequest, CheckPayeeResponse, ListEvidenceRequest,
    ListEvidenceResponse, ListPayeesRequest, ListPayeesResponse, RemovePayeeRequest,
    RemovePayeeResponse, ResolveReceiverRequest, ResolveReceiverResponse,
    SetInstantPaymentsRequest, SetInstantPaymentsResponse, TransferError, TransferEvidence,
    TransferPayee, TransferPayeeState, TransferReceiver, op,
};

/// Entries of a page, and the most one holds.
const PAGE: u32 = 50;
const LARGEST: u32 = 100;

impl<O: Outside> TransferModule<O> {
    pub(crate) async fn resolve(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::ResolveReceiver>,
        request: ResolveReceiverRequest,
    ) -> Result<ResolveReceiverResponse, Fault> {
        let name = "transfer.ResolveReceiver";
        let party = self.party_of(admitted, Touches::default()).await?;
        let once = Once::of(&self.keys, admitted, &request)?;
        if let Some(first) = self.begin(ctx, &once, name).await? {
            return answer(&first);
        }
        let described = match &request.receiver {
            TransferReceiver::OwnWalletId(_) => return Err(invalid("receiver")),
            TransferReceiver::PayeeId(id) => {
                let payee = self.load(ctx, &party, &id.to_string()).await?.payee;
                let view = payee.view(None)?;
                (view.kind, view.masked, None, view.bank_code)
            }
            typed => {
                let d = self.find(ctx, &party, typed).await?.describe()?;
                let name = d.name_masked.as_deref().map(crate::records::masked);
                let bank = d.bank_code.as_deref().map(crate::records::code);
                (
                    d.kind,
                    crate::records::masked(&d.masked)?,
                    name.transpose()?,
                    bank.transpose()?,
                )
            }
        };
        let (kind, masked, name_masked, bank_code) = described;
        let response = ResolveReceiverResponse {
            kind,
            masked,
            name_masked,
            bank_code,
        };
        let kept = self.end(ctx, &once, name, response.write_text()).await?;
        answer(&kept)
    }

    pub(crate) async fn add(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::AddPayee>,
        request: AddPayeeRequest,
    ) -> Result<AddPayeeResponse, Fault> {
        let name = "transfer.AddPayee";
        let party = self.party_of(admitted, Touches::default()).await?;
        let once = Once::of(&self.keys, admitted, &request)?;
        if let Some(first) = self.begin(ctx, &once, name).await? {
            let first: AddPayeeResponse = answer(&first)?;
            return self.named(ctx, &party, first.payee.id).await;
        }
        let nickname = typed(request.nickname.as_ref())?;
        let id = match &request.receiver {
            TransferReceiver::PayeeId(id) => {
                self.load(ctx, &party, &id.to_string()).await?.payee.id
            }
            TransferReceiver::OwnWalletId(_) => return Err(invalid("receiver")),
            receiver => {
                let found = self.find(ctx, &party, receiver).await?;
                if matches!(found, Found::Own(_)) {
                    return Err(invalid("receiver"));
                }
                let target = self.payee_of(ctx, &party, &once, found, true).await?;
                target.payee.id
            }
        };
        let reference = match &nickname {
            Some(text) => {
                let request = once.derive(&self.keys, "nickname");
                let reference = self.outside.put_note(&party, text, request).await?;
                kit_ids::PrivateTextId::parse(&reference)
                    .map_err(|_| Fault::Damaged("reference"))?;
                Some(reference)
            }
            None => None,
        };
        let (payee, saved) = (id.as_str(), reference.as_deref());
        let owner = party.as_str();
        self.boundaries
            .step_boundary(Boundary::new(name, "add", Moment::BeforeChange));
        let view = ctx
            .transaction_boxed(Cause::operation(name), |tx| {
                Box::pin(async move {
                    tx.run::<SavePayee>((payee, saved)).await?;
                    let row = tx.optional::<PayeeById>((payee, owner)).await?;
                    Payee::of(row.ok_or_else(not_found)?)?.view(None)
                })
            })
            .await?;
        let id = view.id;
        let response = AddPayeeResponse { payee: view };
        self.end(ctx, &once, name, response.write_text()).await?;
        self.named(ctx, &party, id).await
    }

    /// A payee with its own name, which is never stored with an answer.
    async fn named(
        &self,
        ctx: &mut Context,
        party: &str,
        id: PayeeId,
    ) -> Result<AddPayeeResponse, Fault> {
        let payee = self.row(ctx, party, &id.to_string()).await?;
        let references: Vec<&str> = payee.nickname_ref.iter().map(String::as_str).collect();
        // No text, no call: a payee without a nickname does not depend on the store of texts.
        let nickname = if references.is_empty() {
            None
        } else {
            self.outside.notes(&references).await?.pop().flatten()
        };
        Ok(AddPayeeResponse {
            payee: payee.view(nickname)?,
        })
    }

    pub(crate) async fn remove(
        &self,
        tx: &mut <DbStore as Store>::Transaction<'_>,
        admitted: &Admitted<op::RemovePayee>,
        request: RemovePayeeRequest,
    ) -> Result<RemovePayeeResponse, Fault> {
        let party = self.party_of(admitted, Touches::default()).await?;
        let once = Once::of(&self.keys, admitted, &request)?;
        if let Some(first) = once.take(tx).await? {
            return answer(&first);
        }
        let id = request.payee_id.to_string();
        tx.run::<RemoveRow>((&id, &party)).await?;
        let row = tx.optional::<PayeeById>((&id, &party)).await?;
        let payee = Payee::of(row.ok_or_else(not_found)?)?;
        if payee.state != TransferPayeeState::Removed {
            return Err(TransferError::PayeeNotUsable.into());
        }
        let response = RemovePayeeResponse {
            payee: payee.view(None)?,
        };
        once.keep(tx, &response.write_text()).await?;
        Ok(response)
    }

    pub(crate) async fn check(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::CheckPayee>,
        request: CheckPayeeRequest,
    ) -> Result<CheckPayeeResponse, Fault> {
        let name = "transfer.CheckPayee";
        let party = self.party_of(admitted, Touches::default()).await?;
        let once = Once::of(&self.keys, admitted, &request)?;
        let check = if let Some(first) = self.begin(ctx, &once, name).await? {
            let first: Value =
                serde_json::from_str(&first).map_err(|_| Fault::Damaged("answer"))?;
            let id = first.get("check").and_then(Value::as_str);
            self.stored_check(ctx, id.ok_or(Fault::Damaged("answer"))?)
                .await?
        } else {
            let asked = typed(request.name.as_ref())?;
            let target = match &request.receiver {
                TransferReceiver::PayeeId(id) => self.load(ctx, &party, &id.to_string()).await?,
                receiver => {
                    let found = self.find(ctx, &party, receiver).await?;
                    self.payee_of(ctx, &party, &once, found, false).await?
                }
            };
            let check = self
                .name_check(ctx, &party, &once, &target, asked.as_deref())
                .await?;
            let marker = json!({ "check": check.id }).to_string();
            self.end(ctx, &once, name, marker).await?;
            check
        };
        Ok(CheckPayeeResponse {
            payee_id: PayeeId::parse(&check.payee_id).map_err(|_| Fault::Damaged("payee"))?,
            check: self.check_view(&check).await?,
        })
    }

    pub(crate) async fn list(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::ListPayees>,
        request: ListPayeesRequest,
    ) -> Result<ListPayeesResponse, Fault> {
        let staff = admitted.principal().caller() == Caller::Staff;
        let asked = request.party_id.map(|p| p.to_string());
        let owner = if staff {
            if !admitted.holds("wallet.transfer.view") {
                return Err(Fault::General(kit_errors::GeneralError::NotAllowed));
            }
            asked.ok_or(invalid("party_id"))?
        } else {
            let own = self.party_of(admitted, Touches::default()).await?;
            if asked.is_some_and(|asked| asked != own) {
                return Err(not_found());
            }
            own
        };
        let size = match request.page_size {
            0 => PAGE,
            size => size.min(LARGEST),
        };
        let after = request.page_token.as_ref().map_or("", Token::as_str);
        let limit = i64::from(size).saturating_add(1);
        let (owner, recent) = (owner.as_str(), request.recent);
        let rows = ctx
            .read_boxed(|rx| {
                Box::pin(async move { rx.all::<ListRows>((owner, after, recent, limit)).await })
            })
            .await?;
        let mut payees = rows
            .into_iter()
            .map(Payee::of)
            .collect::<Result<Vec<_>, _>>()?;
        let size = usize::try_from(size).unwrap_or(usize::MAX);
        let more = payees.len() > size;
        payees.truncate(size);
        let next = payees.last().filter(|_| more).map(|p| p.id.clone());
        let next = next.map(|id| Token::parse(&id).map_err(|_| Fault::Damaged("token")));
        Ok(ListPayeesResponse {
            next_page_token: next.transpose()?,
            payees: self.views(&payees, !staff).await?,
        })
    }

    /// Staff see the masked list only, without the own names.
    async fn views(&self, payees: &[Payee], named: bool) -> Result<Vec<TransferPayee>, Fault> {
        let references: Vec<&str> = payees
            .iter()
            .filter(|_| named)
            .filter_map(|p| p.nickname_ref.as_deref())
            .collect();
        let mut texts = if references.is_empty() {
            Vec::new()
        } else {
            self.outside.notes(&references).await?
        }
        .into_iter();
        let view = |payee: &Payee| {
            let name = payee.nickname_ref.as_ref().filter(|_| named);
            payee.view(name.and_then(|_| texts.next().flatten()))
        };
        payees.iter().map(view).collect()
    }

    pub(crate) async fn set_instant(
        &self,
        tx: &mut Tx<'_>,
        admitted: &Admitted<op::SetInstantPayments>,
        request: SetInstantPaymentsRequest,
    ) -> Result<SetInstantPaymentsResponse, Fault> {
        let party = self.party_of(admitted, Touches::default()).await?;
        let once = Once::of(&self.keys, admitted, &request)?;
        if let Some(first) = once.take(tx).await? {
            return answer(&first);
        }
        tx.run::<SetInstant>((&party, request.on)).await?;
        let response = SetInstantPaymentsResponse { on: request.on };
        once.keep(tx, &response.write_text()).await?;
        Ok(response)
    }

    pub(crate) async fn evidence(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::ListEvidence>,
        request: ListEvidenceRequest,
    ) -> Result<ListEvidenceResponse, Fault> {
        let staff = admitted.principal().caller() == Caller::Staff;
        if !staff || !admitted.holds("wallet.transfer.evidence") {
            return Err(Fault::General(kit_errors::GeneralError::NotAllowed));
        }
        let movement = request.movement_id.to_string();
        let movement = movement.as_str();
        let rows = ctx
            .read_boxed(|rx| Box::pin(async move { rx.all::<Evidence>((movement,)).await }))
            .await?;
        let reference = |r: Option<String>| {
            r.map(|r| kit_ids::PrivateTextId::parse(&r).map_err(|_| Fault::Damaged("reference")))
                .transpose()
        };
        let mut evidence = Vec::with_capacity(rows.len());
        for row in rows {
            let (check, payee, party, word, typed, returned, at, chosen, confirmed, quote, moved) =
                row;
            evidence.push(TransferEvidence {
                check_id: uuid(bytes(&check)?)?,
                payee_id: PayeeId::parse(&payee).map_err(|_| Fault::Damaged("payee"))?,
                party_id: PartyId::parse(&party).map_err(|_| Fault::Damaged("party"))?,
                result: result(&word)?,
                checked_name_ref: reference(typed)?,
                returned_name_ref: reference(returned)?,
                checked_at: instant(&at)?,
                accepted_at: confirmed.then_some(instant(&chosen)?),
                quote_id: Some(QuoteId::parse(&quote).map_err(|_| Fault::Damaged("quote"))?),
                movement_id: Some(
                    MovementId::parse(&moved).map_err(|_| Fault::Damaged("movement"))?,
                ),
            });
        }
        Ok(ListEvidenceResponse { evidence })
    }

    /// Connects a movement to what its quote was asked for (TRF-013). To be called for every
    /// movement event; a quote of another module changes nothing.
    ///
    /// # Errors
    /// The database did not do the work.
    pub async fn movement_created(
        &self,
        ctx: &mut Context,
        quote: QuoteId,
        movement: MovementId,
    ) -> Result<(), Refusal> {
        let (quote, movement) = (quote.to_string(), movement.to_string());
        let (quote, movement) = (quote.as_str(), movement.as_str());
        self.boundaries.step_boundary(Boundary::new(
            "transfer.MovementCreated",
            "movement_created",
            Moment::BeforeChange,
        ));
        ctx.transaction_boxed(Cause::operation("transfer.MovementCreated"), |tx| {
            Box::pin(async move {
                tx.run::<LinkMovement>((quote, movement)).await?;
                Ok::<_, Fault>(())
            })
        })
        .await
        .map_err(Refusal::from)?;
        if self.linked(ctx, quote, movement).await? {
            self.request_moved(ctx, quote, Some(movement), false)
                .await?;
        }
        Ok(())
    }

    /// Whether this movement is the one of this quote.
    async fn linked(&self, ctx: &mut Context, quote: &str, movement: &str) -> Result<bool, Fault> {
        let linked = ctx
            .read_boxed(|rx| Box::pin(rx.optional::<LinkOf>((quote, movement))))
            .await?;
        Ok(linked.is_some_and(|(same,)| same))
    }

    /// No money will move for this movement: it failed or was cancelled. A request that it
    /// was to pay is free again.
    ///
    /// # Errors
    /// The database did not do the work.
    pub async fn movement_failed(
        &self,
        ctx: &mut Context,
        quote: QuoteId,
        movement: MovementId,
    ) -> Result<(), Refusal> {
        self.movement_created(ctx, quote, movement).await?;
        let (quote, movement) = (quote.to_string(), movement.to_string());
        if self.linked(ctx, &quote, &movement).await? {
            self.request_moved(ctx, &quote, None, false).await?;
            self.return_moved(ctx, &quote, None).await?;
            self.claim_ended(ctx, &quote, &movement, "cancelled")
                .await?;
        }
        Ok(())
    }

    /// Nobody claimed the money in time: it went back to the sender through the expiry of
    /// the movement (TRF-025).
    ///
    /// # Errors
    /// The database did not do the work.
    pub async fn movement_expired(
        &self,
        ctx: &mut Context,
        quote: QuoteId,
        movement: MovementId,
    ) -> Result<(), Refusal> {
        self.movement_created(ctx, quote, movement).await?;
        let (quote_text, movement_text) = (quote.to_string(), movement.to_string());
        if self.linked(ctx, &quote_text, &movement_text).await? {
            self.claim_ended(ctx, &quote_text, &movement_text, "returned")
                .await?;
        }
        self.movement_failed(ctx, quote, movement).await
    }

    /// Counts a completed movement for its payee, once (§3.1).
    ///
    /// # Errors
    /// The database did not do the work.
    pub async fn movement_completed(
        &self,
        ctx: &mut Context,
        quote: QuoteId,
        movement: MovementId,
    ) -> Result<(), Refusal> {
        self.movement_created(ctx, quote, movement).await?;
        let (quote, movement) = (quote.to_string(), movement.to_string());
        if !self.linked(ctx, &quote, &movement).await? {
            return Ok(());
        }
        let (quote, movement) = (quote.as_str(), movement.as_str());
        let lifetime = self.rules().claim_lifetime;
        self.boundaries.step_boundary(Boundary::new(
            "transfer.MovementCompleted",
            "movement_completed",
            Moment::BeforeChange,
        ));
        ctx.transaction_boxed(Cause::operation("transfer.MovementCompleted"), |tx| {
            Box::pin(async move {
                if tx.run::<Complete>((quote, movement)).await? > 0 {
                    tx.run::<PayPayee>((quote,)).await?;
                }
                crate::claims::moved(tx, quote, movement, "claimed", lifetime).await?;
                Ok::<_, Fault>(())
            })
        })
        .await
        .map_err(Refusal::from)?;
        self.request_moved(ctx, quote, Some(movement), true).await?;
        Ok(self.return_moved(ctx, quote, Some(movement)).await?)
    }
}

/// Why the module did not take what movement told.
pub type Refusal = kit_contract::Refusal<TransferError>;

/// The text of an answer as it is kept.
trait WriteText {
    fn write_text(&self) -> String;
}

impl<T: kit_contract::Wire> WriteText for T {
    fn write_text(&self) -> String {
        self.write().to_string()
    }
}
