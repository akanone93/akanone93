// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Which contacts of a phone are customers (PTY-080 to PTY-083).

use std::collections::BTreeMap;

use kit_contract::Principal;
use kit_db::{Cause, Context, RowId, Tx};
use kit_flow::{Boundary, Moment};
use kit_ids::PartyId;

use crate::keys::KeyKind;
use crate::module::{party_of, row};
use crate::queries::{Consented, CountMatches, LogReading, MatchPhones, MatchingConsent};
use crate::reading::{mask, personal};
use crate::register::clear;
use crate::seal::unseal;
use crate::{
    Fault, MatchContactsRequest, MatchContactsResponse, Parties, PartyContactMatch, PartyError,
};

impl Parties {
    /// Keeps what `consent` says about `contacts_matching` of a person.
    ///
    /// # Errors
    /// A fault of the database.
    pub async fn note_matching_consent(
        &self,
        tx: &mut Tx<'_>,
        party: PartyId,
        in_force: bool,
    ) -> Result<(), Fault> {
        tx.optional::<MatchingConsent>((row(party), in_force))
            .await?;
        Ok(())
    }

    /// Which of the numbers belong to persons who let themselves be found.
    ///
    /// # Errors
    /// `WLT-1316` without consent, `WLT-1317` above the limits.
    pub(crate) async fn match_contacts_in(
        &self,
        ctx: &mut Context,
        caller: &Principal,
        request: &MatchContactsRequest,
    ) -> Result<MatchContactsResponse, Fault> {
        let party = caller
            .party()
            .ok_or(PartyError::ContactMatchingNotAllowed)?;
        if request.numbers.len() > usize::from(self.settings.contact_match_request_max) {
            return Err(PartyError::ContactMatchingLimit.into());
        }
        let mut sent = BTreeMap::new();
        for number in &request.numbers {
            let number = crate::normal::phone(clear(number))?;
            sent.insert(self.sealer.hash(&["phone", number]), number.to_owned());
        }
        if sent.is_empty() {
            return Err(Fault::field("numbers"));
        }
        let hashes: Vec<Vec<u8>> = sent.keys().cloned().collect();
        let today: String = self.clock.now().to_string().chars().take(10).collect();
        let principal = caller.name();
        let boundary = Boundary::new("party.MatchContactsIn", "store", Moment::BeforeChange);
        self.boundaries.step_boundary(boundary);
        ctx.transaction_boxed(Cause::operation("party.MatchContacts"), |tx| {
            let (sent, hashes, today, principal) = (&sent, &hashes, &today, &principal);
            Box::pin(async move {
                let consent = tx.optional::<Consented>((row(party),)).await?;
                if consent != Some((true,)) {
                    return Err(PartyError::ContactMatchingNotAllowed.into());
                }
                let max = i64::from(self.settings.contact_match_daily_max);
                let params = (row(party), &**today, &hashes[..], max);
                let counted = tx.optional::<CountMatches>(params).await?;
                if counted.is_none_or(|(c,)| c != "done") {
                    return Err(PartyError::ContactMatchingLimit.into());
                }
                self.matches(tx, principal, sent, hashes).await
            })
        })
        .await
    }

    async fn matches(
        &self,
        tx: &mut Tx<'_>,
        principal: &str,
        sent: &BTreeMap<Vec<u8>, String>,
        hashes: &[Vec<u8>],
    ) -> Result<MatchContactsResponse, Fault> {
        let found = tx.all::<MatchPhones>((hashes,)).await?;
        let ids: Vec<RowId> = found.iter().map(|f| f.1).collect();
        let fields = ["name_display".to_owned()];
        let params = (
            &ids[..],
            "party.MatchContacts",
            principal,
            None,
            "contacts_matching",
            &fields[..],
        );
        tx.optional::<LogReading>(params).await?;
        let mut matches = Vec::new();
        for (hash, id, name, wrapped) in found {
            let party = party_of(id)?;
            let (Some(number), Some(name), Some(wrapped)) = (sent.get(&hash), name, wrapped) else {
                continue;
            };
            let key = self.sealer.open(party, KeyKind::Contact, &wrapped).await?;
            let name = unseal(&key, party, "name.display", &name)?;
            let shown: Vec<String> = name.split_whitespace().map(mask).collect();
            matches.push(PartyContactMatch {
                number: personal(number.clone()),
                display_name: personal(shown.join(" ")),
            });
        }
        Ok(MatchContactsResponse { matches })
    }
}
