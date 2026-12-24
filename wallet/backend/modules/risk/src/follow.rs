// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! What a decided case brings with it, in the transaction of the decision (§4.6).

use kit_db::{At, RowId, Tx};
use kit_ids::CaseId;

use crate::cases::{Case, Derived};
use crate::fault::Fault;
use crate::once::uuid;
use crate::queries::{AddListEntry, RestrictLater, SetListState};
use crate::{RiskModule, report};

impl RiskModule {
    /// Report, list entries, restriction and a new rating, as the decision says.
    pub(crate) async fn follow(
        &self,
        tx: &mut Tx<'_>,
        case: &Case,
        by: &str,
        measures: &[String],
    ) -> Result<(), Fault> {
        let settings = self.ports.settings();
        let suspicion = case.kind == "aml" && case.result.as_deref() == Some("suspicion");
        let matched = case.kind == "screening" && case.result.as_deref() == Some("match");
        if suspicion || matched {
            report::prepare(tx, case, settings.cases.report).await?;
        }
        let party = case.party.as_deref().filter(|p| p.starts_with("pty_"));
        let restrict = measures.iter().any(|m| m == "restrict_party")
            || (suspicion && case.way.as_deref() == Some("restrict_party"));
        let Some(party) = party else {
            return Ok(());
        };
        if restrict {
            tx.run::<RestrictLater>((party,)).await?;
        }
        let [block, _, watch] = settings.list_life_seconds;
        for (measure, list, life) in [
            ("block_entry", "block", block),
            ("watch_entry", "watch", watch),
        ] {
            if !measures.iter().any(|m| m == measure) {
                continue;
            }
            let owner = case.proposed_by.as_deref().ok_or(Fault::Damaged)?;
            let id = CaseId::derived(measure, &uuid(case.id))?;
            let id = RowId::new(id.to_bytes());
            let life = i64::try_from(life).unwrap_or(0).saturating_mul(1_000);
            let end = self.clock.now().unix_millis().saturating_add(life);
            let end = kit_ids::Instant::from_unix_millis(end).map_err(|_| Fault::Damaged)?;
            let params = (
                id,
                list,
                "party",
                party,
                &[][..],
                None,
                None,
                "provisional",
                "case",
                None,
                owner,
                i64::from(settings.block_confirm_seconds),
                None,
                At(end),
            );
            tx.run::<AddListEntry>(params).await?;
            tx.run::<SetListState>((id, "active", Some(by))).await?;
        }
        Self::queue_rating(tx, party).await
    }
}
