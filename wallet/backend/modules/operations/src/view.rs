// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Customer views (`OPS-013` to `OPS-020`).

use kit_contract::{Admitted, Code, Principal, Token, UuidText, Wire};
use kit_db::{Cause, Context, RowId, Tx};
use kit_errors::GeneralError;
use kit_ids::{AuditEntryId, Instant, PartyId, StaffId};

use crate::access::{Closed, closed};
use crate::entry::{Entry, restriction};
use crate::fault::{DAMAGED, Fault};
use crate::module::OpsModule;
use crate::once::{Once, row};
use crate::peers::{Peers, Visibility};
use crate::queries::{
    CloseView, CountReveal, ListViewRows, LiveView, OpenItemOf, OpenView, ReadView,
};
use crate::{
    CloseCustomerRequest, CloseCustomerResponse, GetCustomerSectionRequest,
    GetCustomerSectionResponse, ListViewsRequest, ListViewsResponse, OpenCustomerRequest,
    OpenCustomerResponse, OpsAccessRefused, OpsCustomerOpened, OpsError, OpsEvent, OpsShownView,
    OpsView, OpsViewReason, OpsViewState, RevealValueRequest, RevealValueResponse, op,
};

const OPEN: &str = "ops.OpenCustomer";
const SECTION: &str = "ops.GetCustomerSection";
const REVEAL: &str = "ops.RevealValue";
const CLOSE: &str = "ops.CloseCustomer";
/// The bounds of `ops.customerViewLifetime` and of the reveals of an hour.
const LIFETIME: (u32, u32) = (60, 3600);
const REVEALS: (u32, u32) = (1, 100);
const PAGE: usize = 50;

fn reason_word(reason: OpsViewReason) -> &'static str {
    match reason {
        OpsViewReason::Case => "case",
        OpsViewReason::Call => "call",
        OpsViewReason::Review => "review",
        OpsViewReason::Request => "request",
        OpsViewReason::Audit => "audit",
    }
}

fn instant(millis: i64) -> Result<Instant, Fault> {
    Instant::from_unix_millis(millis).map_err(|_| DAMAGED)
}

/// The text form of 16 bytes as a UUID.
pub(crate) fn uuid(bytes: [u8; 16]) -> Result<UuidText, Fault> {
    let hex = format!("{:032x}", u128::from_be_bytes(bytes));
    let mut text = String::new();
    for (at, c) in hex.chars().enumerate() {
        if matches!(at, 8 | 12 | 16 | 20) {
            text.push('-');
        }
        text.push(c);
    }
    UuidText::parse(&text).map_err(|_| DAMAGED)
}

/// A live view of the person.
pub(crate) struct Live {
    pub(crate) id: RowId,
    pub(crate) party: PartyId,
    pub(crate) restriction: &'static str,
}

fn known(restriction: &str) -> &'static str {
    match restriction {
        "" => "",
        "insider" => "insider",
        _ => "aml",
    }
}

pub(crate) fn staff_of(principal: &Principal) -> Result<StaffId, Fault> {
    let person = principal.staff_id();
    person.ok_or(Fault::General(GeneralError::NotAllowed))
}

impl<P: Peers> OpsModule<P> {
    /// A new ID of 16 bytes.
    pub(crate) fn fresh(&self) -> [u8; 16] {
        AuditEntryId::new(&*self.clock, &*self.random).to_bytes()
    }

    /// The role under which the person works; without one, nothing of a customer is done.
    pub(crate) async fn role(&self, principal: &Principal, person: StaffId) -> Result<Code, Fault> {
        let role = self.peers.role_of(principal, person).await?;
        role.ok_or(Fault::General(GeneralError::NotAllowed))
    }

    /// Writes one entry in a transaction of its own, for what changed nothing.
    pub(crate) async fn log(&self, context: &mut Context, entry: Entry) -> Result<(), Fault> {
        context
            .transaction_boxed(Cause::operation("ops.Audit"), |tx| {
                let entry = entry.clone();
                Box::pin(async move { entry.write(tx).await })
            })
            .await
    }

    /// Refuses a record that is closed to the person, records and tells of it (`OPS-017`,
    /// `OPS-018`). Asked on every operation that concerns a party.
    pub(crate) async fn open_to(
        &self,
        context: &mut Context,
        principal: &Principal,
        person: StaffId,
        party: PartyId,
        entry: &Entry,
    ) -> Result<(), Fault> {
        let shut = closed(&*self.peers, context, principal, person, &[party]).await?;
        let Some((_, why)) = shut.first() else {
            return Ok(());
        };
        let (code, error) = match why {
            Closed::Own => ("WLT-2507", OpsError::OwnOrRelatedRecord),
            Closed::Protected => ("WLT-2508", OpsError::ProtectedRecord),
        };
        let entry = entry.clone().party(Some(party)).refused(code);
        let error_code = Code::parse(code).map_err(|_| DAMAGED)?;
        context
            .transaction_boxed(Cause::operation("ops.Audit"), |tx| {
                let (entry, error_code) = (entry.clone(), error_code.clone());
                Box::pin(async move {
                    let event = OpsAccessRefused {
                        staff_id: person,
                        party_id: party,
                        error_code,
                    };
                    kit_events::write(tx, party, &OpsEvent::AccessRefused(event)).await?;
                    entry.write(tx).await
                })
            })
            .await?;
        self.peers.alert(person, code).await;
        Err(Fault::Own(error))
    }

    /// The view with this ID of this person, which must still be live (`OPS-015`).
    pub(crate) async fn live_view(
        &self,
        context: &mut Context,
        person: StaffId,
        view: &UuidText,
        entry: &Entry,
    ) -> Result<Live, Fault> {
        let id = row(&view.to_string()).ok_or(DAMAGED)?;
        let staff = person.to_string();
        let found = context
            .read_boxed(|rx| {
                let staff = staff.clone();
                Box::pin(
                    async move { Ok::<_, Fault>(rx.optional::<ReadView>((id, &staff)).await?) },
                )
            })
            .await?;
        let missing = Fault::General(GeneralError::NotFound);
        let (party, _, _, _, restriction, state) = found.ok_or(missing)?;
        let party = PartyId::parse(&party).map_err(|_| DAMAGED)?;
        if state != "open" {
            let entry = entry.clone().party(Some(party)).refused("WLT-2506");
            self.log(context, entry).await?;
            return Err(Fault::Own(OpsError::ViewExpired));
        }
        Ok(Live {
            id,
            party,
            restriction: known(&restriction),
        })
    }

    /// Refuses unless the person holds a live view of the party.
    pub(crate) async fn require_view(
        &self,
        context: &mut Context,
        person: StaffId,
        party: PartyId,
    ) -> Result<&'static str, Fault> {
        let (staff, party) = (person.to_string(), party.to_string());
        let found = context
            .read_boxed(|rx| {
                let (staff, party) = (staff.clone(), party.clone());
                Box::pin(
                    async move { Ok::<_, Fault>(rx.optional::<LiveView>((&staff, &party)).await?) },
                )
            })
            .await?;
        let (restriction,) = found.ok_or(Fault::Own(OpsError::ViewReasonInvalid))?;
        Ok(known(&restriction))
    }

    pub(crate) async fn open_view(
        &self,
        context: &mut Context,
        admitted: &Admitted<op::OpenCustomer>,
        request: OpenCustomerRequest,
    ) -> Result<OpenCustomerResponse, Fault> {
        let principal = admitted.principal();
        let person = staff_of(principal)?;
        let once = Once::of(&*self.peers, admitted, &request)?;
        let party = request.party_id;
        let word = reason_word(request.reason);
        once.check(context, OPEN).await?;
        let role = self.role(principal, person).await?;
        let entry = self.entry(principal, OPEN, Some(&role)).reason(word);
        self.open_to(context, principal, person, party, &entry)
            .await?;
        let subject = request.subject_id.as_ref().map_or("", Code::as_str);
        let restricted = self.justification(context, &request, &entry).await?;
        let visible = request.reason != OpsViewReason::Audit && restricted.is_empty();
        let shown = match self.peers.view_visibility() {
            Visibility::All if visible => "all",
            Visibility::ActionsOnly if visible => "actions_only",
            _ => "none",
        };
        let lifetime = self.peers.view_lifetime_seconds();
        let lifetime = i64::from(lifetime.clamp(LIFETIME.0, LIFETIME.1));
        let id = self.fresh();
        let entry = entry
            .party(Some(party))
            .subject(&party)
            .restricted(restricted);
        let (staff, party_text, subject) =
            (person.to_string(), party.to_string(), subject.to_owned());
        let view_id = uuid(id)?;
        context
            .transaction_boxed(Cause::operation(OPEN), |tx| {
                let (once, entry, role) = (once.clone(), entry.clone(), role.clone());
                let (staff, party_text, subject) =
                    (staff.clone(), party_text.clone(), subject.clone());
                let view_id = view_id.clone();
                Box::pin(async move {
                    if let Some(first) = once.answer::<OpenCustomerResponse>(tx).await? {
                        return Ok(first);
                    }
                    let values = (
                        RowId::new(id),
                        &*staff,
                        &*party_text,
                        role.as_str(),
                        word,
                        &*subject,
                        lifetime,
                        shown,
                        restricted,
                    );
                    let (opened, expires) =
                        tx.optional::<OpenView>(values).await?.ok_or(DAMAGED)?;
                    let view = OpsView {
                        view_id: view_id.clone(),
                        party_id: party,
                        opened_at: instant(opened)?,
                        expires_at: instant(expires)?,
                        customer_visible: shown == "all",
                        state: OpsViewState::Open,
                    };
                    let event = OpsCustomerOpened {
                        view_id,
                        party_id: party,
                        role_code: role,
                        reason_code: Code::parse(word).map_err(|_| DAMAGED)?,
                        customer_visible: shown == "all",
                    };
                    kit_events::write(tx, party, &OpsEvent::CustomerOpened(event)).await?;
                    entry.write(tx).await?;
                    let answer = OpenCustomerResponse { view };
                    once.keep(tx, Some(&answer.write().to_string())).await?;
                    Ok::<_, Fault>(answer)
                })
            })
            .await
    }

    /// For `case` and `review`, the open item that concerns this party (`OPS-013`).
    async fn justification(
        &self,
        context: &mut Context,
        request: &OpenCustomerRequest,
        entry: &Entry,
    ) -> Result<&'static str, Fault> {
        let needed = matches!(request.reason, OpsViewReason::Case | OpsViewReason::Review);
        let subject = request.subject_id.as_ref().map(|s| s.as_str().to_owned());
        let party = request.party_id.to_string();
        let found = match subject {
            Some(subject) => {
                context
                    .read_boxed(|rx| {
                        let (subject, party) = (subject.clone(), party.clone());
                        Box::pin(async move {
                            let row = rx.optional::<OpenItemOf>((&subject, &party)).await?;
                            Ok::<_, Fault>(row)
                        })
                    })
                    .await?
            }
            None => None,
        };
        if needed && found.is_none() {
            let entry = entry
                .clone()
                .party(Some(request.party_id))
                .refused("WLT-2505");
            self.log(context, entry).await?;
            return Err(Fault::Own(OpsError::ViewReasonInvalid));
        }
        Ok(found.map_or("", |(kind, reason)| restriction(&kind, &reason)))
    }

    /// Records a read in a view that is still live at that moment; only then does data leave.
    async fn record_read(
        &self,
        context: &mut Context,
        operation: &'static str,
        once: Once,
        person: StaffId,
        live: &Live,
        entry: Entry,
    ) -> Result<(), Fault> {
        let (staff, party, id) = (person.to_string(), live.party.to_string(), live.id);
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
        once.check(context, SECTION).await?;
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
        once.check(context, REVEAL).await?;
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

/// Inside the transaction of a read: the view has neither ended nor run out meanwhile.
async fn still_live(tx: &mut Tx<'_>, id: RowId, staff: &str, party: &str) -> Result<(), Fault> {
    let found = tx.optional::<ReadView>((id, staff)).await?;
    match found {
        Some((of, .., state)) if state == "open" && of == party => Ok(()),
        _ => Err(Fault::Own(OpsError::ViewExpired)),
    }
}
