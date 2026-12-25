// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! A stored dispute and how the interface shows it.

use kit_contract::{Code, EntityRef};
use kit_db::RowId;
use kit_ids::{DisputeId, Instant, MovementId, PartyId};
use kit_money::{Currency, Money};
use serde_json::Value;

use crate::case_view::{number_of, party_of};
use crate::fault::Fault;
use crate::{SupportDispute, SupportDisputeState, SupportResult, SupportStatement};

/// A dispute as the queries give it: the row as one JSON object.
pub(crate) struct DisputeRow(Value);

/// Who looks at a dispute: the other side sees nothing of who opened it.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Viewer {
    Own,
    Other,
}

pub(crate) fn dispute_row(id: DisputeId) -> RowId {
    RowId::new(id.to_bytes())
}

impl DisputeRow {
    pub(crate) fn read(text: &str) -> Result<Self, Fault> {
        serde_json::from_str(text)
            .map(Self)
            .map_err(|_| Fault::Damaged("dispute"))
    }

    pub(crate) fn text(&self, name: &str) -> Option<&str> {
        self.0.get(name).and_then(Value::as_str)
    }

    pub(crate) fn word(&self, name: &'static str) -> Result<&str, Fault> {
        self.text(name).ok_or(Fault::Damaged(name))
    }

    pub(crate) fn int(&self, name: &str) -> Option<i64> {
        self.0.get(name).and_then(Value::as_i64)
    }

    pub(crate) fn number_at(&self, name: &'static str) -> Result<i64, Fault> {
        self.int(name).ok_or(Fault::Damaged(name))
    }

    pub(crate) fn flag(&self, name: &str) -> Option<bool> {
        self.0.get(name).and_then(Value::as_bool)
    }

    pub(crate) fn key(&self, name: &str) -> Result<Option<RowId>, Fault> {
        let Some(text) = self.text(name) else {
            return Ok(None);
        };
        let digits: String = text.chars().filter(|c| *c != '-').collect();
        let id = u128::from_str_radix(&digits, 16).map_err(|_| Fault::Damaged("id"))?;
        Ok(Some(RowId::new(id.to_be_bytes())))
    }

    pub(crate) fn row(&self) -> Result<RowId, Fault> {
        self.key("id")?.ok_or(Fault::Damaged("id"))
    }

    pub(crate) fn id(&self) -> Result<DisputeId, Fault> {
        DisputeId::from_bytes(*self.row()?.as_bytes()).map_err(|_| Fault::Damaged("dispute"))
    }

    pub(crate) fn movement(&self) -> Result<MovementId, Fault> {
        let row = self.key("movement_id")?.ok_or(Fault::Damaged("movement"))?;
        MovementId::from_bytes(*row.as_bytes()).map_err(|_| Fault::Damaged("movement"))
    }

    pub(crate) fn party(&self) -> Result<PartyId, Fault> {
        party_of(self.key("party_id")?.ok_or(Fault::Damaged("party"))?)
    }

    pub(crate) fn other_party(&self) -> Result<Option<PartyId>, Fault> {
        self.key("other_party_id")?.map(party_of).transpose()
    }

    pub(crate) fn kind(&self) -> Result<Code, Fault> {
        Code::parse(self.word("kind")?).map_err(|_| Fault::Damaged("kind"))
    }

    pub(crate) fn moment(&self, name: &'static str) -> Result<Instant, Fault> {
        Instant::from_unix_millis(self.number_at(name)?).map_err(|_| Fault::Damaged(name))
    }

    pub(crate) fn money(&self, minor: i64) -> Result<Money, Fault> {
        let currency =
            Currency::parse(self.word("currency")?).map_err(|_| Fault::Damaged("currency"))?;
        Ok(Money::new(currency, minor))
    }

    pub(crate) fn amount(&self) -> Result<Money, Fault> {
        self.money(self.number_at("amount")?)
    }

    pub(crate) fn state(&self) -> Result<&str, Fault> {
        self.word("state")
    }

    /// The dispute as `viewer` sees it, with the statements meant for them.
    pub(crate) fn view(
        &self,
        viewer: Viewer,
        statements: Vec<SupportStatement>,
    ) -> Result<SupportDispute, Fault> {
        let state = match self.state()? {
            "opened" | "collecting" => SupportDisputeState::Open,
            "waiting_other_side" => SupportDisputeState::WaitingOther,
            "deciding" | "appealed" => SupportDisputeState::Deciding,
            "decided" => SupportDisputeState::Decided,
            "closed" => SupportDisputeState::Closed,
            _ => return Err(Fault::Damaged("state")),
        };
        let other = viewer == Viewer::Other;
        // The other side is not told who opened: only that it is asked itself.
        let party = if other {
            self.other_party()?.ok_or(Fault::Damaged("party"))?
        } else {
            self.party()?
        };
        // While a decision is looked at again, it is not shown as the result.
        let ended = matches!(
            state,
            SupportDisputeState::Decided | SupportDisputeState::Closed
        );
        let result = self
            .text("result")
            .filter(|_| ended)
            .map(|r| result_of(r).ok_or(Fault::Damaged("result")))
            .transpose()?;
        let back = self.int("result_amount").filter(|_| ended);
        let back = back.map(|a| self.money(a));
        let reason = self.text("reason_code").filter(|_| ended).map(Code::parse);
        let reason = reason.transpose();
        Ok(SupportDispute {
            dispute_id: self.id()?,
            number: number_of(self.word("number")?)?,
            movement_id: self.movement()?,
            party_id: party,
            kind: self.kind()?,
            state,
            due_at: self.moment("due_ms")?,
            amount: self.amount()?,
            result,
            result_amount: back.transpose()?,
            reason_code: reason.map_err(|_| Fault::Damaged("reason"))?,
            statements,
        })
    }
}

pub(crate) fn result_of(code: &str) -> Option<SupportResult> {
    [
        SupportResult::Reversal,
        SupportResult::Refund,
        SupportResult::Return,
        SupportResult::Chargeback,
        SupportResult::Adjustment,
        SupportResult::Delivered,
        SupportResult::Refused,
        SupportResult::Withdrawn,
    ]
    .into_iter()
    .find(|r| r.code() == code)
}

/// A dispute as a reference of the queue.
pub(crate) fn subject(id: DisputeId) -> Result<EntityRef, Fault> {
    EntityRef::parse(&id.to_string()).map_err(|_| Fault::Damaged("id"))
}
