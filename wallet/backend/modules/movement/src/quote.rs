// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! `movement.Quote`: price and checks of a planned movement (MOV-001 to MOV-005). Nothing is
//! reserved and no counter changes.

use kit_contract::{Admitted, Code};
use kit_db::{Cause, Context, RowId, Tx};
use kit_ids::{Instant, PartyId, QuoteId, WalletId};
use kit_money::{Money, PositiveMoney};
use pricing_limits::{Effect, GiveBack, Payer, Price, PriceRequest, PricingRefusal};
use wallets::WalletError;

use crate::content::{Payment, canonical, object};
use crate::engine::{Asker, CLAIM, Customer, Fault, Receiver, outbound, row, wallet_of};
use crate::holders::{RULE, others};
use crate::payee::outside_of;
use crate::ports::{Rules, WalletFacts};
use crate::price::{Sums, in_app, limit_request, pricing_code, sums};
use crate::queries::{NeedHolders, NeedSecond, NoteKey, PutClaim, PutQuote, PutService, Recent};
use crate::stored::charges;
use crate::{
    Engine, MovementAmountMode, MovementApprovalLevel, MovementContent, MovementError,
    MovementQuote, MovementSecondPerson, MovementVersion, QuoteRequest, QuoteResponse, op,
};

const DAY: i64 = 86_400_000;

pub(crate) fn act(movement_type: &str) -> &'static str {
    match movement_type {
        "own_transfer" => "payment_own",
        "bill_payment" | "prepaid_purchase" => "payment_bill",
        "airtime_purchase" => "payment_airtime",
        "partner_payment" => "payment_partner",
        _ => "payment_send",
    }
}

struct Priced {
    price: Price,
    sums: Sums,
    plus: bool,
}

impl Engine {
    async fn price(
        &self,
        tx: &mut Tx<'_>,
        rules: &Rules,
        request: &QuoteRequest,
        definition: &crate::definitions::Definition,
        (from, to): (&WalletFacts, &Receiver),
    ) -> Result<Priced, Fault> {
        let amount: PositiveMoney = request.amount.require_positive()?;
        let facts = in_app(
            from.limits.facts.clone(),
            pricing_code(request.movement_type.as_str())?,
        )?;
        let price = pricing_limits::price(
            &rules.fees,
            &rules.packs,
            &PriceRequest {
                amount,
                facts: &facts,
                places: &from.limits.places,
                free_used: 0,
            },
        )?;
        let sums = sums(&price, definition)?;
        if request.amount_mode == MovementAmountMode::Receive
            && price.receiver_gets != request.amount
        {
            return Err(MovementError::TypeNotAvailable.into());
        }
        let limits = limit_request(
            &request.movement_type,
            self.parts.clock.now(),
            (request.amount, price.receiver_gets),
            from,
            to,
            false,
        )?;
        let verdict = self
            .parts
            .pricing
            .check_limits(tx, &rules.limits, &rules.rates, &limits, None)
            .await?;
        if let Some(refusal) = verdict.refusal {
            return Err(
                pricing_limits::PricingError::from(PricingRefusal::Limit(Box::new(refusal))).into(),
            );
        }
        if verdict
            .demands
            .iter()
            .any(|d| d.effect != Effect::ApproveMore)
        {
            return Err(MovementError::TypeNotAvailable.into());
        }
        let mut plus = !verdict.demands.is_empty();
        if let Some(from) = rules.approve_plus_from {
            plus |= request.amount.checked_cmp(from)?.is_ge();
        }
        Ok(Priced { price, sums, plus })
    }

    /// Price and checks of a planned payment between wallets.
    ///
    /// # Errors
    /// The first refusal that applies; a general code for a malformed request.
    pub async fn quote(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::Quote>,
        request: QuoteRequest,
    ) -> Result<QuoteResponse, Fault> {
        if let Some(module) = admitted.principal().calling_module() {
            return self.quote_mandate(ctx, module.name(), &request).await;
        }
        let customer = Customer::of(admitted)?;
        if request.mandate.is_some() {
            return Err(MovementError::TypeNotAvailable.into());
        }
        let asker = customer.asker();
        let (asker, request) = (&asker, &request);
        ctx.transaction_boxed(Cause::operation("movement.Quote"), |tx| {
            Box::pin(self.quote_in(tx, asker, request, None))
        })
        .await
    }

    pub(crate) async fn quote_in(
        &self,
        tx: &mut Tx<'_>,
        customer: &Asker,
        request: &QuoteRequest,
        service: Option<&'static str>,
    ) -> Result<QuoteResponse, Fault> {
        let name = request.movement_type.as_str();
        // Only these can be started and carried out by this build.
        let definition = crate::definitions::definition(name)
            .filter(|d| {
                if service.is_some() {
                    return d.name == "partner_payment" && customer.key.is_some();
                }
                if d.name == CLAIM {
                    return self.claims.is_some()
                        && self.outbound.is_some()
                        && customer.key.is_some();
                }
                matches!(d.name, "own_transfer" | "p2p_transfer")
                    || (outbound(d.name) && self.outbound.is_some() && customer.key.is_some())
            })
            .ok_or(MovementError::TypeNotAvailable)?;
        plain(request, service.is_some())?;
        let rules = self
            .parts
            .configuration
            .rules(name, request.amount.currency())
            .ok_or(MovementError::TypeNotAvailable)?;
        let source = wallet_of(&request.source, "source")?;
        let mut owned = None;
        let destination = if let Some(module) = service {
            let found = self.service_rules(
                module,
                name,
                &request.destination,
                request.amount.currency(),
            )?;
            owned = Some((module, found.1));
            found.0
        } else if outbound(name) {
            self.parts
                .configuration
                .sending(name, request.amount.currency())
                .ok_or(MovementError::NetworkUnavailable)?;
            outside_of(name, &request.destination)?
        } else if name == CLAIM {
            outside_of(name, &request.destination)?
        } else {
            row(wallet_of(&request.destination, "destination")?.to_bytes())
        };
        let (available, from, to) = match &owned {
            Some((_, payee)) => self.service_ends(tx, customer.party, source, payee).await?,
            None => {
                self.ends(tx, name, customer.party, source, destination)
                    .await?
            }
        };
        let priced = self
            .price(tx, &rules, request, definition, (&from, &to))
            .await?;
        if available.checked_cmp(priced.price.source_pays)?.is_lt() {
            return Err(insufficient(source, available));
        }
        let others = others(&from, customer.party)?;
        // Nobody is there to confirm for a module, and two needs at once are not built.
        if !others.is_empty() && customer.key.is_none() {
            return Err(wallets::Fault::from(WalletError::HolderApprovalMissing).into());
        }
        // Money sent out waits for nobody else yet.
        let alone = outbound(name) || owned.is_some() || name == CLAIM;
        if alone && !others.is_empty() {
            return Err(wallets::Fault::from(WalletError::HolderApprovalMissing).into());
        }
        if (alone || !others.is_empty()) && request.second_person.is_some() {
            return Err(MovementError::TypeNotAvailable.into());
        }
        let claim = if name == CLAIM {
            // The claimant gets the whole amount.
            if priced.price.receiver_gets != request.amount {
                return Err(MovementError::TypeNotAvailable.into());
            }
            let lifetime = self
                .parts
                .configuration
                .claim_lifetime(request.amount.currency())
                .filter(|ms| (DAY..=30 * DAY).contains(ms))
                .ok_or(MovementError::TypeNotAvailable)?;
            Some((lifetime, priced.price.give_back != GiveBack::None))
        } else {
            None
        };
        let discount = self.discount_for(name, request.amount)?;
        let new = self.new_quote(&rules)?;
        let drawn = Drawn {
            discount,
            request,
            to,
            priced,
            wallets: (source, destination),
            version: definition.version,
            new,
            others,
            claim,
            service: owned.map(|(module, payee)| (module, payee.lifetime_ms, payee.most_captures)),
        };
        self.store(tx, customer, &rules, &drawn).await
    }

    fn new_quote(&self, rules: &Rules) -> Result<New, Fault> {
        let now = self.parts.clock.now();
        let expires = now
            .unix_millis()
            .checked_add(rules.quote_lifetime_ms)
            .and_then(|ms| Instant::from_unix_millis(ms).ok())
            .ok_or(Fault::Damaged("lifetime"))?;
        let id = QuoteId::new(&*self.parts.clock, &*self.parts.random);
        Ok(New { id, now, expires })
    }

    async fn store(
        &self,
        tx: &mut Tx<'_>,
        customer: &Asker,
        rules: &Rules,
        drawn: &Drawn<'_>,
    ) -> Result<QuoteResponse, Fault> {
        let (id_text, until) = (drawn.new.id.to_string(), drawn.new.expires.to_string());
        let payment = drawn.payment(&id_text, &until)?;
        drawn.insert(tx, customer, &canonical(&payment)).await?;
        if let Some(discount) = drawn.discount {
            Self::keep_discount(tx, row(drawn.new.id.to_bytes()), discount).await?;
        }
        if let Some((lifetime, give_back)) = drawn.claim {
            let quote = row(drawn.new.id.to_bytes());
            tx.optional::<PutClaim>((quote, lifetime, give_back))
                .await?;
        }
        if let Some((module, lifetime, most)) = drawn.service {
            let quote = row(drawn.new.id.to_bytes());
            let most = i32::try_from(most).map_err(|_| Fault::Damaged("captures"))?;
            tx.optional::<PutService>((quote, module, lifetime, most))
                .await?;
        }
        if let Some(key) = &customer.key {
            tx.optional::<NoteKey>((row(drawn.new.id.to_bytes()), key.as_str()))
                .await?;
        }
        if let Some(second) = &drawn.request.second_person {
            let quote = row(drawn.new.id.to_bytes());
            tx.optional::<NeedSecond>((quote, second.rule.as_str(), second.set_by.as_str()))
                .await?;
        }
        if !drawn.others.is_empty() {
            let holders: Vec<String> = drawn.others.iter().map(ToString::to_string).collect();
            tx.optional::<NeedHolders>((row(drawn.new.id.to_bytes()), &holders))
                .await?;
        }
        let since = drawn
            .new
            .now
            .unix_millis()
            .saturating_sub(rules.duplicate_window_ms);
        let recent = tx
            .optional::<Recent>((
                row(drawn.wallets.0.to_bytes()),
                drawn.wallets.1,
                drawn.request.amount.minor_units(),
                since,
            ))
            .await?;
        let warnings = match recent {
            Some(_) => vec![code("possible_duplicate")?],
            None => Vec::new(),
        };
        let content = object(&payment, drawn.new.expires)?;
        Ok(QuoteResponse {
            quote: drawn.answer(content, warnings)?,
        })
    }
}

struct New {
    id: QuoteId,
    now: Instant,
    expires: Instant,
}

/// A quote that has passed every check and is about to be stored.
struct Drawn<'r> {
    request: &'r QuoteRequest,
    to: Receiver,
    priced: Priced,
    wallets: (WalletId, RowId),
    version: u32,
    new: New,
    /// The other holders who have to confirm.
    others: Vec<PartyId>,
    /// What the receiving side leaves to the institution.
    discount: Option<Money>,
    /// The lifetime of the claim and whether the charges come back without one.
    claim: Option<(i64, bool)>,
    /// The module that owns the service, its lifetime and the most captures.
    service: Option<(&'static str, i64, u32)>,
}

impl Drawn<'_> {
    fn payment<'a>(&'a self, quote: &'a str, until: &'a str) -> Result<Payment<'a>, Fault> {
        Ok(Payment {
            act: act(self.request.movement_type.as_str()),
            quote,
            until,
            amount: self.request.amount,
            to_account: &self.to.account,
            to_name: &self.to.name,
            charges: self.priced.sums.fee.checked_add(self.priced.sums.tax)?,
            total: self.priced.price.source_pays,
        })
    }

    /// The columns of the charge lines: code, amount and payer.
    fn lines(&self) -> (Vec<String>, Vec<i64>, Vec<String>) {
        let lines = &self.priced.price.lines;
        (
            lines.iter().map(|l| l.code.as_str().to_owned()).collect(),
            lines.iter().map(|l| l.amount.minor_units()).collect(),
            lines.iter().map(|l| payer(l.payer).to_owned()).collect(),
        )
    }

    /// What the request asked, or the other holders of the wallet (MOV-054).
    fn second_person(&self) -> Result<Option<MovementSecondPerson>, Fault> {
        if self.others.is_empty() {
            return Ok(self.request.second_person.clone());
        }
        Ok(Some(MovementSecondPerson {
            rule: code(RULE)?,
            approvers: u32::try_from(self.others.len()).map_err(|_| Fault::Damaged("holders"))?,
            set_by: code("wallets")?,
        }))
    }

    fn level(&self) -> (&'static str, MovementApprovalLevel) {
        if self.priced.plus {
            ("approve_plus", MovementApprovalLevel::ApprovePlus)
        } else {
            ("approve", MovementApprovalLevel::Approve)
        }
    }

    async fn insert(&self, tx: &mut Tx<'_>, customer: &Asker, content: &str) -> Result<(), Fault> {
        let ids = [
            row(self.new.id.to_bytes()),
            customer.session,
            row(self.wallets.0.to_bytes()),
            self.wallets.1,
        ];
        let texts = [
            self.request.movement_type.as_str().to_owned(),
            customer.party.to_string(),
            customer.device.clone(),
            customer.channel.to_owned(),
            self.to.owner.to_string(),
            self.request.amount.currency().code().to_owned(),
            self.level().0.to_owned(),
            content.to_owned(),
        ];
        let price = &self.priced.price;
        let numbers = [
            i64::from(self.version),
            self.request.amount.minor_units(),
            price.receiver_gets.minor_units(),
            price.source_pays.minor_units(),
            self.priced.sums.fee.minor_units(),
            self.priced.sums.tax.minor_units(),
            self.new.now.unix_millis(),
            self.new.expires.unix_millis(),
        ];
        let (codes, amounts, payers) = self.lines();
        tx.optional::<PutQuote>((&ids, &texts, &numbers, &codes, &amounts, &payers))
            .await?;
        Ok(())
    }

    fn answer(
        &self,
        content: MovementContent,
        warnings: Vec<Code>,
    ) -> Result<MovementQuote, Fault> {
        let request = self.request;
        let (codes, amounts, payers) = self.lines();
        Ok(MovementQuote {
            quote_id: self.new.id,
            movement_type: request.movement_type.clone(),
            source: request.source.clone(),
            destination: request.destination.clone(),
            amount_mode: request.amount_mode,
            amount: request.amount,
            received: self.priced.price.receiver_gets,
            charges: charges(&codes, &amounts, &payers, request.amount.currency())?,
            total: self.priced.price.source_pays,
            rate: None,
            route: None,
            arrives_from: self.new.now,
            arrives_to: self.new.now,
            executes_on: None,
            approval_level: self.level().1,
            content: Some(content),
            commission: None,
            second_person: self.second_person()?,
            service_step: self.service.is_some(),
            structured_reference: None,
            warnings,
            versions: vec![MovementVersion {
                kind: code("definition")?,
                code: request.movement_type.clone(),
                version: self.version,
            }],
            expires_at: self.new.expires,
        })
    }
}

/// What is not built is refused and never ignored.
fn plain(request: &QuoteRequest, service: bool) -> Result<(), Fault> {
    let extra = !request.parts.is_empty()
        || request.structured_reference.is_some()
        || request.second_person.as_ref().is_some_and(|second| {
            // A company rule is decided by business, and more than one person is not built.
            second.approvers != 1 || second.set_by.as_str() == "business"
        })
        || request.service_step != service
        || request.parent_id.is_some()
        || request.relation.is_some();
    if extra {
        return Err(MovementError::TypeNotAvailable.into());
    }
    Ok(())
}

pub(crate) fn code(text: &str) -> Result<Code, Fault> {
    Code::parse(text).map_err(|_| Fault::Damaged("code"))
}

fn insufficient(source: WalletId, available: Money) -> Fault {
    let account = kit_ids::LedgerAccountId::from_bytes(source.to_bytes());
    match account {
        Ok(account_id) => Fault::Wallet(wallets::Fault::Ledger(ledger::Fault::Refused(
            ledger::LedgerError::InsufficientFunds {
                account_id,
                available,
            },
        ))),
        Err(_) => Fault::Damaged("account"),
    }
}

fn payer(payer: Payer) -> &'static str {
    match payer {
        Payer::Source => "source",
        Payer::Receiver => "receiver",
        Payer::Institution => "institution",
    }
}
