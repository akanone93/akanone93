// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Who calls, for the calls of partner servers and of partner users. The request layer has
//! checked the signature and names the organisation of the key (`MKT-121`); nothing that a
//! request says about its sender is believed.

use kit_contract::{Admitted, Declared};
use kit_db::{Context, Tx};
use kit_ids::{PartnerId, Random};

use crate::module::is_staff;
use crate::queries::{PartnerOfCaller, PartnerOfParty, PartnerOwner};
use crate::{Fault, MarketError, MarketModule};

/// The partner of the calling organisation and whether it may serve.
pub(crate) struct Calling {
    pub(crate) id: String,
    pub(crate) active: bool,
}

impl Calling {
    /// A partner that is not active starts nothing new (`MKT-006`).
    pub(crate) fn serving(self) -> Result<String, Fault> {
        if self.active {
            Ok(self.id)
        } else {
            Err(MarketError::ServiceStopped.into())
        }
    }

    pub(crate) fn id(&self) -> Result<PartnerId, Fault> {
        PartnerId::parse(&self.id).map_err(|_| Fault::Damaged("partner"))
    }
}

/// Lower-case letters chosen evenly.
pub(crate) fn letters(random: &dyn Random, count: usize) -> String {
    let mut text = String::new();
    while text.len() < count {
        let mut byte = [0; 1];
        random.fill(&mut byte);
        let [byte] = byte;
        // The last 22 values would favour the first letters.
        if byte < 234 {
            text.push(char::from(b'a'.saturating_add(byte.rem_euclid(26))));
        }
    }
    text
}

impl MarketModule {
    pub(crate) async fn calling<O: Declared>(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<O>,
    ) -> Result<Calling, Fault> {
        let acting = admitted.principal().acting_for();
        let whom = acting.ok_or(Fault::not_allowed())?.whom().to_string();
        let row = ctx
            .read_boxed(|rx| {
                let whom = &whom;
                Box::pin(async move { rx.optional::<PartnerOfCaller>((whom,)).await })
            })
            .await?;
        let (id, state) = row.ok_or(Fault::not_found())?;
        Ok(Calling {
            id,
            active: state == "active",
        })
    }

    /// The serving partner of the caller, inside the transaction of the change.
    pub(crate) async fn calling_in<O: Declared>(
        &self,
        tx: &mut Tx<'_>,
        admitted: &Admitted<O>,
    ) -> Result<String, Fault> {
        let acting = admitted.principal().acting_for();
        let whom = acting.ok_or(Fault::not_allowed())?.whom().to_string();
        let row = tx.optional::<PartnerOfParty>((&whom,)).await?;
        let (id, state) = row.ok_or(Fault::not_found())?;
        let active = state == "active";
        Calling { id, active }.serving()
    }

    /// Staff read every partner; a user of a partner only the own one, with the right to view.
    pub(crate) async fn may_read<O: Declared>(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<O>,
        partner: &str,
    ) -> Result<(), Fault> {
        let row = ctx
            .read_boxed(|rx| Box::pin(async move { rx.optional::<PartnerOwner>((partner,)).await }))
            .await?;
        if is_staff(admitted) {
            return row.map(|_| ()).ok_or(MarketError::PartnerNotFound.into());
        }
        let (organisation, _) = self.acting(admitted, "company.partner.view").await?;
        match row {
            Some((party, _)) if party == organisation.to_string() => Ok(()),
            _ => Err(Fault::not_found()),
        }
    }
}

impl MarketModule {
    /// A page of rows of a key and a JSON object, under this name.
    pub(crate) fn page<A: kit_contract::Wire>(
        &self,
        name: &str,
        rows: &[(String, String)],
        full: usize,
    ) -> Result<A, Fault> {
        let next = rows.last().filter(|_| rows.len() == full);
        let items: Vec<&str> = rows.iter().map(|row| row.1.as_str()).collect();
        let next = next.map_or_else(String::new, |row| {
            format!(
                ",\"nextPageToken\":{}",
                serde_json::Value::from(row.0.as_str())
            )
        });
        let text = format!(
            "{{\"{name}\":[{}],\"asOf\":\"{}\"{next}}}",
            items.join(","),
            self.clock.now()
        );
        crate::module::read_answer(&text)
    }
}
