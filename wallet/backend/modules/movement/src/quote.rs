// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! `movement.Quote`: price and checks of a planned movement (MOV-001 to MOV-005). Nothing is
//! reserved and no counter changes.

use kit_contract::{Admitted, Code, Module};
use kit_db::{Cause, Context, RowId, Tx};
use kit_flow::{Boundary, Moment};
use kit_ids::{Instant, PartyId, QuoteId, WalletId};
use kit_money::{Money, PositiveMoney};
use pricing_limits::{Effect, GiveBack, Price, PriceRequest, PricingRefusal};
use wallets::WalletError;

use crate::content::{canonical, object};
use crate::counter::{Counter, at_counter_only, into_float};
use crate::definitions::CASH_BY_CODE;
use crate::engine::{Asker, CLAIM, Customer, CutOff, Fault, Receiver, outbound, row, wallet_of};
use crate::exchange::{EXCHANGE, Exchanged};
use crate::expected::Expected;
use crate::governance::Judged;
use crate::holders::others;
use crate::owed::is_owed;
use crate::payee::outside_of;
use crate::ports::ServiceRules;
use crate::ports::{Rules, WalletFacts};
use crate::price::{Sums, limit_request, pricing_code, seated, sums};
use crate::queries::{
    NeedHolders, NeedSecond, NoteKey, NoteReference, PutClaim, PutExchange, PutGiveBack, PutQuote,
    PutService, Recent,
};
use crate::refusals::{insufficient, plain};
use crate::shop::{PAYMENT, REFUND, ShopTerms};
use crate::{
    Engine, MovementAmountMode, MovementError, MovementProofClass, QuoteRequest, QuoteResponse, op,
};

pub(crate) struct Priced {
    pub(crate) price: Price,
    pub(crate) sums: Sums,
    pub(crate) plus: bool,
}

/// The module that owns a service, and what it is paid by.
type Owned<'m> = (&'m str, ServiceRules);

impl Engine {
    async fn price(
        &self,
        tx: &mut Tx<'_>,
        rules: &Rules,
        request: &QuoteRequest,
        definition: &crate::definitions::Definition,
        (from, to, destination): (&WalletFacts, &Receiver, RowId),
        arrives: Option<Money>,
    ) -> Result<Priced, Fault> {
        let amount: PositiveMoney = request.amount.require_positive()?;
        // A limit on the largest balance of a receiving wallet needs what it holds now.
        let balance = if to.limits.is_some() {
            let destination = crate::stored::wallet(destination)?;
            let found = self.parts.wallets.balance(tx, destination).await?;
            // A float is filled at a counter only, and there nothing else is.
            let float = found.kind == wallets::WalletKind::AgentFloat;
            if float != into_float(request.movement_type.as_str()) {
                return Err(MovementError::DestinationNotUsable.into());
            }
            Some(found.booked)
        } else {
            None
        };
        let kind = pricing_code(request.movement_type.as_str())?;
        let counter = request.counter.is_some();
        let facts = seated(from.limits.facts.clone(), kind, counter.then_some(true))?;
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
            (request.amount, arrives.unwrap_or(price.receiver_gets)),
            from,
            to,
            (false, counter),
        )?;
        let verdict = self
            .parts
            .pricing
            .check_limits(tx, &rules.limits, &rules.rates, &limits, balance)
            .await?;
        if let Some(refusal) = verdict.refusal {
            return Err(
                pricing_limits::PricingFault::from(PricingRefusal::Limit(Box::new(refusal))).into(),
            );
        }
        if verdict
            .demands
            .iter()
            .any(|d| d.effect != Effect::ApproveMore)
        {
            return Err(MovementError::TypeNotAvailable.into());
        }
        let plus = !verdict.demands.is_empty();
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
        if let Some(outlet) = &request.counter {
            return self
                .quote_at_counter(ctx, admitted, (&request, outlet))
                .await;
        }
        if let Some(module) = admitted.principal().calling_module() {
            if request.mandate.is_none() && is_owed(request.movement_type.as_str()) {
                return self.quote_owed(ctx, module.name(), &request).await;
            }
            // With the pass of a customer a module asks for the offer that the customer sees.
            if request.mandate.is_some() || admitted.principal().person_role().is_none() {
                return self.quote_mandate(ctx, module.name(), &request).await;
            }
        }
        let customer = Customer::behind(admitted)?;
        if request.mandate.is_some() {
            return Err(MovementError::TypeNotAvailable.into());
        }
        let mut asker = customer.asker();
        self.asked_help(&mut asker).await?;
        let ends = [&request.source, &request.destination];
        let named: Vec<_> = ends
            .iter()
            .filter_map(|e| wallet_of(e, "source").ok())
            .collect();
        let directory = &self.parts.directory;
        directory.learn(ctx, "movement.Quote", &named).await?;
        let (asker, request) = (&asker, &request);
        let boundary = Boundary::new("movement.Quote", "store", Moment::BeforeChange);
        self.boundaries.step_boundary(boundary);
        ctx.transaction_boxed(Cause::operation("movement.Quote"), |tx| {
            Box::pin(self.quote_in(tx, asker, request, None))
        })
        .await
    }

    /// The definition of a type that this build can start and carry out for this asker.
    fn startable(
        &self,
        name: &str,
        customer: &Asker,
        service: Option<&'static str>,
    ) -> Option<&'static crate::definitions::Definition> {
        // A module pays with a mandate or the word of a company, a person with their own
        // (MOV-110).
        let class = match customer.key {
            Some(_) => MovementProofClass::Person,
            None if customer.device == crate::containers::MODULE => MovementProofClass::Company,
            None => MovementProofClass::Mandate,
        };
        let known = crate::definitions::definition(name).filter(|d| d.permits(class));
        known.filter(|d| {
            if customer.program {
                return d.name == PAYMENT && self.merchants.is_some();
            }
            if let Some(module) = service {
                let own = d.name == "partner_payment"
                    || (d.name == CASH_BY_CODE && module == Module::Cards.name());
                return own && customer.key.is_some();
            }
            if at_counter_only(d.name) {
                return customer.counter.is_some() && customer.key.is_some();
            }
            if d.name == CLAIM {
                return self.claims.is_some() && self.outbound.is_some() && customer.key.is_some();
            }
            if matches!(d.name, PAYMENT | REFUND) {
                return self.merchants.is_some() && customer.key.is_some();
            }
            if crate::goal::direction(d.name).is_some() {
                return crate::goal::startable(d.name, customer);
            }
            matches!(d.name, "own_transfer" | "p2p_transfer" | EXCHANGE)
                // Without a person at it only what a mandate for a payee outside carries.
                || (outbound(d.name)
                    && self.outbound.is_some()
                    && if customer.key.is_some() {
                        d.name != crate::debit::NETWORK_DEBIT
                    } else {
                        crate::debit::carries_out(&customer.device, d.name)
                    })
        })
    }

    pub(crate) async fn quote_in(
        &self,
        tx: &mut Tx<'_>,
        customer: &Asker,
        request: &QuoteRequest,
        service: Option<&'static str>,
    ) -> Result<QuoteResponse, Fault> {
        let name = request.movement_type.as_str();
        let definition = self
            .startable(name, customer, service)
            .ok_or(MovementError::TypeNotAvailable)?;
        plain(request, service.is_some())?;
        // An outlet counts only where a module has named it.
        let named = request.counter.is_some() || request.counter_receiver.is_some();
        if named && customer.counter.is_none() {
            return Err(MovementError::TypeNotAvailable.into());
        }
        let rules = self
            .parts
            .configuration
            .rules(name, request.amount.currency())
            .ok_or(MovementError::TypeNotAvailable)?;
        let source = wallet_of(&request.source, "source")?;
        let (destination, owned, shop) = self
            .drawn_to(tx, service, (customer.party, source), request)
            .await?;
        let (available, from, mut to) = match &owned {
            Some((_, payee)) => self.service_ends(tx, customer.party, source, payee).await?,
            None => {
                self.ends(
                    tx,
                    name,
                    customer.party,
                    (source, destination),
                    customer.counter.as_ref(),
                )
                .await?
            }
        };
        if let Some(shop) = &shop {
            shop.show(&mut to);
        }
        let mut new = self.new_quote(&rules)?;
        let exchange = self
            .drawn_exchange(
                tx,
                request,
                (customer.party, destination),
                &from.limits.facts,
                &mut new,
            )
            .await?;
        let arrives = exchange.as_ref().map(|(given, ..)| given.received);
        let mut priced = self
            .price(
                tx,
                &rules,
                request,
                definition,
                (&from, &to, destination),
                arrives,
            )
            .await?;
        if let Some(shop) = &shop
            && !shop.allows(&priced, request.amount)
        {
            return Err(MovementError::TypeNotAvailable.into());
        }
        // The payer of a refunded payment gets the charges back on top of the amount.
        if let Some(shop) = &shop {
            let (fee, tax, _) = shop.back;
            let back = Money::new(request.amount.currency(), fee.saturating_add(tax));
            priced.price.receiver_gets = priced.price.receiver_gets.checked_add(back)?;
        }
        let received = arrives.unwrap_or(priced.price.receiver_gets);
        let expected = self.expected(name, received, new.now)?;
        let pays = priced.price.source_pays;
        self.helper_allows(tx, customer, request, (&to, pays))
            .await?;
        Self::enough(tx, shop.as_ref(), (source, available), pays).await?;
        let ends = ((source, destination), (customer.party, to.owner));
        let judged = self
            .governed_quote(tx, &rules, (customer, request), ends)
            .await?;
        priced.plus |= judged.plus;
        let others = others(&from, customer.party)?;
        // Nobody is there to confirm for a module, and two needs at once are not built.
        if !others.is_empty() && customer.key.is_none() {
            return Err(wallets::Fault::from(WalletError::HolderApprovalMissing).into());
        }
        // Money sent out waits for nobody else yet.
        let alone = outbound(name) || owned.is_some() || name == CLAIM || shop.is_some();
        if alone && !others.is_empty() {
            return Err(wallets::Fault::from(WalletError::HolderApprovalMissing).into());
        }
        if (alone || !others.is_empty()) && request.second_person.is_some() {
            return Err(MovementError::TypeNotAvailable.into());
        }
        let claim = self.claim_terms(name, request.amount, &priced.price)?;
        let discount = self.discount_for(name, request.amount)?;
        let drawn = Drawn {
            expected,
            judged,
            discount,
            request,
            to,
            payer_name: from.name,
            priced,
            wallets: (source, destination),
            version: definition.version,
            new,
            others,
            claim,
            exchange,
            shop,
            service: owned.map(|(module, payee)| (module, payee.lifetime_ms, payee.most_captures)),
        };
        self.store(tx, customer, &rules, &drawn).await
    }

    /// Refuses more than the source holds; for a refund also counts what is not settled yet.
    async fn enough(
        tx: &mut Tx<'_>,
        shop: Option<&ShopTerms>,
        (source, available): (WalletId, Money),
        pays: Money,
    ) -> Result<(), Fault> {
        // The ledger refuses what the unsettled account does not hold.
        let held = match shop.and_then(ShopTerms::refunds) {
            Some(merchant) => Self::unsettled(tx, merchant, pays).await?,
            None => Money::new(pays.currency(), 0),
        };
        if available.checked_add(held)?.checked_cmp(pays)?.is_lt() {
            return Err(insufficient(source, available));
        }
        Ok(())
    }

    /// The row of the destination; with the payee of a service or the merchant behind it.
    async fn drawn_to<'m>(
        &self,
        tx: &mut Tx<'_>,
        service: Option<&'m str>,
        (party, source): (PartyId, WalletId),
        request: &QuoteRequest,
    ) -> Result<(RowId, Option<Owned<'m>>, Option<ShopTerms>), Fault> {
        let name = request.movement_type.as_str();
        if let Some(module) = service {
            let currency = request.amount.currency();
            let (destination, payee) =
                self.service_rules(module, name, &request.destination, currency)?;
            return Ok((destination, Some((module, payee)), None));
        }
        if matches!(name, PAYMENT | REFUND) {
            let (wallet, terms) = self.shop_terms(tx, party, source, request).await?;
            return Ok((row(wallet.to_bytes()), None, Some(terms)));
        }
        let destination = if outbound(name) {
            let rules = self
                .parts
                .configuration
                .sending(name, request.amount.currency())
                .ok_or(MovementError::NetworkUnavailable)?;
            if rules.cut_off(request.amount.minor_units()) {
                return Err(CutOff.into());
            }
            outside_of(name, &request.destination)?
        } else if name == CLAIM {
            outside_of(name, &request.destination)?
        } else {
            row(wallet_of(&request.destination, "destination")?.to_bytes())
        };
        Ok((destination, None, None))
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
        let (owner, name) = (customer.party.to_string(), &drawn.payer_name);
        let another = |one: &Counter| one.actor != customer.party;
        let for_them = customer.helper.is_some() || customer.counter.as_ref().is_some_and(another);
        let whom = for_them.then_some((owner.as_str(), name.as_str()));
        let payment = drawn.payment(&id_text, &until, whom)?;
        drawn.insert(tx, customer, &canonical(&payment)).await?;
        Self::keep_helper(tx, customer, row(drawn.new.id.to_bytes())).await?;
        Self::keep_counter(tx, customer, row(drawn.new.id.to_bytes())).await?;
        if let Some(discount) = drawn.discount {
            Self::keep_discount(tx, row(drawn.new.id.to_bytes()), discount).await?;
        }
        if let Some((given, _, ppm)) = &drawn.exchange {
            let quote = row(drawn.new.id.to_bytes());
            tx.optional::<PutExchange>((
                quote,
                given.received.currency().code(),
                given.received.minor_units(),
                given.margin.minor_units(),
                &given.text,
                i64::from(*ppm),
            ))
            .await?;
        }
        if let Some(terms) = &drawn.shop {
            Self::keep_shop(tx, row(drawn.new.id.to_bytes()), terms).await?;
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
        if let Some(reference) = &drawn.request.structured_reference {
            let quote = row(drawn.new.id.to_bytes());
            tx.optional::<NoteReference>((quote, reference.as_str()))
                .await?;
        }
        let warnings = drawn.warnings(recent.is_some())?;
        let content = object(&payment, drawn.new.expires)?;
        Ok(QuoteResponse {
            quote: drawn.answer(content, warnings)?,
        })
    }
}

pub(crate) struct New {
    pub(crate) id: QuoteId,
    pub(crate) now: Instant,
    pub(crate) expires: Instant,
}

/// A quote that has passed every check and is about to be stored.
pub(crate) struct Drawn<'r> {
    /// The way and the arrival.
    pub(crate) expected: Expected,
    /// What the rules and the risk side say.
    pub(crate) judged: Judged,
    pub(crate) shop: Option<ShopTerms>,
    pub(crate) request: &'r QuoteRequest,
    pub(crate) to: Receiver,
    /// The name of the payer, for a person who pays for them.
    pub(crate) payer_name: String,
    pub(crate) priced: Priced,
    pub(crate) wallets: (WalletId, RowId),
    pub(crate) version: u32,
    pub(crate) new: New,
    /// The other holders who have to confirm.
    pub(crate) others: Vec<PartyId>,
    /// What the receiving side leaves to the institution.
    pub(crate) discount: Option<Money>,
    /// What an exchange gives and its rate.
    pub(crate) exchange: Option<(Exchanged, kit_money::Rate, i32)>,
    /// The lifetime of the claim and whether the charges come back without one.
    pub(crate) claim: Option<(i64, bool)>,
    /// The module that owns the service, its lifetime and the most captures.
    pub(crate) service: Option<(&'static str, i64, u32)>,
}

impl Drawn<'_> {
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
        let rule = match price.give_back {
            GiveBack::Full => "full",
            GiveBack::Proportion => "proportion",
            GiveBack::None => "none",
        };
        let id = row(self.new.id.to_bytes());
        tx.optional::<PutGiveBack>((id, rule)).await?;
        Ok(())
    }
}

pub(crate) fn code(text: &str) -> Result<Code, Fault> {
    Code::parse(text).map_err(|_| Fault::Damaged("code"))
}
