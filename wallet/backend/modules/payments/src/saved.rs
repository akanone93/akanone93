// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Saved billers (PMT-040) and favourite numbers (PMT-054). An entry of another person is
//! as if it did not exist.

use kit_contract::{Admitted, Masked, PersonalText, Wire};
use kit_db::{Cause, Context, Tx};
use kit_flow::{Boundary, Moment};
use kit_ids::SavedBillerId;

use crate::check::payable;
use crate::fault::{Fault, invalid, not_found};
use crate::fields::{mask, reference};
use crate::module::{PaymentModule, Reading, customer};
use crate::once::{Once, answer};
use crate::ports::{Operator, Outside};
use crate::queries::{
    FavouriteList, FavouriteOne, FavouriteRoom, InsertFavourite, InsertSaved, RemoveFavouriteRow,
    RemoveSaved, SavedList, SavedOne,
};
use crate::records::{code, row, uuid};
use crate::{
    ListSavedBillersResponse, PaymentError, PaymentFavourite, PaymentSavedBiller,
    RemoveBillerRequest, RemoveBillerResponse, RemoveFavouriteRequest, RemoveFavouriteResponse,
    SaveBillerRequest, SaveBillerResponse, SaveFavouriteRequest, SaveFavouriteResponse, op,
};

const SAVE: &str = "payment.SaveBiller";
const FAVOURITE: &str = "payment.SaveFavourite";

/// A phone number in the international form.
pub(crate) fn number(text: &str) -> Result<&str, Fault> {
    let fits = text.strip_prefix('+').is_some_and(|digits| {
        (8..=15).contains(&digits.len()) && digits.bytes().all(|b| b.is_ascii_digit())
    });
    fits.then_some(text).ok_or_else(|| invalid("number"))
}

/// The operator of an answer about this number; the number itself names none (PMT-050).
fn named(found: Option<Operator>, phone: &str) -> Result<String, Fault> {
    let found = found.ok_or(PaymentError::OperatorNotFound)?;
    if found.number != phone || code(&found.code).is_err() {
        return Err(PaymentError::BillerNoAnswer.into());
    }
    Ok(found.code)
}

type SavedRow = <SavedOne as kit_db::Query>::Row;
type FavouriteRow = <FavouriteOne as kit_db::Query>::Row;

fn shown(text: &str) -> Result<Masked, Fault> {
    Masked::parse(text).map_err(|_| Fault::Damaged("masked"))
}

fn saved(row: SavedRow, nickname: Option<String>) -> Result<PaymentSavedBiller, Fault> {
    let (id, biller, masked, _, reminders) = row;
    Ok(PaymentSavedBiller {
        saved_id: SavedBillerId::parse(&id).map_err(|_| Fault::Damaged("saved biller"))?,
        biller_id: biller.parse().map_err(|_| Fault::Damaged("biller"))?,
        reference_masked: shown(&masked)?,
        nickname: nickname.map(PersonalText::new),
        reminders,
        auto_pay: None,
    })
}

fn favourite(row: FavouriteRow, nickname: Option<String>) -> Result<PaymentFavourite, Fault> {
    let (id, masked, _, operator) = row;
    Ok(PaymentFavourite {
        favourite_id: uuid(*id.as_bytes())?,
        number_masked: shown(&masked)?,
        nickname: nickname.map(PersonalText::new),
        operator_code: code(&operator)?,
    })
}

impl<O: Outside> PaymentModule<O> {
    /// The note reference of a nickname.
    async fn keep_nickname(
        &self,
        party: &str,
        nickname: Option<&PersonalText>,
        key: [u8; 16],
    ) -> Result<Option<String>, Fault> {
        let Some(nickname) = nickname else {
            return Ok(None);
        };
        let text = nickname.reveal_for(&Reading).as_str();
        Ok(Some(self.outside.put_note(party, text, key).await?))
    }

    /// The texts of the nickname references, read in one call.
    async fn nicknames(&self, refs: &[Option<&str>]) -> Result<Vec<Option<String>>, Fault> {
        let wanted: Vec<&str> = refs.iter().filter_map(|r| *r).collect();
        let found = if wanted.is_empty() {
            Vec::new()
        } else {
            self.outside.notes(&wanted).await?
        };
        if found.len() != wanted.len() {
            return Err(Fault::Damaged("notes"));
        }
        let mut found = found.into_iter();
        Ok(refs
            .iter()
            .map(|r| r.and_then(|_| found.next().flatten()))
            .collect())
    }

    pub(crate) async fn save(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::SaveBiller>,
        request: SaveBillerRequest,
    ) -> Result<SaveBillerResponse, Fault> {
        let party = customer(admitted)?;
        let once = Once::of(&self.keys, admitted, &request)?;
        if let Some(first) = self.begin(ctx, &once, SAVE).await? {
            return answer(&first);
        }
        let biller = self.biller_of(ctx, request.biller_id).await?;
        payable(&biller)?;
        let values = reference(&biller.shown.fields, &request.values)?;
        let id = biller.shown.biller_id.to_string();
        let hash = self.reference_hash(&id, &values.identity);
        let held =
            self.outside
                .put_reference(&party, &values.whole, once.derive(&self.keys, "reference"));
        let held = held.await?;
        let note_key = once.derive(&self.keys, "nickname");
        let note = self
            .keep_nickname(&party, request.nickname.as_ref(), note_key)
            .await?;
        let new = SavedBillerId::new(&*self.clock, &*self.random).to_string();
        let (party, id, new) = (party.as_str(), id.as_str(), new.as_str());
        let (held, note, shown) = (held.as_str(), note.as_deref(), values.masked.as_str());
        let reminders = request.reminders;
        self.boundaries
            .step_boundary(Boundary::new(SAVE, "save", Moment::BeforeChange));
        let entry = ctx
            .transaction_boxed(Cause::operation(SAVE), |tx| {
                Box::pin(async move {
                    let params = (new, party, id, held, hash, shown, note, reminders);
                    tx.run::<InsertSaved>(params).await?;
                    let entry = tx.optional::<SavedOne>((party, id, hash)).await?;
                    entry.ok_or(Fault::Damaged("saved biller"))
                })
            })
            .await?;
        let nickname = self.nicknames(&[entry.3.as_deref()]).await?;
        let response = SaveBillerResponse {
            saved: saved(entry, nickname.into_iter().next().flatten())?,
        };
        self.keep_answer(ctx, &once, SAVE, &response).await?;
        Ok(response)
    }

    /// Keeps the answer of a request whose work is done.
    pub(crate) async fn keep_answer<A: Wire>(
        &self,
        ctx: &mut Context,
        once: &Once,
        name: &'static str,
        response: &A,
    ) -> Result<(), Fault> {
        let text = response.write().to_string();
        let text = text.as_str();
        self.boundaries
            .step_boundary(Boundary::new(name, "keep_answer", Moment::BeforeChange));
        ctx.transaction_boxed(Cause::operation(name), |tx| {
            Box::pin(async move {
                once.keep(tx, text).await?;
                Ok::<_, Fault>(())
            })
        })
        .await
    }

    pub(crate) async fn list_saved(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::ListSavedBillers>,
    ) -> Result<ListSavedBillersResponse, Fault> {
        let party = customer(admitted)?;
        let party = party.as_str();
        let rules = self.rules();
        let (most, favourites) = (
            i64::from(rules.saved_list_max),
            i64::from(rules.favourite_list_max),
        );
        let (billers, numbers) = ctx
            .read_boxed(|rx| {
                Box::pin(async move {
                    let billers = rx.all::<SavedList>((party, most)).await?;
                    let numbers = rx.all::<FavouriteList>((party, favourites)).await?;
                    Ok::<_, Fault>((billers, numbers))
                })
            })
            .await?;
        let mut autos = self.auto_views(ctx, party, None).await?;
        let refs: Vec<Option<&str>> = billers
            .iter()
            .map(|b| b.3.as_deref())
            .chain(numbers.iter().map(|n| n.2.as_deref()))
            .collect();
        let mut names = self.nicknames(&refs).await?.into_iter();
        let mut next = || names.next().flatten();
        Ok(ListSavedBillersResponse {
            billers: billers
                .into_iter()
                .map(|row| {
                    let auto_pay = autos.remove(&row.0);
                    saved(row, next()).map(|entry| PaymentSavedBiller { auto_pay, ..entry })
                })
                .collect::<Result<_, Fault>>()?,
            favourites: numbers
                .into_iter()
                .map(|row| favourite(row, next()))
                .collect::<Result<_, Fault>>()?,
        })
    }

    pub(crate) async fn forget_biller(
        &self,
        tx: &mut Tx<'_>,
        admitted: &Admitted<op::RemoveBiller>,
        request: RemoveBillerRequest,
    ) -> Result<RemoveBillerResponse, Fault> {
        let party = customer(admitted)?;
        let once = Once::of(&self.keys, admitted, &request)?;
        if let Some(first) = once.take(tx).await? {
            return answer(&first);
        }
        let id = request.saved_id.to_string();
        if tx.run::<RemoveSaved>((&id, &party)).await? == 0 {
            return Err(not_found());
        }
        let response = RemoveBillerResponse {
            saved_id: request.saved_id,
        };
        once.keep(tx, &response.write().to_string()).await?;
        Ok(response)
    }

    pub(crate) async fn keep_favourite(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::SaveFavourite>,
        request: SaveFavouriteRequest,
    ) -> Result<SaveFavouriteResponse, Fault> {
        let party = customer(admitted)?;
        let once = Once::of(&self.keys, admitted, &request)?;
        if let Some(first) = self.begin(ctx, &once, FAVOURITE).await? {
            return answer(&first);
        }
        let phone = number(request.number.reveal_for(&Reading).as_str())?;
        self.count_check(ctx, &party, once.derive(&self.keys, "check"))
            .await?;
        let operator = self.operator(phone).await?;
        let hash = self.number_hash(&party, phone);
        let key = once.derive(&self.keys, "number");
        let held = self.outside.put_reference(&party, phone, key).await?;
        let note_key = once.derive(&self.keys, "nickname");
        let note = self
            .keep_nickname(&party, request.nickname.as_ref(), note_key)
            .await?;
        let id = row(uuid(once.derive(&self.keys, "favourite"))?.as_str())?;
        let max = i32::try_from(self.rules().favourites_max).unwrap_or(0);
        let shown = mask(phone);
        let (party, held, note) = (party.as_str(), held.as_str(), note.as_deref());
        let (shown, operator) = (shown.as_str(), operator.as_str());
        self.boundaries.step_boundary(Boundary::new(
            FAVOURITE,
            "keep_favourite",
            Moment::BeforeChange,
        ));
        let entry = ctx
            .transaction_boxed(Cause::operation(FAVOURITE), |tx| {
                Box::pin(async move {
                    let room = tx.all::<FavouriteRoom>((party, hash, max)).await?;
                    if !room.first().is_some_and(|(room,)| *room) {
                        return Err(invalid("number"));
                    }
                    let params = (id, party, held, hash, shown, note, operator);
                    tx.run::<InsertFavourite>(params).await?;
                    let entry = tx.optional::<FavouriteOne>((party, hash)).await?;
                    entry.ok_or(Fault::Damaged("favourite"))
                })
            })
            .await?;
        let nickname = self.nicknames(&[entry.2.as_deref()]).await?;
        let response = SaveFavouriteResponse {
            favourite: favourite(entry, nickname.into_iter().next().flatten())?,
        };
        self.keep_answer(ctx, &once, FAVOURITE, &response).await?;
        Ok(response)
    }

    pub(crate) fn number_hash(&self, party: &str, phone: &str) -> kit_db::Digest {
        let hashed: [&[u8]; 2] = [party.as_bytes(), phone.as_bytes()];
        kit_db::Digest::new(self.keys.hash("number", &hashed))
    }

    /// The operator that `biller.ValidateReference` names for this number (PMT-050).
    pub(crate) async fn operator(&self, phone: &str) -> Result<String, Fault> {
        let rules = self.rules();
        let found = crate::check::within(&rules, self.outside.operator_of(phone)).await?;
        named(found, phone)
    }

    pub(crate) async fn forget_favourite(
        &self,
        tx: &mut Tx<'_>,
        admitted: &Admitted<op::RemoveFavourite>,
        request: RemoveFavouriteRequest,
    ) -> Result<RemoveFavouriteResponse, Fault> {
        let party = customer(admitted)?;
        let once = Once::of(&self.keys, admitted, &request)?;
        if let Some(first) = once.take(tx).await? {
            return answer(&first);
        }
        let id = row(request.favourite_id.as_str())?;
        if tx.run::<RemoveFavouriteRow>((id, &party)).await? == 0 {
            return Err(not_found());
        }
        let response = RemoveFavouriteResponse {
            favourite_id: request.favourite_id,
        };
        once.keep(tx, &response.write().to_string()).await?;
        Ok(response)
    }
}

#[cfg(test)]
mod tests {
    use super::{Operator, named};
    use crate::PaymentError;
    use crate::fault::Fault;

    // Verifies: PMT-050.
    #[test]
    fn the_operator_comes_from_the_answer_about_this_number_alone() {
        let answer = |number: &str, code: &str| {
            let operator = Operator {
                number: number.to_owned(),
                code: code.to_owned(),
            };
            named(Some(operator), "+999911000001")
        };
        assert!(matches!(answer("+999911000001", "tele"), Ok(code) if code == "tele"));
        assert!(matches!(
            named(None, "+999911000001"),
            Err(Fault::Own(PaymentError::OperatorNotFound))
        ));
        for (number, code) in [("+999911000002", "tele"), ("+999911000001", "te le")] {
            assert!(matches!(
                answer(number, code),
                Err(Fault::Own(PaymentError::BillerNoAnswer))
            ));
        }
    }
}
