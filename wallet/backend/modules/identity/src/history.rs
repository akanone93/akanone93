// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The login history of a person (identity.md §15).

use kit_contract::{Admitted, Code, Halt, PersonalText, Token};
use kit_db::{At, Context, RowId};
use kit_ids::{DeviceId, PartyId, SessionId};

use crate::manage::By;
use crate::module::{Fault, Outside, SignIn, row};
use crate::queries::ListedSignals;
use crate::session::Need;
use crate::{IdentityError, IdentitySignal, IdentitySignalKind, op};
use crate::{ListSecurityEventsRequest, ListSecurityEventsResponse};

type Found = (
    RowId,
    String,
    At,
    Option<RowId>,
    Option<RowId>,
    Option<String>,
    Option<String>,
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
        let next_page_token = next
            .map(|last| {
                let text = format!("{:032x}", u128::from_be_bytes(*last.0.as_bytes()));
                Token::parse(&text).map_err(|_| Fault::damaged())
            })
            .transpose()?;
        let events = rows.into_iter().map(signal).collect::<Result<_, _>>()?;
        Ok(ListSecurityEventsResponse {
            events,
            next_page_token,
            as_of: self.clock.now(),
        })
    }
}

/// The row after which a page goes on.
fn position(token: &str) -> Result<RowId, Fault> {
    let number = u128::from_str_radix(token, 16).map_err(|_| Fault::invalid("page_token"))?;
    Ok(RowId::new(number.to_be_bytes()))
}

fn signal(found: Found) -> Result<IdentitySignal, Fault> {
    let (_, kind, At(at), device, session, place, code) = found;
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
        approval_id: None,
        place: place.map(PersonalText::new),
        result,
    })
}
