// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! `SendPayment`: one payment to another institution.

use kit_connector::{
    Intended, Message, Operation, Places, RawAnswer, ReadContext, Reading, RequestFault, Seen,
    WriteContext,
};
use kit_formats::{Form, State, Transfer, enquire, statuses, write};
use kit_money::Instant;

/// Where the gate finds what a permit names.
pub const PLACES: Places = Places {
    amount: "xpath:/Document/FIToFICstmrCdtTrf/CdtTrfTxInf/IntrBkSttlmAmt",
    currency: "xpath:/Document/FIToFICstmrCdtTrf/CdtTrfTxInf/IntrBkSttlmAmt/@Ccy",
    destination: "xpath:/Document/FIToFICstmrCdtTrf/CdtTrfTxInf/CdtrAcct/Id/Othr/Id",
    reference: "xpath:/Document/FIToFICstmrCdtTrf/CdtTrfTxInf/PmtId/EndToEndId",
};

/// A payment as the wallet orders it. The reference in it is replaced by that of the call.
pub struct Payment {
    transfer: Transfer,
    amount: u64,
}

/// Whether both sides have town and country, each in a field of its own.
fn has_addresses(transfer: &Transfer) -> bool {
    let filled = |text: &Option<String>| text.as_ref().is_some_and(|t| !t.trim().is_empty());
    let both = [&transfer.payer, &transfer.payee];
    both.iter()
        .all(|one| filled(&one.town) && filled(&one.country))
}

impl Payment {
    /// The payment; nothing for an amount that is not above zero, and nothing where the network
    /// asks for structured addresses and one of them lacks its town or country (`CNX-114`).
    #[must_use]
    pub fn new(transfer: Transfer, structured_address: bool) -> Option<Self> {
        if structured_address && !has_addresses(&transfer) {
            return None;
        }
        let amount = u64::try_from(transfer.amount.minor_units()).ok();
        let amount = amount.filter(|amount| *amount > 0)?;
        Some(Self { transfer, amount })
    }
}

impl Intended for Payment {
    fn intended(&self) -> Option<(u64, &str, &str)> {
        let currency = self.transfer.amount.currency().code();
        Some((self.amount, currency, &self.transfer.payee.account))
    }
}

/// A payment that the network has settled.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Settled {
    /// The code with which it says so.
    pub code: String,
}

/// The operation.
pub struct SendPayment;

impl Operation for SendPayment {
    type Request = Payment;
    type Answer = Settled;
    const NAME: &'static str = "SendPayment";
    const JSON: bool = false;

    fn write(request: &Payment, cx: &WriteContext) -> Result<Message, RequestFault> {
        let transfer = Transfer {
            reference: cx.reference.clone(),
            ..request.transfer.clone()
        };
        Ok(Message {
            raw: Some(write(&transfer, Form::Network).ok_or(RequestFault)?),
            places: PLACES,
            ..Message::default()
        })
    }

    /// The network repeats only the reference. An answer about another payment, about several,
    /// or about a whole group says nothing that is certain of this one.
    fn read(_: &Payment, answer: &RawAnswer, cx: &ReadContext) -> Reading<Settled> {
        Self::read_outcome(answer, cx)
    }

    fn read_outcome(answer: &RawAnswer, cx: &ReadContext) -> Reading<Settled> {
        let Ok((found, _)) = statuses(&answer.raw) else {
            return Reading::Unknown;
        };
        let [one] = found.as_slice() else {
            return Reading::Unknown;
        };
        if one.reference != cx.reference {
            return Reading::Unknown;
        }
        let external = one.external.clone();
        match one.state {
            State::Settled => Reading::Done {
                answer: Settled {
                    code: one.code.clone(),
                },
                external_ref: external.unwrap_or_default(),
                seen: Seen {
                    reference: Some(one.reference.clone()),
                    ..Seen::default()
                },
            },
            State::Refused => match one.reason.as_deref() {
                // The network has the reference already: the first result counts.
                Some("AM05" | "DUPL") => Reading::Duplicate,
                reason => Reading::Refused {
                    code: reason.unwrap_or(&one.code).to_owned(),
                },
            },
            State::Accepted => Reading::Accepted {
                external_ref: external,
            },
            State::Unknown => Reading::Unknown,
        }
    }

    fn enquiry(cx: &WriteContext) -> Message {
        let at = i64::try_from(cx.now_ms).ok();
        let at = at.and_then(|at| Instant::from_unix_millis(at).ok());
        let raw = at.and_then(|at| enquire(&cx.reference, &at.to_string()));
        Message {
            // Without a message the gate has nothing to send, and the payment stays unknown.
            raw: Some(raw.unwrap_or_default()),
            ..Message::default()
        }
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, reason = "a test fails loudly")]

    use kit_formats::{Party, settled};
    use kit_money::{Currency, Money};

    use super::*;

    fn payment(units: i64) -> Option<Payment> {
        Payment::new(transfer(units), false)
    }

    fn transfer(units: i64) -> Transfer {
        let party = |name: &str, account: &str| Party {
            name: name.to_owned(),
            account: account.to_owned(),
            institution: "SIMXTXT1".to_owned(),
            country: None,
            town: None,
        };
        Transfer {
            reference: String::new(),
            made_at: "2027-03-01T10:00:00Z".to_owned(),
            day: "2027-03-01".to_owned(),
            amount: Money::new(Currency::parse("XAF").unwrap(), units),
            payer: party("Ada", "XT0001"),
            payee: party("Cy", "XT0002"),
            purpose: None,
            text: None,
            structured: None,
        }
    }

    // Verifies: CNX-114.
    #[test]
    fn a_missing_town_or_country_stops_the_payment_before_it_is_sent() {
        let mut whole = transfer(5);
        for one in [&mut whole.payer, &mut whole.payee] {
            one.town = Some("Zorava".to_owned());
            one.country = Some("XT".to_owned());
        }
        let good = Payment::new(whole.clone(), true).unwrap();
        let cx = WriteContext {
            reference: "K1".to_owned(),
            now_ms: 0,
        };
        let text = String::from_utf8(SendPayment::write(&good, &cx).unwrap().bytes()).unwrap();
        let address = "<PstlAdr><TwnNm>Zorava</TwnNm><Ctry>XT</Ctry></PstlAdr>";
        assert_eq!(text.matches(address).count(), 2);
        let changes: [fn(&mut Transfer); 4] = [
            |t| t.payer.town = None,
            |t| t.payer.country = None,
            |t| t.payee.town = Some(" ".to_owned()),
            |t| t.payee.country = None,
        ];
        for change in changes {
            let mut broken = whole.clone();
            change(&mut broken);
            assert!(Payment::new(broken, true).is_none());
        }
    }

    fn read(inner: &str) -> Reading<Settled> {
        let text = format!(
            "<Document xmlns=\"urn:iso:std:iso:20022:tech:xsd:pacs.002.001.10\"><FIToFIPmtStsRpt>\
             {inner}</FIToFIPmtStsRpt></Document>"
        );
        let answer = RawAnswer {
            status: 200,
            body: serde_json::Map::default(),
            raw: text.into_bytes(),
        };
        let cx = ReadContext {
            reference: "K1".to_owned(),
        };
        SendPayment::read(&payment(5).unwrap(), &answer, &cx)
    }

    fn about(reference: &str, state: &str, reason: &str) -> String {
        format!(
            "<TxInfAndSts><OrgnlEndToEndId>{reference}</OrgnlEndToEndId><TxSts>{state}</TxSts>\
             <StsRsnInf><Rsn><Cd>{reason}</Cd></Rsn></StsRsnInf></TxInfAndSts>"
        )
    }

    // Verifies: CNX-012.
    #[test]
    fn every_attempt_has_the_same_content_with_the_reference_of_the_call() {
        let write = |now_ms| {
            let cx = WriteContext {
                reference: "K1".to_owned(),
                now_ms,
            };
            SendPayment::write(&payment(5).unwrap(), &cx)
                .unwrap()
                .bytes()
        };
        assert_eq!(write(1), write(1_796_000_000_000));
        let sent = settled(&write(1)).ok().unwrap();
        assert_eq!(sent.first().unwrap().reference, "K1");
        assert!(payment(0).is_none());
        assert_eq!(payment(5).unwrap().intended(), Some((5, "XAF", "XT0002")));
    }

    // Verifies: CNX-014.
    #[test]
    fn only_a_certain_word_about_this_payment_ends_it() {
        assert!(matches!(
            read(&about("K1", "ACSC", "X")),
            Reading::Done { .. }
        ));
        assert!(matches!(
            read(&about("K1", "ACSP", "X")),
            Reading::Accepted { .. }
        ));
        assert_eq!(
            read(&about("K1", "RJCT", "AC04")),
            Reading::Refused {
                code: "AC04".to_owned()
            }
        );
        assert_eq!(read(&about("K1", "RJCT", "AM05")), Reading::Duplicate);
        let other = about("K2", "ACSC", "X");
        let both = format!("{}{other}", about("K1", "ACSC", "X"));
        let group = "<OrgnlGrpInfAndSts><GrpSts>RJCT</GrpSts></OrgnlGrpInfAndSts>";
        for unclear in [other.as_str(), &both, group, "", "<x>"] {
            assert_eq!(read(unclear), Reading::Unknown, "{unclear}");
        }
    }

    #[test]
    fn a_question_orders_nothing() {
        let cx = WriteContext {
            reference: "K1".to_owned(),
            now_ms: 1_796_000_000_000,
        };
        let text = String::from_utf8(SendPayment::enquiry(&cx).bytes()).unwrap();
        assert!(text.contains("pacs.028") && text.contains(">K1<"));
        assert!(!text.contains("Amt"));
    }
}
