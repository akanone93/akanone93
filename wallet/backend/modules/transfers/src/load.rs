// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The payee of what was found, and a saved payee against what its receiver is now
//! (TRF-001, TRF-002, TRF-029).

use core::fmt::Write as _;

use kit_contract::EntityRef;
use kit_db::{Cause, Context, Digest};
use kit_flow::{Boundary, Moment};
use kit_ids::{OutsideAccountId, PartyId, PayeeId};

use crate::fault::{Fault, invalid, not_found};
use crate::module::TransferModule;
use crate::once::Once;
use crate::ports::{Outside, Wallet};
use crate::queries::{ChangeTarget, DropCheck, InsertPayee, PayeeByHash, PayeeById};
use crate::receiver::{Described, Details, Found, Target};
use crate::records::Payee;
use crate::{TransferError, TransferEvent, TransferPayeeAdded, TransferPayeeKind};

impl<O: Outside> TransferModule<O> {
    pub(crate) fn value_hash(&self, described: &Described) -> [u8; 32] {
        let [first, second] = &described.parts;
        let kind = described.kind.code().as_bytes();
        let parts: [&[u8]; 3] = [kind, first.as_bytes(), second.as_bytes()];
        self.keys.hash("value", &parts)
    }

    pub(crate) async fn row(
        &self,
        ctx: &mut Context,
        party: &str,
        id: &str,
    ) -> Result<Payee, Fault> {
        let row = ctx
            .read_boxed(|rx| Box::pin(async move { rx.optional::<PayeeById>((id, party)).await }))
            .await?;
        Payee::of(row.ok_or_else(not_found)?)
    }

    /// The payee for what was found, created where the list has none (TRF-001, TRF-002).
    pub(crate) async fn payee_of(
        &self,
        ctx: &mut Context,
        party: &str,
        once: &Once,
        found: Found,
        saved: bool,
    ) -> Result<Target, Fault> {
        let described = found.describe()?;
        let hash = Digest::new(self.value_hash(&described));
        let (details, wallet, target_party) = match found {
            Found::Own(_) => return Err(invalid("receiver")),
            Found::Person { person, wallet, .. } => {
                let id = person.party_id;
                (Details::Person(id.clone()), Some(wallet), Some(id))
            }
            Found::Wallet { wallet, .. } => {
                let owner = wallet.owner.clone();
                (Details::Person(owner.clone()), Some(wallet), Some(owner))
            }
            Found::Account { account, .. } => (Details::Account(account), None, None),
        };
        let held = self.held(ctx, party, hash).await?;
        let external = match (&held, &details) {
            (None, Details::Account(account)) => {
                let key = self
                    .keys
                    .short("account", &[&once.derive(&self.keys, "account")]);
                let reference = self
                    .outside
                    .put_external_account(party, account, key)
                    .await?;
                OutsideAccountId::parse(&reference).map_err(|_| Fault::Damaged("reference"))?;
                Some(reference)
            }
            // The database checks a new row even where the payee is there already.
            (Some(payee), _) => payee.external_ref.clone(),
            _ => None,
        };
        let new = NewPayee {
            id: PayeeId::new(&*self.clock, &*self.random).to_string(),
            hash,
            described,
            target_party,
            target_wallet: wallet.as_ref().map(|w| w.wallet_id.clone()),
            external,
            saved,
        };
        let payee = self.put(ctx, party, &new).await?;
        Ok(Target {
            payee,
            details,
            wallet,
        })
    }

    async fn held(
        &self,
        ctx: &mut Context,
        party: &str,
        hash: Digest,
    ) -> Result<Option<Payee>, Fault> {
        self.boundaries.step_boundary(Boundary::new(
            "transfer.AddPayee",
            "held",
            Moment::BeforeChange,
        ));
        let row = ctx
            .transaction_boxed(Cause::operation("transfer.AddPayee"), |tx| {
                Box::pin(
                    async move { Ok::<_, Fault>(tx.optional::<PayeeByHash>((party, hash)).await?) },
                )
            })
            .await?;
        row.map(Payee::of).transpose()
    }

    /// Adds the payee, or gives the one that is there with the target of now.
    async fn put(&self, ctx: &mut Context, party: &str, new: &NewPayee) -> Result<Payee, Fault> {
        let owner = PartyId::parse(party).map_err(|_| Fault::Damaged("party"))?;
        let payee_id = PayeeId::parse(&new.id).map_err(|_| Fault::Damaged("payee"))?;
        // The name by which a payment to this payee is judged: a rule on young payees needs it.
        let receiver = new.target_party.as_ref().or(new.external.as_ref());
        let receiver = receiver.map(|id| EntityRef::parse(id)).transpose();
        let receiver = receiver.map_err(|_| Fault::Damaged("payee"))?;
        self.boundaries.step_boundary(Boundary::new(
            "transfer.AddPayee",
            "put",
            Moment::BeforeChange,
        ));
        let row = ctx
            .transaction_boxed(Cause::operation("transfer.AddPayee"), |tx| {
                let receiver = receiver.clone();
                Box::pin(async move {
                    let d = &new.described;
                    let added = tx
                        .run::<InsertPayee>((
                            &new.id,
                            party,
                            d.kind.code(),
                            new.hash,
                            new.target_party.as_deref(),
                            new.target_wallet.as_deref(),
                            new.external.as_deref(),
                            d.bank_code.as_deref(),
                            &d.masked,
                            new.saved,
                        ))
                        .await?;
                    if added > 0 {
                        let event = TransferEvent::PayeeAdded(TransferPayeeAdded {
                            payee_id,
                            party_id: owner,
                            kind: d.kind,
                            receiver_ref: receiver,
                        });
                        kit_events::write(tx, &new.id, &event).await?;
                    }
                    let held = tx.optional::<PayeeByHash>((party, new.hash)).await?;
                    let held = Payee::of(held.ok_or(Fault::Damaged("payee"))?)?;
                    let moved = held.target_party != new.target_party
                        || held.target_wallet != new.target_wallet;
                    if moved && held.usable() {
                        tx.run::<ChangeTarget>((
                            &held.id,
                            new.target_party.as_deref(),
                            new.target_wallet.as_deref(),
                            held.external_ref.as_deref(),
                            &d.masked,
                        ))
                        .await?;
                    }
                    Ok::<_, Fault>(tx.optional::<PayeeByHash>((party, new.hash)).await?)
                })
            })
            .await?;
        Payee::of(row.ok_or(Fault::Damaged("payee"))?)
    }

    /// A payee of the sender, checked against what its receiver is now (TRF-029).
    pub(crate) async fn load(
        &self,
        ctx: &mut Context,
        party: &str,
        id: &str,
    ) -> Result<Target, Fault> {
        let payee = self.row(ctx, party, id).await?;
        if !payee.usable() {
            return Err(TransferError::PayeeNotUsable.into());
        }
        match payee.kind {
            TransferPayeeKind::Customer => self.load_customer(ctx, party, payee).await,
            TransferPayeeKind::Wallet => self.load_wallet(ctx, party, payee).await,
            TransferPayeeKind::BankAccount | TransferPayeeKind::Alias => {
                self.load_account(payee).await
            }
            TransferPayeeKind::Abroad => Err(crate::fault::unbuilt()),
        }
    }

    async fn load_customer(
        &self,
        ctx: &mut Context,
        party: &str,
        payee: Payee,
    ) -> Result<Target, Fault> {
        let target = payee.target_party.clone().ok_or(Fault::Damaged("payee"))?;
        let person = self.outside.person(&target).await?;
        let person = person.filter(|p| p.party_id == target);
        let person = person.ok_or(TransferError::PayeeNotUsable)?;
        let mut own_number = false;
        for phone in &person.phones {
            let number: [&[u8]; 3] = [b"customer", phone.as_bytes(), b""];
            own_number |= hex_of(self.keys.hash("value", &number)) == payee.value_hash;
        }
        if !own_number {
            // The number that was saved left this person: nothing is sent through it.
            self.void_check(ctx, &payee.id).await?;
            return Err(TransferError::PayeeNotUsable.into());
        }
        let wallet = person.wallet.filter(|w| w.owner == target && w.may_receive);
        self.with_wallet(ctx, party, payee, wallet).await
    }

    async fn load_wallet(
        &self,
        ctx: &mut Context,
        party: &str,
        payee: Payee,
    ) -> Result<Target, Fault> {
        let id = payee.target_wallet.clone().ok_or(Fault::Damaged("payee"))?;
        let wallet = self.outside.by_id(&id).await?;
        let wallet = wallet.filter(|w| w.wallet_id == id && w.may_receive);
        self.with_wallet(ctx, party, payee, wallet).await
    }

    async fn with_wallet(
        &self,
        ctx: &mut Context,
        party: &str,
        payee: Payee,
        wallet: Option<Wallet>,
    ) -> Result<Target, Fault> {
        let wallet = wallet.ok_or(TransferError::PayeeNotUsable)?;
        if self.blocked(ctx, &wallet.owner, party).await? {
            return Err(TransferError::PayeeNotUsable.into());
        }
        let owner = Some(wallet.owner.clone());
        let moved = payee.target_party != owner
            || payee.target_wallet.as_deref() != Some(wallet.wallet_id.as_str());
        let payee = if moved {
            let masked = payee.masked.clone();
            let (id, to) = (payee.id.as_str(), wallet.wallet_id.as_str());
            let (owner, masked) = (wallet.owner.as_str(), masked.as_str());
            self.boundaries.step_boundary(Boundary::new(
                "transfer.Prepare",
                "with_wallet",
                Moment::BeforeChange,
            ));
            ctx.transaction_boxed(Cause::operation("transfer.Prepare"), |tx| {
                Box::pin(async move {
                    tx.run::<ChangeTarget>((id, Some(owner), Some(to), None, masked))
                        .await?;
                    Ok::<_, Fault>(())
                })
            })
            .await?;
            self.row(ctx, party, id).await?
        } else {
            payee
        };
        Ok(Target {
            payee,
            details: Details::Person(wallet.owner.clone()),
            wallet: Some(wallet),
        })
    }

    async fn load_account(&self, payee: Payee) -> Result<Target, Fault> {
        let reference = payee
            .external_ref
            .as_deref()
            .ok_or(Fault::Damaged("payee"))?;
        let account = self.outside.external_account(reference).await?;
        let account = account.ok_or(TransferError::PayeeNotUsable)?;
        // The vault may answer with another account than was saved.
        let parts: [&[u8]; 3] = [
            payee.kind.code().as_bytes(),
            account.bank_code.as_bytes(),
            account.number.as_bytes(),
        ];
        if hex_of(self.keys.hash("value", &parts)) != payee.value_hash {
            return Err(Fault::Damaged("account"));
        }
        if self.outside.bank(&account.bank_code).await?.is_none() {
            return Err(TransferError::AccountNumberInvalid.into());
        }
        Ok(Target {
            payee,
            details: Details::Account(account),
            wallet: None,
        })
    }

    async fn void_check(&self, ctx: &mut Context, payee: &str) -> Result<(), Fault> {
        self.boundaries.step_boundary(Boundary::new(
            "transfer.Prepare",
            "void_check",
            Moment::BeforeChange,
        ));
        ctx.transaction_boxed(Cause::operation("transfer.Prepare"), |tx| {
            Box::pin(async move {
                tx.run::<DropCheck>((payee,)).await?;
                Ok::<_, Fault>(())
            })
        })
        .await
    }
}

struct NewPayee {
    id: String,
    hash: Digest,
    described: Described,
    target_party: Option<String>,
    target_wallet: Option<String>,
    external: Option<String>,
    saved: bool,
}

/// A hash in the form that the database gives it.
pub(crate) fn hex_of(hash: [u8; 32]) -> String {
    hash.iter()
        .fold(String::with_capacity(64), |mut text, byte| {
            // Writing to a text cannot fail.
            let _ = write!(text, "{byte:02x}");
            text
        })
}
