// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The register of processing (CNS-070) and where data may go (CNS-072).

use std::collections::BTreeSet;

use kit_contract::{Admitted, Country, Module};
use kit_db::Context;

use crate::fault::{Fault, read};
use crate::hold::staff;
use crate::module::ConsentModule;
use crate::queries::RetentionDays;
use crate::reads::{page, token};
use crate::{ConsentError, GetRegisterRequest, GetRegisterResponse, op};

/// Made by `build.rs` from the definitions and `register.tsv`.
const FIELDS: &str = include_str!(concat!(env!("OUT_DIR"), "/register.tsv"));

/// The modules that the register of processing names as holding personal data, each once and in
/// order. Each of them owes a part of a copy (`CNS-045`, `CNS-046`).
#[must_use]
pub fn holders_of_data() -> Vec<String> {
    let named = FIELDS
        .lines()
        .filter_map(|line| line.split(['\t', '.']).next());
    let modules = named.filter(|n| Module::ALL.iter().any(|m| m.name() == *n));
    let found: BTreeSet<&str> = modules.collect();
    found.into_iter().map(str::to_owned).collect()
}

/// One processing of data by a partner or connector.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Processing {
    /// The partner or connector.
    pub source: String,
    /// The retention category of the data.
    pub category: String,
    /// Why it is processed.
    pub purpose: String,
    /// `contract`, `law`, `consent` or `legitimate_interest`.
    pub legal_basis: String,
    /// Who receives it.
    pub receivers: Vec<String>,
    /// Where it is processed, as two letters each.
    pub locations: Vec<String>,
}

impl ConsentModule {
    /// CNS-072: whether a connector with these declared receiver places may be activated. An
    /// unknown list, on either side, is no.
    ///
    /// # Errors
    ///
    /// `WLT-1507` if a place is not allowed or nothing is declared or allowed.
    pub fn allows_locations(&self, declared: &[Country]) -> Result<(), ConsentError> {
        let allowed = self.ports.data_locations();
        let inside = |c: &Country| allowed.iter().any(|a| a == c.as_str());
        let fits = !declared.is_empty() && declared.iter().all(inside);
        fits.then_some(()).ok_or(ConsentError::LocationNotAllowed)
    }

    pub(crate) async fn register(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::GetRegister>,
        request: &GetRegisterRequest,
    ) -> Result<GetRegisterResponse, Fault> {
        staff(admitted)?;
        let periods = ctx
            .read_boxed(|rx| {
                Box::pin(async move { Ok::<_, Fault>(rx.all::<RetentionDays>(()).await?) })
            })
            .await?;
        let locations = self.ports.data_locations();
        let own = FIELDS.lines().map(|line| {
            let mut columns = line.split('\t');
            let mut next = || columns.next().unwrap_or_default();
            let (source, category, purpose, basis, to) = (next(), next(), next(), next(), next());
            let receivers = to.split(',').filter(|r| !r.is_empty());
            Processing {
                source: source.to_owned(),
                category: category.to_owned(),
                purpose: purpose.to_owned(),
                legal_basis: basis.to_owned(),
                receivers: receivers.map(str::to_owned).collect(),
                locations: locations.clone(),
            }
        });
        let mut all: Vec<Processing> = own.chain(self.ports.processors()).collect();
        all.sort_by(|a, b| a.source.cmp(&b.source));
        let after = request.page_token.as_ref().map(|t| t.as_str().to_owned());
        let (size, _) = page(request.page_size);
        let mut rest = all
            .into_iter()
            .filter(|e| after.as_ref().is_none_or(|a| &e.source > a));
        let entries: Vec<Processing> = rest.by_ref().take(size).collect();
        let last = entries.last().filter(|_| rest.next().is_some());
        let next_page_token = last.map(|e| token(&e.source)).transpose()?;
        let entries = entries
            .into_iter()
            .map(|e| {
                let period = periods.iter().find(|(c, _)| *c == e.category);
                let mut value = serde_json::json!({"source": e.source, "category": e.category,
                    "purpose": e.purpose, "receivers": e.receivers, "locations": e.locations,
                    "legalBasis":
                        format!("CONSENT_LEGAL_BASIS_{}", e.legal_basis.to_ascii_uppercase())});
                if let (Some((_, days)), Some(object)) = (period, value.as_object_mut()) {
                    object.insert("period".to_owned(), format!("{days} d").into());
                }
                read(&value.to_string())
            })
            .collect::<Result<_, _>>()?;
        Ok(GetRegisterResponse {
            entries,
            next_page_token,
            as_of: self.clock.now(),
        })
    }
}
