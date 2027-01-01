// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! What a quote of movement must be, and what is shown and kept of it.

use kit_contract::Code;
use serde_json::json;

use crate::TransferNameResult;
use crate::fault::Fault;
use crate::ports::Quoted;
use crate::prepare::Plan;
use crate::records::code;

/// Whether the quote of movement is the one that was asked for.
pub(crate) fn verify(quoted: &Quoted, plan: &Plan) -> Result<(), Fault> {
    let (ask, quote) = (&plan.ask, &quoted.quote);
    let act = match ask.movement_type.as_str() {
        "own_transfer" | "fx_conversion" => "payment_own",
        _ => "payment_send",
    };
    let currency = ask.amount.currency();
    let same = quoted.source == ask.source
        && quoted.destination == ask.destination
        && quote.movement_type.as_str() == ask.movement_type
        && quote.amount == ask.amount;
    // Nothing leaves the source that the quote does not name as its amount or its charge.
    let own = quote
        .charges
        .iter()
        .filter(|c| c.payer.as_str() == "source");
    let mut lines = own.map(|c| c.amount.minor_units());
    let named = lines.try_fold(ask.amount.minor_units(), i64::checked_add);
    let total = quote.total.currency() == currency
        && quote.total.minor_units() >= ask.amount.minor_units()
        && named.is_some_and(|named| quote.total.minor_units() <= named);
    let received = quote.received.currency() == plan.received
        && quote.received.minor_units() > 0
        && (plan.received != currency || quote.received.minor_units() <= ask.amount.minor_units());
    let charges = quote
        .charges
        .iter()
        .all(|charge| charge.amount.currency() == currency && charge.amount.minor_units() >= 0);
    let shown = quote.content.as_ref().is_some_and(|content| {
        content.act.as_str() == act && content.r#ref.as_str() == quote.quote_id.to_string()
    });
    if same && total && received && charges && shown {
        Ok(())
    } else {
        Err(Fault::Damaged("quote"))
    }
}

pub(crate) fn warnings(plan: &Plan) -> Result<Vec<Code>, Fault> {
    let named = plan.check.as_ref().and_then(|check| match check.result {
        TransferNameResult::Match => None,
        TransferNameResult::NotPossible => Some("name_not_checked"),
        TransferNameResult::Timeout => Some("name_check_timeout"),
        TransferNameResult::CloseMatch | TransferNameResult::NoMatch => Some("name_differs"),
    });
    let batch = plan.next_batch.is_some().then_some("next_batch");
    let unknown = (!plan.looked_up).then_some("account_not_looked_up");
    named
        .into_iter()
        .chain(batch)
        .chain(unknown)
        .map(code)
        .collect()
}

/// What is kept with the key: enough to ask movement for the same quote again, and no name.
pub(crate) fn marker(plan: &Plan, quote: &str) -> String {
    let ask = &plan.ask;
    json!({
        "quote": quote,
        "type": ask.movement_type,
        "from": [ask.source.kind, ask.source.reference],
        "to": [ask.destination.kind, ask.destination.reference],
        "amount": ask.amount.minor_units(),
        "network": ask.network_reference,
        "currency": ask.amount.currency().code(),
        "received": plan.received.code(),
        "payee": plan.payee,
        "check": plan.check.as_ref().map(|c| c.id.clone()),
        "batch": plan.next_batch,
        "looked_up": plan.looked_up,
        "own": ask.own,
    })
    .to_string()
}
