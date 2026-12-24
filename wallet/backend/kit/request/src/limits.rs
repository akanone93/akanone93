// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Requests are counted per address, phone, person and institution (`SCR-056`), and the
//! expensive kinds per person (`SCR-142`). Above a setting of the security baseline §11 the
//! answer is `WLT-0009` with a retry time. Without the shared count each instance counts its
//! share and goes on refusing.

use std::num::NonZeroU32;
use std::sync::Arc;
use std::time::Duration;

use kit_errors::GeneralError;
use kit_ids::Instant;

use crate::count::{Counter, SharedCount, Window};

const MINUTE: Duration = Duration::from_secs(60);
const SECOND: Duration = Duration::from_secs(1);
/// The most keys that an instance keeps counts for.
const KEYS: usize = 200_000;

/// The settings `api.ratePer…`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RequestLimits {
    /// `api.ratePerPerson`, per minute.
    pub per_person: u32,
    /// `api.ratePerDevice`, per minute.
    pub per_device: u32,
    /// `api.ratePerDevice` before sign-in, per minute.
    pub before_sign_in: u32,
    /// `api.ratePerAddress`, per minute.
    pub per_address: u32,
    /// `api.ratePerInstitution`, per second.
    pub per_institution: u32,
}

impl Default for RequestLimits {
    fn default() -> Self {
        Self {
            per_person: 120,
            per_device: 120,
            before_sign_in: 20,
            per_address: 3000,
            per_institution: 12_000,
        }
    }
}

impl RequestLimits {
    /// Whether every value lies in the bounds of its setting.
    #[must_use]
    pub fn within_bounds(&self) -> bool {
        (30..=600).contains(&self.per_person)
            && (10..=600).contains(&self.per_device)
            && (10..=600).contains(&self.before_sign_in)
            && (100..=100_000).contains(&self.per_address)
            && (100..=50_000).contains(&self.per_institution)
    }
}

/// Who asks, by what the receiving part has checked itself. Never logged.
#[derive(Clone, Copy)]
pub struct Asker<'a> {
    /// The address of the network.
    pub address: &'a str,
    /// The phone or browser.
    pub device: Option<&'a str>,
    /// The signed-in person.
    pub person: Option<&'a str>,
    /// The institution, that is the cell.
    pub institution: &'a str,
}

/// The expensive kinds of work, `api.expensiveLimits`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Expensive {
    /// 10 in 10 minutes.
    PinCheck,
    /// 30 in a minute.
    Search,
    /// 20 in an hour.
    Document,
}

impl Expensive {
    const fn standard(self) -> Window {
        let (limit, seconds) = match self {
            Self::PinCheck => (10, 600),
            Self::Search => (30, 60),
            Self::Document => (20, 3600),
        };
        Window {
            limit,
            span: Duration::from_secs(seconds),
        }
    }
}

/// The counters of one program.
pub struct Floods {
    limits: RequestLimits,
    /// `api.expensiveLimits` as percent of the default.
    scale: u32,
    instances: NonZeroU32,
    shared: Option<Arc<dyn SharedCount>>,
    local: Counter<String>,
}

impl Floods {
    /// Counters for a part with `instances` instances; nothing for a setting out of bounds.
    #[must_use]
    pub fn new(
        limits: RequestLimits,
        scale: u32,
        instances: NonZeroU32,
        shared: Option<Arc<dyn SharedCount>>,
    ) -> Option<Self> {
        let fits = limits.within_bounds() && (50..=500).contains(&scale);
        fits.then(|| Self {
            limits,
            scale,
            instances,
            shared,
            local: Counter::new(KEYS),
        })
    }

    fn count(&self, key: &str, window: Window, now: Instant) -> Result<(), GeneralError> {
        let refused = |after| GeneralError::TooManyRequests { after };
        let shared = self.shared.as_ref();
        match shared.and_then(|shared| shared.add(key, window.span, 1, now)) {
            Some(total) if total <= u64::from(window.limit) => Ok(()),
            Some(_) => Err(refused(window.span)),
            None => {
                let share = window.limit.checked_div(self.instances.get()).unwrap_or(0);
                let own = Window {
                    limit: share.max(1),
                    ..window
                };
                self.local
                    .take(&key.to_owned(), own, 1, now)
                    .map_err(refused)
            }
        }
    }

    /// Counts one request: the address first, the institution last, so that a flood from one
    /// place is refused before it uses up what all share.
    ///
    /// # Errors
    /// `WLT-0009` with the time to wait.
    pub fn admit(&self, asker: &Asker<'_>, now: Instant) -> Result<(), GeneralError> {
        let limits = self.limits;
        let minute = |limit| Window {
            limit,
            span: MINUTE,
        };
        let address = format!("a {}", asker.address);
        self.count(&address, minute(limits.per_address), now)?;
        if let Some(device) = asker.device {
            let limit = match asker.person {
                Some(_) => limits.per_device,
                None => limits.before_sign_in,
            };
            self.count(&format!("d {device}"), minute(limit), now)?;
        }
        if let Some(person) = asker.person {
            self.count(&format!("p {person}"), minute(limits.per_person), now)?;
        }
        let all = Window {
            limit: limits.per_institution,
            span: SECOND,
        };
        self.count(&format!("i {}", asker.institution), all, now)
    }

    /// Counts one piece of expensive work of a person, or of a phone before sign-in.
    ///
    /// # Errors
    /// `WLT-0009` with the time to wait.
    pub fn expensive(&self, kind: Expensive, who: &str, now: Instant) -> Result<(), GeneralError> {
        let standard = kind.standard();
        let scaled = standard.limit.saturating_mul(self.scale);
        let window = Window {
            limit: scaled.checked_div(100).unwrap_or(0),
            ..standard
        };
        self.count(&format!("x{kind:?} {who}"), window, now)
    }
}
