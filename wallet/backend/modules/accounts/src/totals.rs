// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Totals per currency and the estimate in the main currency.

use std::collections::BTreeMap;

use kit_ids::Instant;
use kit_money::Money;

use crate::fault::Fault;
use crate::sources::within;
use crate::view::{age, balance_kind, span};
use crate::{Account, AccountEstimate, AccountModule, AccountRight};

impl AccountModule {
    /// An estimate in the main currency, only where every total and every rate is there.
    pub(crate) async fn estimate(&self, totals: &[Option<Money>]) -> Option<AccountEstimate> {
        let settings = self.sources.settings().bounded();
        let main = settings.main_currency;
        if totals.len() < 2 {
            return None;
        }
        let now = self.clock.now();
        let mut total = Money::new(main, 0);
        let mut rates = Vec::new();
        let mut oldest = now;
        for part in totals {
            let part = (*part)?;
            if part.currency() == main {
                total = total.checked_add(part).ok()?;
                continue;
            }
            let asked = within(
                settings.source_wait,
                self.sources.rate(part.currency(), main),
            );
            let (rate, at) = asked.await.ok()??;
            if age(now, at) > span(settings.rate_max_age) || rate.quote() != main {
                return None;
            }
            total = total.checked_add(rate.convert(part, now).ok()?).ok()?;
            oldest = oldest.min(at);
            rates.push(rate);
        }
        Some(AccountEstimate {
            total,
            rates,
            as_of: oldest,
        })
    }
}

/// Whether an account counts for the totals.
fn counted(account: &Account) -> bool {
    let owns = matches!(
        account.right,
        AccountRight::Owner | AccountRight::JointHolder
    );
    !account.hidden && owns && balance_kind(account.kind)
}

pub(crate) fn oldest(accounts: &[Account], now: Instant) -> Instant {
    let readings = accounts.iter().filter(|account| counted(account));
    let times = readings.filter_map(|account| account.reading.as_ref()?.as_of);
    times.fold(now, Instant::min)
}

/// Per currency over what the principal owns or holds jointly; nothing for a currency of which
/// one balance is unknown, so that no total leaves it out silently.
pub(crate) fn totals(accounts: &[Account]) -> Result<Vec<Option<Money>>, Fault> {
    let mut totals: BTreeMap<String, Option<Money>> = BTreeMap::new();
    for account in accounts {
        if !counted(account) {
            continue;
        }
        let value = account.reading.as_ref().and_then(|r| r.available);
        let total = totals
            .entry(account.currency.code().to_owned())
            .or_insert_with(|| Some(Money::new(account.currency, 0)));
        *total = match (*total, value) {
            (Some(sum), Some(value)) => Some(
                sum.checked_add(value)
                    .map_err(|_| Fault::Damaged("total"))?,
            ),
            _ => None,
        };
    }
    Ok(totals.into_values().collect())
}
