// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The old system and the new one for one customer, as the tests play them.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Mutex;

use kit_ids::PartyId;
use kit_money::{Instant, Money};
use migration::{
    Cohort, Departure, EXPORT_FILES, ExportControl, ExportFile, Figures, Launch, Member, Movement,
    NewSystem, Notice, OldSystem, PortError, Report, Side, Standing, WalletBalance, Work,
};

use crate::world::money;

#[expect(
    clippy::struct_excessive_bools,
    reason = "each side is up or down, accepts or not"
)]
#[derive(Default)]
pub(crate) struct Sides {
    pub(crate) old_down: bool,
    pub(crate) old_stands: Standing,
    pub(crate) new_holds: Vec<Money>,
    pub(crate) held: Vec<Money>,
    /// Whether each system accepts payments of the customer.
    pub(crate) old_accepts: bool,
    pub(crate) new_accepts: bool,
    pub(crate) signed_in: bool,
    pub(crate) movements: Vec<Movement>,
    pub(crate) delivered: Vec<Movement>,
    pub(crate) announced: usize,
    /// Set when both systems accepted at once: it must never happen.
    pub(crate) both: bool,
    /// The figures of `reporting`; `None` while it does not answer.
    pub(crate) figures: Option<Figures>,
    /// Region and group of a party; others are of region `r1` and no group.
    pub(crate) members: BTreeMap<String, (String, Cohort)>,
    pub(crate) invited: Vec<Notice>,
    pub(crate) alerts: Vec<(u8, String)>,
    pub(crate) reports: Vec<Report>,
    pub(crate) leaving: Leaving,
}

/// The parts as a change of mode and leaving see them.
#[derive(Default)]
pub(crate) struct Leaving {
    /// Who holds money still.
    pub(crate) frozen: BTreeSet<String>,
    pub(crate) open_money: bool,
    pub(crate) before: Vec<(String, Vec<Money>)>,
    pub(crate) after: Vec<(String, Vec<Money>)>,
    pub(crate) took_effect: usize,
    /// What the change of the provider answers instead of done.
    pub(crate) effect_fails: Option<PortError>,
    /// A documented file that the owners do not count.
    pub(crate) uncounted: Option<&'static str>,
    /// A file that lacks its last record.
    pub(crate) cut: Option<&'static str>,
    /// A file whose content has other sums than the owner says.
    pub(crate) wrong_sums: Option<&'static str>,
    /// A part that the institution does not take.
    pub(crate) not_taken: Option<&'static str>,
    pub(crate) handed: BTreeMap<String, Vec<u8>>,
    pub(crate) confirmation: Option<String>,
    pub(crate) retention: Option<Instant>,
    pub(crate) moving: bool,
    pub(crate) erased: usize,
}

/// Figures that pass every limit.
pub(crate) fn good() -> Figures {
    Figures {
        money_differences: Some(0),
        high_incidents: Some(0),
        success_ppm: Some(990_000),
        crash_ppm: Some(1_000),
        complaints_ppm: Some(100),
        support_ppm: Some(1_000),
    }
}

pub(crate) struct Systems {
    pub(crate) state: Mutex<Sides>,
}

impl Default for Systems {
    fn default() -> Self {
        let state = Sides {
            old_accepts: true,
            signed_in: true,
            figures: Some(good()),
            ..Sides::default()
        };
        Self {
            state: Mutex::new(state),
        }
    }
}

impl Systems {
    fn with<'a, T: Send + 'a>(
        &self,
        act: impl FnOnce(&mut Sides) -> Result<T, PortError>,
    ) -> Work<'a, T> {
        let mut state = self.state.lock().unwrap();
        let done = act(&mut state);
        state.both |= state.old_accepts && state.new_accepts;
        Box::pin(async move { done })
    }

    fn old<'a, T: Send + 'a>(&self, act: impl FnOnce(&mut Sides) -> T) -> Work<'a, T> {
        self.with(|s| {
            if s.old_down {
                Err(PortError::Unknown)
            } else {
                Ok(act(s))
            }
        })
    }
}

impl OldSystem for Systems {
    fn stop(&self, _: PartyId) -> Work<'_, Standing> {
        self.old(|s| {
            s.old_accepts = false;
            s.old_stands.clone()
        })
    }

    fn release(&self, _: PartyId) -> Work<'_, ()> {
        self.old(|s| s.old_accepts = true)
    }

    fn moved(&self, _: PartyId) -> Work<'_, ()> {
        self.old(|s| s.old_accepts = false)
    }

    fn deliver<'a>(&'a self, _: PartyId, movements: &'a [Movement]) -> Work<'a, ()> {
        self.old(|s| s.delivered = movements.to_vec())
    }
}

impl NewSystem for Systems {
    fn first_sign_in(&self, _: PartyId) -> Work<'_, bool> {
        self.with(|s| Ok(s.signed_in))
    }

    fn balances(&self, _: PartyId) -> Work<'_, Vec<Money>> {
        self.with(|s| Ok(s.new_holds.clone()))
    }

    fn hold_pending<'a>(&'a self, _: PartyId, pending: &'a [Money]) -> Work<'a, ()> {
        self.with(|s| {
            s.held = pending.to_vec();
            Ok(())
        })
    }

    fn release_pending(&self, _: PartyId) -> Work<'_, ()> {
        self.with(|s| {
            s.held.clear();
            Ok(())
        })
    }

    fn accept_payments(&self, _: PartyId, accept: bool) -> Work<'_, ()> {
        self.with(|s| {
            s.new_accepts = accept;
            Ok(())
        })
    }

    fn movements_since(&self, _: PartyId, _: Instant) -> Work<'_, Vec<Movement>> {
        self.with(|s| Ok(s.movements.clone()))
    }

    fn announce_end(&self, _: Instant) -> Work<'_, ()> {
        self.with(|s| {
            s.announced += 1;
            Ok(())
        })
    }
}

impl Launch for Systems {
    fn figures(&self) -> Work<'_, Figures> {
        self.with(|s| s.figures.ok_or(PortError::Unknown))
    }

    fn members<'a>(&'a self, parties: &'a [PartyId]) -> Work<'a, Vec<Member>> {
        self.with(|s| {
            Ok(parties
                .iter()
                .map(|party| {
                    let known = s.members.get(&party.to_string()).cloned();
                    let (region, cohort) = known.unwrap_or(("r1".to_owned(), Cohort::Other));
                    Member {
                        party: *party,
                        region,
                        cohort,
                    }
                })
                .collect())
        })
    }

    fn invite<'a>(&'a self, notices: &'a [Notice]) -> Work<'a, ()> {
        self.with(|s| {
            s.invited.extend_from_slice(notices);
            Ok(())
        })
    }

    fn alert<'a>(&'a self, wave: u8, figure: &'a str) -> Work<'a, ()> {
        self.with(|s| {
            s.alerts.push((wave, figure.to_owned()));
            Ok(())
        })
    }

    fn report<'a>(&'a self, report: &'a Report) -> Work<'a, ()> {
        self.with(|s| {
            s.reports.push(report.clone());
            Ok(())
        })
    }
}

impl Departure for Systems {
    fn freeze<'a>(&'a self, holder: &'a str) -> Work<'a, ()> {
        self.with(|s| {
            s.leaving.frozen.insert(holder.to_owned());
            Ok(())
        })
    }

    fn thaw<'a>(&'a self, holder: &'a str) -> Work<'a, ()> {
        self.with(|s| {
            s.leaving.frozen.remove(holder);
            Ok(())
        })
    }

    fn open_money(&self) -> Work<'_, bool> {
        self.with(|s| Ok(s.leaving.open_money))
    }

    fn balances<'a>(&'a self, side: Side, after: &'a str) -> Work<'a, Vec<WalletBalance>> {
        self.with(|s| {
            assert!(
                !s.leaving.frozen.is_empty(),
                "money stands still while it is read"
            );
            let all = match side {
                Side::Before => &s.leaving.before,
                Side::After => &s.leaving.after,
            };
            Ok(all
                .iter()
                .filter(|w| w.0.as_str() > after)
                .take(2)
                .map(|(wallet, balances)| WalletBalance {
                    wallet: wallet.clone(),
                    balances: balances.clone(),
                })
                .collect())
        })
    }

    fn take_effect(&self) -> Work<'_, ()> {
        self.with(|s| {
            let still = !s.leaving.frozen.is_empty();
            assert!(still, "money stands still while the provider changes");
            if let Some(fault) = s.leaving.effect_fails {
                return Err(fault);
            }
            s.leaving.took_effect += 1;
            Ok(())
        })
    }

    fn export_controls<'a>(&'a self, _: &'a str) -> Work<'a, Vec<ExportControl>> {
        self.with(|s| {
            Ok(EXPORT_FILES
                .iter()
                .filter(|name| s.leaving.uncounted != Some(**name))
                .map(|name| {
                    let sums = vec![money("KWD", 5)];
                    let written = if s.leaving.wrong_sums == Some(*name) {
                        vec![money("KWD", 4)]
                    } else {
                        sums.clone()
                    };
                    ExportControl {
                        name: (*name).to_owned(),
                        records: 2,
                        sums,
                        written,
                    }
                })
                .collect())
        })
    }

    fn export_file<'a>(&'a self, _: &'a str, name: &'a str) -> Work<'a, ExportFile> {
        self.with(|s| {
            let mut content = format!("id,name\n1,{name}\n2,\"two\nlines\"\n");
            if s.leaving.cut == Some(name) {
                content.truncate(content.len() - 9);
            }
            Ok(ExportFile { content })
        })
    }

    fn hand_over<'a>(&'a self, _: &'a str, name: &'a str, part: &'a [u8]) -> Work<'a, ()> {
        self.with(|s| {
            if s.leaving.not_taken == Some(name) {
                return Err(PortError::Unknown);
            }
            s.leaving.handed.insert(name.to_owned(), part.to_vec());
            Ok(())
        })
    }

    fn confirmation<'a>(&'a self, _: &'a str) -> Work<'a, Option<String>> {
        self.with(|s| Ok(s.leaving.confirmation.clone()))
    }

    fn retention_ends(&self) -> Work<'_, Option<Instant>> {
        self.with(|s| Ok(s.leaving.retention))
    }

    fn still_moving(&self, _: Instant) -> Work<'_, bool> {
        self.with(|s| Ok(s.leaving.moving))
    }

    fn erase<'a>(&'a self, _: &'a str) -> Work<'a, u64> {
        self.with(|s| {
            s.leaving.erased += 1;
            Ok(41)
        })
    }
}
