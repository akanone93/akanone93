// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! What a module makes of the release in force, made anew when that changes.

use std::sync::{Arc, PoisonError, RwLock};

use kit_program::alerts::Alerts;
use kit_program::run::StartFault;

use crate::chosen::Chosen;
use crate::source::{Release, Standing};

type Make<T> = Box<dyn Fn(&Chosen, &Release) -> Result<T, StartFault> + Send + Sync>;

struct Source<T> {
    standing: Arc<Standing>,
    register: &'static str,
    make: Make<T>,
    alerts: Alerts,
}

/// Something made of the values of a module. Who works with it takes it once with
/// [`Live::now`] and keeps it to the end of the work (`CFG-013`).
pub struct Live<T> {
    /// Nothing: the value that was made first stays.
    from: Option<Source<T>>,
    held: RwLock<(i64, String, Arc<T>)>,
}

impl<T> Live<T> {
    /// Makes it for the release in force.
    ///
    /// # Errors
    /// If the module cannot work with these values.
    pub fn new(
        standing: Arc<Standing>,
        register: &'static str,
        alerts: Alerts,
        make: impl Fn(&Chosen, &Release) -> Result<T, StartFault> + Send + Sync + 'static,
    ) -> Result<Self, StartFault> {
        let release = standing.release();
        let first = make(&Chosen::released(register, &release)?, &release)?;
        let (number, day) = release.mark();
        let held = RwLock::new((number, day.to_owned(), Arc::new(first)));
        let from = Some(Source {
            standing,
            register,
            make: Box::new(make),
            alerts,
        });
        Ok(Self { from, held })
    }

    /// For a program of a test cell that follows no release: always this one.
    #[must_use]
    pub fn fixed(only: T) -> Self {
        Self {
            from: None,
            held: RwLock::new((0, String::new(), Arc::new(only))),
        }
    }

    /// The one for now. Values that the module cannot work with leave the earlier one in
    /// force, and staff is alerted (`CFG-111`).
    #[must_use]
    pub fn now(&self) -> Arc<T> {
        let Some(from) = &self.from else {
            let held = self.held.read().unwrap_or_else(PoisonError::into_inner);
            return held.2.clone();
        };
        let release = from.standing.release();
        let (number, day) = release.mark();
        {
            let held = self.held.read().unwrap_or_else(PoisonError::into_inner);
            if (held.0, held.1.as_str()) == (number, day) {
                return held.2.clone();
            }
        }
        let made = Chosen::released(from.register, &release)
            .map_err(StartFault::from)
            .and_then(|chosen| (from.make)(&chosen, &release));
        let mut held = self.held.write().unwrap_or_else(PoisonError::into_inner);
        // Another call may have been faster with a newer one.
        if number >= held.0 {
            let kept = held.2.clone();
            let next = made.map_or_else(
                |_| {
                    from.alerts.raise("config.unusable");
                    kept
                },
                Arc::new,
            );
            *held = (number, day.to_owned(), next);
        }
        held.2.clone()
    }
}
