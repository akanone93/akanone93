// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Recalls (TRF-073 to TRF-075), blocked senders and who may find a person (TRF-071, TRF-072).
//! A recall asks; money moves only when its holder approves the return in movement.

use kit_contract::{Admitted, DbStore, Store, UuidText, Wire};
use kit_db::{Cause, Context, Tx};
use kit_flow::{Boundary, Moment};
use kit_ids::{Instant, MovementId, PartyId};
use serde_json::json;

use crate::acting::Touches;
use crate::fault::{Fault, invalid, not_found};
use crate::module::{TransferModule, customer};
use crate::once::Once;
use crate::ports::Outside;
use crate::queries::{
    AddRecall, Block, CloseRecall, HoldRecall, LapseRecalls, RecallParty, RecallView, RecallsOf,
    SetFindableOf, Unblock,
};
use crate::quoted::verify;
use crate::records::uuid;
use crate::row::Row;
use crate::{
    AnswerRecallRequest, AnswerRecallResponse, BlockSenderRequest, BlockSenderResponse,
    EscalateRecallRequest, EscalateRecallResponse, ListRecallsRequest, ListRecallsResponse,
    RequestRecallRequest, RequestRecallResponse, SetFindableRequest, SetFindableResponse,
    TransferError, TransferEvent, TransferQuote, TransferRecall, TransferRecallChanged,
    TransferRecallState, TransferRefusal, TransferSource, UnblockSenderRequest,
    UnblockSenderResponse, op,
};

fn view(row: &Row) -> Result<TransferRecall, Fault> {
    let state = TransferRecallState::of(row.text("state")?);
    Ok(TransferRecall {
        id: UuidText::parse(row.text("id")?).map_err(|_| Fault::Damaged("recall"))?,
        movement_id: MovementId::parse(row.text("movement")?)
            .map_err(|_| Fault::Damaged("movement"))?,
        state: state.ok_or(Fault::Damaged("state"))?,
        answer_due_at: Instant::parse(row.text("due")?).map_err(|_| Fault::Damaged("time"))?,
        certain: false,
    })
}

/// Writes `transfer.recallChanged`.
pub(crate) async fn changed(tx: &mut Tx<'_>, row: &Row) -> Result<(), Fault> {
    let id = row.text("id")?;
    let state = TransferRecallState::of(row.text("state")?);
    let asked = tx.optional::<RecallParty>((id,)).await?;
    let (asked,) = asked.ok_or(Fault::Damaged("recall"))?;
    let event = TransferEvent::RecallChanged(TransferRecallChanged {
        party_id: PartyId::parse(&asked).map_err(|_| Fault::Damaged("party"))?,
        recall_id: UuidText::parse(id).map_err(|_| Fault::Damaged("recall"))?,
        movement_id: MovementId::parse(row.text("movement")?)
            .map_err(|_| Fault::Damaged("movement"))?,
        state: state.ok_or(Fault::Damaged("state"))?,
    });
    kit_events::write(tx, id, &event).await?;
    Ok(())
}

async fn row_of(tx: &mut Tx<'_>, id: &str, party: &str) -> Result<Row, Fault> {
    let row = tx.optional::<RecallView>((id, party)).await?;
    Row::read(&row.ok_or_else(not_found)?.0)
}

/// Refuses or hands to staff, and tells about it.
async fn close(tx: &mut Tx<'_>, id: &str, party: &str, state: &str) -> Result<Row, Fault> {
    let word = tx.optional::<CloseRecall>((id, party, state)).await?;
    let word = word.map_or_else(String::new, |(word,)| word);
    match word.as_str() {
        "done" | "same" => {}
        "none" => return Err(not_found()),
        _ => return Err(TransferError::RecallNotPossible.into()),
    }
    let row = row_of(tx, id, party).await?;
    if word == "done" {
        changed(tx, &row).await?;
    }
    Ok(row)
}

impl<O: Outside> TransferModule<O> {
    pub(crate) async fn block_sender_of(
        &self,
        tx: &mut <DbStore as Store>::Transaction<'_>,
        admitted: &Admitted<op::BlockSender>,
        request: BlockSenderRequest,
    ) -> Result<BlockSenderResponse, Fault> {
        let party = customer(admitted)?;
        let once = Once::of(&self.keys, admitted, &request)?;
        once.take(tx).await?;
        let sender = request.party_id.to_string();
        if sender == party {
            return Err(invalid("party_id"));
        }
        tx.run::<Block>((&party, &sender)).await?;
        Ok(BlockSenderResponse { blocked: true })
    }

    pub(crate) async fn unblock_sender_of(
        &self,
        tx: &mut <DbStore as Store>::Transaction<'_>,
        admitted: &Admitted<op::UnblockSender>,
        request: UnblockSenderRequest,
    ) -> Result<UnblockSenderResponse, Fault> {
        let party = customer(admitted)?;
        let once = Once::of(&self.keys, admitted, &request)?;
        once.take(tx).await?;
        let sender = request.party_id.to_string();
        tx.run::<Unblock>((&party, &sender)).await?;
        Ok(UnblockSenderResponse { blocked: false })
    }

    pub(crate) async fn set_findable_of(
        &self,
        tx: &mut <DbStore as Store>::Transaction<'_>,
        admitted: &Admitted<op::SetFindable>,
        request: SetFindableRequest,
    ) -> Result<SetFindableResponse, Fault> {
        let party = customer(admitted)?;
        let once = Once::of(&self.keys, admitted, &request)?;
        once.take(tx).await?;
        let findable_by = request.findable_by;
        tx.run::<SetFindableOf>((&party, findable_by.code()))
            .await?;
        Ok(SetFindableResponse { findable_by })
    }

    async fn recall_row(&self, ctx: &mut Context, id: &str, party: &str) -> Result<Row, Fault> {
        let row = ctx
            .read_boxed(|rx| Box::pin(rx.optional::<RecallView>((id, party))))
            .await?;
        Row::read(&row.ok_or_else(not_found)?.0)
    }

    /// Only the sender of a completed payment to a customer, once, within the window.
    pub(crate) async fn request_recall_of(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::RequestRecall>,
        request: RequestRecallRequest,
    ) -> Result<RequestRecallResponse, Fault> {
        let party = self.party_of(admitted, Touches::default()).await?;
        let once = Once::of(&self.keys, admitted, &request)?;
        self.begin(ctx, &once, "transfer.RequestRecall").await?;
        let id = uuid(once.derive(&self.keys, "recall"))?.as_str().to_owned();
        let movement = request.movement_id.to_string();
        let rules = self.rules();
        let secs = |d: core::time::Duration| i64::try_from(d.as_secs()).unwrap_or(i64::MAX);
        let (window, answer) = (secs(rules.recall_window), secs(rules.recall_answer_time));
        let (id, movement, party) = (id.as_str(), movement.as_str(), party.as_str());
        let reason = request.reason.as_str();
        self.boundaries.step_boundary(Boundary::new(
            "transfer.RequestRecall",
            "request_recall_of",
            Moment::BeforeChange,
        ));
        let row = ctx
            .transaction_boxed(Cause::operation("transfer.RequestRecall"), |tx| {
                Box::pin(async move {
                    let word = tx
                        .optional::<AddRecall>((id, movement, party, reason, window, answer))
                        .await?;
                    let word = word.map_or_else(String::new, |(word,)| word);
                    match word.as_str() {
                        "stored" => {}
                        "unknown" => return Err(not_found()),
                        // A repeat of this very call finds its own recall.
                        "open" if tx.optional::<RecallView>((id, party)).await?.is_some() => {}
                        _ => return Err(TransferError::RecallNotPossible.into()),
                    }
                    let row = row_of(tx, id, party).await?;
                    if word == "stored" {
                        changed(tx, &row).await?;
                    }
                    Ok::<_, Fault>(row)
                })
            })
            .await?;
        if row.maybe("receiver").is_none() {
            self.ask_network_for(ctx, id).await?;
        }
        Ok(RequestRecallResponse {
            recall: view(&row)?,
        })
    }

    pub(crate) async fn answer_recall_of(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::AnswerRecall>,
        request: AnswerRecallRequest,
    ) -> Result<AnswerRecallResponse, Fault> {
        let party = self.party_of(admitted, Touches::default()).await?;
        let once = Once::of(&self.keys, admitted, &request)?;
        self.begin(ctx, &once, "transfer.AnswerRecall").await?;
        let id = request.recall_id.as_str();
        let row = self.recall_row(ctx, id, &party).await?;
        if row.text("receiver")? != party {
            return Err(not_found());
        }
        let quote = if request.accept {
            Some(
                self.return_quote(ctx, admitted, &once, &party, &row)
                    .await?,
            )
        } else {
            let party = party.as_str();
            self.boundaries.step_boundary(Boundary::new(
                "transfer.AnswerRecall",
                "answer_recall_of",
                Moment::BeforeChange,
            ));
            ctx.transaction_boxed(Cause::operation("transfer.AnswerRecall"), |tx| {
                Box::pin(async move { close(tx, id, party, "refused").await.map(drop) })
            })
            .await?;
            None
        };
        let row = self.recall_row(ctx, id, &party).await?;
        Ok(AnswerRecallResponse {
            recall: view(&row)?,
            quote,
        })
    }

    /// The quote that sends the money back; the receiver approves it in movement.
    async fn return_quote(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::AnswerRecall>,
        once: &Once,
        party: &str,
        recall: &Row,
    ) -> Result<TransferQuote, Fault> {
        if !matches!(recall.text("state")?, "asked" | "no_answer") {
            return Err(TransferError::RecallNotPossible.into());
        }
        let movement = recall.text("movement")?;
        let held = recall.maybe("return_quote").unwrap_or_default();
        let arrived = self.returnable(ctx, party, movement, held).await?;
        if arrived.left.minor_units() <= 0 {
            return Err(TransferError::RecallNotPossible.into());
        }
        let wallet = kit_ids::WalletId::parse(&arrived.wallet);
        let wallet = wallet.map_err(|_| Fault::Damaged("wallet"))?;
        let source = TransferSource::WalletId(wallet);
        let source = self.source(party, &source, arrived.left).await?;
        let person = self.outside.person(&arrived.sender).await?;
        let person = person.filter(|p| p.party_id == arrived.sender);
        let target = person.and_then(|p| p.wallet);
        let target = target.filter(|w| w.owner == arrived.sender);
        let target = target.ok_or(TransferError::PayeeNotUsable)?.wallet_id;
        let plan = self
            .wallet_plan(ctx, once, party, source, &target, arrived.left)
            .await?;
        let key = once.derive(&self.keys, "quote");
        let quoted = self.outside.quote_return(admitted, key, &plan.ask).await?;
        verify(&quoted, &plan)?;
        self.record(ctx, party, &plan, &quoted.quote).await?;
        let id = recall.text("id")?;
        let quote = quoted.quote.quote_id.to_string();
        let expires = quoted.quote.expires_at.to_string();
        let (quote, expires) = (quote.as_str(), expires.as_str());
        self.boundaries.step_boundary(Boundary::new(
            "transfer.HoldReturn",
            "return_quote",
            Moment::BeforeChange,
        ));
        let held = ctx
            .transaction_boxed(Cause::operation("transfer.HoldReturn"), |tx| {
                Box::pin(async move {
                    let held = tx
                        .optional::<HoldRecall>((id, party, quote, expires))
                        .await?;
                    Ok::<_, Fault>(held)
                })
            })
            .await?;
        match held {
            Some((word,)) if word == "held" => Ok(quoted.quote),
            _ => Err(TransferError::RecallNotPossible.into()),
        }
    }

    pub(crate) async fn escalate_recall_of(
        &self,
        tx: &mut <DbStore as Store>::Transaction<'_>,
        admitted: &Admitted<op::EscalateRecall>,
        request: EscalateRecallRequest,
    ) -> Result<EscalateRecallResponse, Fault> {
        let party = self.party_of(admitted, Touches::default()).await?;
        let once = Once::of(&self.keys, admitted, &request)?;
        once.take(tx).await?;
        let row = close(tx, request.recall_id.as_str(), &party, "case").await?;
        Ok(EscalateRecallResponse {
            recall: view(&row)?,
        })
    }

    pub(crate) async fn list_recalls_of(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::ListRecalls>,
        request: ListRecallsRequest,
    ) -> Result<ListRecallsResponse, Fault> {
        // Staff are not built: what cannot be checked stays refused.
        let party = self.party_of(admitted, Touches::default()).await?;
        if request.party_id.is_some_and(|id| id.to_string() != party) {
            return Err(not_found());
        }
        let size = match request.page_size {
            0 => 50,
            size => size.min(100),
        };
        let after = request.page_token.as_ref().map_or("", |t| t.as_str());
        let movement = request.movement_id.map(|m| m.to_string());
        let movement = movement.as_deref().unwrap_or("");
        let more = i64::from(size).saturating_add(1);
        let party = party.as_str();
        let rows = ctx
            .read_boxed(|rx| Box::pin(rx.all::<RecallsOf>((party, after, movement, more))))
            .await?;
        let size = usize::try_from(size).unwrap_or(usize::MAX);
        let mut recalls = Vec::new();
        for (row,) in rows.iter().take(size) {
            recalls.push(view(&Row::read(row)?)?);
        }
        let next = recalls.last().filter(|_| rows.len() > size);
        let next_page_token = next
            .map(|r| kit_contract::Token::accept(json!(r.id.as_str())))
            .transpose()
            .map_err(|_| Fault::Damaged("page"))?;
        Ok(ListRecallsResponse {
            recalls,
            next_page_token,
        })
    }

    /// Marks recalls that nobody answered in time (TRF-075), at most `page` of them.
    ///
    /// # Errors
    /// The database did not do the work.
    pub async fn lapse_recalls(&self, ctx: &mut Context, page: u16) -> Result<(), TransferRefusal> {
        let page = i32::from(page);
        self.boundaries.step_boundary(Boundary::new(
            "transfer.LapseRecalls",
            "lapse_recalls",
            Moment::BeforeChange,
        ));
        ctx.transaction_boxed(Cause::job("transfer.LapseRecalls"), |tx| {
            Box::pin(async move {
                if let Some((rows,)) = tx.optional::<LapseRecalls>((page,)).await? {
                    let rows = format!("{{\"rows\":{rows}}}");
                    for row in Row::read(&rows)?.list("rows")? {
                        changed(tx, &row).await?;
                    }
                }
                Ok::<_, Fault>(())
            })
        })
        .await?;
        Ok(())
    }
}
