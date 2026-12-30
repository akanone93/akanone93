// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Finding the receiver (TRF-005 to TRF-010). Every typed value is counted before it is
//! looked up. An unknown number and a customer who may not be found take the same steps and
//! get the same answer.

use kit_db::{Cause, Context, Digest};
use kit_flow::{Boundary, Moment};
use kit_ids::{PartyId, mask_account, mask_name, mask_phone};

use crate::fault::{Fault, invalid, not_found};
use crate::module::TransferModule;
use crate::ports::{BankAccount, CodeTarget, Outside, Person, Wallet};
use crate::queries::{Blocked, CountLookup, MayFind};
use crate::records::Payee;
use crate::{
    TransferError, TransferEvent, TransferLookupLimitReached, TransferPayeeKind, TransferReceiver,
};

/// Stands for nobody, so that the same questions are asked for an unknown receiver.
const NOBODY: &str = "pty_00000000000000000000000000";

/// What a typed value names.
pub(crate) enum Found {
    /// A wallet of the sender.
    Own(Wallet),
    /// A customer who may be found by this number.
    Person {
        person: Person,
        wallet: Wallet,
        phone: String,
    },
    /// A wallet of another customer.
    Wallet {
        wallet: Wallet,
        name: Option<String>,
    },
    /// An account at another institution.
    Account { account: BankAccount, alias: bool },
}

/// Whose name a check asks about.
pub(crate) enum Details {
    Person(String),
    Account(BankAccount),
}

/// A payee with what its receiver is now.
pub(crate) struct Target {
    pub(crate) payee: Payee,
    pub(crate) details: Details,
    /// The wallet that receives, for a receiver with one.
    pub(crate) wallet: Option<Wallet>,
}

/// The kind, the hashed parts of the value and the masked form of a receiver.
pub(crate) struct Described {
    pub(crate) kind: TransferPayeeKind,
    pub(crate) parts: [String; 2],
    pub(crate) masked: String,
    pub(crate) name_masked: Option<String>,
    pub(crate) bank_code: Option<String>,
}

fn masked_name(name: &str) -> Option<String> {
    mask_name(name).ok().map(|m| m.to_string())
}

fn masked_number(number: &str) -> Result<String, Fault> {
    let masked = mask_account(number).map_err(|_| invalid("receiver"))?;
    Ok(masked.to_string())
}

impl Found {
    pub(crate) fn describe(&self) -> Result<Described, Fault> {
        Ok(match self {
            Self::Person { person, phone, .. } => Described {
                kind: TransferPayeeKind::Customer,
                parts: [phone.clone(), String::new()],
                masked: mask_phone(phone)
                    .map_err(|_| invalid("receiver"))?
                    .to_string(),
                name_masked: masked_name(&person.name),
                bank_code: None,
            },
            Self::Own(wallet) | Self::Wallet { wallet, .. } => Described {
                kind: TransferPayeeKind::Wallet,
                parts: [wallet.wallet_id.clone(), String::new()],
                masked: masked_number(&wallet.number)?,
                name_masked: match self {
                    Self::Wallet { name, .. } => name.as_deref().and_then(masked_name),
                    _ => None,
                },
                bank_code: None,
            },
            Self::Account { account, alias } => Described {
                kind: if *alias {
                    TransferPayeeKind::Alias
                } else {
                    TransferPayeeKind::BankAccount
                },
                parts: [account.bank_code.clone(), account.number.clone()],
                masked: masked_number(&account.number)?,
                name_masked: None,
                bank_code: Some(account.bank_code.clone()),
            },
        })
    }
}

/// Whether a scanned text holds a web address; such a code is never read.
pub(crate) fn holds_web_address(text: &str) -> bool {
    let text = text.to_ascii_lowercase();
    let schemes = ["://", "www.", "javascript:", "data:", "intent:", "mailto:"];
    let host_and_path = text.split_whitespace().any(|word| {
        word.split_once('/').is_some_and(|(host, _)| {
            host.rsplit_once('.').is_some_and(|(name, end)| {
                !name.is_empty() && end.len() >= 2 && end.bytes().all(|b| b.is_ascii_alphabetic())
            })
        })
    });
    schemes.iter().any(|scheme| text.contains(scheme)) || host_and_path
}

impl<O: Outside> TransferModule<O> {
    /// Counts a look-up, and refuses with the event where the limit is reached (TRF-008).
    async fn count(&self, ctx: &mut Context, party: &str, value: &[&str]) -> Result<(), Fault> {
        let hashed: Vec<&[u8]> = value.iter().map(|v| v.as_bytes()).collect();
        let hash = Digest::new(self.keys.hash("lookup", &hashed));
        let rules = self.rules();
        let hour = i64::from(rules.lookups_per_hour);
        let day = i64::from(rules.lookups_per_day);
        let party_id = PartyId::parse(party).map_err(|_| Fault::Damaged("party"))?;
        self.boundaries.step_boundary(Boundary::new(
            "transfer.ResolveReceiver",
            "count",
            Moment::BeforeChange,
        ));
        let allowed = ctx
            .transaction_boxed(Cause::operation("transfer.ResolveReceiver"), |tx| {
                Box::pin(async move {
                    let row = tx.optional::<CountLookup>((party, hash, hour, day)).await?;
                    let (allowed, counted) = row.ok_or(Fault::Damaged("lookup"))?;
                    if !allowed {
                        let count = u32::try_from(counted).unwrap_or(u32::MAX);
                        let reached = TransferLookupLimitReached { party_id, count };
                        let event = TransferEvent::LookupLimitReached(reached);
                        kit_events::write(tx, party, &event).await?;
                    }
                    Ok::<_, Fault>(allowed)
                })
            })
            .await?;
        if allowed {
            Ok(())
        } else {
            Err(TransferError::TooManyLookups.into())
        }
    }

    /// What a typed value names; a payee is not an input here.
    pub(crate) async fn find(
        &self,
        ctx: &mut Context,
        party: &str,
        receiver: &TransferReceiver,
    ) -> Result<Found, Fault> {
        match receiver {
            TransferReceiver::Phone(phone) => {
                self.by_phone(ctx, party, phone.reveal_for(&Looking)).await
            }
            TransferReceiver::WalletNumber(number) => {
                let number = number.reveal_for(&Looking);
                self.by_number(ctx, party, number).await
            }
            TransferReceiver::BankAccount(account) => {
                let account = BankAccount {
                    bank_code: account.bank_code.to_string(),
                    number: account.number.reveal_for(&Looking).clone(),
                };
                self.by_account(ctx, party, account).await
            }
            TransferReceiver::Code(text) => {
                let text = text.reveal_for(&Looking);
                if holds_web_address(text) {
                    return Err(TransferError::CodeNotSupported.into());
                }
                let target = self.outside.read_code(text).await?;
                match target.ok_or(TransferError::CodeNotSupported)? {
                    CodeTarget::Wallet(number) => self.by_number(ctx, party, &number).await,
                    CodeTarget::Phone(phone) => self.by_phone(ctx, party, &phone).await,
                    CodeTarget::Account(account) => self.by_account(ctx, party, account).await,
                }
            }
            TransferReceiver::OwnWalletId(id) => {
                let id = id.to_string();
                let wallet = self.outside.by_id(&id).await?;
                let own = wallet.filter(|w| w.wallet_id == id && w.owner == party);
                own.map(Found::Own).ok_or_else(not_found)
            }
            TransferReceiver::PayeeId(_) => Err(invalid("receiver")),
        }
    }

    /// One answer for every receiver who is unknown, hidden or blocks the sender: the ways come
    /// from the settings alone, so nothing in it tells the cases apart (TRF-007).
    pub(crate) fn unreachable(&self) -> Fault {
        let ways = self.rules().ways;
        TransferError::ReceiverNotReachable { ways }.into()
    }

    async fn by_phone(&self, ctx: &mut Context, party: &str, phone: &str) -> Result<Found, Fault> {
        mask_phone(phone).map_err(|_| invalid("receiver"))?;
        self.count(ctx, party, &["phone", phone]).await?;
        let person = self.outside.by_phone(phone).await?;
        if person
            .as_ref()
            .is_some_and(|p| !p.phones.iter().any(|n| n == phone))
        {
            return Err(Fault::Damaged("person"));
        }
        let owner = person.as_ref().map_or(NOBODY, |p| p.party_id.as_str());
        let default = self.rules().findable_default.code();
        let may = ctx
            .read_boxed(|rx| {
                Box::pin(async move { rx.optional::<MayFind>((owner, party, default)).await })
            })
            .await?;
        let may = may.is_some_and(|(may,)| may);
        if let Some(person) = &person {
            let wallet = person.wallet.clone().filter(|w| w.owner == person.party_id);
            if let Some(wallet) = wallet.filter(|w| w.may_receive) {
                if person.party_id == party {
                    return Ok(Found::Own(wallet));
                }
                if may {
                    let (person, phone) = (person.clone(), phone.to_owned());
                    return Ok(Found::Person {
                        person,
                        wallet,
                        phone,
                    });
                }
            }
        }
        // The alias service is asked for a hidden customer too, and its answer dropped.
        let alias = self.outside.resolve_alias(phone).await?;
        match (person, alias) {
            (None, Some(account)) => Ok(Found::Account {
                account,
                alias: true,
            }),
            _ => Err(self.unreachable()),
        }
    }

    async fn by_number(
        &self,
        ctx: &mut Context,
        party: &str,
        number: &str,
    ) -> Result<Found, Fault> {
        self.count(ctx, party, &["wallet", number]).await?;
        let wallet = self.outside.by_number(number).await?;
        let wallet = wallet.filter(|w| w.number == number);
        let owner = wallet.as_ref().map_or(NOBODY, |w| w.owner.as_str());
        let blocked = self.blocked(ctx, owner, party).await?;
        let person = self.outside.person(owner).await?;
        let wallet = wallet.filter(|w| w.may_receive && !blocked);
        let wallet = wallet.ok_or_else(|| self.unreachable())?;
        if wallet.owner == party {
            return Ok(Found::Own(wallet));
        }
        let name = person
            .filter(|p| p.party_id == wallet.owner)
            .map(|p| p.name);
        Ok(Found::Wallet { wallet, name })
    }

    pub(crate) async fn blocked(
        &self,
        ctx: &mut Context,
        owner: &str,
        sender: &str,
    ) -> Result<bool, Fault> {
        let row = ctx
            .read_boxed(|rx| Box::pin(async move { rx.optional::<Blocked>((owner, sender)).await }))
            .await?;
        Ok(row.is_none_or(|(blocked,)| blocked))
    }

    async fn by_account(
        &self,
        ctx: &mut Context,
        party: &str,
        account: BankAccount,
    ) -> Result<Found, Fault> {
        let value = ["bank", &account.bank_code, &account.number];
        self.count(ctx, party, &value).await?;
        let bank = self.outside.bank(&account.bank_code).await?;
        if bank.is_none() || !self.outside.account_fits(&account).await? {
            return Err(TransferError::AccountNumberInvalid.into());
        }
        Ok(Found::Account {
            account,
            alias: false,
        })
    }
}

/// Why a typed value is read.
pub(crate) struct Looking;

impl kit_class::Purpose for Looking {
    fn name(&self) -> &'static str {
        "find_receiver"
    }
}

#[cfg(test)]
mod tests {
    use super::holds_web_address;

    // Verifies: TRF-010.
    #[test]
    fn a_text_that_a_browser_would_open_is_a_web_address() {
        for address in [
            "https://a.example",
            "HTTPS://A.EXAMPLE",
            "pay www.a.example",
            "a.example/pay",
            "javascript:x",
            "Data:text/html,x",
            "intent:x",
            "mailto:a",
            "ftp://a",
        ] {
            assert!(holds_web_address(address), "{address}");
        }
        for text in ["OWN:100000000002", "000201010211", "a/b", "1.50/2", ""] {
            assert!(!holds_web_address(text), "{text}");
        }
    }
}
