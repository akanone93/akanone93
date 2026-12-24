// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Carrying out a stored movement between wallets: checks in the order of MOV-013, then the
//! journal, state, limits and event, all in one transaction (MOV-015). The money needs no hold:
//! the ledger takes it from what is available when it posts. A refusal rolls all of it
//! back and is then recorded on its own, so that a refused movement leaves nothing behind.

use kit_db::{Cause, Context, ProofClass, Tx};
use kit_ids::{Instant, MovementId};
use kit_money::Money;
use ledger::{Intent, LedgerPosting, ModuleName};
use pricing_limits::{PricingError, PricingRefusal, Reserved};
use wallets::{Line, Place};

use crate::content::{Payment, canonical};
use crate::definitions::{Amount, Definition, Party, definition};
use crate::engine::{Fault, row};
use crate::events_out::{publish, publish_waiting};
use crate::ports::{Rules, Screened, WalletFacts};
use crate::queries::{
    Approved, Bound, FindMore, FindQuote, HashOf, LockMovement, Need, Open, Step, Use,
};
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

pub(crate) async fn step(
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

/// Locks the movement and tells from which state it goes on: `received`, or waiting with the
/// approval of the second person. Nothing for any other.
async fn begins(tx: &mut Tx<'_>, id: MovementId) -> Result<Option<MovementState>, Fault> {
    use MovementState::{AwaitingApproval, Received};
    let ids = [row(id.to_bytes())];
    let states = tx.lock::<LockMovement>(&ids).await?;
    let state = states.into_iter().find_map(|(state,)| state);
    Ok(match state.as_deref().and_then(MovementState::of) {
        Some(Received) => Some(Received),
        Some(AwaitingApproval) => {
            let approved = tx.optional::<Approved>((row(id.to_bytes()),)).await?;
            approved.map(|_| AwaitingApproval)
        }
        _ => None,
    })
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
            .read_boxed(|rx| {
                Box::pin(async move {
                    let Some(found) = rx.optional::<FindMore>((ids,)).await? else {
                        return Ok::<_, Fault>(None);
                    };
                    let mandate = rx.optional::<Bound>((found.3,)).await?;
                    Ok(Some((found, mandate)))
                })
            })
            .await?;
        let Some((found, mandate)) = found else {
            return Err(Fault::Damaged("movement"));
        };
        let open = [MovementState::Received, MovementState::AwaitingApproval];
        if !open.iter().any(|state| state.code() == found.10) {
            return Ok(());
        }
        let (class, hash) = match mandate {
            Some(mandate) => (ProofClass::Mandate, *mandate.2.as_bytes()),
            None => (ProofClass::Person, *found.5.as_bytes()),
        };
        let done = ctx
            .transaction_boxed(Self::proven(cause, class, hash), |tx| {
                Box::pin(self.execute(tx, id))
            })
            .await;
        match done {
            Ok(()) => Ok(()),
            Err(fault) => match reason(&fault) {
                Some(reason) => {
                    self.point()?;
                    let reason = reason.as_str();
                    ctx.transaction_boxed(Self::proven(cause, class, hash), |tx| {
                        Box::pin(self.refuse(tx, id, reason))
                    })
                    .await
                }
                None => Err(fault),
            },
        }
    }

    async fn refuse(&self, tx: &mut Tx<'_>, id: MovementId, reason: &str) -> Result<(), Fault> {
        use MovementState::{Checking, Refused};
        let Some(from) = begins(tx, id).await? else {
            return Ok(());
        };
        let now = self.now();
        step(tx, id, (from, Checking), None, now).await?;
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
        let Some(begun) = begins(tx, id).await? else {
            return Ok(());
        };
        self.point()?;
        let stored = load(tx, id).await?.ok_or(Fault::Damaged("movement"))?;
        let now = self.now();
        step(tx, id, (begun, Checking), None, now).await?;
        self.point()?;
        let (definition, rules, from, to) = self.standing(tx, &stored).await?;
        let plus = self.approved(tx, &stored, &to).await?;
        self.point()?;
        if begun == Received && self.waits_for_second(tx, &stored).await? {
            return Ok(());
        }
        self.limits(tx, &rules, &stored, (&from, &to), plus).await?;
        self.point()?;
        self.screened(tx, &stored).await?;
        self.point()?;
        let counted = tx.optional::<Use>((row(id.to_bytes()), now)).await?;
        if !matches!(counted, Some((true,))) {
            return Err(MovementError::MandateNotValid.into());
        }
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

    /// Moves a movement that needs a second person to `awaiting_approval` (MOV-052). Nothing
    /// is reserved while it waits; all checks run again after the approval.
    async fn waits_for_second(&self, tx: &mut Tx<'_>, stored: &Stored) -> Result<bool, Fault> {
        use MovementState::{AwaitingApproval, Checking};
        let quote = stored.movement.quote_id.ok_or(Fault::Damaged("quote"))?;
        let Some((rule, until, _)) = tx.optional::<Need>((row(quote.to_bytes()),)).await? else {
            return Ok(false);
        };
        let id = stored.movement.movement_id;
        step(tx, id, (Checking, AwaitingApproval), None, self.now()).await?;
        self.point()?;
        let waiting = load(tx, id).await?.ok_or(Fault::Damaged("movement"))?;
        publish_waiting(tx, &waiting, &rule, until).await?;
        self.point()?;
        Ok(true)
    }

    /// The canonical content of a stored movement, written again from what would be posted,
    /// and whether the stronger approval was asked.
    pub(crate) async fn written(
        &self,
        tx: &mut Tx<'_>,
        stored: &Stored,
        to: &WalletFacts,
    ) -> Result<(String, bool), Fault> {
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
        Ok((content, found.13 == "approve_plus"))
    }

    /// Compares the content written again with what was approved (MOV-051). Tells whether the
    /// stronger approval was asked.
    async fn approved(
        &self,
        tx: &mut Tx<'_>,
        stored: &Stored,
        to: &WalletFacts,
    ) -> Result<bool, Fault> {
        let (content, plus) = self.written(tx, stored, to).await?;
        let hash = tx.optional::<HashOf>((&content,)).await?;
        if hash.is_none_or(|(hash,)| hash.as_bytes() != &stored.approval_hash) {
            return Err(MovementError::ApprovalInvalid.into());
        }
        Ok(plus)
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
        let mut first = self.expire(ctx, page).await.err();
        first = first.or(self.tell_guard(ctx, page).await.err());
        let (mut after, mut last, mut done) = (i64::MIN, row([0; 16]), 0_usize);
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
