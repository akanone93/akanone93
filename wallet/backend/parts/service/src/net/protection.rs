// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! What `trust` has others do for a stop, a report and the own protection of a person.

use kit_contract::{Code, EntityRef, UuidText};
use kit_ids::MovementId;
use kit_program::ask::NotDone;
use serde_json::{Map, Value, json};
use trust::{ProtectionOrder, ReportDone, ReportOrder, StepOrder};

use super::{
    BLOCK_ACCESS, END_SESSION, Net, OPEN_DISPUTE, REQUEST_RECALL, SET_PROTECTION, step, text,
    unread,
};

/// The whole protection of a person as `risk` takes it: what is not named would stay as it was.
fn held(order: &ProtectionOrder) -> Value {
    let mut body = Map::new();
    let mut put = |name: &str, value: Value| body.insert(name.to_owned(), value);
    put("partyId", order.party.to_string().into());
    match order.trusted {
        None => put("removeTrustedPerson", true.into()),
        Some(trusted) => put("trustedPartyId", trusted.to_string().into()),
    };
    if order.trusted.is_some() {
        if let Some(above) = order.above {
            put("trustedAbove", kit_contract::Wire::write(&above));
        }
        let also = order.also.iter().map(|kind| kind.code().to_uppercase());
        let also = also.map(|kind| Value::from(format!("RISK_TRUSTED_KIND_{kind}")));
        put("trustedAlso", also.collect());
    }
    let choice = order.first_payment.code().to_uppercase();
    let choice = format!("RISK_FIRST_PAYMENT_CHOICE_{choice}");
    put("firstPayment", choice.into());
    if let Some(wait) = order.wait {
        put("firstPaymentWait", format!("{} s", wait.as_secs()).into());
    }
    Value::Object(body)
}

/// `WLT-2320`, `WLT-2321` and `WLT-2322` of `support`.
const NOT_THIS_KIND: u16 = 2320;
const ALREADY_OPEN: u16 = 2321;
const TOO_LATE: u16 = 2322;

/// What `support` is asked for one payment of a report. A person who was deceived has confirmed
/// the payment, and all payments of one deception are one case (`SUP-093`, `SUP-096`).
fn disputed(order: &ReportOrder, movement: MovementId, whole: bool) -> Value {
    use trust::TrustReportKind::{NotMe, PhoneStolen, RemoteAccess, SecretTold};
    let party = order.party.to_string();
    let movement_id = movement.to_string();
    if matches!(order.kind, NotMe | PhoneStolen | RemoteAccess | SecretTold) {
        return json!({"partyId": party, "movementId": movement_id, "kind": "not_me"});
    }
    let others = order.movements.iter().filter(|other| **other != movement);
    let others: Vec<String> = others.filter(|_| whole).map(ToString::to_string).collect();
    json!({"partyId": party, "movementId": movement_id, "kind": "tricked",
        "relatedMovementIds": others})
}

/// The key of one sending of a step. Setting a stop twice changes nothing, but an answer from
/// memory after a lift would leave the payments open: every sending has a key of its own.
fn sending(name: &str, order: &StepOrder) -> Result<UuidText, NotDone> {
    let party = order.party.to_string();
    let (stop, sent) = (order.stop_no, order.sent_at.unix_millis());
    step(&[name, &party, &stop.to_string(), &sent.to_string()])
}

impl Net {
    /// `risk` refuses every payment of the person from now on.
    pub(crate) async fn stop_payments(&self, order: &StepOrder) -> Result<(), NotDone> {
        let key = sending("stop_payments", order)?;
        let body = json!({"partyId": order.party.to_string(), "stop": true});
        let answer = self.act(SET_PROTECTION, &key, body).await?;
        text(&answer, "effectiveFrom").map(drop).ok_or_else(unread)
    }

    /// Ends the sessions of the person, except the one that set the stop.
    pub(crate) async fn end_sessions(&self, order: &StepOrder) -> Result<(), NotDone> {
        let key = sending("stop_sessions", order)?;
        let mut others = json!({"partyId": order.party.to_string()});
        if let (Some(kept), Some(fields)) = (order.keep_session, others.as_object_mut()) {
            fields.insert("keptSessionId".to_owned(), kept.to_string().into());
        }
        let body = json!({"choice": {"others": others}});
        self.act(END_SESSION, &key, body).await.map(drop)
    }

    /// Stops all access of a person whose phone is gone.
    pub(crate) async fn block_phone(&self, order: &ReportOrder) -> Result<(), NotDone> {
        let key = step(&["phone_block", &order.key])?;
        let body = json!({"partyId": order.party.to_string(), "reasonCode": "phone_stolen"});
        let answer = self.act(BLOCK_ACCESS, &key, body).await?;
        answer.get("access").map(drop).ok_or_else(unread)
    }

    /// Asks the money of one payment back, for the reason `fraud`. The code is why it cannot be
    /// asked back, as `transfers` says it.
    pub(crate) async fn recall(&self, order: &ReportOrder) -> Result<Option<Code>, NotDone> {
        let movement = order.movement.ok_or(NotDone::NotSent)?.to_string();
        let key = step(&["recall", &order.key])?;
        let body = json!({"movementId": movement, "reason": "fraud"});
        match self.act(REQUEST_RECALL, &key, body).await {
            Ok(answer) => answer.get("recall").map(|_| None).ok_or_else(unread),
            // Only what the module itself says of this payment ends the step.
            Err(NotDone::Refused(why)) if (1800..1850).contains(&why.code().number()) => {
                let code = Code::parse(&why.code().reason().to_lowercase());
                code.map(Some).map_err(|_| unread())
            }
            Err(fault) => Err(fault),
        }
    }

    /// Opens the dispute of one payment in `support`. A payment that has one already, also as a
    /// part of the same deception, needs no other.
    pub(crate) async fn dispute(&self, order: &ReportOrder) -> Result<ReportDone, NotDone> {
        let movement = order.movement.ok_or(NotDone::NotSent)?;
        let whole = disputed(order, movement, true);
        match self.open_dispute(order, &whole).await {
            // Another payment of the report does not fit: this one is a case of its own.
            Ok(ReportDone::NotPossible(_)) if order.movements.len() > 1 => {
                let alone = disputed(order, movement, false);
                self.open_dispute(order, &alone).await
            }
            other => other,
        }
    }

    async fn open_dispute(&self, order: &ReportOrder, body: &Value) -> Result<ReportDone, NotDone> {
        // The report may have got more payments since: that is another question.
        let key = step(&["dispute", &order.key, &body.to_string()])?;
        match self.act(OPEN_DISPUTE, &key, body.clone()).await {
            Ok(answer) => {
                let dispute = answer.get("dispute").and_then(|one| text(one, "disputeId"));
                let dispute = dispute.ok_or_else(unread)?;
                let dispute = EntityRef::parse(&dispute).map_err(|_| unread())?;
                Ok(ReportDone::Referenced(dispute))
            }
            Err(NotDone::Refused(why)) => match why.code().number() {
                ALREADY_OPEN => Ok(ReportDone::Done),
                NOT_THIS_KIND | TOO_LATE => {
                    let code = Code::parse(&why.code().reason().to_lowercase());
                    code.map(ReportDone::NotPossible).map_err(|_| unread())
                }
                // While the outcome is unknown nothing is lost yet; the step comes again.
                _ => Err(NotDone::Refused(why)),
            },
            Err(fault) => Err(fault),
        }
    }

    /// Hands the protection of a person to `risk`, which decides itself whether it is looser
    /// than the one that it holds, and then refuses it without the evidence of the person.
    pub(crate) async fn protect(&self, order: &ProtectionOrder) -> Result<(), NotDone> {
        let party = order.party.to_string();
        let key = step(&["protect", &party, &order.version.to_string()])?;
        let answer = self.act(SET_PROTECTION, &key, held(order)).await?;
        text(&answer, "effectiveFrom").map(drop).ok_or_else(unread)
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, reason = "a test")]

    use core::time::Duration;

    use kit_contract::Wire;
    use kit_ids::{Instant, PartyId};
    use kit_money::{Currency, Money};
    use risk::{RiskFirstPaymentChoice, RiskTrustedKind, SetProtectionRequest};
    use trust::{TrustAlso, TrustFirstPayment, TrustStep, TrustStopBy, TrustStopReason};

    use super::*;

    fn party(last: u8) -> PartyId {
        format!("pty_01jv000000e0080000000000{last:02}")
            .parse()
            .unwrap()
    }

    fn at(millis: i64) -> Instant {
        Instant::from_unix_millis(millis).unwrap()
    }

    // Verifies: TRS-011, TRS-012.
    #[test]
    fn a_stop_that_is_sent_again_is_no_repeat_of_the_first() {
        let mut order = StepOrder {
            step: TrustStep::Payments,
            party: party(1),
            stop_no: 1,
            sent_at: at(1_000),
            stopped_at: at(900),
            by: TrustStopBy::Person,
            reason: TrustStopReason::PhoneLost,
            keep_session: None,
            cancel_since: at(0),
        };
        let first = sending("stop_payments", &order).unwrap();
        assert_eq!(sending("stop_payments", &order).unwrap(), first);
        assert_ne!(sending("stop_sessions", &order).unwrap(), first);
        order.sent_at = at(2_000);
        assert_ne!(sending("stop_payments", &order).unwrap(), first);
    }

    // Verifies: TRS-030.
    #[test]
    fn risk_reads_the_whole_protection_and_nothing_stays_as_it_was() {
        let mut order = ProtectionOrder {
            version: 3,
            party: party(1),
            trusted: Some(party(2)),
            above: Some(Money::new(Currency::parse("XOF").unwrap(), 5_000)),
            also: TrustAlso::ALL.to_vec(),
            first_payment: TrustFirstPayment::Wait,
            wait: Some(Duration::from_secs(3_600)),
            proofs: Vec::new(),
        };
        let read = SetProtectionRequest::accept(held(&order)).unwrap();
        assert_eq!(read.party_id, party(1));
        assert_eq!(read.stop, None, "a protection never touches the stop");
        assert_eq!(read.trusted_party_id, Some(party(2)));
        assert_eq!(read.trusted_above, order.above);
        assert_eq!(read.trusted_also, RiskTrustedKind::ALL);
        assert!(!read.remove_trusted_person);
        assert_eq!(read.first_payment, Some(RiskFirstPaymentChoice::Wait));
        let wait = read.first_payment_wait.unwrap();
        assert_eq!(wait.as_str(), "3600 s");
        for (own, theirs) in [
            (TrustFirstPayment::AtOnce, RiskFirstPaymentChoice::AtOnce),
            (TrustFirstPayment::Off, RiskFirstPaymentChoice::Off),
        ] {
            (order.trusted, order.wait, order.first_payment) = (None, None, own);
            let read = SetProtectionRequest::accept(held(&order)).unwrap();
            assert!(read.remove_trusted_person, "no scope without a person");
            assert_eq!((read.trusted_party_id, read.trusted_above), (None, None));
            assert_eq!(read.first_payment, Some(theirs));
        }
    }

    // Verifies: SUP-093, TRS-053.
    #[test]
    fn a_report_of_a_deception_is_one_case_over_all_its_payments() {
        let movement = |last: u8| {
            MovementId::parse(&format!("mov_01jv000000e0080000000000{last:02}")).unwrap()
        };
        let mut order = ReportOrder {
            action: trust::ReportAction::Dispute,
            key: "trust:dispute:x".to_owned(),
            report: "frp_01jv000000e008000000000001".parse().unwrap(),
            party: party(1),
            kind: trust::TrustReportKind::Tricked,
            movements: vec![movement(1), movement(2)],
            movement: Some(movement(1)),
            payee: None,
            case: None,
            decide_by: at(1),
            joined: Vec::new(),
            text: None,
            amount: None,
            keep: None,
        };
        let read = |order: &ReportOrder, whole| {
            let body = disputed(order, movement(1), whole);
            support::OpenDisputeRequest::accept(body).unwrap()
        };
        let asked = read(&order, true);
        assert_eq!(
            (asked.party_id, asked.kind.as_str()),
            (Some(party(1)), "tricked")
        );
        assert_eq!(asked.related_movement_ids, [movement(2)]);
        assert_eq!(read(&order, false).related_movement_ids, []);
        order.kind = trust::TrustReportKind::PhoneStolen;
        let asked = read(&order, true);
        assert_eq!(asked.kind.as_str(), "not_me");
        assert_eq!(asked.related_movement_ids, []);
    }
}
