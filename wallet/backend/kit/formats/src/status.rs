// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! What a bank or a network says about payments that were sent: `pain.002` and `pacs.002`.

use crate::units::plain;
use crate::xml::{MESSAGE_ELEMENTS, Node, document};
use crate::{FormatFault, MESSAGE_BYTES};

/// What is certain about one payment.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum State {
    /// Settled; only the codes that say so without a condition.
    Settled,
    /// Refused: nothing was carried out.
    Refused,
    /// Taken over or waiting; the result comes later.
    Accepted,
    /// A code that is not certain, or none.
    Unknown,
}

/// The state of one payment.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Status {
    /// The reference of the payment that we gave.
    pub reference: String,
    /// What is certain.
    pub state: State,
    /// The code of the state, as received.
    pub code: String,
    /// The code of the reason, as received.
    pub reason: Option<String>,
    /// The reference of the other side.
    pub external: Option<String>,
}

/// The external code set of payment states, as ISO 20022 defines it. `ACSC` and `ACCC` are
/// settled. Everything that only passed a check, or is settled for one side, is accepted.
fn state(code: &str) -> State {
    match code {
        "ACSC" | "ACCC" => State::Settled,
        "RJCT" | "CANC" => State::Refused,
        "RCVD" | "ACTC" | "ACCP" | "ACSP" | "ACFC" | "ACWC" | "ACWP" | "PDNG" | "PRES" => {
            State::Accepted
        }
        _ => State::Unknown,
    }
}

fn reason(node: &Node) -> Option<String> {
    let reason = node.all("StsRsnInf").next()?;
    let code = reason.text("Rsn/Cd").or_else(|| reason.text("Rsn/Prtry"))?;
    Some(plain(code, 35)?.to_owned())
}

fn status(node: &Node, above: Option<&str>) -> Option<Status> {
    let code = node.text("TxSts").or(above).unwrap_or("");
    Some(Status {
        reference: plain(node.text("OrgnlEndToEndId")?, 35)?.to_owned(),
        state: state(code),
        code: if code.is_empty() {
            String::new()
        } else {
            plain(code, 35)?.to_owned()
        },
        reason: reason(node),
        external: node
            .text("AcctSvcrRef")
            .or_else(|| node.text("ClrSysRef"))
            .and_then(|found| plain(found, 64))
            .map(str::to_owned),
    })
}

/// The states of `pain.002` and `pacs.002`. A state of the whole group counts for a payment that
/// has none of its own; a group that is refused without naming its payments gives an empty list
/// and the second value.
///
/// # Errors
/// Too long, unreadable, or one payment with two different states.
pub fn statuses(bytes: &[u8]) -> Result<(Vec<Status>, Option<State>), FormatFault> {
    let read =
        |message, content| document(bytes, MESSAGE_BYTES, MESSAGE_ELEMENTS, message, content);
    let body = match read("pacs.002", "FIToFIPmtStsRpt") {
        Err(FormatFault::Unreadable) => read("pain.002", "CstmrPmtStsRpt")?,
        other => other?,
    };
    let group = body.one("OrgnlGrpInfAndSts");
    let group = group.and_then(|group| group.text("GrpSts"));
    let mut found: Vec<Status> = Vec::new();
    let batches = body.all("OrgnlPmtInfAndSts").flat_map(|batch| {
        let above = batch.text("PmtInfSts").or(group);
        batch
            .all("TxInfAndSts")
            .map(move |payment| (payment, above))
    });
    let single = body.all("TxInfAndSts").map(|payment| (payment, group));
    for (payment, above) in batches.chain(single) {
        let one = status(payment, above).ok_or(FormatFault::Unreadable)?;
        match found.iter().find(|other| other.reference == one.reference) {
            Some(other) if other.state != one.state => return Err(FormatFault::Contradiction),
            Some(_) => {}
            None => found.push(one),
        }
    }
    Ok((found, group.map(state)))
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, reason = "a test fails loudly")]

    use super::*;

    fn pacs(body: &str) -> Vec<u8> {
        format!(
            "<Document xmlns=\"urn:iso:std:iso:20022:tech:xsd:pacs.002.001.10\"><FIToFIPmtStsRpt>\
             {body}</FIToFIPmtStsRpt></Document>"
        )
        .into_bytes()
    }

    fn payment(reference: &str, state: &str) -> String {
        format!("<TxInfAndSts><OrgnlEndToEndId>{reference}</OrgnlEndToEndId>{state}</TxInfAndSts>")
    }

    // Verifies: CNX-014.
    #[test]
    fn only_a_state_without_a_condition_is_the_end_of_a_payment() {
        for (code, wanted) in [
            ("ACSC", State::Settled),
            ("ACSP", State::Accepted),
            ("ACWC", State::Accepted),
            ("PDNG", State::Accepted),
            ("RJCT", State::Refused),
            ("PART", State::Unknown),
            ("ACSCX", State::Unknown),
        ] {
            let one = payment("K1", &format!("<TxSts>{code}</TxSts>"));
            let (found, _) = statuses(&pacs(&one)).unwrap();
            assert_eq!(found.first().unwrap().state, wanted, "{code}");
        }
        let (none, _) = statuses(&pacs(&payment("K1", ""))).unwrap();
        assert_eq!(none.first().unwrap().state, State::Unknown);
    }

    #[test]
    fn a_refusal_has_its_reason_and_a_group_speaks_for_its_payments() {
        let refused = payment(
            "K1",
            "<TxSts>RJCT</TxSts><StsRsnInf><Rsn><Cd>AC04</Cd></Rsn></StsRsnInf>",
        );
        let (found, _) = statuses(&pacs(&refused)).unwrap();
        assert_eq!(found.first().unwrap().reason.as_deref(), Some("AC04"));
        let group = "<OrgnlGrpInfAndSts><GrpSts>ACSC</GrpSts></OrgnlGrpInfAndSts>";
        let body = format!("{group}{}", payment("K1", ""));
        let (found, whole) = statuses(&pacs(&body)).unwrap();
        assert_eq!(found.first().unwrap().state, State::Settled);
        assert_eq!(whole, Some(State::Settled));
        assert_eq!(
            statuses(&pacs(group)).unwrap(),
            (Vec::new(), Some(State::Settled))
        );
    }

    #[test]
    fn two_different_states_of_one_payment_are_a_contradiction() {
        let one = payment("K1", "<TxSts>ACSC</TxSts>");
        let other = payment("K1", "<TxSts>RJCT</TxSts>");
        let both = statuses(&pacs(&format!("{one}{other}")));
        assert_eq!(both, Err(FormatFault::Contradiction));
        let same = statuses(&pacs(&format!("{one}{one}"))).unwrap();
        assert_eq!(same.0.len(), 1);
    }
}
