// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The events of onboarding (§7), written in the transaction of their change. None holds
//! personal data.

use kit_db::Tx;

use crate::OnboardingEvent;
use crate::app::{App, code};
use crate::closing::Closure;
use crate::fault::Fault;
use crate::{
    OnboardingChannel, OnboardingClosed, OnboardingClosureCancelled, OnboardingClosureRequested,
    OnboardingCompleted, OnboardingExpired, OnboardingLevelReached, OnboardingRefused,
    OnboardingReviewNeeded, OnboardingStarted, OnboardingStepCompleted,
};

kit_events::published!(OnboardingEvent: source = "onboarding", module = crate::Storage, subscribers = [
    "risk" => ["onboarding.levelReached.v1"],
    "agents" => ["onboarding.completed.v1", "onboarding.refused.v1", "onboarding.expired.v1"],
    "merchants" => ["onboarding.completed.v1", "onboarding.refused.v1", "onboarding.expired.v1"],
    "business" => ["onboarding.completed.v1"],
    "messages" => [
        "onboarding.completed.v1",
        "onboarding.reviewNeeded.v1",
        "onboarding.refused.v1",
        "onboarding.expired.v1",
        "onboarding.closureRequested.v1",
        "onboarding.closureCancelled.v1",
        "onboarding.closed.v1",
    ],
]);

async fn write(tx: &mut Tx<'_>, app: &App, event: OnboardingEvent) -> Result<(), Fault> {
    kit_events::write(tx, app.id, &event).await?;
    Ok(())
}

pub(crate) async fn started(tx: &mut Tx<'_>, app: &App) -> Result<(), Fault> {
    let event = OnboardingStarted {
        application_id: app.id,
        kind: app.kind,
        target_level: code(&app.level)?,
        channel: OnboardingChannel::of(&app.channel).ok_or(Fault::Damaged("channel"))?,
    };
    write(tx, app, OnboardingEvent::Started(event)).await
}

/// `millis` is the time since the step before was done, or since the start.
pub(crate) async fn step_completed(
    tx: &mut Tx<'_>,
    app: &App,
    step: &str,
    millis: i64,
) -> Result<(), Fault> {
    let seconds = millis.max(0).checked_div(1000).unwrap_or_default();
    let duration = kit_contract::Duration::parse(&format!("{seconds} s"))
        .map_err(|_| Fault::Damaged("duration"))?;
    let event = OnboardingStepCompleted {
        application_id: app.id,
        step_code: code(step)?,
        duration,
    };
    write(tx, app, OnboardingEvent::StepCompleted(event)).await
}

pub(crate) async fn review_needed(tx: &mut Tx<'_>, app: &App) -> Result<(), Fault> {
    let event = OnboardingReviewNeeded {
        application_id: app.id,
        party_id: app.party,
        reason_code: code(app.reason.as_deref().unwrap_or("unclear"))?,
    };
    write(tx, app, OnboardingEvent::ReviewNeeded(event)).await
}

pub(crate) async fn refused(tx: &mut Tx<'_>, app: &App) -> Result<(), Fault> {
    let event = OnboardingRefused {
        application_id: app.id,
        party_id: app.party,
        reason_code: code(app.reason.as_deref().unwrap_or("refused"))?,
    };
    write(tx, app, OnboardingEvent::Refused(event)).await
}

pub(crate) async fn expired(tx: &mut Tx<'_>, app: &App, last: Option<&str>) -> Result<(), Fault> {
    let event = OnboardingExpired {
        application_id: app.id,
        party_id: app.party,
        last_step_code: last.map(code).transpose()?,
    };
    write(tx, app, OnboardingEvent::Expired(event)).await
}

/// `onboarding.completed` and `onboarding.levelReached` of a finished activation.
pub(crate) async fn completed(
    tx: &mut Tx<'_>,
    app: &App,
    before: &str,
    raised: bool,
) -> Result<(), Fault> {
    let party = app.party.ok_or(Fault::Damaged("party"))?;
    let event = OnboardingCompleted {
        application_id: app.id,
        party_id: party,
        kind: app.kind,
        level: code(&app.level)?,
    };
    write(tx, app, OnboardingEvent::Completed(event)).await?;
    if !raised {
        return Ok(());
    }
    let event = OnboardingLevelReached {
        party_id: party,
        old_level: code(before)?,
        new_level: code(&app.level)?,
    };
    write(tx, app, OnboardingEvent::LevelReached(event)).await
}

pub(crate) async fn closure_requested(tx: &mut Tx<'_>, closure: &Closure) -> Result<(), Fault> {
    let event = OnboardingClosureRequested {
        party_id: closure.party,
        closure_id: closure.id,
        initiator: closure.initiator,
        reason_class: closure.reason.as_deref().map(code).transpose()?,
    };
    let event = OnboardingEvent::ClosureRequested(event);
    kit_events::write(tx, closure.id, &event).await?;
    Ok(())
}

pub(crate) async fn closed(tx: &mut Tx<'_>, closure: &Closure) -> Result<(), Fault> {
    let event = OnboardingClosed {
        party_id: closure.party,
        closure_id: closure.id,
        initiator: closure.initiator,
        reason_class: closure.reason.as_deref().map(code).transpose()?,
    };
    kit_events::write(tx, closure.id, &OnboardingEvent::Closed(event)).await?;
    Ok(())
}

pub(crate) async fn closure_cancelled(tx: &mut Tx<'_>, closure: &Closure) -> Result<(), Fault> {
    let event = OnboardingClosureCancelled {
        party_id: closure.party,
        closure_id: closure.id,
    };
    let event = OnboardingEvent::ClosureCancelled(event);
    kit_events::write(tx, closure.id, &event).await?;
    Ok(())
}
