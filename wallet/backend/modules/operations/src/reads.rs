// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! What is read in an open view: sections and single values (`OPS-014` to `OPS-016`).

use crate::entry::Entry;
use crate::fault::{DAMAGED, Fault};
use crate::module::OpsModule;
use crate::once::{Once, row};
use crate::peers::Peers;
use crate::queries::{CloseView, CountReveal, ListViewRows, ReadView};
use crate::view::{Live, instant, known, staff_of, still_live};
use crate::{
    CloseCustomerRequest, CloseCustomerResponse, GetCustomerSectionRequest,
    GetCustomerSectionResponse, ListViewsRequest, ListViewsResponse, OpsShownView, OpsView,
    OpsViewReason, OpsViewState, RevealValueRequest, RevealValueResponse, op,
};
use kit_contract::{Admitted, Code, Token, Wire};
use kit_db::{Cause, Context, RowId, Tx};
use kit_errors::GeneralError;
use kit_flow::{Boundary, Moment};
use kit_ids::{PartyId, StaffId};

const SECTION: &str = "ops.GetCustomerSection";
const REVEAL: &str = "ops.RevealValue";
const CLOSE: &str = "ops.CloseCustomer";
const REVEALS: (u32, u32) = (1, 100);
const PAGE: usize = 50;

impl<P: Peers> OpsModule<P> {
    /// Records a read in a view that is still live at that moment; only then does data leave.
    pub(crate) async fn record_read(
        &self,
        context: &mut Context,
        operation: &'static str,
        once: Once,
        person: StaffId,
        live: &Live,
        entry: Entry,
    ) -> Result<(), Fault> {
        let (staff, party, id) = (person.to_string(), live.party.to_string(), live.id);
        let boundary = Boundary::new("ops.RecordRead", "store", Moment::BeforeChange);
        self.boundaries.step_boundary(boundary);
        context
            .transaction_boxed(Cause::operation(operation), |tx| {
                let (once, entry) = (once.clone(), entry.clone());
                let (staff, party) = (staff.clone(), party.clone());
                Box::pin(async move {
                    once.mark_only(tx).await?;
                    still_live(tx, id, &staff, &party).await?;
                    entry.write(tx).await
                })
            })
            .await
    }

    pub(crate) async fn view_section(
        &self,
        context: &mut Context,
        admitted: &Admitted<op::GetCustomerSection>,
        request: GetCustomerSectionRequest,
    ) -> Result<GetCustomerSectionResponse, Fault> {
        let principal = admitted.principal();
        let person = staff_of(principal)?;
        let once = Once::of(&*self.peers, admitted, &request)?;
        once.check(&self.boundaries, context, SECTION).await?;
        let role = self.role(principal, person).await?;
        let entry = self
            .entry(principal, SECTION, Some(&role))
            .reason(request.reason.as_str());
        let live = self
            .live_view(context, person, &request.view_id, &entry)
            .await?;
        self.open_to(context, principal, person, live.party, &entry)
            .await?;
        let entries = self
            .peers
            .section(principal, live.party, request.section)
            .await?;
        let entry = entry
            .party(Some(live.party))
            .subject(&live.party)
            .restricted(live.restriction);
        self.record_read(context, SECTION, once, person, &live, entry)
            .await?;
        Ok(GetCustomerSectionResponse {
            section: request.section,
            entries,
        })
    }

    /// One full value: counted and recorded before it is asked for (`OPS-016`).
    pub(crate) async fn reveal_one(
        &self,
        context: &mut Context,
        admitted: &Admitted<op::RevealValue>,
        request: RevealValueRequest,
    ) -> Result<RevealValueResponse, Fault> {
        let principal = admitted.principal();
        let person = staff_of(principal)?;
        let once = Once::of(&*self.peers, admitted, &request)?;
        once.check(&self.boundaries, context, REVEAL).await?;
        let role = self.role(principal, person).await?;
        let entry = self
            .entry(principal, REVEAL, Some(&role))
            .reason(request.reason.as_str());
        let live = self
            .live_view(context, person, &request.view_id, &entry)
            .await?;
        self.open_to(context, principal, person, live.party, &entry)
            .await?;
        let max = self.peers.reveal_hourly_max().clamp(REVEALS.0, REVEALS.1);
        let max = i32::try_from(max).map_err(|_| DAMAGED)?;
        let entry = entry
            .party(Some(live.party))
            .subject(&live.party)
            .restricted(live.restriction);
        let (id, view) = (RowId::new(self.fresh()), live.id);
        let staff = person.to_string();
        let field = request.field.clone();
        let reason = request.reason.clone();
        let boundary = Boundary::new("ops.RevealOne", "store", Moment::BeforeChange);
        self.boundaries.step_boundary(boundary);
        let counted = context
            .transaction_boxed(Cause::operation(REVEAL), |tx| {
                let (once, entry, staff) = (once.clone(), entry.clone(), staff.clone());
                let (field, reason) = (field.clone(), reason.clone());
                Box::pin(async move {
                    once.mark_only(tx).await?;
                    let values = (id, view, &*staff, field.as_str(), reason.as_str(), max);
                    let added = tx.run::<CountReveal>(values).await? == 1;
                    if added {
                        entry.write(tx).await?;
                    } else {
                        entry.refused("WLT-0009").write(tx).await?;
                    }
                    Ok::<_, Fault>(added)
                })
            })
            .await?;
        if !counted {
            self.peers.alert(person, "ops.revealLimit").await;
            let after = core::time::Duration::from_secs(3600);
            return Err(Fault::General(GeneralError::TooManyRequests { after }));
        }
        let value = self
            .peers
            .reveal(principal, live.party, &request.field)
            .await?;
        Ok(RevealValueResponse { value })
    }

    pub(crate) async fn close_view(
        &self,
        tx: &mut Tx<'_>,
        admitted: &Admitted<op::CloseCustomer>,
        request: CloseCustomerRequest,
    ) -> Result<CloseCustomerResponse, Fault> {
        let principal = admitted.principal();
        let person = staff_of(principal)?;
        let once = Once::of(&*self.peers, admitted, &request)?;
        if let Some(first) = once.answer(tx).await? {
            return Ok(first);
        }
        let id = row(&request.view_id.to_string()).ok_or(DAMAGED)?;
        let staff = person.to_string();
        let closed_now = tx.run::<CloseView>((id, &staff)).await? == 1;
        let found = tx.optional::<ReadView>((id, &staff)).await?;
        let missing = Fault::General(GeneralError::NotFound);
        let (party, opened, expires, shown, restriction, state) = found.ok_or(missing)?;
        let party = PartyId::parse(&party).map_err(|_| DAMAGED)?;
        if closed_now {
            self.entry(principal, CLOSE, None)
                .party(Some(party))
                .subject(&party)
                .restricted(known(&restriction))
                .write(tx)
                .await?;
        }
        let view = OpsView {
            view_id: request.view_id,
            party_id: party,
            opened_at: instant(opened)?,
            expires_at: instant(expires)?,
            customer_visible: shown == "all",
            state: if state == "expired" {
                OpsViewState::Expired
            } else {
                OpsViewState::Closed
            },
        };
        let answer = CloseCustomerResponse { view };
        once.keep(tx, Some(&answer.write().to_string())).await?;
        Ok(answer)
    }

    /// The customer's own list: no `audit` view and none for a restricted matter, which the
    /// database never marks as shown (`OPS-019`, `OPS-020`).
    pub(crate) async fn own_views(
        &self,
        context: &mut Context,
        admitted: &Admitted<op::ListViews>,
        request: ListViewsRequest,
    ) -> Result<ListViewsResponse, Fault> {
        let party = admitted.principal().party();
        let party = party.ok_or(Fault::General(GeneralError::NotAllowed))?;
        let after = match &request.cursor {
            Some(cursor) => {
                let field = GeneralError::InvalidRequest { field: "cursor" };
                Some(row(cursor.as_str()).ok_or(Fault::General(field))?)
            }
            None => None,
        };
        let party = party.to_string();
        let mut rows = context
            .read_boxed(|rx| {
                let party = party.clone();
                Box::pin(
                    async move { Ok::<_, Fault>(rx.all::<ListViewRows>((&party, after)).await?) },
                )
            })
            .await?;
        let more = rows.len() > PAGE;
        rows.truncate(PAGE);
        let next_cursor = match rows.last() {
            Some(last) if more => Some(Token::parse(&last.0).map_err(|_| DAMAGED)?),
            _ => None,
        };
        let views = rows
            .into_iter()
            .map(|(_, opened, role, reason)| {
                Ok(OpsShownView {
                    opened_at: instant(opened)?,
                    role_code: Code::parse(&role).map_err(|_| DAMAGED)?,
                    reason: match reason.as_str() {
                        "case" => OpsViewReason::Case,
                        "call" => OpsViewReason::Call,
                        "review" => OpsViewReason::Review,
                        "request" => OpsViewReason::Request,
                        _ => return Err(DAMAGED),
                    },
                })
            })
            .collect::<Result<_, Fault>>()?;
        Ok(ListViewsResponse { views, next_cursor })
    }
}
