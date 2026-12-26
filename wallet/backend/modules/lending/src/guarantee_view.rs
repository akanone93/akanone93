// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! What a guarantor is shown (W-0025): the fixed content and the answer made of it.

use kit_contract::{Code, Hash, PersonalText, Token, UuidText};
use kit_ids::{CalendarDate, Instant};
use kit_money::{Currency, Money, Ppm};
use serde::{Deserialize, Serialize};

use crate::fault::Fault;
use crate::offer::Line;
use crate::{GetGuaranteeResponse, LendingGuaranteeDocument, LendingInstalment};

pub(crate) const CONTRACT: &str = "contract";
pub(crate) const GUARANTEE: &str = "guarantee";

/// What a guarantor is shown, as it is fixed.
#[derive(Serialize, Deserialize)]
pub(crate) struct Shown {
    pub(crate) borrower_name: String,
    pub(crate) currency: String,
    pub(crate) amount: i64,
    pub(crate) instalments: Vec<Line>,
    pub(crate) total_to_pay: i64,
    pub(crate) yearly_cost: i32,
    pub(crate) most_owed: i64,
    pub(crate) asked_when_code: String,
    pub(crate) withdraw_code: String,
    pub(crate) valid_until: String,
    pub(crate) contract_ref: String,
    #[serde(default)]
    pub(crate) guarantee_ref: String,
}

/// The parts of an answer that are not the fixed content.
pub(crate) struct Standing {
    pub(crate) id: Option<String>,
    pub(crate) state: String,
    pub(crate) view_hash: String,
    pub(crate) required: Vec<String>,
    pub(crate) opened: Vec<String>,
    pub(crate) accept_from: Option<String>,
}

fn code(text: &str) -> Result<Code, Fault> {
    Code::parse(text).map_err(|_| Fault::Damaged)
}

pub(crate) fn token(text: &str) -> Result<Token, Fault> {
    Token::parse(text).map_err(|_| Fault::Damaged)
}

fn uuid(text: &str) -> Result<UuidText, Fault> {
    UuidText::parse(text).map_err(|_| Fault::Damaged)
}

pub(crate) fn answer(
    shown: &Shown,
    standing: &Standing,
    open: Option<&str>,
) -> Result<GetGuaranteeResponse, Fault> {
    let currency = Currency::parse(&shown.currency).map_err(|_| Fault::Damaged)?;
    let money = |amount| Money::new(currency, amount);
    let day = |text: &str| CalendarDate::parse(text).map_err(|_| Fault::Damaged);
    let line = |line: &Line| {
        Ok::<_, Fault>(LendingInstalment {
            number: line.n,
            due_date: day(&line.due)?,
            pay_date: day(&line.pay)?,
            principal: money(line.principal),
            interest: money(line.interest),
            fees: money(line.fees),
            outstanding: money(line.outstanding),
        })
    };
    let document = |(kind, reference): (&str, &str)| {
        let wanted = open == Some(kind);
        Ok::<_, Fault>(LendingGuaranteeDocument {
            kind_code: code(kind)?,
            r#ref: wanted.then(|| token(reference)).transpose()?,
            required: standing.required.iter().any(|r| r == kind),
            opened: wanted || standing.opened.iter().any(|o| o == kind),
        })
    };
    let documents = [
        (CONTRACT, &*shown.contract_ref),
        (GUARANTEE, &*shown.guarantee_ref),
    ];
    let accept_from = standing.accept_from.as_deref();
    let accept_from = accept_from.map(|t| Instant::parse(t).map_err(|_| Fault::Damaged));
    Ok(GetGuaranteeResponse {
        guarantee_id: standing.id.as_deref().map(uuid).transpose()?,
        borrower_name: PersonalText::new(shown.borrower_name.clone()),
        amount: money(shown.amount),
        instalments: shown
            .instalments
            .iter()
            .map(line)
            .collect::<Result<_, _>>()?,
        total_to_pay: money(shown.total_to_pay),
        yearly_cost: Ppm::new(shown.yearly_cost).map_err(|_| Fault::Damaged)?,
        most_owed: money(shown.most_owed),
        asked_when_code: code(&shown.asked_when_code)?,
        withdraw_code: code(&shown.withdraw_code)?,
        documents: documents
            .into_iter()
            .map(document)
            .collect::<Result<_, _>>()?,
        version_hash: Hash::parse(&standing.view_hash).map_err(|_| Fault::Damaged)?,
        state_code: code(&standing.state)?,
        accept_from: accept_from.transpose()?,
    })
}
