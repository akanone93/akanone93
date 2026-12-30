// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The events of other modules (`risk.md` §19). Only IDs, codes and amounts are read; an
//! event without a part that is needed is refused, so that the feed does not pass it.

use kit_contract::Refusal;
use kit_db::Tx;
use kit_ids::Instant;
use serde_json::Value;

use crate::fault::{Fault, refusal};
use crate::queries::{AddCompleted, JoinParty};
use crate::signals::{Observation, observe};
use crate::{RiskError, RiskModule};

/// One event of another module, as its envelope gives it.
#[derive(Debug, Clone, Copy)]
pub struct Incoming<'a> {
    /// The type without its version, for example `movement.completed`.
    pub kind: &'a str,
    /// The ID of the event.
    pub id: &'a str,
    /// The `time` of the event.
    pub at: Instant,
    /// The `data` of the envelope.
    pub data: &'a Value,
}

impl Incoming<'_> {
    fn text(&self, name: &str) -> Result<&str, Fault> {
        let found = self.data.get(name).and_then(Value::as_str);
        found
            .filter(|t| !t.is_empty())
            .ok_or(Fault::invalid("event"))
    }

    fn some(&self, name: &str) -> Option<&str> {
        self.text(name).ok()
    }

    fn amount(&self) -> Result<i64, Fault> {
        let units = self.data.get("amount").and_then(|a| a.get("minorUnits"));
        let units = units.and_then(|u| {
            u.as_str()
                .and_then(|t| t.parse().ok())
                .or_else(|| u.as_i64())
        });
        units.filter(|u| *u >= 0).ok_or(Fault::invalid("event"))
    }

    fn act<'a>(
        &'a self,
        source: &'a str,
        code: &'a str,
        key: &'a str,
        value: &'a str,
    ) -> Observation<'a> {
        Observation::Act {
            source,
            code,
            key,
            at: self.at,
            amount: 0,
            value,
        }
    }

    fn mark<'a>(
        &self,
        party: &'a str,
        name: &'a str,
        detail: &'a str,
        first: bool,
    ) -> Observation<'a> {
        Observation::Mark {
            party,
            name,
            at: self.at,
            detail,
            first,
        }
    }
}

impl RiskModule {
    /// Takes in one event of another module in the transaction of the caller; a repeat
    /// changes nothing. An event of a type that the module does not use is passed.
    ///
    /// # Errors
    /// `WLT-0002` for an event that lacks what is needed, and an unavailable database.
    pub async fn take_event(
        &self,
        tx: &mut Tx<'_>,
        event: Incoming<'_>,
    ) -> Result<(), Refusal<RiskError>> {
        take(tx, &event).await.map_err(refusal)
    }
}

async fn take(tx: &mut Tx<'_>, e: &Incoming<'_>) -> Result<(), Fault> {
    match e.kind {
        "identity.signInFailed" | "identity.signedIn" | "identity.deviceRegistered" => {
            sign_in(tx, e).await?;
        }
        // A name may have changed: screened again (`RSK-060`).
        "party.changed" => {
            RiskModule::queue_screening(tx, e.text("partyId")?, "name_change").await?;
            RiskModule::queue_rating(tx, e.text("partyId")?).await?;
        }
        // A factor of the rating may have changed, or a registration reached a level.
        "party.levelChanged" | "onboarding.levelReached" => {
            RiskModule::queue_rating(tx, e.text("partyId")?).await?;
        }
        // Of its two sides, those that are parties: the other one may be a wallet or a shop.
        "party.relationAdded" | "party.relationEnded" => {
            for side in [e.text("fromRef")?, e.text("toRef")?] {
                if side.starts_with("pty_") {
                    RiskModule::queue_rating(tx, side).await?;
                }
            }
        }
        "identity.pinChanged" => {
            observe(
                tx,
                e.mark(e.text("partyId")?, "security", "pin_changed", false),
            )
            .await?;
        }
        "identity.recoveryCompleted" => {
            observe(
                tx,
                e.mark(e.text("partyId")?, "security", "recovery", false),
            )
            .await?;
        }
        "party.phoneChanged" => {
            observe(
                tx,
                e.mark(e.text("partyId")?, "security", "phone_changed", false),
            )
            .await?;
        }
        "pricing.ownLimitChanged" => {
            observe(tx, e.mark(e.text("partyId")?, "limit_raise", "", false)).await?;
        }
        "transfer.payeeAdded" => {
            // An older sender names only the saved payee, by which no payment is judged.
            let receiver = e
                .some("receiverRef")
                .map_or_else(|| e.text("payeeId"), Ok)?;
            let name = format!("payee_added:{receiver}");
            observe(tx, e.mark(e.text("partyId")?, &name, "", true)).await?;
        }
        "party.merged" => merged(tx, e).await?,
        "trust.fraudReported" | "trust.fraudReportDecided" => fraud_report(tx, e).await?,
        "movement.completed" | "movement.received" => movement(tx, e).await?,
        "movement.failed" | "movement.refused" | "movement.cancelled" | "movement.expired" => {
            let source = e.text("movementId")?;
            observe(tx, Observation::TakenBack { source }).await?;
        }
        _ => {}
    }
    Ok(())
}

/// Two parties are one person: the one that stays carries what is known of both, and is screened
/// and rated anew.
async fn merged(tx: &mut Tx<'_>, e: &Incoming<'_>) -> Result<(), Fault> {
    let (gone, stays) = (e.text("aliasId")?, e.text("survivingId")?);
    tx.optional::<JoinParty>((gone, stays)).await?;
    RiskModule::queue_screening(tx, stays, "name_change").await?;
    RiskModule::queue_rating(tx, stays).await
}

/// Reports against one receiver, each reporter counted once. Only a false report counts no more:
/// one that was merely not confirmed stays a sign.
async fn fraud_report(tx: &mut Tx<'_>, e: &Incoming<'_>) -> Result<(), Fault> {
    let report = e.text("reportId")?;
    if e.kind == "trust.fraudReportDecided" {
        if e.text("result")? == "TRUST_REPORT_RESULT_FALSE_REPORT" {
            observe(tx, Observation::TakenBack { source: report }).await?;
        }
        return Ok(());
    }
    let reporter = e.text("partyId")?;
    let payee = e.some("payeePartyId").filter(|payee| *payee != reporter);
    if let Some(payee) = payee {
        observe(tx, e.act(report, "payee_reports", payee, reporter)).await?;
    }
    Ok(())
}

/// Failed and good sign-ins, and new devices.
async fn sign_in(tx: &mut Tx<'_>, e: &Incoming<'_>) -> Result<(), Fault> {
    if e.kind == "identity.signInFailed" {
        for key in [e.some("partyId"), e.some("deviceId")]
            .into_iter()
            .flatten()
        {
            observe(tx, e.act(e.id, "sign_in_failures", key, "")).await?;
        }
        return Ok(());
    }
    let (party, device) = (e.text("partyId")?, e.text("deviceId")?);
    observe(tx, e.act(e.id, "device_parties", device, party)).await?;
    let name = format!("device:{device}");
    observe(tx, e.mark(party, &name, "", true)).await?;
    let first = e.data.get("first").and_then(Value::as_bool) == Some(true);
    if e.kind == "identity.deviceRegistered" && !first {
        observe(tx, e.mark(party, "security", "new_device", false)).await?;
    }
    Ok(())
}

/// Money that arrived and cash, counted once for each movement.
async fn movement(tx: &mut Tx<'_>, e: &Incoming<'_>) -> Result<(), Fault> {
    let id = e.text("movementId")?;
    let kind = e.text("movementType")?;
    let amount = e.amount()?;
    let (from, to) = (e.some("sourcePartyId"), e.some("destinationPartyId"));
    let sum = |code, key, value| Observation::Act {
        source: id,
        code,
        key,
        at: e.at,
        amount,
        value,
    };
    if let Some(to) = to.filter(|to| from != Some(*to)) {
        observe(tx, sum("in", to, from.unwrap_or(""))).await?;
    }
    let cash = match kind {
        "cash_in" => to,
        "cash_out" => from,
        _ => None,
    };
    if let Some(party) = cash {
        observe(tx, sum("cash", party, "")).await?;
    }
    let currency = e.data.get("amount").and_then(|a| a.get("currencyCode"));
    let currency = currency.and_then(Value::as_str);
    let at = kit_db::At(e.at);
    tx.run::<AddCompleted>((id, kind, from, to, amount, at, currency))
        .await?;
    if let (Some(from), Some(to), "movement.completed") = (from, to, e.kind) {
        let name = format!("paid:{to}");
        observe(tx, e.mark(from, &name, "", true)).await?;
    }
    Ok(())
}
