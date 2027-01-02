// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The answers of the parts around the module, as the tests play them.

use kit_contract::{Admitted, Halted, Refusal, Refused, Wire};
use kit_errors::codes::consent::Consent;
use kit_errors::codes::pricing_limits::PricingLimits;
use kit_errors::{GeneralError, UnknownCode, Unresolved};
use kit_ids::Instant;
use kit_ids::{MovementId, PartyId, WalletId};
use kit_money::{Currency, Money};
use serde_json::json;
use transfers::*;

use crate::world::*;

fn compared(expected: &str, name: &str) -> Checked {
    if name == expected {
        Checked::Match(Some(expected.to_owned()))
    } else if expected.starts_with(name.get(..4).unwrap_or(name)) {
        Checked::CloseMatch(expected.to_owned())
    } else {
        Checked::NoMatch(Some(expected.to_owned()))
    }
}

#[expect(
    clippy::unused_async_trait_impl,
    reason = "a part that the tests play waits for nothing"
)]
impl Parties for Around {
    async fn by_phone(&self, number: &str) -> Answered<Option<Person>> {
        self.called("by_phone");
        let found = |p: &&Person| p.phones.iter().any(|n| n == number);
        Ok(self.state().people.iter().find(found).cloned())
    }

    async fn person(&self, party: &str) -> Answered<Option<Person>> {
        self.called("person");
        let found = |p: &&Person| p.party_id == party;
        Ok(self.state().people.iter().find(found).cloned())
    }

    async fn compare_name(&self, party: &str, name: &str) -> Answered<Checked> {
        self.called("compare_name");
        let names = self.state().names;
        match names {
            Names::Silent => core::future::pending().await,
            Names::Down => Err(Down),
            _ => {
                let state = self.state();
                let person = state
                    .people
                    .iter()
                    .find(|p| p.party_id == party)
                    .ok_or(Down)?;
                Ok(compared(&person.name, name))
            }
        }
    }

    async fn put_external_account(
        &self,
        _: &str,
        account: &BankAccount,
        key: [u8; 16],
    ) -> Answered<String> {
        let reference = self.reference("xac", key);
        self.state()
            .accounts
            .insert(reference.clone(), account.clone());
        Ok(reference)
    }

    async fn put_phone(&self, _: &str, _: &str, key: [u8; 16]) -> Answered<String> {
        Ok(self.reference("xac", key))
    }

    async fn external_account(&self, reference: &str) -> Answered<Option<BankAccount>> {
        Ok(self.state().accounts.get(reference).cloned())
    }

    async fn put_note(&self, _: &str, text: &str, key: [u8; 16]) -> Answered<String> {
        let reference = self.reference("nte", key);
        self.state()
            .notes
            .insert(reference.clone(), text.to_owned());
        Ok(reference)
    }

    async fn notes(&self, references: &[&str]) -> Answered<Vec<Option<String>>> {
        let state = self.state();
        if state.notes_down {
            return Err(Down);
        }
        Ok(references
            .iter()
            .map(|r| state.notes.get(*r).cloned())
            .collect())
    }
}

#[expect(
    clippy::unused_async_trait_impl,
    reason = "a part that the tests play waits for nothing"
)]
impl Wallets for Around {
    async fn by_number(&self, number: &str) -> Answered<Option<Wallet>> {
        self.called("by_number");
        Ok(self
            .state()
            .wallets
            .iter()
            .find(|w| w.number == number)
            .cloned())
    }

    async fn by_id(&self, id: &str) -> Answered<Option<Wallet>> {
        Ok(self
            .state()
            .wallets
            .iter()
            .find(|w| w.wallet_id == id)
            .cloned())
    }

    async fn linked_account(&self, party: &str, account: &str) -> Answered<Option<LinkedAccount>> {
        let linked = LinkedAccount {
            currency: birr(1).currency(),
            may_debit: party == ME && account.ends_with('1'),
        };
        Ok(Some(linked))
    }
}

#[expect(
    clippy::unused_async_trait_impl,
    reason = "a part that the tests play waits for nothing"
)]
impl Network for Around {
    async fn request_return(&self, _: &str, _: &str, _: &str) -> Answered<bool> {
        self.called("request_return");
        Ok(!self.state().network_down)
    }

    async fn resolve_alias(&self, number: &str) -> Answered<Option<BankAccount>> {
        self.called("resolve_alias");
        Ok(self.state().aliases.get(number).cloned())
    }

    async fn bank(&self, code: &str) -> Answered<Option<Bank>> {
        let next_batch = Some("2026-12-02".to_owned());
        if self.state().banks_gone {
            return Ok(None);
        }
        Ok(match code {
            "BANKA" => Some(Bank {
                instant: Some((birr(1), birr(1_000_000))),
                next_batch,
            }),
            "BANKB" => Some(Bank {
                instant: None,
                next_batch,
            }),
            _ => None,
        })
    }

    async fn account_fits(&self, account: &BankAccount) -> Answered<bool> {
        Ok(!account.number.ends_with('0'))
    }

    async fn check_payee(&self, _: &BankAccount, name: Option<&str>) -> Answered<Checked> {
        self.called("check_payee");
        let names = self.state().names;
        let expected = self.state().bank_name.clone();
        match names {
            Names::Silent => core::future::pending().await,
            Names::Down => Err(Down),
            Names::Offers => Ok(Checked::NotOffered),
            Names::Compares => Ok(name.map_or(Checked::NotOffered, |n| compared(&expected, n))),
        }
    }

    async fn reported(&self, _: &BankAccount) -> Answered<Reported> {
        self.called("reported");
        self.state().reported.ok_or(Down)
    }

    async fn read_code(&self, code: &str) -> Answered<Option<CodeTarget>> {
        self.called("read_code");
        Ok(code
            .strip_prefix("OWN:")
            .map(|number| CodeTarget::Wallet(number.to_owned())))
    }
}

/// The agent to whom the float of the outlet belongs.
pub(crate) const AGENT: &str = "pty_01jv000000e00800000000000s";

impl Outlets for Around {
    async fn serve(&self, _: [u8; 16], ask: &ServeAsk) -> Result<Seat, Halted> {
        tokio::task::yield_now().await;
        let quote = ask.quote.as_ref();
        let sums = quote.map(|q| [q.amount, q.fee, q.tax].map(kit_money::Money::minor_units));
        self.state().served.push(sums);
        Ok(Seat {
            outlet: ask.counter.outlet_id,
            agent: PartyId::parse(AGENT).unwrap(),
            number: "1042".to_owned(),
            name: "A shop".to_owned(),
            float: WalletId::parse(&wallet_id(9)).unwrap(),
        })
    }
}

impl Around {
    fn quoted(&self, key: [u8; 16], ask: &QuoteAsk) -> Result<Quoted, Halted> {
        let mut state = self.state();
        state.calls.push("quote");
        state.asks.push(ask.clone());
        let carried = matches!(ask.movement_type.as_str(), "own_transfer" | "p2p_transfer");
        match state.engine {
            Engine::OnlyWallets if !carried => {
                return Err(TransferRefusal::from(GeneralError::FeatureDisabled).into());
            }
            Engine::OverLimit => {
                let reached = Limit::Period {
                    remaining: Money::new(Currency::parse("ETB").unwrap(), 100),
                    resets_at: Instant::parse(NOW).unwrap(),
                };
                return Err(Refusal::from(reached).into());
            }
            Engine::TermsOpen if !ask.own => {
                return Err(Refusal::from(Terms::NotAccepted).into());
            }
            Engine::Unknown => {
                let movement = MovementId::parse("mov_01m8qedc00e008000000000001").unwrap();
                let code = UnknownCode::DEADLINE_EXCEEDED;
                return Err(Unresolved::new(code, movement).into());
            }
            _ => {}
        }
        let next = u32::try_from(state.quotes.len()).unwrap().saturating_add(1);
        let number = match state.engine {
            Engine::OldQuote => 1,
            _ => *state.quotes.entry(key).or_insert(next),
        };
        let abroad = ask.movement_type == "remit_out";
        let currency = if ask.destination.reference == wallet_id(4) || abroad {
            "USD"
        } else {
            "ETB"
        };
        let received = if currency == "USD" {
            400
        } else {
            ask.amount.minor_units()
        };
        let mut destination = ask.destination.clone();
        let mut amount = ask.amount;
        match state.engine {
            Engine::OtherAmount => amount = birr(ask.amount.minor_units().saturating_add(1)),
            Engine::OtherReceiver => destination.reference = wallet_id(6),
            _ => {}
        }
        let mut quote = quote(
            ask,
            number,
            amount,
            Money::new(Currency::parse(currency).unwrap(), received),
        );
        if state.engine == Engine::HiddenCharge {
            quote.total = birr(ask.amount.minor_units().saturating_add(1));
            // A charge that the receiver pays takes nothing from the sender.
            let mut other = quote.write();
            let charge = json!([{"code": "fee", "payer": "receiver", "amount": birr(1).write()}]);
            let fields = other.as_object_mut().unwrap();
            fields.insert("charges".to_owned(), charge);
            quote = TransferQuote::accept(other).unwrap();
        }
        if state.lasting {
            quote.expires_at = Instant::parse("2099-01-01T00:00:00.000Z").unwrap();
        }
        if state.engine == Engine::Full {
            let mut full = quote.write();
            let more = json!({
                "serviceStep": true, "structuredReference": "INV_7", "commission": amount.write(),
                "secondPerson": {"rule": "large", "approvers": 1, "setBy": "movement"},
                "versions": [{"kind": "fee", "code": "standard", "version": 3}],
            });
            let object = full.as_object_mut().unwrap();
            object.extend(more.as_object().unwrap().clone());
            quote = TransferQuote::accept(full).unwrap();
        }
        Ok(Quoted {
            source: ask.source.clone(),
            destination,
            quote,
        })
    }
}

#[expect(
    clippy::unused_async_trait_impl,
    reason = "a part that the tests play waits for nothing"
)]
impl Payments for Around {
    async fn credit_return(&self, ask: &ReturnCredit) -> Answered<Option<Credited>> {
        self.called("credit_return");
        let state = self.state();
        let amount = match state.returns {
            Returns::NotBuilt => return Ok(None),
            Returns::Sent => ask.sent,
            Returns::Less => Money::new(ask.sent.currency(), 1),
        };
        Ok(Some(Credited {
            movement_id: "mov_01m8qedc00e008000000000077".to_owned(),
            original: ask.original.clone(),
            party: ask.party.clone(),
            amount,
        }))
    }

    async fn quote(
        &self,
        _: &Admitted<op::Prepare>,
        key: [u8; 16],
        ask: &QuoteAsk,
    ) -> Result<Quoted, Halted> {
        self.quoted(key, ask)
    }

    async fn quote_answer(
        &self,
        _: &Admitted<op::AnswerRequest>,
        key: [u8; 16],
        ask: &QuoteAsk,
    ) -> Result<Quoted, Halted> {
        self.state().lasting = true;
        self.quoted(key, ask)
    }

    async fn quote_return(
        &self,
        _: &Admitted<op::AnswerRecall>,
        key: [u8; 16],
        ask: &QuoteAsk,
    ) -> Result<Quoted, Halted> {
        self.quoted(key, ask)
    }
}

fn quote(ask: &QuoteAsk, number: u32, amount: Money, received: Money) -> TransferQuote {
    let id = format!("qte_01m8qedc00e00800000000{number:04}");
    let own = matches!(ask.movement_type.as_str(), "own_transfer" | "fx_conversion");
    let act = if own { "payment_own" } else { "payment_send" };
    let value = json!({
        "quoteId": id, "movementType": ask.movement_type, "amount": amount.write(),
        "received": received.write(), "total": amount.write(), "arrivesFrom": NOW,
        "arrivesTo": NOW, "approvalLevel": "approve", "expiresAt": NOW,
        "content": {"version": "v1", "act": act, "ref": id, "until": NOW},
    });
    TransferQuote::accept(value).unwrap()
}

kit_contract::module_errors! {
    /// The refusal of whoever asks for a quote while terms are open.
    pub enum Terms(Consent) {
        /// The day of the new terms has passed.
        NotAccepted = TERMS_NOT_ACCEPTED, FailedPrecondition, No;
    }
}

kit_contract::module_errors! {
    /// A limit refusal of movement.
    pub enum Limit(PricingLimits) {
        /// The amount of the period is used up.
        Period { remaining: Money, resets_at: Instant } =
            limit_period_amount(remaining, resets_at), FailedPrecondition, No;
    }
}

impl Settings for Around {
    fn rules(&self) -> Rules {
        self.state().rules
    }

    fn party_data(&self) -> (Currency, Vec<PartyData>) {
        let home = Currency::parse("ETB").unwrap();
        (home, self.state().party_data.clone())
    }
}

#[expect(
    clippy::unused_async_trait_impl,
    reason = "a part that the tests play waits for nothing"
)]
impl Acting for Around {
    async fn may_act(&self, wish: &Wish<'_>) -> Answered<Result<(), Refused>> {
        let mut state = self.state();
        state.wishes.push(crate::acting::said(wish));
        match state.may_act {
            Some(true) => Ok(Ok(())),
            Some(false) => Ok(Err(Refused::of(crate::acting::NoRight::Relation))),
            None => Err(Down),
        }
    }
}

#[expect(
    clippy::unused_async_trait_impl,
    reason = "a part that the tests play waits for nothing"
)]
impl Remittances for Around {
    async fn corridors(&self) -> Answered<Vec<Corridor>> {
        let state = self.state();
        Ok(vec![Corridor {
            country: "XA".to_owned(),
            methods: vec!["account".to_owned()],
            required: state.corridor_items.clone(),
            open: state.corridor_open,
            most: crate::world::birr(100_000),
            currency: kit_money::Currency::parse("USD").unwrap(),
        }])
    }

    async fn sender_lacks(&self, _: &str, items: &[&str]) -> Answered<Vec<String>> {
        let lacks = self.state().sender_lacks.clone();
        Ok(lacks
            .into_iter()
            .filter(|i| items.contains(&i.as_str()))
            .collect())
    }

    async fn keep_receiver(&self, _: &str, _: &AbroadReceiver, key: [u8; 16]) -> Answered<String> {
        Ok(self.reference("xac", key))
    }

    async fn remittance(&self, _: &str) -> Answered<Option<RemitReport>> {
        let state = self.state();
        if state.partner_down {
            return Err(Down);
        }
        Ok(state.partner.clone())
    }

    async fn cancel_remittance(&self, _: &str) -> Answered<CancelOutcome> {
        let state = self.state();
        if state.partner_down {
            return Err(Down);
        }
        Ok(state.cancels)
    }
}
