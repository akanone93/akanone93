// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Messages that a network sends by itself: money that arrives (`pacs.008`), money that comes
//! back (`pacs.004`) and the state of a payment (`pacs.002`). The kit has proven the sender
//! before one of these functions reads anything (`CNX-040`).

use kit_connector::CallbackSeen;
use kit_formats::{Incoming, Party, State, returned, settled, statuses};
use kit_money::Money;
use serde_json::{Map, Value, json};

/// When money that arrives may be credited. The document of the network says it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Finality {
    /// At once: it is settled.
    Final,
    /// When the wallet has accepted it.
    OnAccept,
    /// When the network has confirmed it.
    OnConfirmation,
}

impl Finality {
    const fn word(self) -> &'static str {
        match self {
            Self::Final => "final",
            Self::OnAccept => "on_accept",
            Self::OnConfirmation => "on_confirmation",
        }
    }
}

fn money(amount: Money) -> Value {
    json!({
        "currency_code": amount.currency().code(),
        "minor_units": amount.minor_units().to_string(),
    })
}

/// The name and address as they came. The format does not say whether it is a person.
fn details(party: &Party) -> Value {
    let mut all = json!({"name": {"display": party.name}});
    if let (Some(country), Some(all)) = (&party.country, all.as_object_mut()) {
        let address = json!({"country": country, "city": party.town});
        all.insert("address".to_owned(), address);
    }
    all
}

fn account(party: &Party) -> Value {
    json!({
        "kind": "bank_account",
        "participant": party.institution,
        "number": party.account,
    })
}

fn received(one: Incoming, finality: Finality, back: bool) -> CallbackSeen {
    let mut content = Map::new();
    let mut put = |name: &str, value: Value| {
        content.insert(name.to_owned(), value);
    };
    put("external_ref", one.external.clone().into());
    put("amount", money(one.amount));
    put("settlement_date", one.day.into());
    put("finality", finality.word().into());
    put("status_only", false.into());
    for (name, side) in [("payer", &one.payer), ("payee", &one.payee)] {
        if let Some(side) = side {
            put(name, details(side));
            put(&format!("{name}_account"), account(side));
        }
    }
    if let Some(text) = one.text {
        put("text", text.into());
    }
    // In a payment that comes back the reference and the code are those of ours; in another one
    // the reference is that of a stranger and names nothing here.
    if back {
        put("returns_ref", one.reference.into());
    }
    if let Some(code) = one.code {
        put(if back { "return_reason" } else { "purpose" }, code.into());
    }
    CallbackSeen {
        name: "PaymentReceived".to_owned(),
        request_key: None,
        external_ref: Some(one.external),
        content,
    }
}

/// Money that arrives; nothing where one payment of the message cannot be read.
#[must_use]
pub fn payment_received(bytes: &[u8], finality: Finality) -> Option<Vec<CallbackSeen>> {
    let all = settled(bytes).ok()?.into_iter();
    Some(all.map(|one| received(one, finality, false)).collect())
}

/// Own payments that come back. They are money that arrives, never a new state of the first
/// payment (connector types §3).
#[must_use]
pub fn payment_returned(bytes: &[u8], finality: Finality) -> Option<Vec<CallbackSeen>> {
    let all = returned(bytes).ok()?.into_iter();
    Some(all.map(|one| received(one, finality, true)).collect())
}

/// The state of payments that the network tells by itself. One that is not certain is told to
/// nobody: the payment stays as it is, and the enquiry goes on. Nothing where the message cannot
/// be read.
#[must_use]
pub fn status_changed(bytes: &[u8]) -> Option<Vec<CallbackSeen>> {
    let (all, _) = statuses(bytes).ok()?;
    let certain = all.into_iter().filter_map(|one| {
        let state = match one.state {
            State::Settled => "settled",
            State::Refused => "refused",
            State::Accepted | State::Unknown => return None,
        };
        let external = one.external.unwrap_or_default();
        let content = json!({
            "external_ref": external,
            "state": state,
            "external_code": one.reason.unwrap_or(one.code),
        });
        Some(CallbackSeen {
            name: "PaymentStatusChanged".to_owned(),
            request_key: Some(one.reference),
            external_ref: Some(external).filter(|external| !external.is_empty()),
            content: content.as_object()?.clone(),
        })
    });
    Some(certain.collect())
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, reason = "a test fails loudly")]

    use super::*;

    fn arriving(number: &str) -> String {
        let side = |tag: &str, name: &str, account: &str| {
            format!(
                "<{tag}><Nm>{name}</Nm></{tag}><{tag}Acct><Id><Othr><Id>{account}</Id></Othr></Id>\
                 </{tag}Acct><{tag}Agt><FinInstnId><BICFI>SIMXTXT1</BICFI></FinInstnId></{tag}Agt>"
            )
        };
        format!(
            "<Document xmlns=\"urn:iso:std:iso:20022:tech:xsd:pacs.008.001.08\"><FIToFICstmrCdtTrf>\
             <GrpHdr><NbOfTxs>{number}</NbOfTxs></GrpHdr><CdtTrfTxInf><PmtId>\
             <EndToEndId>THEIRS</EndToEndId><TxId>N1</TxId></PmtId>\
             <IntrBkSttlmAmt Ccy=\"EUR\">12.50</IntrBkSttlmAmt>\
             <IntrBkSttlmDt>2027-03-01</IntrBkSttlmDt>{}{}</CdtTrfTxInf></FIToFICstmrCdtTrf>\
             </Document>",
            side("Dbtr", "Ada", "XT0001"),
            side("Cdtr", "Cy", "XT0002"),
        )
    }

    // Verifies: CNX-045.
    #[test]
    fn money_that_arrives_names_the_network_and_never_one_of_our_payments() {
        let found = payment_received(arriving("1").as_bytes(), Finality::OnAccept).unwrap();
        let one = found.first().unwrap();
        assert_eq!(
            (one.request_key.as_deref(), one.external_ref.as_deref()),
            (None, Some("N1"))
        );
        let amount = json!({"currency_code": "EUR", "minor_units": "1250"});
        assert_eq!(one.content.get("amount"), Some(&amount));
        assert_eq!(one.content.get("finality").unwrap(), "on_accept");
        assert!(!one.content.contains_key("returns_ref"));
        // One payment less than the message says: nothing of it is handed on.
        assert!(payment_received(arriving("2").as_bytes(), Finality::Final).is_none());
        assert!(payment_returned(arriving("1").as_bytes(), Finality::Final).is_none());
    }

    #[test]
    fn money_that_comes_back_arrives_with_the_name_of_our_payment() {
        let text = "<Document xmlns=\"urn:iso:std:iso:20022:tech:xsd:pacs.004.001.09\"><PmtRtr>\
            <GrpHdr><NbOfTxs>1</NbOfTxs><IntrBkSttlmDt>2027-03-02</IntrBkSttlmDt></GrpHdr><TxInf>\
            <RtrId>R1</RtrId><OrgnlEndToEndId>K1</OrgnlEndToEndId>\
            <RtrdIntrBkSttlmAmt Ccy=\"EUR\">5.00</RtrdIntrBkSttlmAmt>\
            <RtrRsnInf><Rsn><Cd>AC04</Cd></Rsn></RtrRsnInf></TxInf></PmtRtr></Document>";
        let found = payment_returned(text.as_bytes(), Finality::Final).unwrap();
        let one = found.first().unwrap();
        assert_eq!(one.name, "PaymentReceived");
        assert_eq!(one.content.get("returns_ref").unwrap(), "K1");
        assert_eq!(one.content.get("return_reason").unwrap(), "AC04");
    }

    // Verifies: CNX-014.
    #[test]
    fn a_state_that_is_not_certain_is_told_to_nobody() {
        let of = |key: &str, state: &str| {
            format!(
                "<TxInfAndSts><OrgnlEndToEndId>{key}</OrgnlEndToEndId><TxSts>{state}</TxSts>\
                 </TxInfAndSts>"
            )
        };
        let all = [
            of("K1", "ACSC"),
            of("K2", "ACSP"),
            of("K3", "RJCT"),
            of("K4", "ODD"),
        ];
        let text = format!(
            "<Document xmlns=\"urn:iso:std:iso:20022:tech:xsd:pacs.002.001.10\"><FIToFIPmtStsRpt>\
             {}</FIToFIPmtStsRpt></Document>",
            all.concat()
        );
        let found = status_changed(text.as_bytes()).unwrap();
        let keys: Vec<_> = found.iter().map(|one| one.request_key.as_deref()).collect();
        assert_eq!(keys, [Some("K1"), Some("K3")]);
        assert!(status_changed(b"<x/>").is_none());
    }
}
