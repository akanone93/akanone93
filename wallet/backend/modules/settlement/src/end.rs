// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! `EndPayoutAccount` (W-0021): the owner takes an account away with the pass alone. The money
//! stays with the owner; nothing is paid to the account from the moment of the end.

use kit_contract::{Admitted, Caller, Module, Principal};
use kit_db::Context;
use kit_flow::{Boundary, Moment};

use crate::fault::{Fault, down, not_found};
use crate::module::{SettlementModule, cause, code, publish, rows, told_held};
use crate::queries::{
    AccountOwner, Currencies, EndByOwner, GuardDone, HoldToAccount, LockCounterparty, OlderWait,
    PendingEnds,
};
use crate::{
    EndPayoutAccountRequest, EndPayoutAccountResponse, Outside, SettlementDestination,
    SettlementDestinationState, SettlementEvent, SettlementPayoutAccountChanged, op,
};

/// Whether the module asks with the pass of the owner: its own operation, the role of the
/// owner, and the party of the account, itself or with the right of the owner.
fn owns(principal: &Principal, party: &str) -> bool {
    let (role, operation) = match principal.calling_module() {
        Some(Module::Merchants) => (Caller::Merchant, "merchant.EndPayoutAccount"),
        Some(Module::Agents) => (Caller::Agent, "agent.EndPayoutAccount"),
        _ => return false,
    };
    if principal.person_role() != Some(role) || principal.pass_operation() != Some(operation) {
        return false;
    }
    match principal.acting_for() {
        None => principal
            .party()
            .is_some_and(|own| own.to_string() == party),
        Some(whom) => {
            role == Caller::Merchant && whom.whom().to_string() == party && whom.holds("shop.owner")
        }
    }
}

impl<O: Outside> SettlementModule<O> {
    /// Ends the account here in one transaction, then in the register of the guard. A repeat
    /// does the same again and changes nothing more.
    pub(crate) async fn end_account(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::EndPayoutAccount>,
        request: &EndPayoutAccountRequest,
    ) -> Result<EndPayoutAccountResponse, Fault> {
        let principal = admitted.principal();
        let counterparty = request.counterparty.as_str();
        let destination = request.destination_id.as_str();
        self.stops.point()?;
        self.boundaries.step_boundary(Boundary::new(
            "settlement.EndPayoutAccount",
            "end",
            Moment::BeforeChange,
        ));
        let party = ctx
            .transaction_boxed(cause("settlement.EndPayoutAccount"), |tx| {
                Box::pin(async move {
                    let currencies = tx.all::<Currencies>((counterparty,)).await?;
                    for (currency,) in &currencies {
                        tx.optional::<LockCounterparty>((counterparty, currency.as_str()))
                            .await?;
                    }
                    let found = tx
                        .optional::<AccountOwner>((counterparty, destination))
                        .await?;
                    let (party, ended) = found.ok_or_else(not_found)?;
                    if !owns(principal, &party) {
                        return Err(not_found());
                    }
                    tx.run::<EndByOwner>((counterparty, destination)).await?;
                    if ended {
                        return Ok::<_, Fault>(party);
                    }
                    tx.run::<OlderWait>((counterparty, destination)).await?;
                    for (held,) in tx.all::<HoldToAccount>((counterparty,)).await? {
                        told_held(tx, &held, "account_ended").await?;
                    }
                    let owner = kit_ids::PartyId::parse(&party);
                    let changed = SettlementPayoutAccountChanged {
                        counterparty: code(counterparty)?,
                        party_id: owner.map_err(|_| Fault::Damaged("party"))?,
                        destination_id: code(destination)?,
                        state: SettlementDestinationState::Ended,
                        usable_from: None,
                    };
                    let event = SettlementEvent::PayoutAccountChanged(changed);
                    publish(tx, counterparty, &event).await?;
                    Ok(party)
                })
            })
            .await?;
        self.end_entry(ctx, counterparty, destination).await?;
        let party = kit_ids::PartyId::parse(&party);
        Ok(EndPayoutAccountResponse {
            destination: SettlementDestination {
                destination_id: request.destination_id.clone(),
                counterparty: request.counterparty.clone(),
                party_id: party.map_err(|_| Fault::Damaged("party"))?,
                state: SettlementDestinationState::Ended,
                usable_from: None,
            },
        })
    }

    /// Ends the entry of the register of the guard and notes that it has ended.
    async fn end_entry(
        &self,
        ctx: &mut Context,
        counterparty: &str,
        destination: &str,
    ) -> Result<(), Fault> {
        self.stops.point()?;
        self.boundaries.step_boundary(Boundary::new(
            "settlement.EndPayoutAccount",
            "end_destination",
            Moment::AfterChange,
        ));
        let entry = self.outside.end_destination(destination).await;
        if !entry.map_err(|_| down())?.ended {
            return Err(down());
        }
        self.stops.point()?;
        self.boundaries.step_boundary(Boundary::new(
            "settlement.EndPayoutAccount",
            "guard_done",
            Moment::BeforeChange,
        ));
        ctx.transaction_boxed(cause("settlement.EndPayoutAccount"), |tx| {
            Box::pin(async move {
                tx.run::<GuardDone>((counterparty, destination)).await?;
                Ok::<_, Fault>(())
            })
        })
        .await
    }

    /// Asks the register again for every end that it has not confirmed; the number left.
    pub(crate) async fn finish_ends(&self, ctx: &mut Context) -> Result<usize, Fault> {
        let mut left = 0_usize;
        for (counterparty, destination) in rows!(ctx, PendingEnds, ())? {
            if self
                .end_entry(ctx, &counterparty, &destination)
                .await
                .is_err()
            {
                left = left.saturating_add(1);
            }
        }
        Ok(left)
    }
}
