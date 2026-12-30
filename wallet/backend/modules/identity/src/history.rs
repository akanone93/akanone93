// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! What is read about persons: the login history, the state of security (identity.md §6, §15),
//! and the agents who may confirm persons.

use kit_contract::{Admitted, Code, Halt, PersonalText, Token};
use kit_db::{At, Context, RowId};
use kit_ids::{ApprovalId, DeviceId, Instant, OutletId, PartyId, SessionId};

use crate::manage::By;
use crate::module::{Fault, Outside, SignIn, row, unanswered};
use crate::queries::{ListedConfirmers, ListedSignals, SecurityState};
use crate::session::Need;
use crate::{GetSecurityStateRequest, GetSecurityStateResponse, IdentityPinState};
use crate::{IdentityAccessState, IdentityConfirmer, IdentityConfirmerState, IdentityMethod};
use crate::{IdentityError, IdentitySignal, IdentitySignalKind, op};
use crate::{IdentitySecurityEvent, ListConfirmersRequest, ListConfirmersResponse};
use crate::{ListSecurityEventsRequest, ListSecurityEventsResponse};

type Found = (
    RowId,
    String,
    At,
    Option<RowId>,
    Option<RowId>,
    Option<String>,
    Option<String>,
    Option<RowId>,
);

impl<P: Send + Sync, O: Outside> SignIn<P, O> {
    /// `identity.ListSecurityEvents`, newest first. A person reads only the own ones.
    ///
    /// # Errors
    /// `WLT-0001` for a page that cannot be asked for, and those of the own session.
    pub async fn list_security_events(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::ListSecurityEvents>,
        request: ListSecurityEventsRequest,
    ) -> Result<ListSecurityEventsResponse, Halt<IdentityError>> {
        let by = By::of(admitted.principal()).map_err(|f| Halt::from(f.refusal()))?;
        let done = self.history(ctx, &by, &request).await;
        done.map_err(|fault| Halt::from(fault.refusal()))
    }

    async fn history(
        &self,
        ctx: &mut Context,
        by: &By,
        request: &ListSecurityEventsRequest,
    ) -> Result<ListSecurityEventsResponse, Fault> {
        let size = request.page_size.unwrap_or(20);
        if !(1..=100).contains(&size) {
            return Err(Fault::invalid("page_size"));
        }
        let after = request.page_token.as_ref();
        let after = after.map(|token| position(token.as_str())).transpose()?;
        let party = match by {
            By::Person(asking) => {
                if request.party_id.is_some_and(|party| party != asking.party) {
                    return Err(Fault::invalid("party_id"));
                }
                let need = (Need::Use, "identity.ListSecurityEvents");
                self.standing(ctx, asking, need).await?;
                asking.party
            }
            By::Other(_) => request.party_id.ok_or(Fault::invalid("party_id"))?,
        };
        self.signals(ctx, party, (after, request.from.map(At), size))
            .await
    }

    async fn signals(
        &self,
        ctx: &mut Context,
        party: PartyId,
        (after, from, size): (Option<RowId>, Option<At>, u32),
    ) -> Result<ListSecurityEventsResponse, Fault> {
        let person = row(party.to_bytes());
        // One more than asked for tells whether there is a next page.
        let limit = i64::from(size).saturating_add(1);
        let mut rows = ctx
            .read_boxed(|rx| {
                Box::pin(async move {
                    let values = (person, after, from, limit);
                    rx.all::<ListedSignals>(values).await.map_err(Fault::from)
                })
            })
            .await?;
        let size = usize::try_from(size).map_err(|_| Fault::damaged())?;
        let more = rows.len() > size;
        rows.truncate(size);
        let next = rows.last().filter(|_| more);
        let next_page_token = next.map(|last| token_of(last.0)).transpose()?;
        let events = rows.into_iter().map(signal).collect::<Result<_, _>>()?;
        Ok(ListSecurityEventsResponse {
            events,
            next_page_token,
            as_of: self.clock.now(),
        })
    }
}

impl<P: Send + Sync, O: Outside> SignIn<P, O> {
    /// `identity.GetSecurityState`, for modules.
    ///
    /// # Errors
    /// `WLT-0002` for a person without access, `WLT-0010` while the PIN service is silent.
    pub async fn get_security_state(
        &self,
        ctx: &mut Context,
        _admitted: &Admitted<op::GetSecurityState>,
        request: GetSecurityStateRequest,
    ) -> Result<GetSecurityStateResponse, Halt<IdentityError>> {
        let done = self.state_of(ctx, request.party_id).await;
        done.map_err(|fault| Halt::from(fault.refusal()))
    }

    async fn state_of(
        &self,
        ctx: &mut Context,
        party: PartyId,
    ) -> Result<GetSecurityStateResponse, Fault> {
        let person = row(party.to_bytes());
        let found = ctx
            .read_boxed(|rx| {
                Box::pin(async move {
                    let found = rx.optional::<SecurityState>((person,)).await;
                    found.map_err(Fault::from)
                })
            })
            .await?;
        let (state, cooling, event, event_at, checked, changed, key) =
            found.ok_or(Fault::invalid("party_id"))?;
        let access = IdentityAccessState::of(&state).ok_or_else(Fault::damaged)?;
        let pin_state = self.outside.pin_state(party).await;
        let pin_state = pin_state.ok_or_else(unanswered)?;
        // Only what is sure: nothing for an access that is not open.
        let open = access == IdentityAccessState::Open;
        let methods = [
            (open && key, IdentityMethod::ApprovalKey),
            (
                open && pin_state == IdentityPinState::Active,
                IdentityMethod::Pin,
            ),
        ];
        let at = |at: Option<At>| -> Option<Instant> { at.map(|At(at)| at) };
        let security_event = event
            .map(|event| IdentitySecurityEvent::of(&event).ok_or_else(Fault::damaged))
            .transpose()?;
        Ok(GetSecurityStateResponse {
            access,
            cooling_off_until: at(cooling),
            security_event,
            security_event_at: at(event_at),
            sim_checked_at: at(checked),
            sim_changed_at: at(changed),
            pin_state,
            methods: methods
                .into_iter()
                .filter_map(|(possible, method)| possible.then_some(method))
                .collect(),
        })
    }

    /// `identity.ListConfirmers`, for staff.
    ///
    /// # Errors
    /// `WLT-0002` for a page that cannot be asked for.
    pub async fn list_confirmers(
        &self,
        ctx: &mut Context,
        _admitted: &Admitted<op::ListConfirmers>,
        request: ListConfirmersRequest,
    ) -> Result<ListConfirmersResponse, Halt<IdentityError>> {
        let done = self.confirmers(ctx, &request).await;
        done.map_err(|fault| Halt::from(fault.refusal()))
    }

    async fn confirmers(
        &self,
        ctx: &mut Context,
        request: &ListConfirmersRequest,
    ) -> Result<ListConfirmersResponse, Fault> {
        let size = request.page_size.unwrap_or(20);
        if !(1..=100).contains(&size) {
            return Err(Fault::invalid("page_size"));
        }
        let after = request.page_token.as_ref();
        let after = after.map(|token| position(token.as_str())).transpose()?;
        let state = request.state.map(IdentityConfirmerState::code);
        let limit = i64::from(size).saturating_add(1);
        let mut rows = ctx
            .read_boxed(|rx| {
                Box::pin(async move {
                    let values = (state, after, limit);
                    rx.all::<ListedConfirmers>(values)
                        .await
                        .map_err(Fault::from)
                })
            })
            .await?;
        let size = usize::try_from(size).map_err(|_| Fault::damaged())?;
        let more = rows.len() > size;
        rows.truncate(size);
        let next = rows.last().filter(|_| more);
        let next_page_token = next.map(|last| token_of(last.0)).transpose()?;
        let confirmers = rows.into_iter().map(confirmer).collect::<Result<_, _>>()?;
        Ok(ListConfirmersResponse {
            confirmers,
            next_page_token,
            as_of: self.clock.now(),
        })
    }
}

type Listed = (RowId, RowId, String, At, Option<At>, i64, i64, i64);

fn confirmer(found: Listed) -> Result<IdentityConfirmer, Fault> {
    let (party, outlet, state, At(since), ended, today, month, later) = found;
    let count = |n: i64| u32::try_from(n).map_err(|_| Fault::damaged());
    Ok(IdentityConfirmer {
        party_id: PartyId::from_bytes(*party.as_bytes()).map_err(|_| Fault::damaged())?,
        outlet_id: OutletId::from_bytes(*outlet.as_bytes()).map_err(|_| Fault::damaged())?,
        state: IdentityConfirmerState::of(&state).ok_or_else(Fault::damaged)?,
        since,
        ended_at: ended.map(|At(at)| at),
        confirmations_today: count(today)?,
        confirmations_30_days: count(month)?,
        refused_later: count(later)?,
    })
}

fn token_of(id: RowId) -> Result<Token, Fault> {
    let text = format!("{:032x}", u128::from_be_bytes(*id.as_bytes()));
    Token::parse(&text).map_err(|_| Fault::damaged())
}

/// The row after which a page goes on.
fn position(token: &str) -> Result<RowId, Fault> {
    let number = u128::from_str_radix(token, 16).map_err(|_| Fault::invalid("page_token"))?;
    Ok(RowId::new(number.to_be_bytes()))
}

fn signal(found: Found) -> Result<IdentitySignal, Fault> {
    let (_, kind, At(at), device, session, place, code, approval) = found;
    let approval_id = approval
        .map(|id| ApprovalId::from_bytes(*id.as_bytes()).map_err(|_| Fault::damaged()))
        .transpose()?;
    let device_id = device
        .map(|id| DeviceId::from_bytes(*id.as_bytes()).map_err(|_| Fault::damaged()))
        .transpose()?;
    let session_id = session
        .map(|id| SessionId::from_bytes(*id.as_bytes()).map_err(|_| Fault::damaged()))
        .transpose()?;
    let result = code
        .map(|code| Code::parse(&code).map_err(|_| Fault::damaged()))
        .transpose()?;
    Ok(IdentitySignal {
        kind: IdentitySignalKind::of(&kind).ok_or_else(Fault::damaged)?,
        at,
        device_id,
        session_id,
        approval_id,
        place: place.map(PersonalText::new),
        result,
    })
}
