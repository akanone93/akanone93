// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Making, limiting and removing links: what events of other modules say, and the customer.

use kit_class::Personal;
use kit_contract::{Code, EntityRef, Refusal};
use kit_db::{Cause, Context, RowId, Tx};
use kit_events::write;
use kit_ids::{BankAccountId, Instant, PartyId};
use kit_money::Currency;
use serde_json::json;

use crate::fault::Fault;
use crate::queries::{
    DropIndex, DropOlder, LinksOfId, MakeLink, RemoveClosed, RemoveLink, RemoveRelated, SetStatus,
};
use crate::seal::hex;
use crate::sources::within;
use crate::store::{Row, uuid_text};
use crate::view::{code, link_in, not_viewer};
use crate::{
    Account, AccountError, AccountEvent, AccountKind, AccountLinked, AccountModule, AccountRight,
    AccountUnlinked,
};

/// A link that an event of another module asks for.
pub struct NewLink {
    /// Who sees it.
    pub party: PartyId,
    /// The kind of the thing; a bank account is linked only by its operation.
    pub kind: AccountKind,
    /// The ID of the thing.
    pub id: EntityRef,
    /// The right.
    pub right: AccountRight,
    /// The relation on which the right rests, so that its end removes the link.
    pub relation: Option<EntityRef>,
    /// Currency.
    pub currency: Currency,
}

const fn right_word(right: AccountRight) -> &'static str {
    match right {
        AccountRight::Owner => "owner",
        AccountRight::JointHolder => "joint_holder",
        AccountRight::Guardian => "guardian",
        AccountRight::Viewer => "viewer",
    }
}

/// Removes the index of removed links and tells of each. Documents stay.
async fn removed(tx: &mut Tx<'_>, links: &[Row], reason: &str) -> Result<(), Fault> {
    let rows: Vec<RowId> = links
        .iter()
        .map(|l| l.id("row"))
        .collect::<Result<_, _>>()?;
    tx.run::<DropIndex>((&rows,)).await?;
    tx.run::<DropOlder>((&rows,)).await?;
    for link in links {
        let id = link.entity("id")?;
        let event = AccountUnlinked {
            party_id: PartyId::parse(link.text("party")?).map_err(|_| Fault::Damaged("party"))?,
            link_id: id.clone(),
            kind: link.kind()?,
            reason_code: code(reason)?,
        };
        write(tx, id, &AccountEvent::Unlinked(event)).await?;
    }
    Ok(())
}

impl AccountModule {
    /// The stored form of a core reference: a keyed hash, so that equal ones are found.
    pub(crate) fn bank_ref(&self, reference: &str) -> String {
        hex(&self.keys.hash("core_ref", &[reference.as_bytes()]))
    }

    /// The form of a reference as the links hold it.
    pub(crate) fn stored_ref(&self, kind: AccountKind, reference: &str) -> String {
        if kind == AccountKind::BankAccount {
            self.bank_ref(reference)
        } else {
            reference.to_owned()
        }
    }

    /// A wallet was opened, a card issued, a loan paid out, a saving opened, a group joined or a
    /// relation added. A second delivery changes nothing; one that comes after the relation has
    /// ended or the source was closed makes no link.
    ///
    /// # Errors
    /// A bank account, which only `account.LinkBankAccount` links, and the database's.
    pub async fn linked(
        &self,
        tx: &mut Tx<'_>,
        new: &NewLink,
    ) -> Result<(), Refusal<AccountError>> {
        if new.kind == AccountKind::BankAccount {
            return Err(Fault::invalid("kind").into());
        }
        let row = BankAccountId::new(&*self.clock, &*self.random).to_bytes();
        let id = new.id.to_string();
        let data = json!({"row": uuid_text(row), "party": new.party.to_string(),
            "id": id, "kind": new.kind.code(), "ref": id, "held_as": right_word(new.right),
            "relation": new.relation.as_ref().map(ToString::to_string),
            "currency": new.currency.code()})
        .to_string();
        let (link, made) = tx
            .optional::<MakeLink>((&data,))
            .await
            .map_err(Fault::from)?
            .ok_or(Fault::Damaged("link"))?;
        if let (Some(link), true) = (link, made) {
            let id = Row::read(&link)?.entity("id")?;
            let event = AccountLinked {
                party_id: new.party,
                link_id: id.clone(),
                kind: new.kind,
                right: new.right,
            };
            write(tx, id, &AccountEvent::Linked(event))
                .await
                .map_err(Fault::from)?;
        }
        Ok(())
    }

    /// The source is blocked, dormant, closed or frozen (a reason code of the core), or usable
    /// again (none), at the time `at` of the event; an older event changes nothing. A code without
    /// a translation gives the general text and is told to staff.
    ///
    /// # Errors
    /// Those of the database.
    pub async fn source_status(
        &self,
        tx: &mut Tx<'_>,
        kind: AccountKind,
        reference: &str,
        core_code: Option<&str>,
        at: Instant,
    ) -> Result<(), Refusal<AccountError>> {
        let stored = self.stored_ref(kind, reference);
        let (status, class) = match core_code {
            None => ("active", None),
            Some(word) => {
                let known = self.sources.reason(word);
                if known.is_none() {
                    // Staff is told where it can be; the status holds without it.
                    let _told = within(
                        self.sources.settings().source_wait,
                        self.sources.report_unknown(word),
                    )
                    .await;
                }
                let general = || Ok::<_, Fault>((code("other")?, code("contact_us")?));
                ("limited", Some(known.map_or_else(general, Ok)?))
            }
        };
        let reason = class.as_ref().map(|c| c.0.to_string());
        let step = class.as_ref().map(|c| c.1.to_string());
        let params = (
            kind.code(),
            &*stored,
            status,
            reason.as_deref(),
            step.as_deref(),
            at.min(self.clock.now()).unix_millis(),
        );
        tx.optional::<SetStatus>(params)
            .await
            .map_err(Fault::from)?;
        Ok(())
    }

    /// A relation ended: the links that rested on it go at once, and none is made on it again.
    ///
    /// # Errors
    /// Those of the database.
    pub async fn relation_ended(
        &self,
        tx: &mut Tx<'_>,
        relation: &EntityRef,
    ) -> Result<(), Refusal<AccountError>> {
        let relation = relation.to_string();
        let rows = tx
            .all::<RemoveRelated>((&relation,))
            .await
            .map_err(Fault::from)?;
        removed(tx, &Row::all(rows)?, "relation_ended").await?;
        Ok(())
    }

    /// Removes links to sources closed for longer than `account.closedKeep`.
    ///
    /// # Errors
    /// Those of the database.
    pub async fn remove_closed(&self, ctx: &mut Context) -> Result<(), Refusal<AccountError>> {
        let keep = self.sources.settings().bounded().closed_keep.as_secs();
        let keep = i64::try_from(keep).unwrap_or(i64::MAX);
        let done = ctx.transaction_boxed::<_, Fault, _>(Cause::job("account.RemoveClosed"), |tx| {
            Box::pin(async move {
                let rows = tx.all::<RemoveClosed>((keep,)).await?;
                removed(tx, &Row::all(rows)?, "closed").await
            })
        });
        Ok(done.await?)
    }

    /// Removes the link of a bank account and its index; the core is not touched. A second
    /// removal answers the same.
    pub(crate) async fn unlink(
        &self,
        tx: &mut Tx<'_>,
        party: &str,
        account: &str,
    ) -> Result<Account, Fault> {
        let rows = tx.all::<LinksOfId>((account, Some(party))).await?;
        let link = Row::all(rows)?.into_iter().next();
        let link = link.ok_or_else(Fault::not_found)?;
        if link.kind()? != AccountKind::BankAccount {
            return Err(Fault::invalid("account_id"));
        }
        not_viewer(&link)?;
        if link.text("status")? != "removed" {
            link_in(tx, account, Some(party)).await?;
            tx.run::<RemoveLink>((link.id("row")?,)).await?;
            removed(tx, core::slice::from_ref(&link), "unlinked").await?;
        }
        let rows = tx.all::<LinksOfId>((account, Some(party))).await?;
        let link = Row::all(rows)?.into_iter().next();
        let mut answer = self.account(&link.ok_or_else(Fault::not_found)?, None)?;
        answer.payable = false;
        answer.not_payable_reason = None::<Code>;
        answer.nickname = None::<Personal<String>>;
        Ok(answer)
    }
}
