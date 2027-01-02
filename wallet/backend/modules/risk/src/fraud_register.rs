// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Accounts confirmed as used for fraud go to the register of the country, and a wrong report
//! comes back from it (`RSK-111`). The entry of the block list leads; the database ties both.

use aws_lc_rs::aead::{AES_256_GCM, Aad, NONCE_LEN, Nonce, RandomizedNonceKey};
use aws_lc_rs::hmac;
use kit_db::{Cause, Context, RowId, Tx};
use kit_flow::{Boundary, Moment};
use kit_ids::CaseId;

use crate::fault::Fault;
use crate::once::uuid;
use crate::queries::{
    AccountEntered, AccountWithdrawn, ForgetNumbers, NextReports, ReportAccount, WithdrawalTold,
};
use crate::{RiskError, RiskModule};

/// Longest number and institution that the register takes.
const LONGEST: usize = 35;

/// Reports of one run.
const PAGE: i64 = 100;

/// What the register of reported accounts is told. Its content is shown nowhere.
pub struct ReportedAccount {
    /// The institution that keeps the account.
    pub institution: String,
    /// The full number.
    pub number: String,
    /// Why, as the code of the entry.
    pub reason: String,
    /// The same for each attempt at one entry, so that the register takes it once.
    pub reference: String,
}

/// An entry that is to be reported once a second person has signed it.
pub(crate) struct ToReport {
    institution: String,
    number: String,
    within: i32,
}

/// The key that seals full numbers, derived from the one that hashes them.
pub(crate) struct NumberSeal(Option<RandomizedNonceKey>);

impl NumberSeal {
    pub(crate) fn of(hash: &hmac::Key) -> Self {
        // No account gives this text: their normal form has no small letters.
        let derived = hmac::sign(hash, b"seal of reported accounts");
        Self(RandomizedNonceKey::new(&AES_256_GCM, derived.as_ref()).ok())
    }

    /// The nonce and the sealed number, bound to its entry.
    fn close(&self, entry: RowId, number: &str) -> Result<Vec<u8>, Fault> {
        let mut sealed = number.as_bytes().to_vec();
        let key = self.0.as_ref().ok_or(Fault::Damaged)?;
        let nonce = key
            .seal_in_place_append_tag(Aad::from(entry.as_bytes()), &mut sealed)
            .map_err(|_| Fault::Damaged)?;
        let mut whole = nonce.as_ref().to_vec();
        whole.append(&mut sealed);
        Ok(whole)
    }

    fn open(&self, entry: RowId, sealed: &[u8]) -> Option<String> {
        let (nonce, text) = sealed.split_at_checked(NONCE_LEN)?;
        let nonce = Nonce::try_assume_unique_for_key(nonce).ok()?;
        let mut text = text.to_vec();
        let aad = Aad::from(entry.as_bytes());
        let plain = self.0.as_ref()?.open_in_place(nonce, aad, &mut text).ok()?;
        String::from_utf8(plain.to_vec()).ok()
    }
}

/// Letters and digits in capitals, as an account is compared and reported.
pub(crate) fn normal(account: &str) -> String {
    account
        .chars()
        .filter(|c| c.is_alphanumeric() || *c == '+')
        .flat_map(char::to_uppercase)
        .collect()
}

impl RiskModule {
    /// What is to be reported of a new block, checked: only where the country keeps a register.
    pub(crate) fn to_report(&self, institution: &str, account: &str) -> Result<ToReport, Fault> {
        let within = self.ports.settings().fraud_register_minutes;
        let within = within.ok_or(Fault::Own(RiskError::ListEntryInvalid))?;
        let number = normal(account);
        let fits = |text: &str| (1..=LONGEST).contains(&text.len()) && text.is_ascii();
        if !fits(&number) || !fits(institution) {
            return Err(Fault::Own(RiskError::ListEntryInvalid));
        }
        Ok(ToReport {
            institution: institution.to_owned(),
            number,
            within: i32::try_from(within).map_err(|_| Fault::Damaged)?,
        })
    }

    pub(crate) async fn keep_report(
        &self,
        tx: &mut Tx<'_>,
        (entry, reason): (RowId, &str),
        report: &ToReport,
    ) -> Result<(), Fault> {
        let sealed = self.numbers.close(entry, &report.number)?;
        let institution = report.institution.as_str();
        tx.run::<ReportAccount>((entry, institution, &*sealed, reason, report.within))
            .await?;
        Ok(())
    }

    /// Tells the register what it has to hear now. One that gives no answer hears it again, and
    /// none stops the others. Staff learn of what is late and of every report taken back.
    pub(crate) async fn tell_register(&self, ctx: &mut Context) -> Result<(), Fault> {
        self.before("forget_numbers");
        let cause = Cause::operation("risk.ForgetNumbers");
        ctx.transaction_boxed(cause, |tx| {
            Box::pin(async move { Ok::<_, Fault>(tx.take::<ForgetNumbers>((PAGE,)).await?) })
        })
        .await?;
        self.before("next_reports");
        let cause = Cause::operation("risk.NextReports");
        let next = ctx
            .transaction_boxed(cause, |tx| {
                Box::pin(async move { Ok::<_, Fault>(tx.take::<NextReports>((PAGE,)).await?) })
            })
            .await?;
        for (entry, state, institution, sealed, reason, late) in next {
            if late && state != "withdrawn" {
                self.ports.fraud_register_late(&uuid(entry));
            }
            if state == "withdrawn" {
                if self.ports.report_taken_back(&uuid(entry)).await {
                    self.before("withdrawal_told");
                    self.noted::<WithdrawalTold>(ctx, (entry,)).await?;
                }
                continue;
            }
            let number = sealed.and_then(|sealed| self.numbers.open(entry, &sealed));
            let reference = CaseId::from_bytes(*entry.as_bytes()).ok();
            let (Some(number), Some(reference)) = (number, reference) else {
                // Without its number nobody can report it: staff have to, and the others go on.
                self.ports.fraud_register_late(&uuid(entry));
                continue;
            };
            let account = ReportedAccount {
                institution,
                number,
                reason,
                reference: reference.to_string(),
            };
            if state == "due" {
                if let Some(given) = self.ports.enter_reported(&account).await {
                    self.before("account_entered");
                    self.entered(ctx, entry, &given).await?;
                }
            } else if self.ports.withdraw_reported(&account).await {
                self.before("account_withdrawn");
                self.noted::<AccountWithdrawn>(ctx, (entry,)).await?;
            }
        }
        Ok(())
    }

    fn before(&self, step: &'static str) {
        self.boundaries
            .step_boundary(Boundary::new("risk.register", step, Moment::BeforeChange));
    }

    async fn entered(&self, ctx: &mut Context, entry: RowId, given: &str) -> Result<(), Fault> {
        ctx.transaction_boxed(Cause::operation("risk.AccountReported"), |tx| {
            Box::pin(async move {
                tx.run::<AccountEntered>((entry, given)).await?;
                Ok(())
            })
        })
        .await
    }

    async fn noted<Q>(&self, ctx: &mut Context, entry: (RowId,)) -> Result<(), Fault>
    where
        Q: for<'a> kit_db::Query<Row = (), Params<'a> = (RowId,)>,
    {
        ctx.transaction_boxed(Cause::operation("risk.AccountReported"), |tx| {
            Box::pin(async move {
                tx.run::<Q>(entry).await?;
                Ok(())
            })
        })
        .await
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use super::*;

    // Verifies: RSK-111.
    #[test]
    fn a_number_opens_only_for_its_own_entry() {
        let seal = NumberSeal::of(&hmac::Key::new(hmac::HMAC_SHA256, &[3; 32]));
        let (one, two) = (RowId::new([1; 16]), RowId::new([2; 16]));
        let closed = seal.close(one, "XB001").unwrap();
        assert!(!closed.windows(5).any(|part| part == b"XB001"));
        assert_eq!(seal.open(one, &closed).as_deref(), Some("XB001"));
        assert_eq!(seal.open(two, &closed), None);
        assert_eq!(seal.open(one, b"short"), None);
        let other = NumberSeal::of(&hmac::Key::new(hmac::HMAC_SHA256, &[4; 32]));
        assert_eq!(other.open(one, &closed), None);
    }

    #[test]
    fn an_account_is_reported_in_one_form() {
        assert_eq!(normal("xb 00-1a"), "XB001A");
        assert_eq!(normal("+237 600"), "+237600");
        let random = kit_ids::SeededRandom::new(1);
        let reference = CaseId::new(&kit_ids::SystemClock, &random).to_string();
        // The register takes 30 characters.
        assert!(reference.len() <= 30, "{reference}");
    }
}
