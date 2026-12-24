// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Linking a bank account (`ACC-011` to `ACC-013`), behind the check that the person has
//! approved exactly this account.

use std::sync::Arc;

use kit_contract::{Admitted, Approval, Channel, Evidence, Halt, Hash, UuidText};
use kit_db::{Cause, Context, Tx};
use kit_errors::GeneralError;
use kit_events::write;
use kit_ids::{ApprovalId, BankAccountId, PartyId};
use serde_json::json;

use crate::fault::Fault;
use crate::queries::{BankClosed, MakeLink};
use crate::seal::hex;
use crate::sources::{Asking, CoreAccount, within};
use crate::store::{Once, Row, uuid_text};
use crate::view::Use;
use crate::{
    AccountError, AccountEvent, AccountKind, AccountLinked, AccountModule, AccountRight,
    LinkBankAccountRequest, LinkBankAccountResponse, op,
};

/// The act of the approval of `account.LinkBankAccount`.
const ACT: &str = "change:account_bank_link:account";

/// What is asked before a bank account is linked. It holds the account number and must not be
/// logged.
pub struct LinkQuestion<'a> {
    /// The approval that the evidence of the request names.
    pub approval: ApprovalId,
    /// The hash of the content that the person has confirmed, as the evidence names it.
    pub content: &'a Hash,
    /// The operation that uses the approval.
    pub operation: &'static str,
    /// The act that was to be confirmed.
    pub act: &'static str,
    /// Who has signed in and asks.
    pub party: PartyId,
    /// The key of the intention; the approval is used for it and no other.
    pub key: &'a UuidText,
    /// Where the request comes from.
    pub channel: Channel,
    /// The account number of this request.
    pub account_number: &'a str,
}

/// The answer to a [`LinkQuestion`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LinkApproval {
    /// The approval covers exactly this request and is used for it. It names which approval of
    /// whom was checked; another one than asked about counts as no.
    Yes {
        /// The approval that was checked.
        approval: ApprovalId,
        /// The person who gave it.
        party: PartyId,
    },
    /// It does not: another content, person or act, used or ended.
    No,
}

/// The check of approvals, which the composing program answers.
pub trait Approvals: Send + Sync {
    /// An implementation makes the content with the function `content` of `wallet/proofs` from
    /// the act and the account number of the question, with the reference and the end of the
    /// approval that is kept, never from a content of the caller. It compares that with the
    /// hash of the question and has it checked and used with `identity.VerifyApproval` under
    /// the operation and key of the question. Where it cannot tell, it gives
    /// [`crate::SourceDown`].
    fn linking<'a>(&'a self, question: LinkQuestion<'a>) -> Asking<'a, LinkApproval>;
}

/// The one account of the core with this number: open, and neither the number nor its reference
/// stands twice.
fn the_one(core: &[CoreAccount], number: &str) -> Option<CoreAccount> {
    let mut found = core.iter().filter(|account| account.number == number);
    let (Some(one), None) = (found.next(), found.next()) else {
        return None;
    };
    let same = core.iter().filter(|a| a.reference == one.reference);
    let usable = one.open && !number.is_empty() && !one.reference.is_empty();
    (usable && same.count() == 1).then(|| one.clone())
}

impl AccountModule {
    /// Wires the check of approvals. Without it `account.LinkBankAccount` stays refused.
    #[must_use]
    pub fn with_approvals(mut self, approvals: Arc<dyn Approvals>) -> Self {
        self.approvals = Some(approvals);
        self
    }

    /// The key first, then the approval, then the core. Every account that cannot be linked
    /// takes the same steps.
    pub(crate) async fn link_bank(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::LinkBankAccount>,
        request: LinkBankAccountRequest,
    ) -> Result<LinkBankAccountResponse, Halt<AccountError>> {
        let approvals = self.approvals.as_deref().ok_or_else(Fault::unbuilt)?;
        admitted.demand(&[Approval::Approve])?;
        let party = admitted.principal().party().ok_or_else(Fault::not_found)?;
        let once = Once::of(self, admitted, &request)?;
        let first = ctx
            .transaction_boxed::<_, Fault, _>(Cause::operation("account.LinkBankAccount"), |tx| {
                let once = &once;
                Box::pin(async move { once.first::<LinkBankAccountResponse>(self, tx).await })
            })
            .await?;
        if let Some(first) = first {
            return Ok(first);
        }
        let number = request.account_number.reveal_for(&Use).as_str();
        self.confirmed(approvals, admitted, party, number).await?;
        let wait = self.sources.settings().bounded().source_wait;
        let core = within(wait, self.sources.bank_accounts(party)).await;
        let found = the_one(&core.map_err(|_| Fault::down())?, number);
        // An account that the core does not report is asked about under a reference that no
        // account has, so that the refusal does the same work.
        let reference = match &found {
            Some(account) => self.bank_ref(&account.reference),
            None => hex(&self.keys.hash("no_account", &[number.as_bytes()])),
        };
        let answer = ctx
            .transaction_boxed::<_, Fault, _>(Cause::operation("account.LinkBankAccount"), |tx| {
                let (once, found, reference) = (&once, found.as_ref(), reference.as_str());
                Box::pin(async move { self.keep_link(tx, once, party, found, reference).await })
            })
            .await?;
        Ok(answer)
    }

    /// Only a yes for this approval of this person goes on; no answer is never a yes.
    async fn confirmed(
        &self,
        approvals: &dyn Approvals,
        admitted: &Admitted<op::LinkBankAccount>,
        party: PartyId,
        number: &str,
    ) -> Result<(), Fault> {
        let refused = || Fault::General(GeneralError::ApprovalRequired);
        let Evidence::Approval(_, approved) = admitted.evidence() else {
            return Err(refused());
        };
        if approved.act().as_str() != ACT {
            return Err(refused());
        }
        let question = LinkQuestion {
            approval: approved.id(),
            content: approved.content(),
            operation: "account.LinkBankAccount",
            act: ACT,
            party,
            key: admitted.key().ok_or_else(|| Fault::invalid("key"))?,
            channel: admitted.principal().channel(),
            account_number: number,
        };
        let wait = self.sources.settings().bounded().source_wait;
        let answer = within(wait, approvals.linking(question)).await;
        let yes = LinkApproval::Yes {
            approval: approved.id(),
            party,
        };
        (answer.map_err(|_| Fault::down())? == yes)
            .then_some(())
            .ok_or_else(refused)
    }

    /// Makes the link, or gives the existing one, and keeps the answer under the key.
    async fn keep_link(
        &self,
        tx: &mut Tx<'_>,
        once: &Once,
        party: PartyId,
        found: Option<&CoreAccount>,
        reference: &str,
    ) -> Result<LinkBankAccountResponse, Fault> {
        if let Some(first) = once.first(self, tx).await? {
            return Ok(first);
        }
        let person = party.to_string();
        let closed = tx.optional::<BankClosed>((&person, reference)).await?;
        let (closed,) = closed.ok_or(Fault::Damaged("closed"))?;
        let account = found.filter(|_| !closed);
        let account = account.ok_or(Fault::Refused(AccountError::LinkNotPossible))?;
        let link = self.make_bank(tx, party, account, reference).await?;
        let answer = LinkBankAccountResponse {
            account: self.account(&link, None)?,
        };
        once.keep(self, tx, &answer).await?;
        Ok(answer)
    }

    async fn make_bank(
        &self,
        tx: &mut Tx<'_>,
        party: PartyId,
        account: &CoreAccount,
        reference: &str,
    ) -> Result<Row, Fault> {
        let row = BankAccountId::new(&*self.clock, &*self.random).to_bytes();
        let id = BankAccountId::new(&*self.clock, &*self.random).to_string();
        let place = format!("ref:{id}");
        let sealed = hex(&self.keys.seal(&place, &account.reference)?);
        let place = format!("number:{id}");
        let number = hex(&self.keys.seal(&place, &account.number)?);
        let data = json!({"row": uuid_text(row), "party": party.to_string(), "id": id,
            "kind": AccountKind::BankAccount.code(), "ref": reference, "sealed": sealed,
            "number": number, "held_as": "owner", "currency": account.currency.code()})
        .to_string();
        let made = tx.optional::<MakeLink>((&data,)).await?;
        let (link, made) = made.ok_or(Fault::Damaged("link"))?;
        let link = link.ok_or(Fault::Refused(AccountError::LinkNotPossible))?;
        let link = Row::read(&link)?;
        if made {
            let id = link.entity("id")?;
            let event = AccountLinked {
                party_id: party,
                link_id: id.clone(),
                kind: AccountKind::BankAccount,
                right: AccountRight::Owner,
            };
            write(tx, id, &AccountEvent::Linked(event)).await?;
        }
        Ok(link)
    }
}
