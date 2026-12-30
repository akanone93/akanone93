// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Transfers to a number without a wallet (TRF-023 to TRF-026). The money is held by
//! movement; here the claim waits, is offered to the holder of the number, and ends once. An
//! offer and a refusal tell nothing about the sender.

use kit_contract::PersonalText;
use kit_db::{Cause, Context, Digest, Tx};
use kit_flow::{Boundary, Moment};
use kit_ids::{Instant, MovementId, OutsideAccountId, PartyId, QuoteId};
use kit_money::{Currency, Money};
use serde_json::json;

use crate::fault::{Fault, invalid, not_found};
use crate::load::hex_of;
use crate::module::TransferModule;
use crate::once::Once;
use crate::ports::{Endpoint, Outside, QuoteAsk, Wallet};
use crate::prepare::{Plan, Source};
use crate::queries::{ClaimMoved, ClaimOffers, ClaimQuote, MatchClaim};
use crate::records::code;
use crate::row::Row;
use crate::{
    TransferClaimWaiting, TransferContent, TransferContentRow, TransferError, TransferEvent,
    TransferRefusal,
};

/// A transfer that waits for this person, with what they are to confirm.
pub struct ClaimOffer {
    /// The movement that they decide with `movement.DecideApproval`.
    pub movement_id: MovementId,
    /// What they would get.
    pub amount: Money,
    /// Until when it waits.
    pub expires_at: Instant,
    /// The content of the act `payment_claim`.
    pub content: TransferContent,
}

/// A person with the keyed hashes of the numbers that are theirs now.
struct Holder {
    hashes: String,
    wallet: Wallet,
    name: String,
}

fn money(row: &Row) -> Result<Money, Fault> {
    let currency = Currency::parse(row.text("currency")?);
    let currency = currency.map_err(|_| Fault::Damaged("currency"))?;
    Ok(Money::new(currency, row.number("amount")?))
}

/// Writes what movement told about a claim, and `transfer.claimWaiting` when it begins.
pub(crate) async fn moved(
    tx: &mut Tx<'_>,
    quote: &str,
    movement: &str,
    state: &str,
    lifetime: core::time::Duration,
) -> Result<(), Fault> {
    let lifetime = i32::try_from(lifetime.as_secs()).map_err(|_| Fault::Damaged("lifetime"))?;
    let row = tx
        .optional::<ClaimMoved>((quote, movement, state, lifetime))
        .await?;
    let Some((row,)) = row.filter(|(row,)| !row.is_empty()) else {
        return Ok(());
    };
    let row = Row::read(&row)?;
    let receiver = OutsideAccountId::parse(row.text("ref")?);
    let deadline = Instant::parse(row.text("expires_at")?);
    let event = TransferEvent::ClaimWaiting(TransferClaimWaiting {
        movement_id: MovementId::parse(movement).map_err(|_| Fault::Damaged("movement"))?,
        receiver_ref: receiver.map_err(|_| Fault::Damaged("reference"))?,
        amount: money(&row)?,
        deadline: deadline.map_err(|_| Fault::Damaged("time"))?,
    });
    kit_events::write(tx, movement, &event).await?;
    Ok(())
}

impl<O: Outside> TransferModule<O> {
    fn number_hash(&self, phone: &str) -> [u8; 32] {
        self.keys.hash("claim", &[phone.as_bytes()])
    }

    /// The quote of `claim_transfer` for a number that nobody can be paid at directly. A
    /// hidden, a blocking and an unknown number are treated alike.
    pub(crate) async fn claim_plan(
        &self,
        party: &str,
        once: &Once,
        source: Source,
        phone: &str,
        amount: Money,
    ) -> Result<Plan, Fault> {
        if source.end.kind != "wallet" {
            return Err(TransferError::ReceiverNotReachable.into());
        }
        let sender = self.outside.person(party).await?;
        if sender.is_some_and(|p| p.phones.iter().any(|own| own == phone)) {
            return Err(invalid("receiver"));
        }
        let hash = self.number_hash(phone);
        let key = self
            .keys
            .short("number", &[&once.derive(&self.keys, "number"), &hash]);
        let reference = self.outside.put_phone(party, phone, key).await?;
        OutsideAccountId::parse(&reference).map_err(|_| Fault::Damaged("reference"))?;
        Ok(Plan {
            ask: QuoteAsk {
                network_reference: None,
                movement_type: "claim_transfer".to_owned(),
                source: source.end,
                destination: Endpoint {
                    kind: "phone".to_owned(),
                    reference: reference.clone(),
                },
                amount,
            },
            received: amount.currency(),
            payee: None,
            check: None,
            next_batch: None,
            claim: Some((reference, hash)),
            remit: None,
        })
    }

    /// Keeps whom a claim quote is for.
    pub(crate) async fn record_claim(
        &self,
        ctx: &mut Context,
        quote: &str,
        (reference, hash): &(String, [u8; 32]),
    ) -> Result<(), Fault> {
        let (reference, hash) = (reference.as_str(), Digest::new(*hash));
        self.boundaries.step_boundary(Boundary::new(
            "transfer.Prepare",
            "record_claim",
            Moment::BeforeChange,
        ));
        ctx.transaction_boxed(Cause::operation("transfer.Prepare"), |tx| {
            Box::pin(async move {
                tx.run::<ClaimQuote>((quote, reference, hash)).await?;
                Ok::<_, Fault>(())
            })
        })
        .await
    }

    /// The numbers that are this person's now, where they may receive. A number that has
    /// gone to another person counts for that person only.
    async fn holder(&self, party: &str) -> Result<Option<Holder>, Fault> {
        let person = self.outside.person(party).await?;
        let Some(person) = person.filter(|p| p.party_id == party) else {
            return Ok(None);
        };
        let wallet = person.wallet.filter(|w| w.owner == party && w.may_receive);
        let Some(wallet) = wallet else {
            return Ok(None);
        };
        let mut hashes = Vec::new();
        for phone in person.phones.iter().take(5) {
            let now = self.outside.by_phone(phone).await?;
            if now.is_some_and(|now| now.party_id == party) {
                hashes.push(hex_of(self.number_hash(phone)));
            }
        }
        Ok(Some(Holder {
            hashes: json!(hashes).to_string(),
            wallet,
            name: person.name,
        }))
    }

    /// The answer to `movement` who the claimant is (TRF-024): whether this person holds the
    /// number of the waiting claim now.
    ///
    /// # Errors
    /// `ClaimNotOpen` for the holder of a claim that has ended; not found for everyone else.
    pub async fn may_claim(
        &self,
        ctx: &mut Context,
        movement: MovementId,
        party: PartyId,
    ) -> Result<(), TransferRefusal> {
        let (movement, party) = (movement.to_string(), party.to_string());
        let holder = self.holder(&party).await?.ok_or_else(not_found)?;
        let currency = holder.wallet.currency.code();
        let (movement, party, hashes) = (&*movement, &*party, &*holder.hashes);
        self.boundaries.step_boundary(Boundary::new(
            "transfer.MayClaim",
            "may_claim",
            Moment::BeforeChange,
        ));
        let word = ctx
            .transaction_boxed(Cause::operation("transfer.MayClaim"), |tx| {
                Box::pin(async move {
                    let word = tx
                        .optional::<MatchClaim>((movement, party, currency, hashes))
                        .await?;
                    Ok::<_, Fault>(word)
                })
            })
            .await?;
        match word.as_ref().map(|(word,)| word.as_str()) {
            Some("open") => Ok(()),
            Some("closed") => Err(Fault::from(TransferError::ClaimNotOpen).into()),
            _ => Err(not_found().into()),
        }
    }

    /// The transfers that wait for this person, with the content that they confirm.
    ///
    /// # Errors
    /// The database or another part did not do the work.
    pub async fn claim_offers(
        &self,
        ctx: &mut Context,
        party: PartyId,
    ) -> Result<Vec<ClaimOffer>, TransferRefusal> {
        let party = party.to_string();
        let Some(holder) = self.holder(&party).await? else {
            return Ok(Vec::new());
        };
        let currency = holder.wallet.currency.code();
        let (party, hashes) = (&*party, &*holder.hashes);
        let rows = ctx
            .read_boxed(|rx| Box::pin(rx.all::<ClaimOffers>((hashes, party, currency))))
            .await
            .map_err(Fault::from)?;
        let offers = rows.iter().map(|(row,)| offer(&Row::read(row)?, &holder));
        Ok(offers.collect::<Result<_, Fault>>()?)
    }

    /// The claim of a quote ended without the money moving on.
    pub(crate) async fn claim_ended(
        &self,
        ctx: &mut Context,
        quote: &str,
        movement: &str,
        state: &str,
    ) -> Result<(), Fault> {
        let lifetime = self.rules().claim_lifetime;
        self.boundaries.step_boundary(Boundary::new(
            "transfer.MovementEvent",
            "claim_ended",
            Moment::BeforeChange,
        ));
        ctx.transaction_boxed(Cause::operation("transfer.MovementEvent"), |tx| {
            Box::pin(moved(tx, quote, movement, state, lifetime))
        })
        .await
    }

    /// The movement waits for the claim: the claim opens and the number is told (TRF-023).
    ///
    /// # Errors
    /// The database did not do the work.
    pub async fn movement_waiting(
        &self,
        ctx: &mut Context,
        quote: QuoteId,
        movement: MovementId,
    ) -> Result<(), TransferRefusal> {
        self.movement_created(ctx, quote, movement).await?;
        let lifetime = self.rules().claim_lifetime;
        let (quote, movement) = (quote.to_string(), movement.to_string());
        let (quote, movement) = (quote.as_str(), movement.as_str());
        self.boundaries.step_boundary(Boundary::new(
            "transfer.MovementWaiting",
            "movement_waiting",
            Moment::BeforeChange,
        ));
        ctx.transaction_boxed(Cause::operation("transfer.MovementWaiting"), |tx| {
            Box::pin(moved(tx, quote, movement, "waiting", lifetime))
        })
        .await?;
        Ok(())
    }
}

fn offer(row: &Row, holder: &Holder) -> Result<ClaimOffer, Fault> {
    let amount = money(row)?;
    let movement = MovementId::parse(row.text("movement")?);
    let expires_at = Instant::parse(row.text("expires_at")?);
    let expires_at = expires_at.map_err(|_| Fault::Damaged("time"))?;
    let shown = |key: &str, kind: &str, value: String| {
        Ok::<_, Fault>(TransferContentRow {
            key: code(key)?,
            r#type: code(kind)?,
            value: PersonalText::new(value),
        })
    };
    let value = format!("{} {}", amount.to_decimal_text(), amount.currency().code());
    Ok(ClaimOffer {
        movement_id: movement.map_err(|_| Fault::Damaged("movement"))?,
        amount,
        expires_at,
        content: TransferContent {
            version: code("1")?,
            act: code("payment_claim")?,
            rows: vec![
                shown("amount", "amount", value)?,
                shown("to_account", "account", holder.wallet.number.clone())?,
                shown("to_name", "name", holder.name.clone())?,
            ],
            r#ref: code(row.text("quote")?)?,
            hash: None,
            until: expires_at,
        },
    })
}
