// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Carrying out a stored movement between wallets: checks in the order of MOV-013, then the
//! journal, state, limits and event, all in one transaction (MOV-015). The money needs no hold:
//! the ledger takes it from what is available when it posts. A refusal rolls all of it
//! back and is then recorded on its own, so that a refused movement leaves nothing behind.

use kit_db::{Cause, Context, Tx};
use kit_ids::{Instant, MovementId};
use kit_money::Money;
use ledger::{Intent, LedgerPosting, ModuleName};
use pricing_limits::{PricingError, PricingRefusal, Reserved};
use wallets::{Line, Place};

use crate::content::{Payment, canonical};
use crate::definitions::{Amount, Definition, Party, definition};
use crate::engine::{Fault, row};
use crate::events_out::publish;
use crate::ports::{Rules, Screened, WalletFacts};
use crate::queries::{FindMore, FindQuote, HashOf, LockMovement, Open, Step};
use crate::quote::{act, code, limit_request};
use crate::stored::{Stored, load};
use crate::{Engine, MovementError, MovementState};

fn registered(error: &impl kit_contract::registry::ModuleError) -> String {
    kit_contract::registry::code(error).to_string()
}

/// The code of a refusal; nothing for a failure, after which the movement stays `received`.
fn reason(fault: &Fault) -> Option<String> {
    use wallets::Fault as Wallet;
    match fault {
        Fault::Refused(error) => Some(registered(error)),
        Fault::Wallet(Wallet::Refused(error)) => Some(registered(error)),
        Fault::Wallet(Wallet::Ledger(ledger::Fault::Refused(error))) => Some(registered(error)),
        Fault::Wallet(Wallet::General(kit_errors::GeneralError::NotFound)) => {
            Some(registered(&MovementError::DestinationNotUsable))
        }
        Fault::Pricing(PricingError::Refused(error)) => Some(registered(error)),
        _ => None,
    }
}

fn intent(step: &str, id: MovementId) -> Result<Intent, Fault> {
    Ok(Intent {
        module: ModuleName::parse("movement").map_err(|_| Fault::Damaged("module"))?,
        key: code(&format!("{step}:{id}"))?,
    })
}

/// The lines of the journal of a definition with the amounts of this movement.
fn lines(definition: &Definition, rules: &Rules, stored: &Stored) -> Result<Vec<Line>, Fault> {
    let movement = &stored.movement;
    let total = movement.total.ok_or(Fault::Damaged("total"))?;
    let mut lines = Vec::new();
    for posting in definition.postings {
        let amount: Money = match posting.amount {
            Amount::Amount => movement.amount,
            Amount::Received => movement.received,
            Amount::Total => total,
            Amount::Fee => stored.fee,
            Amount::Tax => stored.tax,
            Amount::Margin | Amount::AmountLessMargin => return Err(invalid()),
        };
        if amount.minor_units() == 0 {
            continue;
        }
        let place = match (posting.party, posting.account) {
            (Party::Source, _) => Place::Wallet(stored.source),
            (Party::Destination, _) => Place::Wallet(stored.destination),
            (Party::Institution, "4000") => Place::Account(rules.fee_account),
            (Party::Institution, "2500") => Place::Account(rules.tax_account),
            (Party::Institution, _) => return Err(invalid()),
        };
        lines.push(Line {
            place,
            side: posting.side,
            amount,
        });
    }
    Ok(lines)
}

fn invalid() -> Fault {
    MovementError::DefinitionInvalid {
        amounts: Vec::new(),
    }
    .into()
}

async fn step(
    tx: &mut Tx<'_>,
    id: MovementId,
    (from, to): (MovementState, MovementState),
    reason: Option<&str>,
    now: i64,
) -> Result<(), Fault> {
    let done = tx
        .optional::<Step>((row(id.to_bytes()), from.code(), to.code(), reason, now))
        .await?;
    match done {
        Some((true,)) => Ok(()),
        _ => Err(MovementError::IllegalTransition.into()),
    }
}

/// Locks the movement; true if it still waits to be carried out.
async fn waits(tx: &mut Tx<'_>, id: MovementId) -> Result<bool, Fault> {
    let ids = [row(id.to_bytes())];
    let state = tx.lock::<LockMovement>(&ids).await?;
    let received = MovementState::Received.code();
    Ok(state
        .iter()
        .any(|(state,)| state.as_deref() == Some(received)))
}

impl Engine {
    /// Carries out a movement that is still `received`; does nothing for any other.
    pub(crate) async fn carry_out(
        &self,
        ctx: &mut Context,
        id: MovementId,
        cause: Cause,
    ) -> Result<(), Fault> {
        let ids = [row(id.to_bytes())];
        let ids = &ids;
        let found = ctx
            .read_boxed(|rx| Box::pin(rx.optional::<FindMore>((ids,))))
            .await?;
        let Some(found) = found else {
            return Err(Fault::Damaged("movement"));
        };
        if found.10 != MovementState::Received.code() {
            return Ok(());
        }
        let hash = *found.5.as_bytes();
        let done = ctx
            .transaction_boxed(Self::proven(cause, hash), |tx| {
                Box::pin(self.execute(tx, id))
            })
            .await;
        match done {
            Ok(()) => Ok(()),
            Err(fault) => match reason(&fault) {
                Some(reason) => {
                    self.point()?;
                    let reason = reason.as_str();
                    ctx.transaction_boxed(Self::proven(cause, hash), |tx| {
                        Box::pin(self.refuse(tx, id, reason))
                    })
                    .await
                }
                None => Err(fault),
            },
        }
    }

    async fn refuse(&self, tx: &mut Tx<'_>, id: MovementId, reason: &str) -> Result<(), Fault> {
        use MovementState::{Checking, Received, Refused};
        if !waits(tx, id).await? {
            return Ok(());
        }
        let now = self.now();
        step(tx, id, (Received, Checking), None, now).await?;
        self.point()?;
        step(tx, id, (Checking, Refused), Some(reason), now).await?;
        self.point()?;
        let stored = load(tx, id).await?.ok_or(Fault::Damaged("movement"))?;
        publish(tx, &stored).await?;
        self.point()
    }

    /// Feature and channel, then the state of parties and endpoints.
    async fn standing(
        &self,
        tx: &mut Tx<'_>,
        stored: &Stored,
    ) -> Result<(&'static Definition, Rules, WalletFacts, WalletFacts), Fault> {
        let kind = stored.movement.movement_type.as_str();
        let definition = definition(kind)
            .filter(|known| known.version == stored.movement.definition_version)
            .ok_or(MovementError::TypeNotAvailable)?;
        let rules = self
            .parts
            .configuration
            .rules(kind, stored.movement.amount.currency())
            .ok_or(MovementError::TypeNotAvailable)?;
        let (_, from, to) = self
            .ends(tx, kind, stored.party, stored.source, stored.destination)
            .await?;
        if to.owner != stored.destination_party {
            return Err(MovementError::DestinationNotUsable.into());
        }
        Ok((definition, rules, from, to))
    }

    async fn execute(&self, tx: &mut Tx<'_>, id: MovementId) -> Result<(), Fault> {
        use MovementState::{Authorised, Checking, Completed, Received};
        if !waits(tx, id).await? {
            return Ok(());
        }
        self.point()?;
        let stored = load(tx, id).await?.ok_or(Fault::Damaged("movement"))?;
        let now = self.now();
        step(tx, id, (Received, Checking), None, now).await?;
        self.point()?;
        let (definition, rules, from, to) = self.standing(tx, &stored).await?;
        let plus = self.approved(tx, &stored, &to).await?;
        self.point()?;
        self.limits(tx, &rules, &stored, (&from, &to), plus).await?;
        self.point()?;
        self.screened(tx, &stored).await?;
        self.point()?;
        step(tx, id, (Checking, Authorised), None, now).await?;
        self.point()?;
        self.book(tx, definition, &rules, &stored).await?;
        self.point()?;
        self.parts.pricing.confirm_limits(tx, id).await?;
        self.point()?;
        step(tx, id, (Authorised, Completed), None, now).await?;
        self.point()?;
        let done = load(tx, id).await?.ok_or(Fault::Damaged("movement"))?;
        publish(tx, &done).await?;
        self.point()
    }

    /// Writes the content again from the movement about to be authorised and compares it with
    /// what was approved (MOV-051). Tells whether the stronger approval was asked.
    async fn approved(
        &self,
        tx: &mut Tx<'_>,
        stored: &Stored,
        to: &WalletFacts,
    ) -> Result<bool, Fault> {
        let movement = &stored.movement;
        let quote = movement.quote_id.ok_or(Fault::Damaged("quote"))?;
        let found = tx.optional::<FindQuote>((row(quote.to_bytes()),)).await?;
        let found = found.ok_or(Fault::Damaged("quote"))?;
        let until = Instant::from_unix_millis(found.12).map_err(|_| Fault::Damaged("instant"))?;
        let content = canonical(&Payment {
            act: act(movement.movement_type.as_str()),
            quote: &quote.to_string(),
            until: &until.to_string(),
            amount: movement.amount,
            to_account: &to.number,
            to_name: &to.name,
            charges: stored.fee.checked_add(stored.tax)?,
            total: movement.total.ok_or(Fault::Damaged("total"))?,
        });
        let hash = tx.optional::<HashOf>((&content,)).await?;
        if hash.is_none_or(|(hash,)| hash.as_bytes() != &stored.approval_hash) {
            return Err(MovementError::ApprovalInvalid.into());
        }
        Ok(found.13 == "approve_plus")
    }

    async fn limits(
        &self,
        tx: &mut Tx<'_>,
        rules: &Rules,
        stored: &Stored,
        (from, to): (&WalletFacts, &WalletFacts),
        plus: bool,
    ) -> Result<(), Fault> {
        let movement = &stored.movement;
        let at =
            Instant::from_unix_millis(stored.created_ms).map_err(|_| Fault::Damaged("instant"))?;
        let request = limit_request(
            &movement.movement_type,
            at,
            (movement.amount, movement.received),
            from,
            to,
            plus,
        )?;
        let pricing = &self.parts.pricing;
        let locked = pricing
            .lock_limits(tx, &rules.limits, &rules.rates, request)
            .await?;
        // Read only now: from here no other movement can change what counts.
        let balance = if locked.needs_balance() {
            let wallet = self.parts.wallets.balance(tx, stored.destination).await?;
            Some(wallet.booked)
        } else {
            None
        };
        let reserved = pricing
            .reserve_limits(tx, &rules.rates, locked, movement.movement_id, balance)
            .await?;
        match reserved {
            Reserved::Yes => Ok(()),
            Reserved::No(verdict) => Err(match verdict.refusal {
                Some(refusal) => {
                    PricingError::from(PricingRefusal::Limit(Box::new(refusal))).into()
                }
                None => MovementError::ApprovalInvalid.into(),
            }),
        }
    }

    async fn screened(&self, tx: &mut Tx<'_>, stored: &Stored) -> Result<(), Fault> {
        let answer = self
            .parts
            .screening
            .screen(
                tx,
                stored.party,
                stored.destination_party,
                stored.movement.amount,
            )
            .await?;
        match answer {
            Screened::Clear => Ok(()),
            Screened::Refused | Screened::Missing => {
                Err(MovementError::RefusedForSafety { reference: None }.into())
            }
        }
    }

    async fn book(
        &self,
        tx: &mut Tx<'_>,
        definition: &Definition,
        rules: &Rules,
        stored: &Stored,
    ) -> Result<(), Fault> {
        let id = stored.movement.movement_id;
        let posting = LedgerPosting {
            source_key: code(&format!("post:{id}"))?,
            movement_id: id,
            rule: code(&format!("{}:{}", definition.name, definition.version))?,
            kind: code("transfer")?,
            reverses: None,
            business_date: None,
            value_date: None,
            lines: Vec::new(),
            captures: Vec::new(),
        };
        let lines = lines(definition, rules, stored)?;
        self.parts
            .wallets
            .post(tx, &intent("post", id)?, posting, &lines, &[stored.party])
            .await?;
        Ok(())
    }

    /// Carries out every movement that was stored at or before `before_ms` and is still
    /// `received`, as after a crash (MOV-061), `page` at a time, the oldest first. A movement
    /// that fails does not stop those behind it. Answers how many were carried out.
    ///
    /// # Errors
    /// The first failure, after all were tried; a failed movement stays for the next run.
    pub async fn resume(
        &self,
        ctx: &mut Context,
        before_ms: i64,
        page: u16,
    ) -> Result<usize, Fault> {
        let (mut after, mut last, mut done, mut first) = (i64::MIN, row([0; 16]), 0_usize, None);
        loop {
            let asked = (before_ms, i64::from(page.max(1)), after, last);
            let open = ctx.read_boxed(|rx| Box::pin(rx.all::<Open>(asked))).await?;
            let Some(&(id, created)) = open.last() else {
                break;
            };
            (after, last) = (created, id);
            for (id, _) in open {
                let id =
                    MovementId::from_bytes(*id.as_bytes()).map_err(|_| Fault::Damaged("movement"));
                let carried = match id {
                    Ok(id) => self.carry_out(ctx, id, Cause::job("movement.Resume")).await,
                    Err(fault) => Err(fault),
                };
                match carried {
                    Ok(()) => done = done.saturating_add(1),
                    Err(fault) => first = first.or(Some(fault)),
                }
            }
        }
        first.map_or(Ok(done), Err)
    }
}
