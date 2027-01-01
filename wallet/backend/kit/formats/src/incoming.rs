// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Payments that arrive from a network: `pacs.008`, and `pacs.004` for one that comes back.

use kit_money::Money;

use crate::transfer::Party;
use crate::units::{day, plain};
use crate::xml::{MESSAGE_ELEMENTS, Node, document};
use crate::{FormatFault, MESSAGE_BYTES};

/// A payment that arrived. It has no `Debug`, because it names persons.
#[derive(Clone)]
pub struct Incoming {
    /// The reference of the network; the same one is the same payment.
    pub external: String,
    /// The reference of the payer, or ours in a payment that comes back.
    pub reference: String,
    /// How much.
    pub amount: Money,
    /// The day of settlement.
    pub day: String,
    /// Who paid; nothing in a payment that comes back.
    pub payer: Option<Party>,
    /// Who gets it; nothing in a payment that comes back.
    pub payee: Option<Party>,
    /// What the payer wrote.
    pub text: Option<String>,
    /// The code of the purpose, or why the payment comes back.
    pub code: Option<String>,
}

fn party(node: &Node, [person, account, agent]: [&str; 3]) -> Option<Party> {
    let text = |path: &str| node.text(path).map(str::to_owned);
    let id = ["Id/IBAN", "Id/Othr/Id"];
    let id = id
        .iter()
        .find_map(|path| node.text(&format!("{account}/{path}")));
    let at = format!("{agent}/FinInstnId");
    let code = ["BICFI", "ClrSysMmbId/MmbId"];
    let code = code
        .iter()
        .find_map(|path| node.text(&format!("{at}/{path}")));
    let name = text(&format!("{person}/Nm"))?;
    (name.chars().count() <= 140).then_some(())?;
    Some(Party {
        name,
        account: plain(id?, 34)?.to_owned(),
        institution: plain(code?, 35)?.to_owned(),
        country: text(&format!("{person}/PstlAdr/Ctry")),
        town: text(&format!("{person}/PstlAdr/TwnNm")),
    })
}

/// The day of one payment, or that of the whole message.
fn settled_on(group: &Node, node: &Node) -> Option<String> {
    let own = node.text("IntrBkSttlmDt");
    day(own.or_else(|| group.text("IntrBkSttlmDt"))?)
}

/// The list, if the group says the same number and nothing stands in it twice.
fn whole(group: &Node, all: Option<Vec<Incoming>>) -> Result<Vec<Incoming>, FormatFault> {
    let all = all.filter(|all| !all.is_empty());
    let all = all.ok_or(FormatFault::Unreadable)?;
    let said: Option<usize> = group.text("NbOfTxs").and_then(|number| number.parse().ok());
    let mut names: Vec<&str> = all.iter().map(|one| one.external.as_str()).collect();
    names.sort_unstable();
    let twice = names.windows(2).any(|pair| pair.first() == pair.last());
    if said != Some(all.len()) || twice {
        return Err(FormatFault::Contradiction);
    }
    Ok(all)
}

/// The payments of a `pacs.008`.
///
/// # Errors
/// Too long, unreadable, another number than the message says, or one payment twice.
pub fn settled(bytes: &[u8]) -> Result<Vec<Incoming>, FormatFault> {
    let root = "FIToFICstmrCdtTrf";
    let body = document(bytes, MESSAGE_BYTES, MESSAGE_ELEMENTS, "pacs.008", root)?;
    let group = body.one("GrpHdr").ok_or(FormatFault::Unreadable)?;
    let read = |node: &Node| {
        let id = node.one("PmtId")?;
        let amount = node.amount("IntrBkSttlmAmt")?;
        Some(Incoming {
            external: plain(id.text("TxId").or_else(|| id.text("UETR"))?, 36)?.to_owned(),
            reference: plain(id.text("EndToEndId")?, 35)?.to_owned(),
            amount: Some(amount).filter(|amount| amount.minor_units() > 0)?,
            day: settled_on(group, node)?,
            payer: Some(party(node, ["Dbtr", "DbtrAcct", "DbtrAgt"])?),
            payee: Some(party(node, ["Cdtr", "CdtrAcct", "CdtrAgt"])?),
            text: node.text("RmtInf/Ustrd").map(str::to_owned),
            code: node.text("Purp/Cd").map(str::to_owned),
        })
    };
    whole(group, body.all("CdtTrfTxInf").map(read).collect())
}

/// The payments that come back with a `pacs.004`.
///
/// # Errors
/// As [`settled`].
pub fn returned(bytes: &[u8]) -> Result<Vec<Incoming>, FormatFault> {
    let body = document(bytes, MESSAGE_BYTES, MESSAGE_ELEMENTS, "pacs.004", "PmtRtr")?;
    let group = body.one("GrpHdr").ok_or(FormatFault::Unreadable)?;
    let read = |node: &Node| {
        let amount = node.amount("RtrdIntrBkSttlmAmt")?;
        Some(Incoming {
            external: plain(node.text("RtrId")?, 35)?.to_owned(),
            reference: plain(node.text("OrgnlEndToEndId")?, 35)?.to_owned(),
            amount: Some(amount).filter(|amount| amount.minor_units() > 0)?,
            day: settled_on(group, node)?,
            payer: None,
            payee: None,
            text: None,
            code: node.text("RtrRsnInf/Rsn/Cd").map(str::to_owned),
        })
    };
    whole(group, body.all("TxInf").map(read).collect())
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, reason = "a test fails loudly")]

    use super::*;
    use crate::transfer::tests::sample;
    use crate::{Form, write};

    // Verifies: CNX-058.
    #[test]
    fn what_was_written_is_read_back_the_same() {
        let sent = sample();
        let bytes = write(&sent, Form::Network).unwrap();
        let read = settled(&bytes).ok().unwrap();
        let one = read.first().unwrap();
        assert_eq!((one.amount, &one.reference), (sent.amount, &sent.reference));
        assert_eq!(one.payee.as_ref().unwrap().name, sent.payee.name);
        assert_eq!(one.payer.as_ref().unwrap().account, sent.payer.account);
        assert_eq!(one.text, sent.text);
        // The message to a bank is another one.
        let other = write(&sent, Form::Bank).unwrap();
        assert!(settled(&other).is_err());
    }

    #[test]
    fn a_wrong_number_or_a_second_payment_of_one_name_is_a_contradiction() {
        let text = String::from_utf8(write(&sample(), Form::Network).unwrap()).unwrap();
        let wrong = text.replace("<NbOfTxs>1<", "<NbOfTxs>2<");
        let fault = |text: &str| settled(text.as_bytes()).err();
        assert_eq!(fault(&wrong), Some(FormatFault::Contradiction));
        let (start, rest) = wrong.split_once("<CdtTrfTxInf>").unwrap();
        let (one, end) = rest.split_once("</CdtTrfTxInf>").unwrap();
        let twice =
            format!("{start}<CdtTrfTxInf>{one}</CdtTrfTxInf><CdtTrfTxInf>{one}</CdtTrfTxInf>{end}");
        assert_eq!(fault(&twice), Some(FormatFault::Contradiction));
        let other = twice.replacen("<TxId>01JV-K1<", "<TxId>01JV-K2<", 1);
        assert_eq!(settled(other.as_bytes()).ok().unwrap().len(), 2);
    }

    #[test]
    fn a_payment_that_comes_back_names_ours() {
        let text = |amount: &str| {
            format!(
                "<Document xmlns=\"urn:iso:std:iso:20022:tech:xsd:pacs.004.001.09\"><PmtRtr><GrpHdr>\
                 <NbOfTxs>1</NbOfTxs><IntrBkSttlmDt>2027-03-02</IntrBkSttlmDt></GrpHdr><TxInf>\
                 <RtrId>R1</RtrId><OrgnlEndToEndId>K1</OrgnlEndToEndId><RtrdIntrBkSttlmAmt \
                 Ccy=\"EUR\">{amount}</RtrdIntrBkSttlmAmt><RtrRsnInf><Rsn><Cd>AC04</Cd></Rsn>\
                 </RtrRsnInf></TxInf></PmtRtr></Document>"
            )
        };
        let read = returned(text("5.00").as_bytes()).ok().unwrap();
        let one = read.first().unwrap();
        assert_eq!(
            (one.reference.as_str(), one.day.as_str()),
            ("K1", "2027-03-02")
        );
        assert_eq!(
            (one.amount.minor_units(), one.code.as_deref()),
            (500, Some("AC04"))
        );
        assert!(returned(text("0.00").as_bytes()).is_err());
    }
}
