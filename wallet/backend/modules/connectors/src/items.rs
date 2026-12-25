// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Items that need a decision of staff (§17).

use kit_contract::{Admitted, Approval};
use kit_db::{At, Context, Tx};
use kit_errors::GeneralError;
use serde_json::json;

use crate::decode::parsed;
use crate::fault::Fault;
use crate::module::ConnectorModule;
use crate::queries::{
    DecideItem, FindItem, ItemDismiss, ItemInform, ItemJson, ItemMatch, ListItems, LockItem,
    OpenItem, Settle,
};
use crate::records::{locked, row, uuid};
use crate::registry::read_json;
use crate::send::millis;
use crate::tell::tell;
use crate::{
    ConnectorCallState as State, ConnectorDecision as Decision, ConnectorError, ConnectorEvent,
    ConnectorItemKind, ConnectorItemOpened, ConnectorItemState, ConnectorOpenItem,
    DecideOpenItemRequest, ListOpenItemsRequest, ListOpenItemsResponse, op,
};

/// The decisions that only two people take (§17).
fn needs_two(kind: &str, decision: Decision) -> bool {
    matches!(
        decision,
        Decision::Match | Decision::Skip | Decision::Accept
    ) || matches!(kind, "contradiction" | "outcome_unknown")
}

/// The number of entries of a page: 20, or 1 to 100.
pub(crate) fn page(size: Option<u32>) -> Result<usize, Fault> {
    let size = size.unwrap_or(20);
    if (1..=100).contains(&size) {
        usize::try_from(size).map_err(|_| Fault::Damaged)
    } else {
        Err(Fault::invalid("page_size"))
    }
}

impl ConnectorModule {
    /// Opens an item once for its subject and publishes `connector.itemOpened`.
    pub(crate) async fn open_item(
        &self,
        tx: &mut Tx<'_>,
        connector: &str,
        kind: &str,
        subject: &str,
    ) -> Result<(), Fault> {
        let id = self.new_row();
        if tx.run::<OpenItem>((id, connector, kind, subject)).await? == 0 {
            return Ok(());
        }
        let event = ConnectorEvent::ItemOpened(ConnectorItemOpened {
            item_id: parsed(&uuid(id))?,
            kind: ConnectorItemKind::of(kind).ok_or(Fault::Damaged)?,
            connector_id: parsed(connector)?,
        });
        tell(tx, uuid(id), &event).await
    }

    pub(crate) async fn items(
        &self,
        ctx: &mut Context,
        request: ListOpenItemsRequest,
    ) -> Result<ListOpenItemsResponse, Fault> {
        let size = page(request.page_size)?;
        let after = request.page_token.as_ref().map(|t| row(t.as_str()));
        let after = after.transpose()?;
        let limit = i64::try_from(size.saturating_add(1)).map_err(|_| Fault::Damaged)?;
        let request = &request;
        let found = ctx.read_boxed(|rx| {
            Box::pin(async move {
                let filters = (
                    request
                        .connector_id
                        .as_ref()
                        .map(kit_contract::Code::as_str),
                    request.kind.map(ConnectorItemKind::code),
                    request.state.map(ConnectorItemState::code),
                    request.opened_before.map(At),
                    after,
                    limit,
                );
                Ok::<_, Fault>(rx.all::<ListItems>(filters).await?)
            })
        });
        let mut found = found.await?;
        let more = found.len() > size;
        found.truncate(size);
        let next = found.last().filter(|_| more).map(|r| parsed(&uuid(r.0)));
        let items = found
            .iter()
            .map(|r| read_json(r.1.as_deref().ok_or(Fault::Damaged)?))
            .collect::<Result<_, _>>()?;
        Ok(ListOpenItemsResponse {
            items,
            next_page_token: next.transpose()?,
            as_of: self.0.clock.now(),
        })
    }

    /// Takes the one decision of an item, with two people where §17 asks for them.
    pub(crate) async fn decided(
        &self,
        tx: &mut Tx<'_>,
        admitted: &Admitted<op::DecideOpenItem>,
        request: &DecideOpenItemRequest,
    ) -> Result<ConnectorOpenItem, Fault> {
        let id = row(request.item_id.as_str())?;
        tx.lock::<LockItem>(&[id]).await?;
        let found = tx.optional::<FindItem>((id,)).await?;
        let (connector, kind, state, subject) = found.ok_or(GeneralError::NotFound)?;
        let decision = request.decision;
        if needs_two(&kind, decision) {
            admitted.demand(&[Approval::FourEyes, Approval::Reason])?;
        }
        if state != "open" || !decides(&kind, decision) {
            return Err(ConnectorError::IllegalState.into());
        }
        self.effect_of(tx, (&connector, &kind, &subject), request)
            .await?;
        let by = admitted.principal().name();
        let change = (
            id,
            decision.code(),
            request.reason_code.as_str(),
            by.as_str(),
            self.now(),
            request.wait_until.map(At),
        );
        tx.run::<DecideItem>(change).await?;
        let text = tx.optional::<ItemJson>((id,)).await?.and_then(|r| r.0);
        read_json(&text.ok_or(Fault::Damaged)?)
    }

    /// What a decision does to the thing it concerns.
    async fn effect_of(
        &self,
        tx: &mut Tx<'_>,
        (connector, kind, subject): (&str, &str, &str),
        request: &DecideOpenItemRequest,
    ) -> Result<(), Fault> {
        let done = match (kind, request.decision) {
            ("reference_unknown", Decision::Match) => {
                let call = request.call_id.as_ref();
                let call = call.ok_or(Fault::invalid("call_id"))?;
                let params = (row(subject)?, row(call.as_str())?, self.now());
                tx.run::<ItemMatch>(params).await?
            }
            ("reference_unknown", Decision::Dismiss) => {
                tx.run::<ItemDismiss>((row(subject)?,)).await?
            }
            ("contradiction", Decision::InformOwner) => {
                tx.run::<ItemInform>((row(subject)?, self.now())).await?
            }
            ("outcome_unknown", _) => self.ended_by_staff(tx, connector, subject, request).await?,
            ("file_missing" | "file_gap" | "file_changed", decision) => {
                self.file_decided(tx, subject, decision).await?
            }
            _ => 1,
        };
        if done == 0 {
            return Err(ConnectorError::IllegalState.into());
        }
        Ok(())
    }

    /// A call without a movement that staff end with evidence, or give up.
    async fn ended_by_staff(
        &self,
        tx: &mut Tx<'_>,
        connector: &str,
        subject: &str,
        request: &DecideOpenItemRequest,
    ) -> Result<u64, Fault> {
        let id = row(subject)?;
        let call = locked(tx, id).await?.ok_or(Fault::Damaged)?;
        let open = matches!(call.state, State::Accepted | State::Unknown);
        let evidence = request
            .evidence_ref
            .as_ref()
            .map(kit_contract::Code::as_str);
        let state = match request.decision {
            Decision::Done if evidence.is_some() => State::Done,
            Decision::Refused if evidence.is_some() => State::Refused,
            Decision::GivenUp if !call.json.flag("value") => State::GivenUp,
            _ => return Ok(0),
        };
        if !open || call.json.text("connector_id")? != connector {
            return Ok(0);
        }
        let now = millis(self.0.clock.now());
        let proof = (state != State::GivenUp).then_some("staff");
        let update = json!({"state": state.code(), "evidence": proof, "reason": evidence,
            "finished_at": now, "next_attempt_at": now, "enquired": 0});
        let changed = tx.run::<Settle>((id, &update.to_string())).await?;
        Ok(u64::from(changed > 0))
    }
}

/// The decisions that §17 gives each kind; the database holds the same list.
fn decides(kind: &str, decision: Decision) -> bool {
    let allowed: &[Decision] = match kind {
        "reference_unknown" => &[Decision::Match, Decision::Dismiss],
        "message_unreadable" => &[Decision::Repeat, Decision::Dismiss],
        "contradiction" => &[Decision::Keep, Decision::InformOwner],
        "outcome_unknown" => &[Decision::Done, Decision::Refused, Decision::GivenUp],
        "file_missing" | "file_gap" => &[Decision::Wait, Decision::Skip],
        "file_refused" => &[Decision::AskAgain, Decision::Dismiss],
        "file_changed" => &[Decision::Accept, Decision::Dismiss],
        "code_unmapped" | "calendar_missing" => &[Decision::Dismiss],
        _ => &[],
    };
    allowed.contains(&decision)
}
