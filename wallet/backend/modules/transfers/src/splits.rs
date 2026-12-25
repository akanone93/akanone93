// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Splits (TRF-067, TRF-068). Each share of another person is a money request. The database
//! holds that the shares add up, and stores all of a split or none.

use kit_contract::{Admitted, DbStore, Store, UuidText};
use kit_db::Tx;
use kit_ids::{PartyId, PaymentRequestId};
use kit_money::{Currency, Money};
use serde_json::{Value, json};

use crate::fault::{Fault, invalid, not_found};
use crate::module::{TransferModule, customer};
use crate::once::Once;
use crate::ports::{Outside, Wallet};
use crate::queries::{AddSplit, CloseSplit, SplitView};
use crate::records::{code, uuid};
use crate::requests::{new_request_id, received};
use crate::row::Row;
use crate::{
    CloseSplitRequest, CloseSplitResponse, CreateSplitRequest, CreateSplitResponse, TransferError,
    TransferShare, TransferSplit, TransferSplitMode, op,
};

/// The rows of the shares, and the requests to tell about.
type Shares<'a> = (Vec<Value>, Vec<(String, &'a str, Money)>);

/// The parts of a total by position. Position 1 takes the rounding difference.
fn amounts(request: &CreateSplitRequest) -> Result<Vec<i64>, Fault> {
    let total = request.total.minor_units();
    let currency = request.total.currency();
    let people = i64::try_from(request.shares.len()).unwrap_or(i64::MAX);
    if !(2..=30).contains(&people) || total <= 0 {
        return Err(TransferError::SplitInvalid.into());
    }
    let parts: Option<Vec<i64>> = match request.mode {
        TransferSplitMode::Equal => {
            let each = total.checked_div(people).unwrap_or(0);
            let others = each.checked_mul(people.saturating_sub(1));
            let first = others.and_then(|others| total.checked_sub(others));
            let given = request.shares.iter().any(|s| s.amount.is_some());
            first.filter(|_| !given).map(|first| {
                let rest = request.shares.iter().skip(1).map(|_| each);
                core::iter::once(first).chain(rest).collect()
            })
        }
        TransferSplitMode::Individual => request
            .shares
            .iter()
            .map(|s| s.amount.filter(|a| a.currency() == currency))
            .map(|a| a.map(Money::minor_units))
            .collect(),
    };
    let parts = parts.ok_or(TransferError::SplitInvalid)?;
    let sum = parts.iter().try_fold(0_i64, |sum, p| sum.checked_add(*p));
    if sum != Some(total) || parts.iter().any(|p| *p <= 0) {
        return Err(TransferError::SplitInvalid.into());
    }
    Ok(parts)
}

/// The people of a split, each once.
fn people(request: &CreateSplitRequest) -> Result<Vec<String>, Fault> {
    let mut found = Vec::new();
    for share in &request.shares {
        let party = share.party_id.ok_or(TransferError::SplitInvalid)?;
        let party = party.to_string();
        if found.contains(&party) {
            return Err(TransferError::SplitInvalid.into());
        }
        found.push(party);
    }
    Ok(found)
}

async fn view(tx: &mut Tx<'_>, id: &str, party: &str) -> Result<TransferSplit, Fault> {
    let row = tx.optional::<SplitView>((id, party)).await?;
    let row = Row::read(&row.ok_or_else(not_found)?.0)?;
    let currency = row.text("currency")?;
    let currency = Currency::parse(currency).map_err(|_| Fault::Damaged("currency"))?;
    let shares = row.list("shares")?;
    let shares = shares.iter().map(|share| {
        let request = share.maybe("request").map(PaymentRequestId::parse);
        Ok(TransferShare {
            party_id: Some(
                PartyId::parse(share.text("party")?).map_err(|_| Fault::Damaged("party"))?,
            ),
            amount: Some(Money::new(currency, share.number("amount")?)),
            state: Some(code(share.text("state")?)?),
            request_id: request.transpose().map_err(|_| Fault::Damaged("request"))?,
        })
    });
    Ok(TransferSplit {
        id: UuidText::parse(id).map_err(|_| Fault::Damaged("split"))?,
        total: row.money("total")?,
        shares: shares.collect::<Result<_, Fault>>()?,
        closed: row.flag("closed"),
    })
}

impl<O: Outside> TransferModule<O> {
    /// The wallet of the owner that the shares are paid into.
    async fn split_wallet(&self, party: &str, currency: Currency) -> Result<Wallet, Fault> {
        let person = self.outside.person(party).await?;
        let person = person.filter(|p| p.party_id == party);
        let wallet = person.and_then(|p| p.wallet);
        let wallet = wallet.filter(|w| w.owner == party && w.may_receive && w.currency == currency);
        wallet.ok_or_else(|| invalid("total"))
    }

    /// The shares as they are stored; that of another person with its request.
    fn shares<'a>(
        &self,
        id: &str,
        wallet: &Wallet,
        people: &'a [String],
        amounts: &[i64],
    ) -> Result<Shares<'a>, Fault> {
        let lifetime = self.rules().request_lifetime.as_secs();
        let owner = wallet.owner.as_str();
        let mut shares = Vec::new();
        let mut asked = Vec::new();
        for ((position, payer), amount) in (1_i32..).zip(people).zip(amounts) {
            let mut share = json!({"position": position, "party_id": payer, "amount": amount});
            if payer != owner {
                let key = [id.as_bytes(), payer.as_bytes()];
                let request_id = new_request_id(self.keys.short("share", &key))?;
                let row = json!({
                    "id": request_id, "requester_party_id": owner,
                    "requester_wallet_id": wallet.wallet_id, "origin": "split",
                    "payer_party_id": payer, "amount": amount,
                    "currency": wallet.currency.code(), "split_id": id, "lifetime": lifetime,
                });
                if let Some(fields) = share.as_object_mut() {
                    fields.insert("request".to_owned(), row);
                }
                let money = Money::new(wallet.currency, *amount);
                asked.push((request_id, payer.as_str(), money));
            }
            shares.push(share);
        }
        Ok((shares, asked))
    }

    pub(crate) async fn create_split_of(
        &self,
        tx: &mut <DbStore as Store>::Transaction<'_>,
        admitted: &Admitted<op::CreateSplit>,
        request: CreateSplitRequest,
    ) -> Result<CreateSplitResponse, Fault> {
        let party = customer(admitted)?;
        let once = Once::of(&self.keys, admitted, &request)?;
        if let Some(id) = once.take(tx).await? {
            let split = view(tx, &id, &party).await?;
            return Ok(CreateSplitResponse { split });
        }
        let amounts = amounts(&request)?;
        let people = people(&request)?;
        let wallet = self.split_wallet(&party, request.total.currency()).await?;
        let id = uuid(once.derive(&self.keys, "split"))?.as_str().to_owned();
        let (shares, asked) = self.shares(&id, &wallet, &people, &amounts)?;
        let rules = self.rules();
        let row = json!({
            "id": id, "owner_party_id": party,
            "source_movement_id": request.source_movement_id.map(|m| m.to_string()),
            "total": request.total.minor_units(), "currency": wallet.currency.code(),
            "mode": request.mode.code(), "shares": Value::Array(shares),
        })
        .to_string();
        let day = i64::from(rules.requests_per_day);
        let each = i64::from(rules.requests_per_receiver);
        let stored = tx.optional::<AddSplit>((&row, day, each)).await?;
        match stored.as_ref().map(|(word,)| word.as_str()) {
            Some("stored") => {
                for (request_id, payer, amount) in &asked {
                    received(tx, request_id, payer, "split", Some(*amount)).await?;
                }
            }
            Some("known") => {}
            Some("limit") => return Err(TransferError::RequestLimit.into()),
            Some("unknown") => return Err(TransferError::ReceiverNotReachable.into()),
            _ => return Err(TransferError::SplitInvalid.into()),
        }
        once.keep(tx, &id).await?;
        let split = view(tx, &id, &party).await?;
        Ok(CreateSplitResponse { split })
    }

    pub(crate) async fn close_split_of(
        &self,
        tx: &mut <DbStore as Store>::Transaction<'_>,
        admitted: &Admitted<op::CloseSplit>,
        request: CloseSplitRequest,
    ) -> Result<CloseSplitResponse, Fault> {
        let party = customer(admitted)?;
        let once = Once::of(&self.keys, admitted, &request)?;
        once.take(tx).await?;
        let id = request.split_id.as_str();
        let closed = tx.optional::<CloseSplit>((id, &party)).await?;
        if !closed.is_some_and(|(found,)| found) {
            return Err(not_found());
        }
        let split = view(tx, id, &party).await?;
        Ok(CloseSplitResponse { split })
    }
}
