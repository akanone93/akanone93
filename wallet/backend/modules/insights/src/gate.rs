// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Consent, asked for each request and for each step of a calculation and never remembered
//! (`INS-001`, `INS-006`).

use kit_db::{Context, Tx};
use kit_flow::{Boundary, Moment};
use kit_ids::{ConsentId, PartyId};

use crate::queries::{Hold, Status};
use crate::{Consented, Fault, InsightError, InsightModule, InsightState};

/// What the other parts say now.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Standing {
    /// The consent holds, under this record.
    Allowed(ConsentId),
    /// No record holds: results are to be deleted.
    Ended,
    /// Barred, unknown or not answered: nothing is shown or calculated.
    Refused,
}

/// The row of a person, or what a person without one has.
pub(crate) struct Analysis {
    pub(crate) state: InsightState,
    pub(crate) consent_no: i64,
    pub(crate) record: Option<String>,
    pub(crate) cursor: Option<String>,
    pub(crate) synced_to: Option<String>,
}

type Row = (String, i64, Option<String>, Option<String>, Option<String>);

fn analysis(row: Option<Row>) -> Result<Analysis, Fault> {
    let Some((state, consent_no, record, cursor, synced_to)) = row else {
        return Ok(Analysis {
            state: InsightState::Off,
            consent_no: 0,
            record: None,
            cursor: None,
            synced_to: None,
        });
    };
    let state = match state.as_str() {
        "off" => InsightState::Off,
        "building" => InsightState::Building,
        "ready" => InsightState::Ready,
        "erasing" => InsightState::Erasing,
        _ => return Err(Fault::Damaged("state")),
    };
    Ok(Analysis {
        state,
        consent_no,
        record,
        cursor,
        synced_to,
    })
}

/// The number of the consent under which results may be read or written now, or why not.
pub(crate) fn require(found: &Analysis, standing: Standing) -> Result<i64, Fault> {
    match (found.state, standing) {
        (InsightState::Erasing, _) | (_, Standing::Ended | Standing::Refused) => {
            Err(Fault::no_consent())
        }
        (InsightState::Off, _) => Err(InsightError::NotReady.into()),
        // A record that was replaced without this module hearing of the end.
        (_, Standing::Allowed(record))
            if found.record.as_deref() != Some(record.to_string().as_str()) =>
        {
            Err(Fault::no_consent())
        }
        _ => Ok(found.consent_no),
    }
}

impl InsightModule {
    /// Asks `consent` and, for a person below the age of majority, whether a guardian gave the
    /// consent. An answer that does not come is never a yes.
    pub(crate) async fn standing(&self, flow: &'static str, party: PartyId) -> Standing {
        self.boundaries
            .step_boundary(Boundary::new(flow, "consent", Moment::BeforeChange));
        let (record, by_guardian) = match self.in_time(self.others.consent(party)).await {
            Ok(Consented::Yes {
                record,
                by_guardian,
            }) => (record, by_guardian),
            Ok(Consented::No) => return Standing::Ended,
            Ok(Consented::Held) | Err(_) => return Standing::Refused,
        };
        self.boundaries
            .step_boundary(Boundary::new(flow, "age", Moment::BeforeChange));
        match self.in_time(self.others.minor(party)).await {
            Ok(false) => Standing::Allowed(record),
            Ok(true) if by_guardian => Standing::Allowed(record),
            _ => Standing::Refused,
        }
    }

    /// Refuses an answer whose consent ended, or became unclear, while a part was asked.
    pub(crate) async fn still(
        &self,
        ctx: &mut Context,
        flow: &'static str,
        party: PartyId,
        number: i64,
    ) -> Result<(), Fault> {
        let now = self.standing(flow, party).await;
        let found = self.analysis(ctx, &party.to_string()).await?;
        if require(&found, now)? != number {
            return Err(Fault::no_consent());
        }
        Ok(())
    }

    pub(crate) async fn analysis(&self, ctx: &mut Context, party: &str) -> Result<Analysis, Fault> {
        let owned = party.to_owned();
        let row = ctx
            .read_boxed(|rx| {
                let party = owned.clone();
                Box::pin(async move { Ok::<_, Fault>(rx.optional::<Status>((&party,)).await?) })
            })
            .await?;
        analysis(row)
    }

    /// The check of a change, in its transaction: consent is asked, then the status is held
    /// until the commit, so that an end of the consent waits or has already refused.
    pub(crate) async fn gate_change(
        &self,
        flow: &'static str,
        tx: &mut Tx<'_>,
        party: PartyId,
    ) -> Result<i64, Fault> {
        let standing = self.standing(flow, party).await;
        let id = party.to_string();
        let found = analysis(tx.optional::<Status>((&id,)).await?)?;
        let number = require(&found, standing)?;
        hold(tx, &id, number).await?;
        Ok(number)
    }
}

/// Holds the status until the end of the transaction, or refuses where the consent of this
/// number has ended meanwhile.
/// Whether the history is read to its end: only then is a sum whole.
pub(crate) async fn whole_history(tx: &mut Tx<'_>, party: &str) -> Result<bool, Fault> {
    let found = analysis(tx.optional::<Status>((party,)).await?)?;
    Ok(found.state == InsightState::Ready)
}

pub(crate) async fn hold(tx: &mut Tx<'_>, party: &str, number: i64) -> Result<(), Fault> {
    match tx.optional::<Hold>((party, number)).await? {
        Some((true,)) => Ok(()),
        _ => Err(Fault::no_consent()),
    }
}
