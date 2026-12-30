// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Details to receive money, quotes between a wallet and a bank account, and mini statements.

use kit_class::Personal;
use kit_contract::{Admitted, Code, DbStore, Store};
use kit_db::Context;
use kit_errors::GeneralError;
use kit_events::write;
use kit_ids::{Instant, PartyId, ReportId};
use kit_money::Money;
use serde_json::json;

use crate::fault::Fault;
use crate::papers::TopUp;
use crate::queries::PaperChange;
use crate::sheet::only;
use crate::sources::{Target, within};
use crate::store::{Once, Row};
use crate::view::{Use, balance_kind, link_in, link_of, not_viewer, whose};
use crate::{
    AccountDirection, AccountEntryState, AccountError, AccountEvent, AccountKind,
    AccountMiniStatementRequested, AccountModule, AccountTopUpDirection, PrepareTopUpRequest,
    PrepareTopUpResponse, RequestMiniStatementRequest, RequestMiniStatementResponse, ShareRequest,
    ShareResponse, op,
};

/// One line of a mini statement.
#[derive(Clone, Debug)]
pub struct MiniLine {
    /// In or out.
    pub direction: AccountDirection,
    /// The amount.
    pub amount: Money,
    /// Movement type.
    pub r#type: Code,
    /// State.
    pub state: AccountEntryState,
    /// The time it is listed under.
    pub at: Instant,
}

/// Only who owns an account or holds it jointly gives its details away or moves its money.
fn holds(link: &Row) -> Result<(), Fault> {
    if !matches!(link.text("held_as")?, "owner" | "joint_holder") {
        return Err(AccountError::RightTooLow.into());
    }
    Ok(())
}

/// The refusal of an account that cannot be paid from now.
fn not_payable(reason: Option<&Code>) -> Fault {
    match reason.map(Code::as_str) {
        Some("WLT-1753") => AccountError::AccountLimited.into(),
        Some("WLT-1754") => AccountError::RightTooLow.into(),
        Some("WLT-1751") => AccountError::BalanceTooOld.into(),
        _ => AccountError::SourceUnavailable.into(),
    }
}

impl AccountModule {
    pub(crate) async fn details(
        &self,
        ctx: &mut Context,
        party: Option<String>,
        request: ShareRequest,
    ) -> Result<ShareResponse, Fault> {
        let account = request.account_id.to_string();
        let link = link_of(ctx, &account, party.as_deref()).await?;
        holds(&link)?;
        let papers = self.papers()?;
        if !balance_kind(link.kind()?) {
            return Err(Fault::invalid("account_id"));
        }
        if link.text("status")? != "active" {
            return Err(AccountError::AccountLimited.into());
        }
        let currency = link.currency()?;
        if request
            .amount
            .is_some_and(|a| a.currency() != currency || a.minor_units() <= 0)
        {
            return Err(Fault::invalid("amount"));
        }
        let reference = self.reference(&link)?;
        let target = Target {
            kind: link.kind()?,
            reference: &reference,
        };
        let person = PartyId::parse(link.text("party")?).map_err(|_| Fault::Damaged("party"))?;
        let wait = self.sources.settings().source_wait;
        let holder = within(wait, papers.holder(person, target)).await;
        let holder = holder.map_err(|_| Fault::down())?;
        if !holder.receives {
            return Err(AccountError::AccountLimited.into());
        }
        let number = holder.number.reveal_for(&Use);
        let institution = papers.rules().institution;
        // A sign that divides the code can stand in neither part of it.
        let sound = |text: &str| {
            (1..=40).contains(&text.len()) && text.bytes().all(|b| b.is_ascii_alphanumeric())
        };
        if !sound(number) || !sound(&institution) {
            return Err(Fault::down());
        }
        let mut code = format!("WR:{institution}:{number}");
        if let Some(amount) = request.amount {
            code = format!("{code}:{}:{}", amount.minor_units(), currency.code());
        }
        Ok(ShareResponse {
            receive_code: Personal::new(code),
            holder_name: holder.name,
            number: holder.number,
        })
    }

    pub(crate) async fn quote_top_up(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::PrepareTopUp>,
        request: PrepareTopUpRequest,
    ) -> Result<PrepareTopUpResponse, Fault> {
        const NAME: &str = "account.PrepareTopUp";
        let once = Once::of(self, admitted, &request)?;
        if let Some(first) = self.answered(ctx, NAME, &once).await? {
            return Ok(first);
        }
        let party = whose(admitted)?.ok_or_else(Fault::not_found)?;
        let wallet = request.wallet_id.to_string();
        let bank = request.bank_account_id.to_string();
        let bank_link = link_of(ctx, &bank, Some(&party)).await?;
        let wallet_link = link_of(ctx, &wallet, Some(&party)).await?;
        for (link, kind) in [
            (&bank_link, AccountKind::BankAccount),
            (&wallet_link, AccountKind::Wallet),
        ] {
            holds(link)?;
            if link.kind()? != kind {
                return Err(Fault::invalid("bank_account_id"));
            }
        }
        let papers = self.papers()?;
        let currency = wallet_link.currency()?;
        if bank_link.currency()? != currency
            || request.amount.currency() != currency
            || request.amount.minor_units() <= 0
        {
            return Err(Fault::invalid("amount"));
        }
        let (source, target) = match request.direction {
            AccountTopUpDirection::ToWallet => (&bank, &wallet_link),
            AccountTopUpDirection::ToBank => (&wallet, &bank_link),
        };
        let (seen, _) = self.one(ctx, source, Some(&party)).await?;
        if !seen.payable {
            return Err(not_payable(seen.not_payable_reason.as_ref()));
        }
        if target.text("status")? != "active" {
            return Err(AccountError::AccountLimited.into());
        }
        let reference = self.reference(&bank_link)?;
        let key = admitted.key().ok_or(Fault::invalid("key"))?.to_string();
        let ask = TopUp {
            party: PartyId::parse(&party).map_err(|_| Fault::Damaged("party"))?,
            wallet: &wallet,
            bank: &reference,
            direction: request.direction,
            amount: request.amount,
            key: &key,
        };
        let wait = self.sources.settings().source_wait;
        let quoted = within(wait, papers.top_up(ask)).await;
        let quoted = quoted.map_err(|_| Fault::down())?;
        // A quote for something else than was asked is no quote.
        let fee = only(currency, quoted.fee).map_err(|_| Fault::down())?;
        if quoted.amount != request.amount
            || fee.minor_units() < 0
            || quoted.ends_at <= self.clock.now()
        {
            return Err(Fault::down());
        }
        let answer = PrepareTopUpResponse {
            quote_id: quoted.quote,
            amount: quoted.amount,
            fee,
            total: quoted.amount.checked_add(fee).map_err(|_| Fault::down())?,
            expires_at: quoted.ends_at,
        };
        self.kept(ctx, NAME, &once, answer).await
    }

    pub(crate) async fn begin_mini(
        &self,
        tx: &mut <DbStore as Store>::Transaction<'_>,
        party: &str,
        request: &RequestMiniStatementRequest,
    ) -> Result<RequestMiniStatementResponse, Fault> {
        let account = request.account_id.to_string();
        let link = link_in(tx, &account, Some(party)).await?;
        not_viewer(&link)?;
        let rules = self.papers()?.rules().bounded();
        let document_id = ReportId::new(&*self.clock, &*self.random);
        let asked = json!({"id": document_id.to_string(), "party": party, "account": account,
            "now": self.clock.now().unix_millis(), "most": rules.mini_per_day});
        let asked = asked.to_string();
        tx.optional::<PaperChange>(("begin_mini", &asked)).await?;
        let event = AccountMiniStatementRequested {
            party_id: PartyId::parse(party).map_err(|_| Fault::Damaged("party"))?,
            link_id: request.account_id.clone(),
            document_id,
        };
        let event = AccountEvent::MiniStatementRequested(event);
        write(tx, request.account_id.clone(), &event).await?;
        Ok(RequestMiniStatementResponse { document_id })
    }

    /// The lines of a mini statement for the message that `account.miniStatementRequested`
    /// asks for, newest first. Nothing for an unknown one, or one whose account has gone.
    ///
    /// # Errors
    /// Those of the database.
    pub async fn mini_lines(
        &self,
        ctx: &mut Context,
        document: &ReportId,
    ) -> Result<Vec<MiniLine>, GeneralError> {
        let lines = async {
            let rules = self.papers()?.rules().bounded();
            let asked = json!({"id": document.to_string(), "count": rules.mini_count});
            let rows = self.read_paper(ctx, "mini_lines", &asked).await?;
            let rows = rows.map_or_else(Vec::new, Row::rows);
            rows.iter()
                .map(|row| {
                    Ok(MiniLine {
                        direction: crate::history::direction_of(row.text("direction")?)?,
                        amount: row.money("amount")?.ok_or(Fault::Damaged("amount"))?,
                        r#type: row.code("type").ok_or(Fault::Damaged("type"))?,
                        state: crate::history::state_of(row.text("state")?)?,
                        at: row.instant("at").ok_or(Fault::Damaged("at"))?,
                    })
                })
                .collect::<Result<Vec<_>, Fault>>()
        };
        lines.await.map_err(|fault| match fault {
            Fault::General(error) => error,
            _ => GeneralError::DependencyUnavailable {
                after: core::time::Duration::from_secs(5),
            },
        })
    }
}
