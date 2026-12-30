// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Money requests (TRF-060 to TRF-066). A request goes only to a payee that the requester
//! already has, so nobody is looked up or reached by guessing. It is paid by a payment that the
//! payer approves in movement; one payment at a time.

use kit_contract::{Admitted, DbStore, Names, PersonalText, Store, Wire};
use kit_db::{Cause, Context, Tx};
use kit_flow::{Boundary, Moment};
use kit_ids::{CalendarDate, Instant, MovementId, PartyId, PaymentRequestId};
use kit_money::Money;
use serde_json::json;

use crate::acting::Touches;
use crate::fault::{Fault, invalid, not_found};
use crate::load::hex_of;
use crate::module::TransferModule;
use crate::once::{Keys, Once};
use crate::ports::{Outside, Wallet};
use crate::queries::{
    AddRequest, CloseRequest, ExpireRequests, PayeeById, RemindRow, RequestView, RequestsReceived,
    RequestsSent,
};
use crate::receiver::Looking;
use crate::records::{Payee, code};
use crate::row::Row;
use crate::{
    CancelRequestRequest, CancelRequestResponse, CreateRequestRequest, CreateRequestResponse,
    ListRequestsRequest, ListRequestsResponse, RemindRequestRequest, RemindRequestResponse,
    TransferError, TransferEvent, TransferMoneyRequest, TransferReceiver, TransferRefusal,
    TransferRequestReceived, TransferRequestState, op,
};

/// The longest note (TRF-076).
const NOTE_LENGTH: usize = 140;

/// A note as it may be kept: short, and without characters that steer a screen or a log.
pub(crate) fn note_text(note: Option<&PersonalText>) -> Result<Option<String>, Fault> {
    let Some(note) = note else { return Ok(None) };
    let text = note.reveal_for(&Looking).trim();
    if text.chars().count() > NOTE_LENGTH {
        return Err(TransferError::NoteTooLong.into());
    }
    let steering = |c: char| {
        c.is_control()
            || matches!(c, '\u{200b}'..='\u{200f}' | '\u{2028}'..='\u{202e}' | '\u{2066}'..='\u{2069}')
    };
    if text.chars().any(steering) {
        return Err(invalid("note"));
    }
    Ok((!text.is_empty()).then(|| text.to_owned()))
}

/// The secret of the link of a request; the same on every repeat of its creation.
fn link_code(keys: &Keys, id: &str) -> String {
    hex_of(keys.hash("link", &[id.as_bytes()]))
}

/// What is stored of a link code.
pub(crate) fn link_hash(keys: &Keys, code: &str) -> [u8; 32] {
    keys.hash("link_code", &[code.as_bytes()])
}

fn request_code(keys: &Keys, id: &str, link: bool) -> Option<PersonalText> {
    link.then(|| PersonalText::new(link_code(keys, id)))
}

pub(crate) fn request_id(text: &str) -> Result<PaymentRequestId, Fault> {
    PaymentRequestId::parse(text).map_err(|_| Fault::Damaged("request"))
}

/// A `req_` ID from 16 bytes of a keyed hash.
pub(crate) fn new_request_id(mut bytes: [u8; 16]) -> Result<String, Fault> {
    for (place, byte) in bytes.iter_mut().enumerate() {
        match place {
            6 => *byte = (*byte & 0x0f) | 0x70,
            8 => *byte = (*byte & 0x3f) | 0x80,
            _ => {}
        }
    }
    let id = PaymentRequestId::from_bytes(bytes).map_err(|_| Fault::Damaged("request"))?;
    Ok(id.to_string())
}

/// Writes `transfer.requestReceived`.
pub(crate) async fn received(
    tx: &mut Tx<'_>,
    id: &str,
    payer: &str,
    origin: &str,
    amount: Option<Money>,
) -> Result<(), Fault> {
    let event = TransferEvent::RequestReceived(TransferRequestReceived {
        request_id: request_id(id)?,
        payer_id: PartyId::parse(payer).map_err(|_| Fault::Damaged("party"))?,
        origin: code(origin)?,
        amount,
    });
    kit_events::write(tx, id, &event).await?;
    Ok(())
}

pub(crate) async fn view_row(tx: &mut Tx<'_>, id: &str, party: &str) -> Result<Row, Fault> {
    let row = tx.optional::<RequestView>((id, party)).await?;
    Row::read(&row.ok_or_else(not_found)?.0)
}

/// Nobody can be asked for money in another way, so the answer names none.
pub(crate) fn unasked() -> Fault {
    let ways = Names::NONE;
    TransferError::ReceiverNotReachable { ways }.into()
}

pub(crate) fn refused(word: &str) -> Fault {
    match word {
        "none" => not_found(),
        "closed" => TransferError::RequestNotOpen.into(),
        "busy" => TransferError::RequestBeingPaid.into(),
        "limit" => TransferError::RequestLimit.into(),
        "blocked" => unasked(),
        _ => Fault::Damaged("request"),
    }
}

impl<O: Outside> TransferModule<O> {
    /// The request as it is shown, with the text of its note.
    pub(crate) async fn request_shown(&self, row: &Row) -> Result<TransferMoneyRequest, Fault> {
        let note = match row.maybe("note") {
            Some(reference) => self.outside.notes(&[reference]).await?.pop().flatten(),
            None => None,
        };
        let note = note.map(PersonalText::new);
        let due = row.maybe("due_date").map(CalendarDate::parse).transpose();
        let movement = row.maybe("movement").map(MovementId::parse).transpose();
        let state = TransferRequestState::of(row.text("state")?);
        Ok(TransferMoneyRequest {
            id: request_id(row.text("id")?)?,
            state: state.ok_or(Fault::Damaged("state"))?,
            amount: match row.number("amount") {
                Ok(_) => Some(row.money("amount")?),
                Err(_) => None,
            },
            due_date: due.map_err(|_| Fault::Damaged("date"))?,
            expires_at: Instant::parse(row.text("expires_at")?)
                .map_err(|_| Fault::Damaged("time"))?,
            movement_id: movement.map_err(|_| Fault::Damaged("movement"))?,
            unknown_requester: row.flag("unknown"),
            note,
        })
    }

    /// The party behind a payee of the requester; only such a party can be asked.
    async fn payer_of(
        &self,
        tx: &mut Tx<'_>,
        party: &str,
        payer: Option<&TransferReceiver>,
    ) -> Result<String, Fault> {
        // A typed value would be a look-up that a refusal forgets.
        let Some(TransferReceiver::PayeeId(saved)) = payer else {
            return Err(invalid("payer"));
        };
        let id = saved.to_string();
        let row = tx.optional::<PayeeById>((&id, party)).await?;
        let found = Payee::of(row.ok_or_else(not_found)?)?;
        let target = found.target_party.clone().filter(|_| found.usable());
        target.ok_or_else(unasked)
    }

    /// A wallet of the person that may receive.
    async fn receiving(&self, party: &str, id: &str) -> Result<Wallet, Fault> {
        let wallet = self.outside.by_id(id).await?;
        let wallet = wallet.filter(|w| w.wallet_id == id && w.owner == party && w.may_receive);
        wallet.ok_or_else(not_found)
    }

    async fn keep_note(
        &self,
        once: &Once,
        party: &str,
        note: Option<&str>,
    ) -> Result<Option<String>, Fault> {
        let Some(text) = note else { return Ok(None) };
        let key = once.derive(&self.keys, "note");
        let reference = self.outside.put_note(party, text, key).await?;
        kit_ids::PrivateTextId::parse(&reference).map_err(|_| Fault::Damaged("reference"))?;
        Ok(Some(reference))
    }

    pub(crate) async fn create_request_of(
        &self,
        tx: &mut <DbStore as Store>::Transaction<'_>,
        admitted: &Admitted<op::CreateRequest>,
        request: CreateRequestRequest,
    ) -> Result<CreateRequestResponse, Fault> {
        let wallet = request.wallet_id.to_string();
        let touches = Touches {
            wallet: Some(&wallet),
            amount: request.amount,
        };
        let party = self.party_of(admitted, touches).await?;
        let once = Once::of(&self.keys, admitted, &request)?;
        let payer_of_link = request.payer.is_none();
        if let Some(id) = once.take(tx).await? {
            let request = self
                .request_shown(&view_row(tx, &id, &party).await?)
                .await?;
            let link_code = request_code(&self.keys, &request.id.to_string(), payer_of_link);
            return Ok(CreateRequestResponse { request, link_code });
        }
        let note = note_text(request.note.as_ref())?;
        let today = self.outside.local_now().date;
        let due = request.due_date.map(|d| d.to_string());
        if due.as_ref().is_some_and(|due| *due < today) {
            return Err(invalid("due_date"));
        }
        // Without a payer the request is made as a link.
        let payer = match &request.payer {
            None => None,
            payer => Some(self.payer_of(tx, &party, payer.as_ref()).await?),
        };
        if payer.as_ref() == Some(&party) {
            return Err(invalid("payer"));
        }
        let wallet = self
            .receiving(&party, &request.wallet_id.to_string())
            .await?;
        let wrong = |a: Money| a.minor_units() <= 0 || a.currency() != wallet.currency;
        if request.amount.is_some_and(wrong) {
            return Err(invalid("amount"));
        }
        let note_ref = self.keep_note(&once, &party, note.as_deref()).await?;
        let id = new_request_id(once.derive(&self.keys, "request"))?;
        let rules = self.rules();
        let row = json!({
            "id": id, "requester_party_id": party, "requester_wallet_id": wallet.wallet_id,
            "origin": if payer.is_some() { "customer" } else { "link" },
            "payer_party_id": payer,
            "link_hash": payer.is_none().then(|| {
                format!("\\x{}", hex_of(link_hash(&self.keys, &link_code(&self.keys, &id))))
            }),
            "amount": request.amount.map(Money::minor_units),
            "currency": wallet.currency.code(), "note_ref": note_ref, "due_date": due,
            "lifetime": rules.request_lifetime.as_secs(),
        })
        .to_string();
        let limits = (
            i64::from(rules.requests_per_day),
            i64::from(rules.requests_per_receiver),
        );
        let stored = tx
            .optional::<AddRequest>((&row, limits.0, limits.1))
            .await?;
        match stored.as_ref().map(|(word,)| word.as_str()) {
            Some("stored") => {
                if let Some(payer) = &payer {
                    received(tx, &id, payer, "customer", request.amount).await?;
                }
            }
            Some("known") => {}
            other => return Err(refused(other.unwrap_or_default())),
        }
        once.keep(tx, &id).await?;
        let request = self
            .request_shown(&view_row(tx, &id, &party).await?)
            .await?;
        let link_code = request_code(&self.keys, &id, payer_of_link);
        Ok(CreateRequestResponse { request, link_code })
    }

    pub(crate) async fn list_requests_of(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::ListRequests>,
        request: ListRequestsRequest,
    ) -> Result<ListRequestsResponse, Fault> {
        let party = self.party_of(admitted, Touches::default()).await?;
        let size = match request.page_size {
            0 => 50,
            size => size.min(100),
        };
        let after = request.page_token.as_ref().map_or("", |t| t.as_str());
        let more = i64::from(size).saturating_add(1);
        let (party, as_payer) = (party.as_str(), request.received);
        let rows = ctx
            .read_boxed(|rx| {
                Box::pin(async move {
                    if as_payer {
                        rx.all::<RequestsReceived>((party, after, more)).await
                    } else {
                        rx.all::<RequestsSent>((party, after, more)).await
                    }
                })
            })
            .await?;
        let size = usize::try_from(size).unwrap_or(usize::MAX);
        let mut requests = Vec::new();
        for (row,) in rows.iter().take(size) {
            requests.push(self.request_shown(&Row::read(row)?).await?);
        }
        let next = requests.last().filter(|_| rows.len() > size);
        let next_page_token = next
            .map(|r| kit_contract::Token::accept(json!(r.id.to_string())))
            .transpose()
            .map_err(|_| Fault::Damaged("page"))?;
        Ok(ListRequestsResponse {
            requests,
            next_page_token,
        })
    }

    pub(crate) async fn request_row(
        &self,
        ctx: &mut Context,
        id: &str,
        party: &str,
    ) -> Result<Row, Fault> {
        let row = ctx
            .read_boxed(|rx| Box::pin(rx.optional::<RequestView>((id, party))))
            .await?;
        Row::read(&row.ok_or_else(not_found)?.0)
    }

    pub(crate) async fn remind_request_of(
        &self,
        tx: &mut <DbStore as Store>::Transaction<'_>,
        admitted: &Admitted<op::RemindRequest>,
        request: RemindRequestRequest,
    ) -> Result<RemindRequestResponse, Fault> {
        let party = self.party_of(admitted, Touches::default()).await?;
        let once = Once::of(&self.keys, admitted, &request)?;
        let id = request.request_id.to_string();
        if once.take(tx).await?.is_none() {
            let word = tx.optional::<RemindRow>((&id, &party)).await?;
            match word.as_ref().map(|(word,)| word.as_str()) {
                Some("done") => {}
                Some("limit") => return Err(TransferError::ReminderLimit.into()),
                other => return Err(refused(other.unwrap_or_default())),
            }
            let row = view_row(tx, &id, &party).await?;
            let amount = row.number("amount").ok().map(|_| row.money("amount"));
            received(tx, &id, row.text("payer")?, "customer", amount.transpose()?).await?;
            once.keep(tx, &id).await?;
        }
        let request = self
            .request_shown(&view_row(tx, &id, &party).await?)
            .await?;
        Ok(RemindRequestResponse { request })
    }

    pub(crate) async fn cancel_request_of(
        &self,
        tx: &mut <DbStore as Store>::Transaction<'_>,
        admitted: &Admitted<op::CancelRequest>,
        request: CancelRequestRequest,
    ) -> Result<CancelRequestResponse, Fault> {
        let party = self.party_of(admitted, Touches::default()).await?;
        let once = Once::of(&self.keys, admitted, &request)?;
        once.take(tx).await?;
        let id = request.request_id.to_string();
        let word = tx
            .optional::<CloseRequest>((&id, &party, "cancelled"))
            .await?;
        match word.as_ref().map(|(word,)| word.as_str()) {
            Some("done" | "same") => {}
            other => return Err(refused(other.unwrap_or_default())),
        }
        let request = self
            .request_shown(&view_row(tx, &id, &party).await?)
            .await?;
        Ok(CancelRequestResponse { request })
    }

    /// Marks requests whose time has passed, at most `page` of them.
    ///
    /// # Errors
    /// The database did not do the work.
    pub async fn expire_requests(
        &self,
        ctx: &mut Context,
        page: u16,
    ) -> Result<(), TransferRefusal> {
        let page = i32::from(page);
        self.boundaries.step_boundary(Boundary::new(
            "transfer.ExpireRequests",
            "expire_requests",
            Moment::BeforeChange,
        ));
        ctx.transaction_boxed(Cause::job("transfer.ExpireRequests"), |tx| {
            Box::pin(async move {
                tx.optional::<ExpireRequests>((page,)).await?;
                Ok::<_, Fault>(())
            })
        })
        .await?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use kit_contract::PersonalText;

    use super::note_text;
    use crate::TransferError;
    use crate::fault::Fault;

    // Verifies: TRF-076.
    #[test]
    fn a_note_has_at_most_140_characters_and_none_that_steer() {
        let read = |text: &str| note_text(Some(&PersonalText::new(text.to_owned())));
        let longest = "é".repeat(140);
        assert!(matches!(read(&longest), Ok(Some(text)) if text == longest));
        assert!(matches!(read(&format!("  {longest} ")), Ok(Some(_))));
        assert!(matches!(
            read(&"é".repeat(141)),
            Err(Fault::Own(TransferError::NoteTooLong))
        ));
        assert!(matches!(read("   "), Ok(None)) && matches!(note_text(None), Ok(None)));
        for steering in ["a\nb", "a\u{202e}b", "a\u{200b}b", "a\u{2066}b", "a\u{7}"] {
            assert!(read(steering).is_err(), "{steering:?}");
        }
    }
}
