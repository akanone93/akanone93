// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! One payment as the message of a bank (`pain.001`) or of a network (`pacs.008`).

use kit_money::Money;

use crate::units::{day, decimal, plain};
use crate::xml::escape;

/// For whom the message is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Form {
    /// To the bank that keeps our account: `pain.001`.
    Bank,
    /// To a network between institutions: `pacs.008`.
    Network,
}

/// One side of a payment. It has no `Debug`, because it names a person.
#[derive(Clone)]
pub struct Party {
    /// The name.
    pub name: String,
    /// The account; an IBAN is written as one.
    pub account: String,
    /// The code of the institution that keeps the account.
    pub institution: String,
    /// The country of the address, as two letters.
    pub country: Option<String>,
    /// The town, where the rules ask for a structured address.
    pub town: Option<String>,
}

/// One payment. It has no `Debug`, because it names persons.
#[derive(Clone)]
pub struct Transfer {
    /// The reference that comes back in every answer and statement.
    pub reference: String,
    /// When the message is made, as `YYYY-MM-DDTHH:MM:SSZ`.
    pub made_at: String,
    /// The day on which it is carried out.
    pub day: String,
    /// How much; above zero.
    pub amount: Money,
    /// Who pays.
    pub payer: Party,
    /// Who gets it.
    pub payee: Party,
    /// A code of the ISO 20022 list of purposes.
    pub purpose: Option<String>,
    /// What the payee reads.
    pub text: Option<String>,
    /// The structured reference of a bill.
    pub structured: Option<String>,
}

const LONGEST_NAME: usize = 140;

/// Whether this is an IBAN whose check digits are right.
#[must_use]
pub fn is_iban(account: &str) -> bool {
    let plain = |b: u8| b.is_ascii_uppercase() || b.is_ascii_digit();
    let shape = (15..=34).contains(&account.len()) && account.bytes().all(plain);
    let Some((front, back)) = account.split_at_checked(4).filter(|_| shape) else {
        return false;
    };
    let country = front.bytes().take(2).all(|b| b.is_ascii_uppercase());
    let check = front.bytes().skip(2).all(|b| b.is_ascii_digit());
    let rest = back
        .chars()
        .chain(front.chars())
        .try_fold(0_u32, |rest, c| {
            let value = c.to_digit(36)?;
            let shift = if value > 9 { 100 } else { 10 };
            rest.checked_mul(shift)?.checked_add(value)?.checked_rem(97)
        });
    country && check && rest == Some(1)
}

fn account(tag: &str, account: &str) -> Option<String> {
    let inner = if is_iban(account) {
        format!("<IBAN>{account}</IBAN>")
    } else {
        format!("<Othr><Id>{}</Id></Othr>", plain(account, 34)?)
    };
    Some(format!("<{tag}><Id>{inner}</Id></{tag}>"))
}

/// A text of a person: every script, no control character, not longer than the format allows.
/// It is never cut, because a cut name is another name.
fn text(value: &str, longest: usize) -> Option<String> {
    let fits = !value.trim().is_empty()
        && value.chars().count() <= longest
        && !value.chars().any(char::is_control);
    fits.then(|| escape(value))
}

fn person(tag: &str, party: &Party) -> Option<String> {
    let name = text(&party.name, LONGEST_NAME)?;
    let mut address = String::new();
    if let Some(town) = &party.town {
        address = format!("<TwnNm>{}</TwnNm>", text(town, 35)?);
    }
    if let Some(country) = &party.country {
        let code = country.len() == 2 && country.bytes().all(|b| b.is_ascii_uppercase());
        code.then_some(())?;
        let part = format!("<Ctry>{country}</Ctry>");
        address.push_str(&part);
    }
    if !address.is_empty() {
        address = format!("<PstlAdr>{address}</PstlAdr>");
    }
    Some(format!("<{tag}><Nm>{name}</Nm>{address}</{tag}>"))
}

fn agent(tag: &str, institution: &str) -> Option<String> {
    let code = plain(institution, 35)?;
    let letters = |range: &str| range.bytes().all(|b| b.is_ascii_uppercase());
    let bic = matches!(code.len(), 8 | 11)
        && code.get(..6).is_some_and(letters)
        && code
            .bytes()
            .all(|b| b.is_ascii_uppercase() || b.is_ascii_digit());
    let inner = if bic {
        format!("<BICFI>{code}</BICFI>")
    } else {
        format!("<ClrSysMmbId><MmbId>{code}</MmbId></ClrSysMmbId>")
    };
    Some(format!("<{tag}><FinInstnId>{inner}</FinInstnId></{tag}>"))
}

/// What both messages say after the two sides.
fn about(transfer: &Transfer) -> Option<String> {
    let mut out = String::new();
    if let Some(purpose) = &transfer.purpose {
        let fits = (1..=4).contains(&purpose.len())
            && purpose
                .bytes()
                .all(|b| b.is_ascii_uppercase() || b.is_ascii_digit());
        fits.then_some(())?;
        let part = format!("<Purp><Cd>{purpose}</Cd></Purp>");
        out.push_str(&part);
    }
    let mut inner = String::new();
    if let Some(note) = &transfer.text {
        let part = format!("<Ustrd>{}</Ustrd>", text(note, 140)?);
        inner.push_str(&part);
    }
    if let Some(reference) = &transfer.structured {
        let reference = plain(reference, 35)?;
        let part = format!("<Strd><CdtrRefInf><Ref>{reference}</Ref></CdtrRefInf></Strd>");
        inner.push_str(&part);
    }
    if !inner.is_empty() {
        let part = format!("<RmtInf>{inner}</RmtInf>");
        out.push_str(&part);
    }
    Some(out)
}

fn debtor(payer: &Party) -> Option<String> {
    let parts = [
        person("Dbtr", payer)?,
        account("DbtrAcct", &payer.account)?,
        agent("DbtrAgt", &payer.institution)?,
    ];
    Some(parts.concat())
}

fn creditor(payee: &Party) -> Option<String> {
    let parts = [
        agent("CdtrAgt", &payee.institution)?,
        person("Cdtr", payee)?,
        account("CdtrAcct", &payee.account)?,
    ];
    Some(parts.concat())
}

/// One payment of a `pain.001`.
fn credit(transfer: &Transfer) -> Option<String> {
    let reference = plain(&transfer.reference, 35)?;
    let (to, about) = (creditor(&transfer.payee)?, about(transfer)?);
    let amount = decimal(transfer.amount)?;
    let currency = transfer.amount.currency().code();
    Some(format!(
        "<CdtTrfTxInf><PmtId><EndToEndId>{reference}</EndToEndId></PmtId><Amt><InstdAmt \
         Ccy=\"{currency}\">{amount}</InstdAmt></Amt>{to}{about}</CdtTrfTxInf>"
    ))
}

/// The message with one payment; nothing where a value does not fit unchanged, because a payment
/// with a changed name or reference is another payment.
#[must_use]
pub fn write(transfer: &Transfer, form: Form) -> Option<Vec<u8>> {
    let reference = plain(&transfer.reference, 35)?;
    if form == Form::Bank {
        let one = std::slice::from_ref(transfer);
        return write_file(reference, &transfer.made_at, one);
    }
    let made = plain(&transfer.made_at, 30).filter(|at| at.ends_with('Z'))?;
    day(made)?;
    let on = day(&transfer.day).filter(|on| *on == transfer.day)?;
    let amount = decimal(transfer.amount).filter(|_| transfer.amount.minor_units() > 0)?;
    let currency = transfer.amount.currency().code();
    let (from, to) = (debtor(&transfer.payer)?, creditor(&transfer.payee)?);
    let about = about(transfer)?;
    let document = format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?><Document \
         xmlns=\"urn:iso:std:iso:20022:tech:xsd:pacs.008.001.08\"><FIToFICstmrCdtTrf><GrpHdr>\
         <MsgId>{reference}</MsgId><CreDtTm>{made}</CreDtTm><NbOfTxs>1</NbOfTxs><SttlmInf>\
         <SttlmMtd>CLRG</SttlmMtd></SttlmInf></GrpHdr><CdtTrfTxInf><PmtId>\
         <EndToEndId>{reference}</EndToEndId><TxId>{reference}</TxId></PmtId>\
         <IntrBkSttlmAmt Ccy=\"{currency}\">{amount}</IntrBkSttlmAmt>\
         <IntrBkSttlmDt>{on}</IntrBkSttlmDt><ChrgBr>SLEV</ChrgBr>{from}{to}{about}\
         </CdtTrfTxInf></FIToFICstmrCdtTrf></Document>"
    );
    Some(document.into_bytes())
}

/// One file `pain.001` for a bank: payments of one account in one currency on one day, under the
/// name of the file. The same payments give the same bytes. Nothing where one does not fit, where
/// two have one reference, or where they differ in what the file says once: a bank that took half
/// of a file would leave the other half in doubt.
#[must_use]
pub fn write_file(name: &str, made_at: &str, transfers: &[Transfer]) -> Option<Vec<u8>> {
    let name = plain(name, 35)?;
    let made = plain(made_at, 30).filter(|at| at.ends_with('Z'))?;
    day(made)?;
    let first = transfers.first()?;
    let on = day(&first.day).filter(|on| *on == first.day)?;
    let (mut sum, mut body) = (Money::new(first.amount.currency(), 0), String::new());
    let mut seen = std::collections::BTreeSet::new();
    for one in transfers {
        let alike = one.day == first.day
            && one.payer.account == first.payer.account
            && one.payer.institution == first.payer.institution
            && one.amount.currency() == first.amount.currency();
        (alike && one.amount.minor_units() > 0 && seen.insert(&one.reference)).then_some(())?;
        let units = sum.minor_units().checked_add(one.amount.minor_units())?;
        sum = Money::new(sum.currency(), units);
        body.push_str(&credit(one)?);
    }
    let (sum, count) = (decimal(sum)?, transfers.len());
    let from = debtor(&first.payer)?;
    let document = format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?><Document \
         xmlns=\"urn:iso:std:iso:20022:tech:xsd:pain.001.001.09\"><CstmrCdtTrfInitn><GrpHdr>\
         <MsgId>{name}</MsgId><CreDtTm>{made}</CreDtTm><NbOfTxs>{count}</NbOfTxs>\
         <CtrlSum>{sum}</CtrlSum><InitgPty/></GrpHdr><PmtInf><PmtInfId>{name}</PmtInfId>\
         <PmtMtd>TRF</PmtMtd><ReqdExctnDt><Dt>{on}</Dt></ReqdExctnDt>{from}{body}</PmtInf>\
         </CstmrCdtTrfInitn></Document>"
    );
    Some(document.into_bytes())
}

/// The question to a network what became of an earlier payment: `pacs.028`. It orders nothing.
#[must_use]
pub fn enquire(reference: &str, made_at: &str) -> Option<Vec<u8>> {
    let reference = plain(reference, 35)?;
    let made = plain(made_at, 30).filter(|at| at.ends_with('Z'))?;
    day(made)?;
    let document = format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?><Document \
         xmlns=\"urn:iso:std:iso:20022:tech:xsd:pacs.028.001.03\"><FIToFIPmtStsReq><GrpHdr>\
         <MsgId>{reference}</MsgId><CreDtTm>{made}</CreDtTm></GrpHdr><TxInf>\
         <OrgnlEndToEndId>{reference}</OrgnlEndToEndId></TxInf></FIToFIPmtStsReq></Document>"
    );
    Some(document.into_bytes())
}

#[cfg(test)]
pub(crate) mod tests {
    #![allow(clippy::unwrap_used, reason = "a test fails loudly")]

    use kit_money::Currency;

    use super::*;

    pub(crate) fn sample() -> Transfer {
        let party = |name: &str, account: &str, institution: &str| Party {
            name: name.to_owned(),
            account: account.to_owned(),
            institution: institution.to_owned(),
            country: Some("XT".to_owned()),
            town: None,
        };
        Transfer {
            reference: "01JV-K1".to_owned(),
            made_at: "2027-03-01T10:00:00Z".to_owned(),
            day: "2027-03-01".to_owned(),
            amount: Money::new(Currency::parse("KWD").unwrap(), 12_505),
            payer: party("Ada <Stone>", "XT0001", "SIMXTXT1"),
            payee: party("ሰላም & Co", "XT0002", "00042"),
            purpose: Some("SALA".to_owned()),
            text: Some("it's for March".to_owned()),
            structured: None,
        }
    }

    // Verifies: CNX-058.
    #[test]
    fn a_payment_is_written_unchanged_or_not_at_all() {
        let good = write(&sample(), Form::Network).unwrap();
        let text = String::from_utf8(good).unwrap();
        for part in [
            "Ccy=\"KWD\">12.505<",
            "Ada &lt;Stone&gt;",
            "ሰላም &amp; Co",
            "<BICFI>SIMXTXT1</BICFI>",
            "<MmbId>00042</MmbId>",
        ] {
            assert!(text.contains(part), "{part}");
        }
        let broken: [fn(&mut Transfer); 9] = [
            |t| t.reference = "K1</EndToEndId>".to_owned(),
            |t| t.reference = "K".repeat(36),
            |t| t.payee.name = "a".repeat(141),
            |t| t.payee.name = "a\nb".to_owned(),
            |t| t.payee.account = "XT<1>".to_owned(),
            |t| t.amount = Money::new(t.amount.currency(), 0),
            |t| t.amount = Money::new(t.amount.currency(), -1),
            |t| t.day = "2027-02-30".to_owned(),
            |t| t.purpose = Some("sala".to_owned()),
        ];
        for (at, change) in broken.iter().enumerate() {
            let mut other = sample();
            change(&mut other);
            assert!(write(&other, Form::Bank).is_none(), "{at}");
        }
    }

    // Verifies: CNX-055.
    #[test]
    fn a_file_holds_each_payment_once_with_its_sum_or_is_not_written() {
        let mut other = sample();
        other.reference = "01JV-K2".to_owned();
        other.amount = Money::new(other.amount.currency(), 7_500);
        let both = [sample(), other];
        let made = "2027-03-01T10:00:00Z";
        let file = write_file("F7", made, &both).unwrap();
        assert_eq!(write_file("F7", made, &both).unwrap(), file);
        let text = String::from_utf8(file).unwrap();
        assert!(text.contains("<NbOfTxs>2</NbOfTxs><CtrlSum>20.005</CtrlSum>"));
        assert_eq!(text.matches("<CdtTrfTxInf>").count(), 2);
        let changes: [fn(&mut Transfer); 6] = [
            |t| t.reference = "01JV-K1".to_owned(),
            |t| t.payer.account = "XT0009".to_owned(),
            |t| t.day = "2027-03-02".to_owned(),
            |t| t.amount = Money::new(Currency::parse("EUR").unwrap(), 1),
            |t| t.amount = Money::new(t.amount.currency(), i64::MAX),
            |t| t.payee.name = String::new(),
        ];
        for (at, change) in changes.iter().enumerate() {
            let mut wrong = both.clone();
            change(wrong.last_mut().unwrap());
            assert!(write_file("F7", made, &wrong).is_none(), "{at}");
        }
        assert!(write_file("F7", made, &[]).is_none());
    }

    #[test]
    fn only_right_check_digits_make_an_iban() {
        assert!(is_iban("GB82WEST12345698765432"));
        assert!(!is_iban("GB83WEST12345698765432"));
        assert!(!is_iban("gb82WEST12345698765432"));
        assert!(!is_iban("XT0001"));
    }
}
