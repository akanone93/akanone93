// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The agents who may confirm persons, each entered with two signatures of staff, and the
//! persons who are expected before their first PIN, with the guardian of a child.

use kit_contract::{Admitted, Halt};
use kit_db::{At, Cause, Context, RowId};
use kit_errors::GeneralError;
use kit_flow::{Boundary, Moment};
use kit_ids::{OutletId, PartyId};
use pin::PinApi;

use crate::advance::Keyed;
use crate::decide::two;
use crate::module::{Fault, Outside, SignIn, row, unanswered};
use crate::queries::{
    AddExpected, AddGuardian, EndConfirmer, FindAccess, GuardianOf, SetConfirmerRow, ViewConfirmer,
};
use crate::recovery::UNKNOWN;
use crate::stops::Gives;
use crate::{ExpectPersonRequest, ExpectPersonResponse, IdentityConfirmer, IdentityError};
use crate::{IdentityConfirmerState as Entry, SetConfirmerRequest, SetConfirmerResponse, op};

fn count(number: i64) -> Result<u32, Fault> {
    u32::try_from(number).map_err(|_| Fault::damaged())
}

impl<P: PinApi<Store = kit_contract::NoStore>, O: Outside> SignIn<P, O> {
    /// `identity.SetConfirmer`: enters or ends an agent. An ended entry counts for nothing that
    /// has not completed.
    ///
    /// # Errors
    /// `WLT-0004` for an entry of this outlet that there is not.
    pub async fn set_confirmer(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::SetConfirmer>,
        request: SetConfirmerRequest,
    ) -> Result<SetConfirmerResponse, Halt<IdentityError>> {
        let done = async {
            let staff = two(admitted.principal().evidence().signed())?;
            if request.state == Entry::Active {
                // Ending an entry only takes away, so it asks nothing more.
                self.has_access(ctx, request.party_id).await?;
                let who = (Some(request.party_id), None);
                self.may_give(ctx, who, Gives::Access).await?;
            }
            let confirmer = self.entered(ctx, &request, staff).await?;
            Ok::<_, Fault>(SetConfirmerResponse { confirmer })
        };
        done.await.map_err(|fault| Halt::from(fault.refusal()))
    }

    /// A person without access confirms nobody, and is not entered.
    async fn has_access(&self, ctx: &mut Context, party: PartyId) -> Result<(), Fault> {
        let person = row(party.to_bytes());
        let found = ctx
            .read_boxed(|rx| {
                Box::pin(async move { Ok::<_, Fault>(rx.optional::<FindAccess>((person,)).await?) })
            })
            .await?;
        found.map(drop).ok_or(UNKNOWN)
    }

    async fn entered(
        &self,
        ctx: &mut Context,
        request: &SetConfirmerRequest,
        (first, second): (RowId, RowId),
    ) -> Result<IdentityConfirmer, Fault> {
        let party = row(request.party_id.to_bytes());
        let outlet = row(request.outlet_id.to_bytes());
        let state = request.state;
        self.boundaries.step_boundary(Boundary::new(
            "identity.confirmers",
            "entered 1",
            Moment::BeforeChange,
        ));
        let found = ctx
            .transaction_boxed(Cause::operation("identity.SetConfirmer"), |tx| {
                Box::pin(async move {
                    let values = (party, outlet, first, second);
                    match state {
                        Entry::Active => tx.run::<SetConfirmerRow>(values).await?,
                        Entry::Ended => tx.run::<EndConfirmer>(values).await?,
                    };
                    Ok::<_, Fault>(tx.optional::<ViewConfirmer>((party,)).await?)
                })
            })
            .await?;
        let (at, stored, At(since), ended, today, month, refused) = found.ok_or(UNKNOWN)?;
        let stored = Entry::of(&stored).ok_or_else(Fault::damaged)?;
        if at != outlet || stored != state {
            return Err(UNKNOWN);
        }
        let outlet_id = OutletId::from_bytes(*at.as_bytes()).map_err(|_| Fault::damaged())?;
        Ok(IdentityConfirmer {
            party_id: request.party_id,
            outlet_id,
            state: stored,
            since,
            ended_at: ended.map(|At(at)| at),
            confirmations_today: count(today)?,
            confirmations_30_days: count(month)?,
            refused_later: count(refused)?,
        })
    }

    /// `identity.ExpectPerson`: a person who has money before the first PIN. A guardian who
    /// was noted stays; another one is refused.
    ///
    /// # Errors
    /// `WLT-0003` for a person as the own guardian, `WLT-0007` for another guardian.
    pub async fn expect_person(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::ExpectPerson>,
        request: ExpectPersonRequest,
    ) -> Result<ExpectPersonResponse, Halt<IdentityError>> {
        let done = async {
            let party = request.party_id;
            if request.guardian_id == Some(party) {
                return Err(Fault::invalid("guardian_id"));
            }
            self.may_give(ctx, (Some(party), None), Gives::NewMeans)
                .await?;
            self.guarded(ctx, party, request.guardian_id).await?;
            self.expected(party, request.guardian_id, admitted).await?;
            Ok::<_, Fault>(ExpectPersonResponse { party_id: party })
        };
        done.await.map_err(|fault| Halt::from(fault.refusal()))
    }

    async fn guarded(
        &self,
        ctx: &mut Context,
        party: PartyId,
        guardian: Option<PartyId>,
    ) -> Result<(), Fault> {
        let guardian = guardian.map(|guardian| row(guardian.to_bytes()));
        let person = row(party.to_bytes());
        self.boundaries.step_boundary(Boundary::new(
            "identity.confirmers",
            "guarded 1",
            Moment::BeforeChange,
        ));
        ctx.transaction_boxed(Cause::operation("identity.ExpectPerson"), |tx| {
            Box::pin(async move {
                tx.run::<AddExpected>((person,)).await?;
                let Some(guardian) = guardian else {
                    return Ok(());
                };
                tx.run::<AddGuardian>((person, guardian)).await?;
                let stored = tx.optional::<GuardianOf>((person,)).await?;
                if stored != Some((guardian,)) {
                    return Err(Fault::General(GeneralError::ChangedMeanwhile));
                }
                Ok::<_, Fault>(())
            })
        })
        .await
    }

    async fn expected(
        &self,
        party: PartyId,
        guardian: Option<PartyId>,
        admitted: &Admitted<op::ExpectPerson>,
    ) -> Result<(), Fault> {
        let call = self.to_pin(
            "identity.ExpectPerson",
            "pin-expect",
            Keyed(party.to_bytes()),
            admitted.deadline(),
        )?;
        let admitted = Admitted::<pin::op::ExpectPerson>::check(&call)?;
        let request = pin::ExpectPersonRequest {
            party_id: party,
            guardian_id: guardian,
        };
        let told = self.pin.expect_person(&mut (), &admitted, request).await;
        told.map(drop).map_err(|_| unanswered())
    }
}
