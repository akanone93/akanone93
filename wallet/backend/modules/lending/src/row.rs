// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! A stored application. It holds sensitive values: it has no `Debug`.

use kit_class::Purpose;
use kit_contract::{Code, EntityRef, Language, PersonalText, Token};
use kit_db::Tx;
use kit_ids::{ApplicationId, Instant, PartyId};
use kit_money::{Currency, Money};
use serde::{Deserialize, Serialize};

use crate::fault::Fault;
use crate::queries::SaveApplication;
use crate::{LendingAnswer, LendingApplication, LendingApplicationState as State, LendingStep};

/// The reason for which answers leave their wrapper: they are stored.
struct Stored;

impl Purpose for Stored {
    fn name(&self) -> &'static str {
        "application_answers"
    }
}

pub(crate) const STEPS: [(LendingStep, u8); 3] = [
    (LendingStep::Request, 1),
    (LendingStep::Answers, 2),
    (LendingStep::Documents, 4),
];
pub(crate) const ALL_STEPS: u8 = 7;

#[derive(Clone, Serialize, Deserialize)]
pub(crate) struct Row {
    pub(crate) id: String,
    pub(crate) borrower: String,
    pub(crate) party_id: String,
    pub(crate) acting_for: Option<String>,
    pub(crate) product_code: String,
    pub(crate) product_version: u32,
    pub(crate) currency: String,
    pub(crate) amount: Option<i64>,
    pub(crate) term: Option<u32>,
    pub(crate) purpose_code: Option<String>,
    pub(crate) payout_target: Option<String>,
    pub(crate) answers: Vec<(String, String)>,
    pub(crate) document_refs: Vec<String>,
    pub(crate) missing_documents: Vec<String>,
    pub(crate) reason_codes: Vec<String>,
    pub(crate) channel: String,
    pub(crate) language: String,
    pub(crate) saved_steps: u8,
    pub(crate) data_confirmed: bool,
    pub(crate) state: String,
    pub(crate) lifetime_days: u16,
    pub(crate) expires_at: String,
    pub(crate) version: i32,
}

fn parsed<T, E>(value: Result<T, E>) -> Result<T, Fault> {
    value.map_err(|_| Fault::Damaged)
}

fn codes(all: &[String]) -> Result<Vec<Code>, Fault> {
    all.iter().map(|code| parsed(Code::parse(code))).collect()
}

/// The answers as they are stored.
pub(crate) fn stored(answers: &[LendingAnswer]) -> Vec<(String, String)> {
    let one = |a: &LendingAnswer| {
        let value = a.value.reveal_for(&Stored).clone();
        (a.code.as_str().to_owned(), value)
    };
    answers.iter().map(one).collect()
}

impl Row {
    /// Reads a row; one whose time has passed is `expired`, whatever still stands in it.
    pub(crate) fn read(text: &str, lapsed: bool) -> Result<Self, Fault> {
        let mut row: Self = parsed(serde_json::from_str(text))?;
        if lapsed {
            "expired".clone_into(&mut row.state);
        }
        Ok(row)
    }

    pub(crate) fn state(&self) -> Result<State, Fault> {
        State::of(&self.state).ok_or(Fault::Damaged)
    }

    /// Whether the application is not at its end.
    pub(crate) fn open(&self) -> bool {
        !matches!(
            self.state.as_str(),
            "accepted" | "refused" | "withdrawn" | "expired"
        )
    }

    pub(crate) fn id(&self) -> Result<ApplicationId, Fault> {
        parsed(ApplicationId::parse(&self.id))
    }

    pub(crate) fn borrower(&self) -> Result<PartyId, Fault> {
        parsed(PartyId::parse(&self.borrower))
    }

    pub(crate) fn money(&self) -> Result<Option<Money>, Fault> {
        let currency = parsed(Currency::parse(&self.currency))?;
        Ok(self.amount.map(|amount| Money::new(currency, amount)))
    }

    pub(crate) fn expires(&self) -> Result<Instant, Fault> {
        parsed(Instant::parse(&self.expires_at))
    }

    /// Writes the row over the version that was read; nothing else may have changed it.
    pub(crate) async fn save(&self, tx: &mut Tx<'_>) -> Result<bool, Fault> {
        let text = parsed(serde_json::to_string(self))?;
        Ok(tx.run::<SaveApplication>((&text,)).await? == 1)
    }

    /// The row as an answer shows it.
    pub(crate) fn shown(&self) -> Result<LendingApplication, Fault> {
        let answer = |(code, value): &(String, String)| {
            Ok::<_, Fault>(LendingAnswer {
                code: parsed(Code::parse(code))?,
                value: PersonalText::new(value.clone()),
            })
        };
        let saved = STEPS.iter().filter(|(_, bit)| self.saved_steps & bit != 0);
        let target = self.payout_target.as_deref();
        let refs = self.document_refs.iter().map(|r| parsed(Token::parse(r)));
        Ok(LendingApplication {
            id: self.id()?,
            party_id: parsed(PartyId::parse(&self.party_id))?,
            acting_for: self
                .acting_for
                .as_deref()
                .map(|p| parsed(PartyId::parse(p)))
                .transpose()?,
            product_code: parsed(Code::parse(&self.product_code))?,
            product_version: self.product_version,
            amount: self.money()?,
            term: self.term,
            purpose_code: self
                .purpose_code
                .as_deref()
                .map(|c| parsed(Code::parse(c)))
                .transpose()?,
            payout_target: target.map(|t| parsed(EntityRef::parse(t))).transpose()?,
            state: self.state()?,
            reason_codes: codes(&self.reason_codes)?,
            language: parsed(Language::parse(&self.language))?,
            answers: self.answers.iter().map(answer).collect::<Result<_, _>>()?,
            document_refs: refs.collect::<Result<_, _>>()?,
            saved_steps: saved.map(|(step, _)| *step).collect(),
            missing_documents: codes(&self.missing_documents)?,
            expires_at: self.expires()?,
            etag: parsed(Code::parse(&self.version.to_string()))?,
        })
    }
}
