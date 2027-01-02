// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! What every module of this program has around it.

use std::path::PathBuf;
use std::sync::Arc;

use kit_program::alerts::Alerts;
use kit_program::run::StartFault;
use standing::{Chosen, House, Live, Own, Release, Standing};

use crate::net::Net;

/// The other parts, the institution and the alerts of one module.
#[derive(Clone)]
pub(crate) struct Around {
    pub(crate) net: Arc<Net>,
    pub(crate) own: Own,
    pub(crate) standing: Arc<Standing>,
    pub(crate) alerts: Alerts,
    /// Where the text packs of the platform lie, if the installation has any.
    pub(crate) texts: Option<PathBuf>,
    /// The object store, where the module has one.
    pub(crate) stored: Option<Arc<crate::files::Stored>>,
}

impl Around {
    /// The module as the values of its register and the pack make it, always for the release in
    /// force (`CFG-113`).
    pub(crate) fn live<T>(
        &self,
        register: &'static str,
        make: impl Fn(&Self, &Chosen, House) -> Result<T, StartFault> + Send + Sync + 'static,
    ) -> Result<Arc<Live<T>>, StartFault> {
        self.live_alone(register, make).map(Arc::new)
    }

    /// The same for values that one owner holds.
    pub(crate) fn live_alone<T>(
        &self,
        register: &'static str,
        make: impl Fn(&Self, &Chosen, House) -> Result<T, StartFault> + Send + Sync + 'static,
    ) -> Result<Live<T>, StartFault> {
        self.live_released(register, move |around, chosen, release| {
            make(around, chosen, House::of(&around.own, release)?)
        })
    }

    /// The same for what is made of the documents of the release as well.
    pub(crate) fn live_released<T>(
        &self,
        register: &'static str,
        make: impl Fn(&Self, &Chosen, &Release) -> Result<T, StartFault> + Send + Sync + 'static,
    ) -> Result<Live<T>, StartFault> {
        let around = self.clone();
        let make = move |chosen: &Chosen, release: &Release| make(&around, chosen, release);
        let standing = self.standing.clone();
        Live::new(standing, register, self.alerts.clone(), make)
    }
}
