// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The releases that act (`RSK-032` to `RSK-034`). Rules act only through [`RiskModule::adopt`]:
//! every instance checks both signatures itself, and the database checks that the silent run
//! was long enough. A decision takes the rules once and keeps them to its end.

use core::fmt::Write as _;
use kit_flow::{Boundary, Moment};
use std::sync::{Arc, PoisonError};

use aws_lc_rs::digest;
use kit_contract::Refusal;
use kit_db::{Cause, Context, Tx};

use crate::fault::{Fault, refusal};
use crate::queries::{AddRelease, EndRuns, NewestRelease, ReleaseReady, RunningRuns};
use crate::rules::RuleSet;
use crate::{RiskError, RiskModule};

/// What the release rests on.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Basis {
    /// A trial and a silent run of exactly this content.
    Tried,
    /// Content that acted before (`config.Rollback`).
    Rollback,
    /// An urgent rule, with its reason.
    Urgent(String),
}

impl Basis {
    const fn code(&self) -> &'static str {
        match self {
            Self::Tried => "tried",
            Self::Rollback => "rollback",
            Self::Urgent(_) => "urgent",
        }
    }

    fn reason(&self) -> &str {
        match self {
            Self::Urgent(reason) => reason,
            _ => "",
        }
    }
}

/// The signature of one person of the staff over [`Release::digest`].
#[derive(Debug, Clone)]
pub struct Signature {
    /// Who signed.
    pub staff: String,
    /// The signature.
    pub bytes: Vec<u8>,
}

/// A release of the kind `risk_rules`, as `configuration` delivers it.
#[derive(Debug, Clone)]
pub struct Release {
    /// Its number; each release has a higher one.
    pub version: u32,
    /// The rules of the institution.
    pub rules: String,
    /// The mandatory rules of the country pack.
    pub mandatory: String,
    /// Who prepared the content.
    pub author: String,
    /// Two persons, neither of them the author.
    pub signatures: [Signature; 2],
    /// What it rests on.
    pub basis: Basis,
}

/// A version that is not yet in force.
#[derive(Debug, Clone)]
pub struct RuleVersion {
    /// The rules of the institution.
    pub rules: String,
    /// The mandatory rules of the country pack.
    pub mandatory: String,
    /// Whether `configuration` has checked it.
    pub checked: bool,
}

/// The rules of one moment: those that act and those that run silently.
#[derive(Debug)]
pub(crate) struct InForce {
    pub(crate) rules: RuleSet,
    /// The hash of the content and the rules of each silent run.
    pub(crate) silent: Vec<(String, RuleSet)>,
}

/// The hash of a content, as trials and silent runs are known by.
pub(crate) fn content_hash(rules: &str) -> String {
    let digest = digest::digest(&digest::SHA256, rules.as_bytes());
    let bytes = digest.as_ref().iter();
    bytes.fold(String::new(), |mut text, byte| {
        // Writing to a text cannot fail.
        let _ = write!(text, "{byte:02x}");
        text
    })
}

impl Release {
    /// What the two persons sign: every part, each with its length in front.
    #[must_use]
    pub fn digest(&self) -> Vec<u8> {
        let mut context = digest::Context::new(&digest::SHA256);
        let version = self.version.to_string();
        let parts = [
            "risk.release",
            &version,
            &self.rules,
            &self.mandatory,
            &self.author,
            self.basis.code(),
            self.basis.reason(),
        ];
        for part in parts {
            context.update(&u64::try_from(part.len()).unwrap_or(u64::MAX).to_be_bytes());
            context.update(part.as_bytes());
        }
        context.finish().as_ref().to_vec()
    }
}

fn not_ready() -> Fault {
    Fault::Own(RiskError::RulesNotReady)
}

impl RiskModule {
    /// The rules of this moment; nothing before the first release was adopted.
    pub(crate) fn in_force(&self) -> Option<Arc<InForce>> {
        self.current
            .read()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }

    /// Both persons signed exactly this, and the content passes every check.
    fn verified(&self, release: &Release) -> Result<RuleSet, Fault> {
        let [first, second] = &release.signatures;
        let digest = release.digest();
        let good = |s: &crate::Signature| {
            s.staff != release.author && self.ports.signed(&s.staff, &digest, &s.bytes)
        };
        if first.staff == second.staff || !good(first) || !good(second) {
            return Err(not_ready());
        }
        let catalog = self.ports.catalog();
        RuleSet::read(
            release.version,
            &release.rules,
            &release.mandatory,
            &catalog,
        )
        .map_err(|_| Fault::Own(RiskError::RuleSetInvalid))
    }

    /// Takes a release into force on every instance: it is stored, and each instance reads it
    /// with [`RiskModule::reload`] and checks it again.
    ///
    /// # Errors
    /// `WLT-1701` for content that fails a check; `WLT-1702` for signatures that do not
    /// count, content without its silent run, and a return to content that never acted.
    pub async fn adopt(
        &self,
        ctx: &mut Context,
        release: Release,
    ) -> Result<(), Refusal<RiskError>> {
        let set = self.verified(&release).map_err(refusal)?;
        if let Basis::Urgent(reason) = &release.basis {
            self.urgent(reason, &set).map_err(refusal)?;
        }
        let release = &release;
        self.boundaries.step_boundary(Boundary::new(
            "risk.release",
            "adopt 1",
            Moment::BeforeChange,
        ));
        ctx.transaction_boxed(Cause::operation("risk.AdoptRules"), |tx| {
            Box::pin(async move { store(tx, release).await })
        })
        .await
        .map_err(refusal)?;
        self.reload(ctx).await
    }

    /// `RSK-033`: what is new in an urgent release ends by itself.
    fn urgent(&self, reason: &str, set: &RuleSet) -> Result<(), Fault> {
        let life = i64::from(self.ports.settings().urgent_life_seconds);
        let latest = self.clock.now().unix_millis();
        let latest = latest.saturating_add(life.saturating_mul(1_000));
        let before = self.in_force();
        let old = |rule: &crate::rules::Rule| {
            before
                .as_ref()
                .is_some_and(|b| b.rules.rules.iter().any(|r| r.same(rule)))
        };
        let ends = |rule: &crate::rules::Rule| rule.until.is_some_and(|until| until <= latest);
        if reason.trim().is_empty() || !set.rules.iter().all(|r| old(r) || ends(r)) {
            return Err(not_ready());
        }
        Ok(())
    }

    /// Reads the newest release and the silent runs. The program calls it at least every
    /// 5 s. A release that fails a check is not taken and the one before stays.
    ///
    /// # Errors
    /// `WLT-1701` or `WLT-1702` for a stored release that fails, and the database.
    pub async fn reload(&self, ctx: &mut Context) -> Result<(), Refusal<RiskError>> {
        let most = i64::from(self.ports.settings().upkeep_batch);
        let (newest, runs) = ctx
            .read_boxed(|rx| {
                Box::pin(async move {
                    let newest = rx.optional::<NewestRelease>(()).await?;
                    let runs = rx.all::<RunningRuns>((most,)).await?;
                    Ok::<_, Fault>((newest, runs))
                })
            })
            .await
            .map_err(refusal)?;
        let Some(row) = newest else {
            return Ok(());
        };
        let release = stored(row).map_err(refusal)?;
        let rules = self.verified(&release).map_err(refusal)?;
        let catalog = self.ports.catalog();
        let silent = runs
            .into_iter()
            .filter_map(|(_, text, mandatory)| {
                let set = RuleSet::read(0, &text, &mandatory, &catalog).ok()?;
                Some((content_hash(&text), set))
            })
            .collect();
        let next = InForce { rules, silent };
        *self.current.write().unwrap_or_else(PoisonError::into_inner) = Some(Arc::new(next));
        Ok(())
    }
}

type Stored = (
    i64,
    String,
    String,
    String,
    String,
    Vec<u8>,
    String,
    Vec<u8>,
    String,
    String,
);

fn stored(row: Stored) -> Result<Release, Fault> {
    let (version, rules, mandatory, author, one, first, two, second, basis, reason) = row;
    let basis = match basis.as_str() {
        "tried" => Basis::Tried,
        "rollback" => Basis::Rollback,
        "urgent" => Basis::Urgent(reason),
        _ => return Err(Fault::Damaged),
    };
    let signature = |staff, bytes| Signature { staff, bytes };
    Ok(Release {
        version: u32::try_from(version).map_err(|_| Fault::Damaged)?,
        rules,
        mandatory,
        author,
        signatures: [signature(one, first), signature(two, second)],
        basis,
    })
}

async fn store(tx: &mut Tx<'_>, release: &Release) -> Result<(), Fault> {
    let hash = content_hash(&release.rules);
    let found = tx.optional::<ReleaseReady>((&hash,)).await?;
    let (silent_ready, acted) = found.ok_or(Fault::Damaged)?;
    let ready = match release.basis {
        Basis::Tried => silent_ready,
        Basis::Rollback => acted,
        Basis::Urgent(_) => true,
    };
    if !ready {
        return Err(not_ready());
    }
    let [one, two] = &release.signatures;
    let params = (
        i64::from(release.version),
        &*hash,
        &*release.rules,
        &*release.mandatory,
        &*release.author,
        &*one.staff,
        &*one.bytes,
        &*two.staff,
        &*two.bytes,
        release.basis.code(),
        release.basis.reason(),
    );
    // The database refuses an older number and a release that is not ready.
    tx.run::<AddRelease>(params).await?;
    tx.run::<EndRuns>((&hash,)).await?;
    Ok(())
}
