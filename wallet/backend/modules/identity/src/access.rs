// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The block of a person's access and its lift (identity.md §3.1, `IDN-056`). A block ends all
//! sessions and open sign-ins in the same change, which the database does.

use kit_contract::{Admitted, Caller, Halt, Module, Principal};
use kit_db::{At, Cause, Context};
use kit_flow::{Boundaries, Boundary, Moment};
use kit_ids::PartyId;

use crate::module::{Fault, Outside, SignIn, row};
use crate::queries::PhoneKeyOwner;
use crate::queries::{CloseAccess, EndSessions, LiveSessions, LockAccessAlone, LockDeviceAlone};
use crate::queries::{LockSession, OpenAccess, ReadOnlyAccess, UnblockPhones};
use crate::secrets::{bytes_of, url64};
use crate::session::{Asking, Need};
use crate::stops::Gives;
use crate::tell::tell;
use crate::{BlockAccessRequest, BlockAccessResponse, UnblockAccessRequest, UnblockAccessResponse};
use crate::{IdentityError, op};

/// On whose side a block is, and whether it may name a date for reading.
fn side(principal: &Principal) -> Result<&'static str, Fault> {
    match principal.caller() {
        Caller::Customer => Ok("customer"),
        Caller::Staff | Caller::Agent => Ok("staff"),
        _ => match principal.calling_module() {
            Some(Module::Trust) => Ok("trust"),
            Some(Module::Onboarding) => Ok("party"),
            _ => Err(Fault::invalid("party_id")),
        },
    }
}

impl<P: Send + Sync, O: Outside> SignIn<P, O> {
    /// `identity.BlockAccess`. A person blocks only the own access, also from a locked screen.
    /// A repeat changes nothing.
    ///
    /// # Errors
    /// `WLT-0001` for a person that cannot be named and a date that only `onboarding` may give,
    /// and those of the own session of a person.
    pub async fn block_access(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::BlockAccess>,
        request: BlockAccessRequest,
    ) -> Result<BlockAccessResponse, Halt<IdentityError>> {
        let done = self.block(ctx, admitted.principal(), &request).await;
        done.map_err(|fault| Halt::from(fault.refusal()))
    }

    async fn block(
        &self,
        ctx: &mut Context,
        principal: &Principal,
        request: &BlockAccessRequest,
    ) -> Result<BlockAccessResponse, Fault> {
        let by = side(principal)?;
        if request.read_until.is_some() && by != "party" {
            return Err(Fault::invalid("read_until"));
        }
        let party = if let Some(key) = principal.blocking_key() {
            // A pass of the phone key alone names nobody: the key names its own person.
            let party = self.owner_of(ctx, key).await?;
            if by != "customer" || request.party_id.is_some_and(|named| named != party) {
                return Err(Fault::invalid("party_id"));
            }
            party
        } else if by == "customer" {
            let asking = Asking::of(principal)?;
            if request.party_id.is_some_and(|party| party != asking.party) {
                return Err(Fault::invalid("party_id"));
            }
            let need = (Need::Unlocked, "identity.BlockAccess");
            self.standing(ctx, &asking, need).await?;
            asking.party
        } else {
            request.party_id.ok_or(Fault::invalid("party_id"))?
        };
        store_block(&self.boundaries, ctx, party, by, request).await?;
        let access = self.access_of(ctx, party).await?;
        Ok(BlockAccessResponse { access })
    }

    /// The person of the trusted phone with this key; refused for every other key.
    async fn owner_of(
        &self,
        ctx: &mut Context,
        key: &kit_contract::Hash,
    ) -> Result<PartyId, Fault> {
        let refused = || Fault::invalid("party_id");
        let thumbprint = url64(&bytes_of(key.as_str()).ok_or_else(refused)?);
        let thumbprint = thumbprint.ok_or_else(Fault::damaged)?;
        let found = ctx
            .read_boxed(|rx| {
                let thumbprint = thumbprint.clone();
                Box::pin(async move {
                    let found = rx.optional::<PhoneKeyOwner>((&thumbprint,)).await;
                    found.map_err(Fault::from)
                })
            })
            .await?;
        let (party,) = found.ok_or_else(refused)?;
        PartyId::from_bytes(*party.as_bytes()).map_err(|_| Fault::damaged())
    }

    /// `identity.UnblockAccess`, of staff with a second person. Also lifts the block of the
    /// phones that the person confirmed as the own ones.
    ///
    /// # Errors
    /// `WLT-0001` for a person without access.
    pub async fn unblock_access(
        &self,
        ctx: &mut Context,
        _admitted: &Admitted<op::UnblockAccess>,
        request: UnblockAccessRequest,
    ) -> Result<UnblockAccessResponse, Halt<IdentityError>> {
        let done = async {
            // Only the watch lifts a stop order: until then nothing here opens the access, under
            // an own stop neither.
            let who = (Some(request.party_id), None);
            self.may_give(ctx, who, Gives::Named).await?;
            store_unblock(&self.boundaries, ctx, &request).await?;
            let access = self.access_of(ctx, request.party_id).await?;
            Ok::<_, Fault>(UnblockAccessResponse { access })
        };
        done.await.map_err(|fault| Halt::from(fault.refusal()))
    }
}

async fn store_block(
    bounds: &Boundaries,
    ctx: &mut Context,
    party: PartyId,
    by: &'static str,
    request: &BlockAccessRequest,
) -> Result<(), Fault> {
    let person = row(party.to_bytes());
    let reason = request.reason_code.as_str();
    let until = request.read_until;
    bounds.step_boundary(Boundary::new(
        "identity.access",
        "store_block 1",
        Moment::BeforeChange,
    ));
    ctx.transaction_boxed(Cause::operation("identity.BlockAccess"), |tx| {
        Box::pin(async move {
            let access = tx.lock::<LockAccessAlone>(&[person]).await?;
            let state = access.first().map(|(state,)| state.as_str());
            match (state, until) {
                (None, _) => return Err(Fault::invalid("party_id")),
                (Some("open" | "blocked"), Some(until)) => {
                    tx.run::<ReadOnlyAccess>((person, reason, At(until)))
                        .await?;
                }
                (Some("open"), None) => {
                    tx.run::<CloseAccess>((person, by, reason)).await?;
                }
                // There is no way from reading to blocked: the sessions end all the same.
                (Some("read_only"), None) => {
                    let live = tx.all::<LiveSessions>((person,)).await?;
                    let live: Vec<_> = live.into_iter().map(|(id,)| id).collect();
                    tx.lock::<LockSession>(&live).await?;
                    tx.run::<EndSessions>((&live, "blocked")).await?;
                }
                _ => {}
            }
            tell(tx).await
        })
    })
    .await
}

async fn store_unblock(
    bounds: &Boundaries,
    ctx: &mut Context,
    request: &UnblockAccessRequest,
) -> Result<(), Fault> {
    let person = row(request.party_id.to_bytes());
    let reason = request.reason_code.as_str();
    let phones: Vec<_> = request
        .device_ids
        .iter()
        .map(|device| row(device.to_bytes()))
        .collect();
    bounds.step_boundary(Boundary::new(
        "identity.access",
        "store_unblock 1",
        Moment::BeforeChange,
    ));
    ctx.transaction_boxed(Cause::operation("identity.UnblockAccess"), |tx| {
        let phones = phones.clone();
        Box::pin(async move {
            let access = tx.lock::<LockAccessAlone>(&[person]).await?;
            if access.is_empty() {
                return Err(Fault::invalid("party_id"));
            }
            tx.run::<OpenAccess>((person, reason)).await?;
            tx.lock::<LockDeviceAlone>(&phones).await?;
            tx.run::<UnblockPhones>((person, phones)).await?;
            tell(tx).await
        })
    })
    .await
}
