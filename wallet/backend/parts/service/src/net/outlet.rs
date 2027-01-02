// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Questions to `agents` about an outlet.

use kit_contract::{UuidText, Value, Wire as _};
use kit_ids::{PartyId, QuoteId, WalletId};
use kit_money::Money;
use kit_program::ask::NotDone;
use serde_json::json;

use super::{Net, SERVE_FROM_FLOAT, text, unread};

/// An outlet that serves somebody who pays in cash, as `agents` answers it.
pub(crate) struct Served {
    pub(crate) agent: PartyId,
    pub(crate) number: String,
    pub(crate) name: String,
    pub(crate) float: WalletId,
}

/// What is asked of an outlet: the counter as the request of the module writes it, the word of
/// the service, and the quote with its amount, fees and taxes.
pub(crate) struct ServeBody<'a> {
    pub(crate) counter: Value,
    pub(crate) service: &'a str,
    pub(crate) quote: Option<(QuoteId, [Money; 3])>,
}

impl Net {
    /// Asks whether the outlet may serve, for the person of this call, and with a quote has
    /// the service recorded.
    pub(crate) async fn serve(
        &self,
        key: &UuidText,
        asked: ServeBody<'_>,
    ) -> Result<Served, NotDone> {
        let Value::Object(mut body) = asked.counter else {
            return Err(NotDone::NotSent);
        };
        let source = body.get_mut("fix").and_then(|fix| fix.get_mut("source"));
        let source = source.ok_or(NotDone::NotSent)?;
        let word = source.as_str().ok_or(NotDone::NotSent)?.to_uppercase();
        *source = format!("AGENT_LOCATION_SOURCE_{word}").into();
        let service = format!("AGENT_SERVICE_KIND_{}", asked.service);
        body.insert("service".to_owned(), service.into());
        if let Some((quote, [amount, fee, tax])) = asked.quote {
            let quote = json!({"quoteId": quote.to_string(), "amount": amount.write(),
                "fee": fee.write(), "tax": tax.write()});
            body.insert("quote".to_owned(), quote);
        }
        let answer = self.act(SERVE_FROM_FLOAT, key, body.into()).await?;
        let read = || {
            Some(Served {
                agent: PartyId::parse(&text(&answer, "agentPartyId")?).ok()?,
                number: text(&answer, "outletNumber")?,
                name: text(&answer, "outletName")?,
                float: WalletId::parse(&text(&answer, "floatWalletId")?).ok()?,
            })
        };
        read().ok_or_else(unread)
    }
}
