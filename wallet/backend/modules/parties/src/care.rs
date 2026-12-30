// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The mark that more care is needed (PTY-109, PTY-110). It says what helps and how the person
//! wishes to be reached, never why. Only the person, support and trust read it.

use kit_contract::{Admitted, Caller, Code, Module, Principal};
use kit_db::{Cause, Context, Tx};
use kit_flow::{Boundary, Moment};
use kit_ids::{CalendarDate, PartyId};

use crate::keys::KeyKind;
use crate::module::row;
use crate::queries::{DropCare, EndCare, ReadCare, SetCare};
use crate::reading::{code, manages, personal};
use crate::register::clear;
use crate::seal::{seal, unseal};
use crate::{
    EndCareRequest, EndCareResponse, Fault, GetCareRequest, GetCareResponse, Parties, PartyCare,
    PartyError, SetCareRequest, SetCareResponse, op,
};

/// The purpose for which support and trust read the mark.
const PURPOSE: &str = "more_care";
/// Where the mark stands, for the seal.
const PLACE: &str = "care.mark";

/// Whether staff call; a customer calls only for a party that it manages.
fn by_staff(caller: &Principal, party: PartyId) -> Result<bool, Fault> {
    match caller.caller() {
        Caller::Staff => Ok(true),
        Caller::Customer if manages(caller, &party.to_string()) => Ok(false),
        Caller::Customer => Err(PartyError::PartyNotFound.into()),
        _ => Err(PartyError::CallerNotAllowed.into()),
    }
}

fn listed(list: &[Code], given: &Code, field: &'static str) -> Result<(), Fault> {
    if list.contains(given) {
        Ok(())
    } else {
        Err(Fault::field(field))
    }
}

impl Parties {
    /// The last day of the mark: not before today and not beyond the longest time.
    fn care_ends(&self, given: &str) -> Result<CalendarDate, Fault> {
        let wrong = || Fault::field("ends_on");
        let ends = CalendarDate::parse(given).map_err(|_| wrong())?;
        let day = i64::from(self.settings.care_max_days).saturating_mul(86_400_000);
        let last = self.clock.now().unix_millis().saturating_add(day);
        let last = kit_ids::Instant::from_unix_millis(last).map_err(|_| wrong())?;
        let last: String = last.to_string().chars().take(10).collect();
        // Days of the calendar are written alike, so their order is that of their texts.
        if ends.to_string() < self.today() || ends.to_string() > last {
            return Err(wrong());
        }
        Ok(ends)
    }

    /// States that more care is needed; the newest statement holds.
    ///
    /// # Errors
    /// `WLT-1301` for a code outside the lists of the institution or a wrong end, `WLT-1319` for
    /// staff without the consent of the person.
    pub(crate) async fn set_care_in(
        &self,
        tx: &mut Tx<'_>,
        admitted: &Admitted<op::SetCare>,
        request: &SetCareRequest,
    ) -> Result<SetCareResponse, Fault> {
        let party = self.survivor(tx, request.party_id).await?;
        let staff = by_staff(admitted.principal(), party)?;
        listed(&self.settings.care_needs, &request.need, "need")?;
        listed(&self.settings.care_contacts, &request.contact, "contact")?;
        let ends = self.care_ends(clear(&request.ends_on))?.to_string();
        let evidence: Vec<&str> = request.evidence.iter().map(clear).collect();
        let given = evidence.iter().any(|e| !e.trim().is_empty());
        if staff && !given {
            return Err(PartyError::ProofMissing.into());
        }
        if !staff && given {
            return Err(Fault::field("evidence"));
        }
        let key = self.locked_key(tx, party, KeyKind::Contact).await?;
        let mark = format!("{}\n{}", request.need.as_str(), request.contact.as_str());
        let sealed = seal(&key, party, PLACE, &mark)?;
        let evidence = staff.then(|| seal(&key, party, "care.evidence", &evidence.join("\n")));
        let evidence = evidence.transpose()?;
        let params = (
            row(party),
            &sealed[..],
            staff,
            evidence.as_deref(),
            &*ends,
            &*self.today(),
        );
        let set = tx.optional::<SetCare>(params).await?;
        if !set.is_some_and(|s| s.0) {
            return Err(PartyError::StateNotAllowed.into());
        }
        let care = PartyCare {
            need: request.need.clone(),
            contact: request.contact.clone(),
            ends_on: personal(ends),
            by_staff: staff,
        };
        Ok(SetCareResponse { care })
    }

    /// Removes the mark, at any time and as often as asked.
    ///
    /// # Errors
    /// `WLT-1300` for the party of somebody else.
    pub(crate) async fn end_care_in(
        &self,
        tx: &mut Tx<'_>,
        admitted: &Admitted<op::EndCare>,
        request: &EndCareRequest,
    ) -> Result<EndCareResponse, Fault> {
        let party = self.survivor(tx, request.party_id).await?;
        by_staff(admitted.principal(), party)?;
        tx.optional::<EndCare>((row(party),)).await?;
        Ok(EndCareResponse { party_id: party })
    }

    /// The mark in force, for the person or for a module that may know it.
    ///
    /// # Errors
    /// `WLT-1312` for another module or purpose, which raises an alert as well.
    pub(crate) async fn get_care_in(
        &self,
        ctx: &mut Context,
        caller: &Principal,
        request: &GetCareRequest,
    ) -> Result<GetCareResponse, Fault> {
        let answer = self.care_for(ctx, caller, request).await;
        self.watched(ctx, caller, "party.GetCare", answer).await
    }

    async fn care_for(
        &self,
        ctx: &mut Context,
        caller: &Principal,
        request: &GetCareRequest,
    ) -> Result<GetCareResponse, Fault> {
        let module = caller.calling_module();
        let purpose = request.purpose.as_ref().map(Code::as_str);
        let person = caller.caller() == Caller::Customer;
        if !person {
            let known = matches!(module, Some(Module::Support | Module::Trust));
            if !known || purpose != Some(PURPOSE) {
                return Err(PartyError::FieldNotPermitted.into());
            }
        }
        let (principal, today) = (caller.name(), self.today());
        self.boundaries.step_boundary(Boundary::new(
            "party.care",
            "care_for 1",
            Moment::BeforeChange,
        ));
        ctx.transaction_boxed(Cause::operation("party.GetCare"), |tx| {
            let (principal, today) = (&principal, &today);
            Box::pin(async move {
                let party = self.survivor(tx, request.party_id).await?;
                if person {
                    by_staff(caller, party)?;
                }
                let Some(r) = tx.optional::<ReadCare>((row(party), &**today)).await? else {
                    return Ok(GetCareResponse { care: None });
                };
                if !person {
                    let read = "party.GetCare";
                    Self::note_reading(tx, row(party), read, principal, PURPOSE).await?;
                }
                let wrapped = r.3.ok_or(PartyError::PrivateValueNotFound)?;
                let key = self.sealer.open(party, KeyKind::Contact, &wrapped).await?;
                let mark = unseal(&key, party, PLACE, &r.0)?;
                let (need, contact) = mark.split_once('\n').ok_or(Fault::Damaged("care"))?;
                let care = PartyCare {
                    need: code(need)?,
                    contact: code(contact)?,
                    ends_on: personal(r.2),
                    by_staff: r.1,
                };
                Ok(GetCareResponse { care: Some(care) })
            })
        })
        .await
    }

    /// Deletes marks whose last day has passed.
    pub(crate) async fn drop_care(&self, tx: &mut Tx<'_>) -> Result<(), Fault> {
        tx.optional::<DropCare>((&*self.today(),)).await?;
        Ok(())
    }
}
