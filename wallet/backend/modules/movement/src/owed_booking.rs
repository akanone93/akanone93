// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The booking of what is owed. The payers are taken in their order, and what they lack stands
//! on `1320` (MOV-103, STL-014). The movement, its basis, its journal and its event are one
//! transaction, so a stop leaves nothing. The database refuses a split that does not fit what
//! the accounts hold at the end; then it is drawn again.

use std::sync::PoisonError;

use kit_contract::{Admitted, Call, Code, Halted, Module, Principal};
use kit_db::{Cause, Constraint, Context, DbError, Digest, ProofClass, RowId, Tx};
use kit_errors::GeneralError;
use kit_flow::{Boundary, Moment};
use kit_ids::{Instant, MovementId, MovementReference, WalletId};
use kit_money::{Currency, Money};
use ledger::LedgerSide;
use wallets::provider::{
    FirstThenBook as _, PostRequest, ProviderAccount, ProviderLine, ProviderPlace,
};

use crate::booking::{Act, CALL_MS, POST, Stopped, key_of_step};
use crate::engine::{Engine, Fault, row};
use crate::owed::{CHARGEBACK, CLEARED, Funds, Payer, RECOVERY, entity, is_owed};
use crate::process::step;
use crate::queries::{CheckOwed, FindKey, OwedOf, OwedShown, PutOwed};
use crate::quote::code;
use crate::stored::{Stored, hash_of, institution, merchant_end, wallet as wallet_id};
use crate::submit::key_of;
use crate::{
    Movement, MovementError, MovementProof, MovementProofClass, MovementRelation, MovementRule,
    MovementState, SubmitRequest, SubmitResponse, op,
};

/// How often a split is drawn again when the accounts have moved in between.
const DRAWS: u8 = 5;
/// The most inputs that a rule names here.
const INPUTS: usize = 20;

/// The quote of what is owed, as the database holds it.
#[derive(Clone)]
struct Quoted {
    kind: String,
    from: Option<String>,
    to: Option<String>,
    owner: String,
    merchant: bool,
    source: RowId,
    destination: RowId,
    amount: Money,
    hash: Digest,
}

/// What the movement rests on, as text whose hash is kept.
#[derive(Clone)]
struct Basis {
    class: ProofClass,
    rule: Option<(String, i32, String)>,
    statement: Option<(String, String)>,
    text: String,
}

/// Everything that the first part of the booking stores.
#[derive(Clone)]
pub(crate) struct Owed {
    quote: RowId,
    quoted: Quoted,
    basis: Basis,
    module: &'static str,
    key: RowId,
    reference: String,
    shortfall: i64,
    kept: i64,
}

fn same_type(quoted: &Quoted, named: &str) -> Result<(), Fault> {
    if quoted.kind == named {
        Ok(())
    } else {
        Err(MovementError::EvidenceMissing.into())
    }
}

/// The rule in one form: code, version and the inputs in the order of their names.
fn rule_text(rule: &MovementRule) -> Result<(String, i32, String), Fault> {
    let mut inputs: Vec<(&str, &str)> = rule
        .inputs
        .iter()
        .map(|input| (input.key.as_str(), input.value.as_str()))
        .collect();
    inputs.sort_unstable();
    let twice = inputs.windows(2).any(|pair| match pair {
        [(one, _), (next, _)] => one == next,
        _ => false,
    });
    let version = i32::try_from(rule.version)
        .ok()
        .filter(|version| *version > 0 && !twice && inputs.len() <= INPUTS)
        .ok_or(Fault::invalid("proofs"))?;
    let inputs: Vec<String> = inputs
        .iter()
        .map(|(key, of)| format!("{key}={of}"))
        .collect();
    Ok((rule.code.as_str().to_owned(), version, inputs.join("\n")))
}

impl Engine {
    /// Submits such a quote with its rule or its statement. A repeat of the key answers the
    /// first movement.
    pub(crate) async fn submit_owed(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::Submit>,
        request: &SubmitRequest,
    ) -> Result<SubmitResponse, Fault> {
        let module = admitted.principal().calling_module();
        let module = module.ok_or(MovementError::TypeNotAvailable)?.name();
        let key = key_of(admitted.key())?;
        let quote = row(request.quote_id.to_bytes());
        for _ in 0..DRAWS {
            if let Some(movement) = self.owed_before(ctx, module, key, request).await? {
                return Ok(answer(movement));
            }
            let drawn = self
                .draw(ctx, module, (quote, key), &request.proofs)
                .await?;
            let (one, funds) = drawn;
            let id = MovementId::new(&*self.parts.clock, &*self.parts.random);
            match self.book_owed(ctx, id, one, &funds).await {
                Ok(()) => return Ok(answer(self.movement(ctx, id).await?)),
                // Another submission took the key or the quote, or an account has moved.
                Err(Fault::Database(DbError::Refused { kind, name }))
                    if name == "owed_split" || kind == Constraint::Unique =>
                {
                    if name == "owed_statement_once" {
                        return Err(MovementError::ApprovalInvalid.into());
                    }
                }
                Err(Fault::Database(DbError::Refused { name, .. })) if name == "owed_within" => {
                    return Err(MovementError::NotReversible { possible: None }.into());
                }
                Err(fault) => return Err(fault),
            }
        }
        Err(Fault::General(GeneralError::ChangedMeanwhile))
    }

    /// The movement of this key, if it is that of the same quote.
    async fn owed_before(
        &self,
        ctx: &mut Context,
        module: &'static str,
        key: RowId,
        request: &SubmitRequest,
    ) -> Result<Option<Movement>, Fault> {
        let principal = format!("module:{module}");
        let found = ctx
            .read_boxed(|rx| Box::pin(rx.optional::<FindKey>((principal.as_str(), key))))
            .await?;
        let Some((id,)) = found else {
            return Ok(None);
        };
        let id = MovementId::from_bytes(*id.as_bytes()).map_err(|_| Fault::Damaged("movement"))?;
        let movement = self.movement(ctx, id).await?;
        if movement.quote_id != Some(request.quote_id) {
            return Err(Fault::General(GeneralError::KeyReused));
        }
        Ok(Some(movement))
    }

    async fn draw(
        &self,
        ctx: &mut Context,
        module: &'static str,
        (quote, key): (RowId, RowId),
        proofs: &[MovementProof],
    ) -> Result<(Owed, Funds), Fault> {
        self.boundaries.step_boundary(Boundary::new(
            "movement.Submit",
            "draw_owed",
            Moment::BeforeChange,
        ));
        ctx.transaction_boxed(Cause::operation("movement.Submit"), |tx| {
            Box::pin(self.drawn_owed(tx, module, (quote, key), proofs))
        })
        .await
    }

    async fn drawn_owed(
        &self,
        tx: &mut Tx<'_>,
        module: &'static str,
        (quote, key): (RowId, RowId),
        proofs: &[MovementProof],
    ) -> Result<(Owed, Funds), Fault> {
        let found = tx.optional::<OwedOf>((quote, module)).await?;
        let found = found.ok_or(MovementError::QuoteExpired)?;
        let (kind, from, to, owner, merchant, source, destination, currency, units, hash) = found;
        let currency = Currency::parse(&currency).map_err(|_| Fault::Damaged("currency"))?;
        let quoted = Quoted {
            kind,
            from,
            to,
            owner,
            merchant: merchant.is_some(),
            source,
            destination,
            amount: Money::new(currency, units),
            hash,
        };
        let basis = self.basis(&quoted, proofs)?;
        let funds = if quoted.from.is_none() {
            let merchant = quoted.merchant.then_some(quoted.owner.as_str());
            self.funds(tx, &quoted.kind, currency, (source, merchant))
                .await?
        } else {
            Funds {
                payers: Vec::new(),
                kept: 0,
            }
        };
        // The recovery of a debt has no shortfall: what is not there stays owed.
        let shortfall = if quoted.from.is_none() && quoted.kind != RECOVERY {
            units.saturating_sub(funds.sum()).max(0)
        } else {
            0
        };
        let one = Owed {
            quote,
            quoted,
            basis,
            module,
            key,
            reference: MovementReference::new(&*self.parts.random).to_string(),
            shortfall,
            kept: funds.kept,
        };
        Ok((one, funds))
    }

    /// The one proof in the class of the type. Nothing is taken on the word of the module: a
    /// clearing and a chargeback need the genuine statement of the connector.
    fn basis(&self, quoted: &Quoted, proofs: &[MovementProof]) -> Result<Basis, Fault> {
        let missing = || Fault::from(MovementError::EvidenceMissing);
        let class = match quoted.kind.as_str() {
            CLEARED => ProofClass::Card,
            CHARGEBACK => ProofClass::Inbound,
            _ => ProofClass::Rule,
        };
        match proofs {
            [MovementProof::Rule(rule)] if class == ProofClass::Rule => {
                same_type(quoted, rule.code.as_str())?;
                let rule = rule_text(rule)?;
                let text = format!("{} {}\n{}", rule.0, rule.1, rule.2);
                Ok(Basis {
                    class,
                    rule: Some(rule),
                    statement: None,
                    text,
                })
            }
            [MovementProof::Statement(signed)] if class != ProofClass::Rule => {
                let signed = signed.as_str();
                let port = self.arrivals.as_ref().ok_or_else(missing)?;
                let stated = port.stated(signed).ok_or_else(missing)?;
                same_type(quoted, &stated.movement_type)?;
                if stated.amount != quoted.amount {
                    return Err(missing());
                }
                Ok(Basis {
                    class,
                    rule: None,
                    statement: Some((stated.connector, stated.external_ref)),
                    text: signed.to_owned(),
                })
            }
            _ => Err(missing()),
        }
    }

    async fn book_owed(
        &self,
        ctx: &mut Context,
        id: MovementId,
        one: Owed,
        funds: &Funds,
    ) -> Result<(), Fault> {
        let principal = Principal::module(self.parts.cell, Module::Movement, "movement.Submit")
            .ok_or(Fault::Damaged("purpose"))?;
        let now = self.parts.clock.now();
        let deadline = Instant::from_unix_millis(self.now().saturating_add(CALL_MS))
            .map_err(|_| Fault::Damaged("instant"))?;
        let call = Call::new(principal, deadline).with_key(key_of_step(id, POST)?);
        let admitted = Admitted::check(&call).map_err(Fault::General)?;
        let request = PostRequest {
            movement_id: id,
            r#type: Code::parse(&one.quoted.kind).map_err(|_| Fault::Damaged("type"))?,
            lines: lines(&one.quoted, funds, one.shortfall)?,
            value_date: self
                .parts
                .zone
                .business_date(now, self.parts.closing)
                .map_err(|_| Fault::Damaged("instant"))?,
            // Empty for a rule: nobody has confirmed it (wallets.md §4.1).
            approved_by: Vec::new(),
        };
        let proof = (one.basis.class, one.quoted.hash);
        let booking = self.booking(id, Act::Owed(Box::new(one)), proof);
        let provider = &self.parts.provider;
        self.boundaries.step_boundary(Boundary::new(
            "movement.Submit",
            "book_owed",
            Moment::BeforeChange,
        ));
        let posted = provider.post_after(ctx, &admitted, request, &booking, &booking);
        let Err(halt) = posted.await else {
            return Ok(());
        };
        let stopped = booking.stopped.into_inner();
        Err(match stopped.unwrap_or_else(PoisonError::into_inner) {
            Some(Stopped::Failed(fault)) => *fault,
            _ => match halt.pass() {
                Halted::Refused(refused) => Fault::Booking(Box::new(refused)),
                Halted::Unknown(_) => Fault::Unresolved,
            },
        })
    }

    /// The first part of the booking: the movement with its basis, and its states.
    pub(crate) async fn owed(
        &self,
        tx: &mut Tx<'_>,
        id: MovementId,
        one: &Owed,
    ) -> Result<bool, Fault> {
        use MovementState::{Authorised, Checking, Completed, Received};
        let (quoted, basis) = (&one.quoted, &one.basis);
        let rule = basis.rule.as_ref();
        let statement = basis.statement.as_ref();
        self.point()?;
        let stored = tx
            .optional::<PutOwed>((
                row(id.to_bytes()),
                one.reference.as_str(),
                one.quote,
                one.module,
                one.key,
                basis.class.as_str(),
                rule.map(|rule| rule.0.as_str()),
                rule.map(|rule| rule.1),
                rule.map(|rule| rule.2.as_str()),
                statement.map(|statement| statement.0.as_str()),
                statement.map(|statement| statement.1.as_str()),
                basis.text.as_str(),
                one.shortfall,
                one.kept,
                self.now(),
            ))
            .await?;
        match stored.as_ref().map(|(word,)| word.as_str()) {
            Some("done") => {}
            _ => return Err(MovementError::QuoteExpired.into()),
        }
        self.point()?;
        for change in [
            (Received, Checking),
            (Checking, Authorised),
            (Authorised, Completed),
        ] {
            step(tx, id, change, None, self.now()).await?;
        }
        let owner = entity(&quoted.owner)?;
        let owing = (one.shortfall > 0).then_some("1320");
        let given = (quoted.from.as_deref() == Some("1330")).then_some("1330");
        for account in [owing, given].into_iter().flatten() {
            let currency = quoted.amount.currency();
            let wallets = &self.parts.wallets;
            wallets.open_owed(tx, account, &owner, currency).await?;
        }
        self.point()?;
        Ok(true)
    }

    /// The last part: what was booked is what is owed, and the event tells it.
    pub(crate) async fn owed_booked(&self, tx: &mut Tx<'_>, id: MovementId) -> Result<(), Fault> {
        self.point()?;
        tx.optional::<CheckOwed>((row(id.to_bytes()),)).await?;
        self.announce(tx, id).await
    }
}

fn answer(movement: Movement) -> SubmitResponse {
    SubmitResponse {
        movement,
        permit: None,
    }
}

fn account(of: &str, owner: Option<&str>) -> Result<ProviderPlace, Fault> {
    Ok(ProviderPlace::Account(ProviderAccount {
        account_code: code(of)?,
        owner_ref: owner.map(entity).transpose()?,
    }))
}

/// The institution keeps one account for each owner of a debt or a credit, and one for a scheme.
fn own(of: &str, owner: &str) -> Result<ProviderPlace, Fault> {
    account(of, matches!(of, "1320" | "1330").then_some(owner))
}

/// The payers in their order, the shortfall last, and who receives.
fn lines(quoted: &Quoted, funds: &Funds, shortfall: i64) -> Result<Vec<ProviderLine>, Fault> {
    let currency = quoted.amount.currency();
    let line = |place, side, units| ProviderLine {
        place,
        side,
        amount: Money::new(currency, units),
    };
    let mut lines = Vec::new();
    if let Some(from) = &quoted.from {
        let place = own(from, &quoted.owner)?;
        lines.push(line(place, LedgerSide::Debit, quoted.amount.minor_units()));
    } else {
        let mut left = quoted.amount.minor_units().saturating_sub(shortfall);
        for (payer, units) in &funds.payers {
            let part = left.min(*units);
            left = left.saturating_sub(part);
            if part > 0 {
                let place = match payer {
                    Payer::Unsettled => account("2210", Some(&quoted.owner))?,
                    Payer::Reserve => account("2220", Some(&quoted.owner))?,
                    Payer::Wallet => ProviderPlace::Wallet(wallet_id(quoted.source)?),
                };
                lines.push(line(place, LedgerSide::Debit, part));
            }
        }
        if left > 0 {
            let source: WalletId = wallet_id(quoted.source)?;
            let available = Money::new(currency, funds.sum());
            return Err(crate::refusals::insufficient(source, available));
        }
        if shortfall > 0 {
            let place = own("1320", &quoted.owner)?;
            lines.push(line(place, LedgerSide::Debit, shortfall));
        }
    }
    let place = match &quoted.to {
        Some(to) => own(to, &quoted.owner)?,
        None => ProviderPlace::Wallet(wallet_id(quoted.destination)?),
    };
    lines.push(line(place, LedgerSide::Credit, quoted.amount.minor_units()));
    Ok(lines)
}

/// Shows such movements as what they are: their accounts, their basis and their original.
pub(crate) async fn show_owed(
    tx: &mut Tx<'_>,
    ids: &[RowId],
    all: &mut [Stored],
) -> Result<(), Fault> {
    if !all
        .iter()
        .any(|one| is_owed(one.movement.movement_type.as_str()))
    {
        return Ok(());
    }
    for (id, from, to, merchant, original, class, hash, shortfall) in
        tx.all::<OwedShown>((ids,)).await?
    {
        let Some(one) = all
            .iter_mut()
            .find(|one| row(one.movement.movement_id.to_bytes()) == id)
        else {
            continue;
        };
        one.shortfall = Some(shortfall).filter(|units| *units > 0);
        let movement = &mut one.movement;
        if let Some(from) = from {
            movement.source = institution(&from)?;
        } else if let Some(merchant) = merchant {
            movement.source = merchant_end(merchant)?;
        }
        if let Some(to) = to {
            movement.destination = institution(&to)?;
        }
        movement.approval_id = None;
        movement.proof_class = match class.as_str() {
            "rule" => MovementProofClass::Rule,
            "card" => MovementProofClass::Card,
            "inbound" => MovementProofClass::Inbound,
            _ => return Err(Fault::Damaged("class")),
        };
        movement.proof_hash = Some(hash_of(*hash.as_bytes())?);
        if let Some(original) = original {
            let parent = MovementId::from_bytes(*original.as_bytes());
            movement.parent_id = Some(parent.map_err(|_| Fault::Damaged("movement"))?);
            let back = movement.movement_type.as_str() == CHARGEBACK;
            movement.relation = Some(if back {
                MovementRelation::ChargesBack
            } else {
                MovementRelation::Corrects
            });
        }
    }
    Ok(())
}
