// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The emergency switch (CFG-044, 046, 071). It can only take away: a feature is on where the
//! signed documents say so and the switch does not hold it off. One person stops a feature at
//! once. Clearing the stop is asked by two persons and takes effect with the signatures of two
//! others than the asker over the feature, the scope, the number of the stop and the time.

use std::collections::BTreeSet;
use std::sync::Arc;
use std::time::Duration;

use kit_contract::{Admitted, Approval, Halt, PersonalText, Refusal, Wire};
use kit_db::{Cause, Context, DbError, RowId, Tx};
use kit_errors::GeneralError;
use kit_flow::{Boundary, Moment};
use kit_ids::{Instant, StaffChangeId};

use crate::activate::halt;
use crate::life::Fault;
use crate::module::{Configuration, code, damaged, database, in_force, read};
use crate::queries::{
    Switch, SwitchAnswer, SwitchAsk, SwitchClear, SwitchDrop, SwitchKeep, SwitchLock, SwitchOne,
    SwitchOpen, SwitchSign,
};
use crate::sign::{Clearing, Outcome, Proposal, Signature, Subject, signed_for};
use crate::transfer::Keyed;
use crate::{ConfigError, ConfigEvent, ConfigFeature, ConfigFeatureChanged, features, op};

/// Who switches, with the second person where there is one.
struct Asked {
    name: String,
    on: bool,
    by: String,
    second: Option<String>,
    reason: String,
    keyed: Keyed,
}

/// Where a request stands after its first transaction.
#[derive(Clone)]
enum Step {
    Done(ConfigFeature),
    /// The stop with this number needs signatures before it is cleared.
    Sign(i64),
}

/// A stored switch: off, number, person, reason and time.
type Stored = (bool, i64, String, String, String);

fn stopped(stop: GeneralError) -> Fault {
    Fault::Stopped(stop.into())
}

impl Keyed {
    /// The first answer of this key; nobody else uses the key until the transaction ends.
    async fn answered(&self, tx: &mut Tx<'_>) -> Result<Option<ConfigFeature>, Fault> {
        tx.optional::<SwitchLock>((&*self.intent,)).await?;
        match tx.optional::<SwitchAnswer>((&*self.intent,)).await? {
            None => Ok(None),
            Some((hash, answer)) if hash == self.hash => {
                let value = serde_json::from_str(&answer).ok();
                let answer = value.and_then(|v| crate::SetFeatureResponse::accept(v).ok());
                let answer = answer.ok_or_else(|| Fault::Stopped(damaged(())))?;
                Ok(Some(answer.feature))
            }
            Some(_) => Err(stopped(GeneralError::KeyReused)),
        }
    }

    async fn keep(&self, tx: &mut Tx<'_>, feature: &ConfigFeature) -> Result<(), Fault> {
        let answer = crate::SetFeatureResponse {
            feature: feature.clone(),
        };
        let answer = answer.write().to_string();
        tx.run::<SwitchKeep>((&*self.intent, &*self.hash, &*answer))
            .await?;
        Ok(())
    }
}

/// A stored switch as the interface shows it.
fn shown(name: &str, on: bool, stored: &Stored) -> Result<ConfigFeature, Fault> {
    let (off, _, by, reason, at) = stored;
    Ok(ConfigFeature {
        name: code(name)?,
        on: on && !off,
        emergency_off: *off,
        by: kit_ids::StaffId::parse(by).ok(),
        reason: Some(PersonalText::new(reason.clone())),
        at: Instant::parse(at).ok(),
        change_id: None,
    })
}

impl Configuration {
    async fn told(&self, tx: &mut Tx<'_>, name: &str, on: bool, at: &str) -> Result<(), Fault> {
        let event = ConfigEvent::FeatureChanged(ConfigFeatureChanged {
            name: code(name)?,
            on,
            emergency: true,
        });
        let at = Instant::parse(at).map_err(|_| Fault::Stopped(damaged(())))?;
        let subject = format!("feature:{}", at.unix_millis());
        kit_events::write(tx, subject, &event).await?;
        Ok(())
    }

    /// Stops a feature at once, or finds which stop is to be cleared.
    async fn set(&self, tx: &mut Tx<'_>, asked: &Asked) -> Result<Step, Fault> {
        if let Some(first) = asked.keyed.answered(tx).await? {
            return Ok(Step::Done(first));
        }
        let documents = in_force(tx).await?;
        let named = documents
            .iter()
            .filter(|((kind, _), _)| kind == "features")
            .any(|(_, d)| d.get("features").and_then(|f| f.get(&asked.name)).is_some());
        if !named {
            return Err(stopped(GeneralError::NotFound));
        }
        let (pack, day) = (self.reader.pack(), self.today());
        let feature = if asked.on {
            let missing = features::missing(&asked.name, &documents, pack, &day);
            if !missing.is_empty() {
                let missing = missing.iter().map(|m| code(m)).collect::<Result<_, _>>()?;
                let refusal = ConfigError::FeatureDependency { missing };
                return Err(Fault::Stopped(refusal.into()));
            }
            let on = features::on(&asked.name, &documents, pack, &day);
            match tx.optional::<SwitchOne>((&*asked.name,)).await? {
                Some(stored) if stored.0 => return Ok(Step::Sign(stored.1)),
                Some(stored) => shown(&asked.name, on, &stored)?,
                // Nothing has stopped it, so there is nothing to clear.
                None => ConfigFeature {
                    name: code(&asked.name)?,
                    on,
                    emergency_off: false,
                    by: None,
                    reason: None,
                    at: None,
                    change_id: None,
                },
            }
        } else {
            let params = (&*asked.name, &*asked.by, &*asked.reason);
            let at = tx.optional::<Switch>(params).await?;
            let (at,) = at.ok_or_else(|| Fault::Stopped(damaged(())))?;
            self.told(tx, &asked.name, false, &at).await?;
            let stored = (true, 0, asked.by.clone(), asked.reason.clone(), at);
            shown(&asked.name, false, &stored)?
        };
        asked.keyed.keep(tx, &feature).await?;
        Ok(Step::Done(feature))
    }

    /// Notes the change of `staff` that would clear the stop with this number.
    async fn waiting(
        &self,
        tx: &mut Tx<'_>,
        asked: &Asked,
        number: i64,
        change: StaffChangeId,
        at: Instant,
    ) -> Result<ConfigFeature, Fault> {
        if let Some(first) = asked.keyed.answered(tx).await? {
            return Ok(first);
        }
        let second = asked.second.as_deref().unwrap_or_default();
        let change_row = RowId::new(change.to_bytes());
        let at = at.to_string();
        let params = (
            &*asked.name,
            number,
            change_row,
            &*asked.by,
            second,
            &*asked.reason,
            &*at,
        );
        if tx.optional::<SwitchAsk>(params).await?.is_none() {
            return Err(stopped(GeneralError::ChangedMeanwhile));
        }
        let stored = (true, number, asked.by.clone(), asked.reason.clone(), at);
        let mut feature = shown(&asked.name, false, &stored)?;
        feature.change_id = Some(change);
        asked.keyed.keep(tx, &feature).await?;
        Ok(feature)
    }

    /// Asks `staff` to open the change for the signatures.
    async fn ask_signatures(
        &self,
        ctx: &mut Context,
        asked: Arc<Asked>,
        number: i64,
    ) -> Result<ConfigFeature, Halt<ConfigError>> {
        let asked_at = self.clock.now();
        let proposal = Proposal {
            content: Subject::Clearing(Clearing {
                feature: asked.name.clone(),
                number,
                asked_at,
            }),
            preparer: asked.by.clone(),
        };
        let change = self.changes.prepare(proposal).await.map_err(|_| {
            let after = Duration::from_secs(5);
            Halt::from(Refusal::from(GeneralError::DependencyUnavailable { after }))
        })?;
        let boundary = Boundary::new("config.AskSignatures", "store", Moment::BeforeChange);
        self.boundaries.step_boundary(boundary);
        let done: Result<_, Fault> = ctx
            .transaction_boxed(Cause::operation("config.SetFeature"), move |tx| {
                let asked = asked.clone();
                Box::pin(async move { self.waiting(tx, &asked, number, change, asked_at).await })
            })
            .await;
        halt(done)
    }

    pub(crate) async fn switch(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::SetFeature>,
        request: crate::SetFeatureRequest,
    ) -> Result<crate::SetFeatureResponse, Halt<ConfigError>> {
        let refused = |e: GeneralError| Halt::from(Refusal::from(e));
        if !admitted.holds("wallet.config.emergency") {
            return Err(refused(GeneralError::NotAllowed));
        }
        // Switching on again needs two persons; switching off never waits for anybody.
        if request.on {
            let two = [Approval::FourEyes, Approval::Reason];
            admitted.demand(&two).map_err(refused)?;
        }
        let signed = admitted.evidence().signed();
        let by = signed.map(kit_contract::Signed::staff);
        let by = by.ok_or_else(|| refused(GeneralError::NotAllowed))?;
        let second = signed.and_then(kit_contract::Signed::second);
        let second = second.filter(|_| request.on);
        if request.on && second.is_none() {
            return Err(refused(GeneralError::ApprovalRequired));
        }
        let asked = Arc::new(Asked {
            keyed: Keyed::of(admitted, &request).map_err(Halt::from)?,
            name: request.name.as_str().to_owned(),
            on: request.on,
            by: by.to_string(),
            second: second.map(|s| s.to_string()),
            reason: read(&request.reason).to_owned(),
        });
        let first = asked.clone();
        let boundary = Boundary::new("config.Switch", "store", Moment::BeforeChange);
        self.boundaries.step_boundary(boundary);
        let done: Result<_, Fault> = ctx
            .transaction_boxed(Cause::operation("config.SetFeature"), move |tx| {
                let asked = first.clone();
                Box::pin(async move { self.set(tx, &asked).await })
            })
            .await;
        let feature = match halt(done)? {
            Step::Done(feature) => feature,
            Step::Sign(number) => self.ask_signatures(ctx, asked, number).await?,
        };
        Ok(crate::SetFeatureResponse { feature })
    }

    async fn cleared(
        &self,
        tx: &mut Tx<'_>,
        name: &str,
        number: i64,
        change: RowId,
        signatures: Option<&[Signature]>,
    ) -> Result<(), Fault> {
        let Some(signatures) = signatures else {
            tx.optional::<SwitchDrop>((name, number, change)).await?;
            return Ok(());
        };
        for s in signatures {
            let at = s.signed_at.to_string();
            let params = (
                name, number, change, &*s.signer, &*s.key_id, &*s.bytes, &*at,
            );
            tx.optional::<SwitchSign>(params).await?;
        }
        // Stopped again meanwhile: nothing is cleared.
        let params = (name, number, change);
        if tx.optional::<SwitchClear>(params).await?.is_some() {
            let stored = tx.optional::<SwitchOne>((name,)).await?;
            let stored = stored.ok_or_else(|| Fault::Stopped(damaged(())))?;
            self.told(tx, name, true, &stored.4).await?;
        }
        Ok(())
    }

    /// Takes what `staff` says of every clearing that waits. A change that ended, or
    /// signatures that do not hold, leave the feature off.
    pub(crate) async fn collect_clearings(
        &self,
        ctx: &mut Context,
    ) -> Result<(), Refusal<ConfigError>> {
        let open = ctx
            .read_boxed(|rx| Box::pin(rx.all::<SwitchOpen>(())))
            .await
            .map_err(|e: DbError| database(e))?;
        for (name, number, change, asked_at, asker) in open {
            let staff = StaffChangeId::from_bytes(*change.as_bytes()).map_err(damaged)?;
            let outcome = self.changes.outcome(staff).await.map_err(|_| {
                let after = Duration::from_secs(5);
                GeneralError::DependencyUnavailable { after }
            })?;
            let signatures = match outcome {
                Outcome::Open => continue,
                Outcome::Ended => None,
                Outcome::Signed(signatures) => {
                    let asked_at = Instant::parse(&asked_at).map_err(damaged)?;
                    let subject = Subject::Clearing(Clearing {
                        feature: name.clone(),
                        number,
                        asked_at,
                    });
                    let trust = self.reader.trust();
                    let excluded = BTreeSet::from([asker.as_str()]);
                    signed_for(trust, trust.cell(), &subject, &excluded, &signatures)
                        .then_some(signatures)
                }
            };
            let shared = Arc::new((name, signatures));
            let boundary = Boundary::new("config.CollectClearings", "store", Moment::BeforeChange);
            self.boundaries.step_boundary(boundary);
            let done: Result<_, Fault> = ctx
                .transaction_boxed(Cause::operation("config.SetFeature"), move |tx| {
                    let shared = shared.clone();
                    Box::pin(async move {
                        let (name, signatures) = &*shared;
                        let signatures = signatures.as_deref();
                        self.cleared(tx, name, number, change, signatures).await
                    })
                })
                .await;
            match done {
                Ok(()) => {}
                Err(Fault::Stopped(stop)) => return Err(stop),
                Err(Fault::Database(error)) => return Err(database(error)),
            }
        }
        Ok(())
    }
}
