// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The proof (`LED-060` to `LED-063`). The checks have queries of their own, which only read;
//! nothing here uses the posting code.

use kit_db::{Cause, Context, RowId, Rx, Tx};
use kit_flow::{Boundary, Moment};
use kit_ids::{BusinessDate, LedgerAccountId};

use crate::queries::{
    AccountsOfBlock, AccountsOfJournals, CheckBooks, Differences, FindProof, FinishProof,
    FirstBlockSince, NewestProof, RunningProofs, StartProof, TakeProof,
};
use crate::source::Source;
use crate::values::{Key, code, count, date, instant, known, money};
use crate::{
    Fault, Ledger, LedgerAccountStatus, LedgerAccountStatusChanged, LedgerDifference, LedgerEvent,
    LedgerProof, LedgerProofFailed, LedgerProofKind, LedgerProofResult, LedgerProofSucceeded,
    SealReport,
};

/// Before every business day: a proof of everything.
const EVERYTHING: &str = "0001-01-01";

/// One difference, as it is stored.
#[derive(Default)]
struct Finding {
    check: String,
    account: Option<RowId>,
    journal: Option<RowId>,
    block: Option<i64>,
    currency: Option<String>,
    expected: Option<i64>,
    found: Option<i64>,
}

impl Ledger {
    /// Starts a proof; [`check_proof`](Self::check_proof) gives it its result. Without days it
    /// covers the days that are not closed, or, as a full proof, all days.
    ///
    /// # Errors
    /// `InvalidRequest` for days that the ledger does not have or in the wrong order.
    pub async fn start_proof(
        &self,
        tx: &mut Tx<'_>,
        kind: LedgerProofKind,
        from: Option<BusinessDate>,
        to: Option<BusinessDate>,
    ) -> Result<u64, Fault> {
        let (from, to) = (from.map(|d| d.to_string()), to.map(|d| d.to_string()));
        let params = (kind.code(), from.as_deref(), to.as_deref());
        let started = tx.optional::<StartProof>(params).await?;
        let number = started.and_then(|row| row.0);
        count(number.ok_or(Fault::invalid("from_date"))?)
    }

    /// The number of the newest proof that has a result.
    ///
    /// # Errors
    /// `NotFound` if no proof has ended.
    pub async fn newest_proof<'a, 'env: 'a>(
        &self,
        source: impl Into<Source<'a, 'env>>,
    ) -> Result<u64, Fault> {
        let row = source.into().optional::<NewestProof>(()).await?;
        let (number,) = row.ok_or(Fault::General(kit_errors::GeneralError::NotFound))?;
        count(number)
    }

    /// A proof with everything that it has found.
    ///
    /// # Errors
    /// `NotFound` for a number that no proof has.
    pub async fn get_proof<'a, 'env: 'a>(
        &self,
        source: impl Into<Source<'a, 'env>>,
        number: u64,
    ) -> Result<LedgerProof, Fault> {
        let mut source = source.into();
        let key = i64::try_from(number)
            .map_err(|_| Fault::General(kit_errors::GeneralError::NotFound))?;
        let row = source.optional::<FindProof>((key,)).await?;
        let (kind, from, to, result, started, finished) =
            row.ok_or(Fault::General(kit_errors::GeneralError::NotFound))?;
        let rows = source.all::<Differences>((key,)).await?;
        let differences = rows
            .into_iter()
            .map(|(check, block, account, currency, expected, found)| {
                let amount = |units: Option<i64>| match (&currency, units) {
                    (Some(currency), Some(units)) => money(currency, units).map(Some),
                    _ => Ok(None),
                };
                let check = block.map_or_else(|| check.clone(), |no| format!("{check}:{no}"));
                Ok(LedgerDifference {
                    check: code(&check)?,
                    account_id: account.map(LedgerAccountId::read).transpose()?,
                    expected: amount(expected)?,
                    found: amount(found)?,
                })
            })
            .collect::<Result<Vec<_>, Fault>>()?;
        Ok(LedgerProof {
            number,
            kind: known(LedgerProofKind::of(&kind))?,
            from_date: date(&from)?,
            to_date: date(&to)?,
            result: known(LedgerProofResult::of(&result))?,
            differences,
            started_at: instant(started)?,
            finished_at: finished.map(instant).transpose()?,
        })
    }

    /// Runs every waiting proof. Answers the numbers of those that have failed.
    ///
    /// # Errors
    /// Those of [`check_proof`](Self::check_proof).
    pub async fn check_waiting_proofs(&self, ctx: &mut Context) -> Result<Vec<u64>, Fault> {
        let waiting = ctx
            .read_boxed(|rx| {
                Box::pin(async move { Ok::<_, Fault>(rx.all::<RunningProofs>(()).await?) })
            })
            .await?;
        let mut failed = Vec::new();
        for (number,) in waiting {
            let number = count(number)?;
            if self.check_proof(ctx, number).await?.result == LedgerProofResult::Failed {
                failed.push(number);
            }
        }
        Ok(failed)
    }

    /// Makes the checks of a started proof with reading queries, stores what was found, blocks
    /// the accounts concerned and changes nothing else (`LED-063`). A finished proof is only
    /// answered.
    ///
    /// # Errors
    /// `DependencyUnavailable` without the key service while blocks exist: the proof keeps
    /// waiting. Every `DbError` as `Database`.
    pub async fn check_proof(&self, ctx: &mut Context, number: u64) -> Result<LedgerProof, Fault> {
        let proof = self.stored_proof(ctx, number).await?;
        if proof.result != LedgerProofResult::Running {
            return Ok(proof);
        }
        let since = match proof.kind {
            LedgerProofKind::Full => EVERYTHING.to_owned(),
            LedgerProofKind::Partial => proof.from_date.to_string(),
        };
        let (mut findings, from_block) = ctx
            .read_boxed(|rx| {
                let since = &since;
                Box::pin(async move { books(rx, since).await })
            })
            .await?;
        let seal = self.verify_seal(ctx, from_block, None).await?;
        let broken = ctx
            .read_boxed(|rx| {
                let seal = &seal;
                Box::pin(async move { seal_findings(rx, seal).await })
            })
            .await?;
        findings.extend(broken);
        let findings = &findings;
        let proof_of = &proof;
        let boundary = Boundary::new("ledger.CheckProof", "store", Moment::BeforeChange);
        self.boundaries.step_boundary(boundary);
        ctx.transaction_boxed(Cause::job("ledger.Proof"), |tx| {
            Box::pin(async move { self.finish(tx, proof_of, findings).await })
        })
        .await?;
        self.stored_proof(ctx, number).await
    }

    async fn stored_proof(&self, ctx: &mut Context, number: u64) -> Result<LedgerProof, Fault> {
        ctx.read_boxed(|rx| Box::pin(async move { self.get_proof(rx, number).await }))
            .await
    }

    async fn finish(
        &self,
        tx: &mut Tx<'_>,
        proof: &LedgerProof,
        findings: &[Finding],
    ) -> Result<(), Fault> {
        let number = i64::try_from(proof.number).map_err(|_| Fault::Damaged("proof"))?;
        let taken = tx.optional::<TakeProof>((number,)).await?;
        if !taken.is_some_and(|row| row.0) {
            return Ok(());
        }
        let checks: Vec<&str> = findings.iter().map(|f| f.check.as_str()).collect();
        let accounts: Vec<_> = findings.iter().map(|f| f.account).collect();
        let journals: Vec<_> = findings.iter().map(|f| f.journal).collect();
        let blocks: Vec<_> = findings.iter().map(|f| f.block).collect();
        let currencies: Vec<_> = findings.iter().map(|f| f.currency.as_deref()).collect();
        let expected: Vec<_> = findings.iter().map(|f| f.expected).collect();
        let found: Vec<_> = findings.iter().map(|f| f.found).collect();
        let params = (
            number,
            checks.as_slice(),
            accounts.as_slice(),
            journals.as_slice(),
            blocks.as_slice(),
            currencies.as_slice(),
            expected.as_slice(),
            found.as_slice(),
        );
        for (account, old_status) in tx.all::<FinishProof>(params).await? {
            let event = LedgerAccountStatusChanged {
                account_id: LedgerAccountId::read(account)?,
                old_status: known(LedgerAccountStatus::of(&old_status))?,
                new_status: LedgerAccountStatus::Blocked,
                reason_code: code("proof_failed")?,
            };
            self.tell(tx, LedgerEvent::AccountStatusChanged(event))
                .await?;
        }
        self.tell(tx, result_event(proof, findings.len())?).await
    }
}

fn result_event(proof: &LedgerProof, differences: usize) -> Result<LedgerEvent, Fault> {
    let differences = u32::try_from(differences).map_err(|_| Fault::Damaged("count"))?;
    let (number, kind) = (proof.number, proof.kind);
    let (from_date, to_date) = (proof.from_date, proof.to_date);
    Ok(if differences == 0 {
        LedgerEvent::ProofSucceeded(LedgerProofSucceeded {
            number,
            kind,
            from_date,
            to_date,
            differences,
        })
    } else {
        LedgerEvent::ProofFailed(LedgerProofFailed {
            number,
            kind,
            from_date,
            to_date,
            differences,
        })
    })
}

/// The checks of the books, and the block from which the seal has to be verified.
async fn books(rx: &mut Rx<'_>, since: &str) -> Result<(Vec<Finding>, u64), Fault> {
    let findings = rx
        .all::<CheckBooks>((since,))
        .await?
        .into_iter()
        .map(
            |(check, account, journal, currency, expected, found)| Finding {
                check,
                account,
                journal,
                block: None,
                currency,
                expected,
                found,
            },
        )
        .collect();
    let from = if since == EVERYTHING {
        1
    } else {
        let first = rx.optional::<FirstBlockSince>((since,)).await?;
        // Without a sealed journal of these days only the end of the chain is looked at.
        first.and_then(|row| row.0).unwrap_or(i64::MAX)
    };
    Ok((findings, count(from)?))
}

/// What the seal has found, with the accounts concerned.
async fn seal_findings(rx: &mut Rx<'_>, seal: &SealReport) -> Result<Vec<Finding>, Fault> {
    let mut findings = Vec::new();
    if let Some(block) = seal.first_wrong_block {
        let block = i64::try_from(block).map_err(|_| Fault::Damaged("block"))?;
        let of = |account: Option<RowId>| Finding {
            check: "seal_block".to_owned(),
            account,
            block: Some(block),
            ..Finding::default()
        };
        let accounts = rx.all::<AccountsOfBlock>((block,)).await?;
        if accounts.is_empty() {
            findings.push(of(None));
        }
        findings.extend(accounts.into_iter().map(|(account,)| of(Some(account))));
    }
    if !seal.loose_journals.is_empty() {
        let ids: Vec<RowId> = seal.loose_journals.iter().map(|id| id.row()).collect();
        let accounts = rx.all::<AccountsOfJournals>((&ids,)).await?;
        for id in ids {
            let of = |account: Option<RowId>| Finding {
                check: "seal_loose".to_owned(),
                account,
                journal: Some(id),
                ..Finding::default()
            };
            let before = findings.len();
            let own = accounts.iter().filter(|row| row.0 == id);
            findings.extend(own.map(|row| of(Some(row.1))));
            if findings.len() == before {
                findings.push(of(None));
            }
        }
    }
    Ok(findings)
}
