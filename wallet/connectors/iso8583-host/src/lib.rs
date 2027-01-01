// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The connector `iso8583-host`: a card host that asks in ISO 8583 whether a payment may happen.
//! It is made of pure functions. The host names the card in field 102 by its own reference; the
//! number of the card in field 2 is never read, handed on or repeated (connector types §4).

use kit_formats::{CardFault, CardMessage, Kind, PLAIN};

/// The fields that every answer repeats from its question.
const SAME: &[u8] = &[3, 4, 7, 11, 12, 13, 32, 37, 41, 42, 49];

/// Numbers and letters of the currencies that the institution uses, such as `("978", "EUR")`.
pub type Currencies<'a> = &'a [(&'a str, &'a str)];

/// What the holder wants to do.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Wish {
    /// Pay a merchant.
    Payment,
    /// Take cash.
    Cash,
    /// Get money back.
    Refund,
    /// Only find out whether the card lives.
    AccountCheck,
}

/// A question or report of the host as facts of the contract.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Asked {
    /// May this happen? (`AuthorisationRequested`)
    Authorisation(Authorisation),
    /// It is taken back (`AuthorisationReversed`).
    Reversal(Authorisation),
    /// The connection itself; it is answered without the wallet.
    Echo,
}

/// The facts of a payment by card.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Authorisation {
    /// The reference of the host. The same one is the same payment.
    pub reference: String,
    /// The reference of the card at the host.
    pub card_ref: String,
    /// What is wanted.
    pub wish: Wish,
    /// The amount in minor units; zero only for a check of the account.
    pub amount: u64,
    /// The currency in letters.
    pub currency: String,
    /// The category of the merchant.
    pub category: Option<String>,
    /// The merchant as the host names it.
    pub merchant: Option<String>,
    /// Whether the host has decided already and only reports (`stand_in`).
    pub reported: bool,
}

/// What the wallet decided.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Decision {
    /// The whole amount.
    Approve,
    /// A part of it, in minor units.
    Part(u64),
    /// No, for this reason of the wallet.
    Decline(Reason),
}

/// The reasons that a host understands. Each other reason is the general one.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Reason {
    /// Not enough money.
    Funds,
    /// Above a limit.
    Limit,
    /// The card is frozen, blocked or ended.
    Card,
    /// Everything else, and no decision in time.
    Other,
}

fn owned(message: &CardMessage, field: u8) -> Option<String> {
    let text = message.get(field)?.trim();
    (!text.is_empty()).then(|| text.to_owned())
}

fn authorisation(message: &CardMessage, currencies: Currencies<'_>) -> Option<Authorisation> {
    let wish = match message.get(3)?.get(..2)? {
        "00" | "09" => Wish::Payment,
        "01" => Wish::Cash,
        "20" => Wish::Refund,
        "30" | "31" | "39" => Wish::AccountCheck,
        _ => return None,
    };
    let amount: u64 = message.get(4)?.parse().ok()?;
    (amount > 0 || wish == Wish::AccountCheck).then_some(())?;
    let code = message.get(49)?;
    let currency = currencies.iter().find(|(number, _)| *number == code)?.1;
    Some(Authorisation {
        // Without its own reference a payment has the trace number with time and terminal.
        reference: owned(message, 37).or_else(|| {
            let parts = [message.get(7)?, message.get(11)?, message.get(41)?.trim()];
            Some(parts.join("-"))
        })?,
        card_ref: owned(message, 102)?,
        wish,
        amount,
        currency: currency.to_owned(),
        category: owned(message, 18),
        merchant: owned(message, 42),
        reported: message.kind()? == Kind::Tell,
    })
}

/// A message of the host with its facts.
///
/// # Errors
/// Another form. A message that can be read and not understood gives no facts; it is answered
/// with [`declined`].
pub fn read(
    bytes: &[u8],
    currencies: Currencies<'_>,
) -> Result<(CardMessage, Option<Asked>), CardFault> {
    let message = CardMessage::read(bytes, PLAIN)?;
    let facts = || authorisation(&message, currencies);
    let asked = match message.kind().ok_or(CardFault::Form)? {
        Kind::Ask | Kind::Tell => facts().map(Asked::Authorisation),
        Kind::Reverse => facts().map(Asked::Reversal),
        Kind::Network => Some(Asked::Echo),
        // An answer to a question that nobody asked.
        Kind::Answer => return Err(CardFault::Form),
    };
    Ok((message, asked))
}

/// The answer to a question. An approval of more than was asked, or of a part that is nothing or
/// the whole, is no answer of the wallet and becomes a refusal.
#[must_use]
pub fn answer(question: &CardMessage, decision: Decision, code: Option<&str>) -> Option<Vec<u8>> {
    let asked: Option<u64> = question.get(4).and_then(|amount| amount.parse().ok());
    let decision = match decision {
        Decision::Part(part) if part == 0 || asked.is_none_or(|asked| part >= asked) => {
            Decision::Decline(Reason::Other)
        }
        // The host must be able to name an approval later.
        Decision::Approve | Decision::Part(_) if code.is_none_or(|code| code.len() != 6) => {
            Decision::Decline(Reason::Other)
        }
        other => other,
    };
    let said = match decision {
        Decision::Approve => "00",
        Decision::Part(_) => "10",
        Decision::Decline(Reason::Funds) => "51",
        Decision::Decline(Reason::Limit) => "61",
        Decision::Decline(Reason::Card) => "62",
        Decision::Decline(Reason::Other) => "05",
    };
    let mut answer = question.answer(SAME)?.with(PLAIN, 39, said)?;
    if let Decision::Part(part) = decision {
        answer = answer.with(PLAIN, 4, &format!("{part:012}"))?;
    }
    if !matches!(decision, Decision::Decline(_)) {
        answer = answer.with(PLAIN, 38, code?)?;
    }
    answer.write(PLAIN).ok()
}

/// The safe answer, where the wallet does not decide in time or cannot understand the question.
#[must_use]
pub fn declined(question: &CardMessage) -> Option<Vec<u8>> {
    answer(question, Decision::Decline(Reason::Other), None)
}

/// The acknowledgement of a report, a reversal or an echo. It decides nothing.
#[must_use]
pub fn acknowledged(question: &CardMessage) -> Option<Vec<u8>> {
    let mut same = SAME.to_vec();
    same.push(70);
    match question.kind()? {
        Kind::Tell | Kind::Reverse | Kind::Network => {}
        Kind::Ask | Kind::Answer => return None,
    }
    let answer = question.answer(&same)?.with(PLAIN, 39, "00")?;
    answer.write(PLAIN).ok()
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, reason = "a test fails loudly")]

    use super::*;

    const MONEY: Currencies<'_> = &[("978", "EUR")];

    fn message(kind: [u8; 4], other: &[(u8, &str)]) -> Vec<u8> {
        let mut message = CardMessage::new(kind).unwrap();
        let usual = [
            (2, "4000000000000002"),
            (3, "000000"),
            (4, "000000001250"),
            (7, "0301100000"),
            (11, "000042"),
            (37, "HOST00000001"),
            (49, "978"),
            (102, "crd-1"),
        ];
        for (field, value) in usual.iter().chain(other) {
            message = message.with(PLAIN, *field, value).unwrap();
        }
        message.write(PLAIN).unwrap()
    }

    // Verifies: CNX-046, CNX-059.
    #[test]
    fn a_question_has_its_facts_without_the_number_of_the_card() {
        let (question, asked) = read(&message(*b"0100", &[]), MONEY).unwrap();
        let Some(Asked::Authorisation(facts)) = asked else {
            unreachable!("an authorisation")
        };
        assert_eq!((facts.amount, facts.currency.as_str()), (1_250, "EUR"));
        assert_eq!(
            (facts.card_ref.as_str(), facts.wish),
            ("crd-1", Wish::Payment)
        );
        assert!(!format!("{facts:?}{question:?}").contains("4000"));
        for (decision, code, said) in [
            (Decision::Approve, Some("A00001"), "00"),
            (Decision::Approve, None, "05"),
            (Decision::Part(1_000), Some("A00001"), "10"),
            (Decision::Part(1_250), Some("A00001"), "05"),
            (Decision::Part(0), Some("A00001"), "05"),
            (Decision::Decline(Reason::Funds), Some("A00001"), "51"),
        ] {
            let bytes = answer(&question, decision, code).unwrap();
            let answer = CardMessage::read(&bytes, PLAIN).unwrap();
            assert_eq!(answer.get(39), Some(said), "{decision:?}");
            assert_eq!(answer.get(38).is_some(), matches!(said, "00" | "10"));
            assert_eq!(answer.get(2), None);
        }
    }

    #[test]
    fn what_is_not_understood_is_declined_and_never_approved() {
        for other in [
            [(49, "840")],
            [(3, "990000")],
            [(4, "000000000000")],
            [(102, " ")],
        ] {
            let (question, asked) = read(&message(*b"0100", &other), MONEY).unwrap();
            assert_eq!(asked, None, "{other:?}");
            let bytes = declined(&question).unwrap();
            let said = CardMessage::read(&bytes, PLAIN).unwrap();
            assert_eq!(said.get(39), Some("05"));
        }
        assert_eq!(read(&message(*b"0110", &[]), MONEY), Err(CardFault::Form));
        // A question is never only acknowledged, which would approve it.
        let (question, _) = read(&message(*b"0200", &[]), MONEY).unwrap();
        assert_eq!(acknowledged(&question), None);
    }

    #[test]
    fn a_report_and_a_reversal_are_facts_and_only_acknowledged() {
        let (told, asked) = read(&message(*b"0120", &[]), MONEY).unwrap();
        assert!(matches!(asked, Some(Asked::Authorisation(facts)) if facts.reported));
        assert!(acknowledged(&told).is_some());
        let (back, asked) = read(&message(*b"0400", &[]), MONEY).unwrap();
        assert!(matches!(asked, Some(Asked::Reversal(_))));
        let said = CardMessage::read(&acknowledged(&back).unwrap(), PLAIN).unwrap();
        assert!(back.is_answered_by(&said));
    }
}
