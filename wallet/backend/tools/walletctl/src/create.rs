// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! `cell create`: an empty cell from the signed release. Each step finds what the step before
//! a stop has done and continues there; the release in force is the last step, and a cell that
//! has it is refused (CFG-091).

use std::time::Duration;

use kit_db::{Context, Database, Digest, KIT_MIGRATIONS, Limits, Migration, NoTls, Program};
use kit_ids::{Random as _, SystemRandom};
use kit_program::part::context_for;

use crate::Fault;
use crate::plan::{New, Plan};
use crate::set::Release;
use crate::{keys, server, set};

/// What was made.
#[derive(Clone, Copy, Debug)]
pub struct Made {
    /// How many migrations this call has applied.
    pub migrations: usize,
}

/// Every migration of every module in the order of its number.
pub(crate) fn migrations() -> Vec<Migration> {
    let kit = [
        kit_request::PASS_MIGRATION,
        kit_record::RECORD_MIGRATION,
        kit_request::COPIES_MIGRATION,
        kit_program::applied::APPLIED_MIGRATION,
    ];
    let modules = [
        accounts::MIGRATIONS,
        agents::MIGRATIONS,
        business::MIGRATIONS,
        cards::MIGRATIONS,
        configuration::MIGRATIONS,
        connectors::MIGRATIONS,
        consent::MIGRATIONS,
        identity::MIGRATIONS,
        insights::MIGRATIONS,
        ledger::MIGRATIONS,
        lending::MIGRATIONS,
        marketplace::MIGRATIONS,
        merchants::MIGRATIONS,
        messages::MIGRATIONS,
        migration::MIGRATIONS,
        movement::MIGRATIONS,
        onboarding::MIGRATIONS,
        operations::MIGRATIONS,
        parties::MIGRATIONS,
        payments::MIGRATIONS,
        pricing_limits::MIGRATIONS,
        reach::MIGRATIONS,
        reporting::MIGRATIONS,
        risk::MIGRATIONS,
        savings::MIGRATIONS,
        settlement::MIGRATIONS,
        staff::MIGRATIONS,
        support::MIGRATIONS,
        transfers::MIGRATIONS,
        trust::MIGRATIONS,
        wallets::MIGRATIONS,
    ];
    let all = kit.into_iter().chain(modules.concat());
    let mut all: Vec<_> = KIT_MIGRATIONS.iter().copied().chain(all).collect();
    all.sort_by_key(kit_db::Migration::number);
    all
}

/// A database for one procedure, as this role.
pub(crate) fn opened(plan: &Plan, user: &str, longest: Duration) -> Result<Database, Fault> {
    let mut instance = [0; 8];
    SystemRandom.fill(&mut instance);
    let program = Program {
        instance: format!("walletctl-{}", u64::from_be_bytes(instance)),
        build: Digest::new([0; 32]),
    };
    let limits = Limits {
        connections: 1,
        statement: longest,
        lock_wait: Duration::from_secs(10),
    };
    let config = server::config(plan, user, &plan.database);
    Ok(Database::open(config, NoTls, program, limits)?)
}

pub(crate) fn working(database: &Database, longest: Duration) -> Result<Context, Fault> {
    let context = context_for(database, &SystemRandom, "release-line", longest);
    context.ok_or(Fault::Server("no context"))
}

/// The time of one step of the set-up.
const STEP: Duration = Duration::from_secs(600);

/// Builds the cell of the plan, or continues where an earlier call has stopped.
///
/// # Errors
/// The first step that does not hold. Nothing is changed before the whole release is checked.
pub async fn create(plan: &Plan) -> Result<Made, Fault> {
    let new = plan.new.as_ref().ok_or(Fault::Usage)?;
    let release = set::read(new)?;
    server::alone(plan, new, async || build(plan, new, &release).await).await
}

/// Brings the database of a finished cell to the migrations of this program, forward only. Each
/// one holds whole or not at all, and a call after a stop continues. A database whose migrations
/// this program does not know, or knows with other content, is refused without a change.
///
/// # Errors
/// A database without a finished cell, and the first migration that does not hold.
pub async fn migrate(plan: &Plan) -> Result<Made, Fault> {
    if !server::is_finished(plan).await? {
        return Err(Fault::Server("it holds no finished cell"));
    }
    let owner = opened(plan, "wallet_owner", STEP)?;
    let migrations = working(&owner, STEP)?.migrate(&migrations()).await?;
    Ok(Made { migrations })
}

pub(crate) async fn build(plan: &Plan, new: &New, release: &Release) -> Result<Made, Fault> {
    let migrations = {
        let owner = opened(plan, "wallet_owner", STEP)?;
        working(&owner, STEP)?.migrate(&migrations()).await?
    };
    server::name_cell(plan, new).await?;
    let trust = release.files.iter().find(|(name, _)| *name == "trust");
    let trust = trust.ok_or(Fault::Keys("the staff key list"))?;
    keys::make(&plan.keys, &trust.1)?;
    let staff = opened(plan, "staff", STEP)?;
    let mut context = working(&staff, STEP)?;
    let exists = |_| Fault::Exists;
    let set_up = release.module.set_up(&mut context, &new.setup).await;
    set_up.map_err(exists)?;
    let begun = release.module.begin(&mut context, &release.first).await;
    begun.map_err(exists)?;
    Ok(Made { migrations })
}
