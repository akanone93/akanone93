// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Who leads an incident and whom it must be told (security.md §8.3, `SCR-133`). A receiver is
//! opened once with its deadline and is never taken away again; the leader is alerted at half
//! of each period and then again and again until the notice is recorded.

use core::time::Duration;

use kit_contract::Code;
use kit_db::{At, Tx};
use kit_ids::Instant;
use kit_jobs::Task;

use crate::fault::Fault;
use crate::jobs::alert_person;
use crate::module::ConsentModule;
use crate::queries::{LeadIncident, OpenReceivers, ReceiverTold, TellReceiver};

/// How a notice to one of these is named in `sent`.
pub(crate) const NOTICE: &str = "notice";
/// The pause between two alerts after the end of a period.
const AGAIN: Duration = Duration::from_hours(1);
/// Other institutions and the owner of the platform are told within this time.
const PLATFORM_HOURS: u32 = 1;

/// What an incident concerns, with the receiver that hears of it.
const CONCERNS: [(&str, &str); 6] = [
    ("data", "data_protection_authority"),
    ("persons", "persons_concerned"),
    ("supervisor", "supervisor"),
    ("networks", "networks"),
    ("fraud", "fraud_office"),
    ("platform", "platform_and_institutions"),
];

/// The receivers of what was named; everybody when nothing was, since nobody knows yet.
fn receivers(concerns: &[Code], class: &str, all: bool) -> Result<Vec<&'static str>, Fault> {
    let known = |code: &Code| {
        CONCERNS
            .iter()
            .any(|(concern, _)| *concern == code.as_str())
    };
    if !concerns.iter().all(known) {
        return Err(Fault::invalid("concerns"));
    }
    let named = |concern: &str| {
        (all && concerns.is_empty())
            || concerns.iter().any(|code| code.as_str() == concern)
            || (concern == "supervisor" && class == "I1")
    };
    let of = CONCERNS.iter().filter(|(concern, _)| named(concern));
    Ok(of.map(|(_, receiver)| *receiver).collect())
}

/// One receiver of one incident.
pub(crate) struct Told<'a> {
    pub(crate) id: &'a str,
    pub(crate) receiver: &'a str,
}

impl ConsentModule {
    /// Names the leader and opens the receivers that are not open yet. `all` is for a new
    /// incident: without a word about whom it concerns, it concerns everybody.
    pub(crate) async fn inform(
        &self,
        tx: &mut Tx<'_>,
        (id, found): (&str, Instant),
        (class, leader): (&str, Option<&str>),
        (concerns, all): (&[Code], bool),
    ) -> Result<(), Fault> {
        if let Some(leader) = leader {
            tx.run::<LeadIncident>((id, leader)).await?;
        }
        let settings = self.ports.settings();
        let authority = settings.incident_notice_period.as_secs() / 3_600;
        let hours = |receiver: &str| match receiver {
            "data_protection_authority" | "persons_concerned" => u32::try_from(authority).ok(),
            "supervisor" => settings.supervisor_hours,
            "fraud_office" => settings.fraud_report_hours,
            "platform_and_institutions" => Some(PLATFORM_HOURS),
            _ => None,
        };
        let names = receivers(concerns, class, all)?;
        let due: Vec<i32> = names
            .iter()
            .map(|name| hours(name).and_then(|n| i32::try_from(n).ok()).unwrap_or(0))
            .collect();
        let names: Vec<String> = names.into_iter().map(ToOwned::to_owned).collect();
        for (receiver, due) in tx.all::<OpenReceivers>((id, &names, &due)).await? {
            let what = format!("receiver:{receiver}");
            self.watch(tx, id, &what, found, due).await?;
        }
        Ok(())
    }

    /// Records that a receiver was told; the first record stays.
    pub(crate) async fn told(
        &self,
        tx: &mut Tx<'_>,
        told: &Told<'_>,
        at: Instant,
        receipt: &[u8],
    ) -> Result<(), Fault> {
        let key = (told.id, told.receiver);
        if tx.optional::<ReceiverTold>(key).await?.is_none() {
            return Err(Fault::invalid("sent"));
        }
        tx.run::<TellReceiver>((told.id, told.receiver, At(at), receipt))
            .await?;
        Ok(())
    }

    /// Alerts the leader while a receiver was not told, and looks again later once the period
    /// is over.
    pub(crate) async fn receiver_due(
        &self,
        tx: &mut Tx<'_>,
        told: &Told<'_>,
        point: &str,
        task: &Task,
    ) -> Result<(), Fault> {
        let found = tx
            .optional::<ReceiverTold>((told.id, told.receiver))
            .await?;
        let (done, _, leader) = found.ok_or(Fault::Damaged("incident"))?;
        if done {
            return Ok(());
        }
        let leader = leader.as_deref().unwrap_or("nobody");
        let (key, content) = (task.key(), format!("{} {leader}", task.key()));
        if point == "half" {
            return alert_person(tx, "incident_half", key, &content).await;
        }
        alert_person(tx, "incident_due", key, &content).await?;
        let next = point.parse::<u32>().unwrap_or(0).saturating_add(1);
        let key = format!("{}:receiver:{}:{next}", told.id, told.receiver);
        let content = format!("{} receiver:{} {next}", told.id, told.receiver);
        let at = At(self.clock.now()).later(AGAIN);
        self.watch_notice(tx, key, &content, at).await
    }
}
