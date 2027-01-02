// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Transfers abroad (TRF-030 to TRF-036). They go out only through a quote of `remit_out`;
//! here are the corridor and data checks, the reports of the partner and cancellation.

use kit_contract::{Admitted, Caller, Country, Names};
use kit_db::{Cause, Context};
use kit_flow::{Boundary, Moment};
use kit_ids::{MovementId, OutsideAccountId};
use kit_money::Money;
use serde_json::json;

use crate::abroad_ports::{AbroadReceiver, CancelOutcome, Corridor, RemitReport, RemitStatus};
use crate::acting::Touches;
use crate::fault::{Fault, invalid, not_found};
use crate::module::TransferModule;
use crate::once::Once;
use crate::party_data::SENDER;
use crate::ports::{Endpoint, Outside, QuoteAsk};
use crate::prepare::{Plan, Source};
use crate::queries::{RemitCancel, RemitQuote, RemitReported, RemitView};
use crate::records::code;
use crate::{
    CancelRemittanceRequest, CancelRemittanceResponse, GetRemittanceRequest, GetRemittanceResponse,
    ListCorridorsResponse, TransferAbroad, TransferCorridor, TransferError, TransferQuote,
    TransferRefusal, TransferRemittance, TransferRemittanceState, op,
};

const METHODS: [&str; 3] = ["account", "wallet", "cash_pickup"];

/// What is kept of a transfer abroad beside its quote.
pub(crate) struct RemitTerms {
    country: String,
    method: String,
    reference: String,
    purpose: String,
    relation: String,
    funds: String,
}

/// Adds a missing item. An item that the register of names does not have is named as `fields`,
/// so that no text of another system leaves in a refusal.
fn lacking(missing: &mut Names, item: &str) {
    let more = missing.with(item).or_else(|| missing.with("fields"));
    *missing = more.unwrap_or(*missing);
}

/// The given data of the receiver, where it is exactly what the corridor lists (TRF-031).
fn listed(
    order: &TransferAbroad,
    corridor: &Corridor,
    missing: &mut Names,
) -> Result<Vec<(String, String)>, Fault> {
    let mut given = Vec::with_capacity(corridor.required.len());
    let mut known = 0_usize;
    for item in corridor.required.iter().filter(|i| !i.starts_with(SENDER)) {
        let mut found = order.fields.iter().filter(|f| f.code.as_str() == item);
        let first = found.next();
        if found.next().is_some() {
            return Err(invalid("fields"));
        }
        known = known.saturating_add(usize::from(first.is_some()));
        let value = first.map(|f| f.value.reveal_for(&crate::receiver::Looking).trim());
        match value.filter(|v| !v.is_empty() && v.chars().count() <= 140) {
            Some(value) => given.push((item.clone(), value.to_owned())),
            None => lacking(missing, item),
        }
    }
    if known != order.fields.len() {
        return Err(invalid("fields"));
    }
    Ok(given)
}

impl<O: Outside> TransferModule<O> {
    /// Adds what the law asks for beside the partner (TRF-085).
    fn with_law(&self, corridor: &mut Corridor, amount: Option<Money>) {
        for item in self.asked_by_law("remit_out", amount).iter() {
            if !corridor.required.iter().any(|known| known == item) {
                corridor.required.push(item.to_owned());
            }
        }
    }

    /// The open corridor for this order and amount (TRF-030).
    async fn corridor(&self, order: &TransferAbroad, amount: Money) -> Result<Corridor, Fault> {
        let method = order.method.as_str();
        let corridors = self.outside.corridors().await?;
        let mut found = corridors.into_iter().find(|c| {
            c.open
                && c.country == order.country.as_str()
                && METHODS.contains(&method)
                && c.methods.iter().any(|m| m == method)
                && c.most.currency() == amount.currency()
                && c.most.minor_units() >= amount.minor_units()
        });
        if let Some(corridor) = &mut found {
            self.with_law(corridor, Some(amount));
        }
        Ok(found.ok_or(TransferError::CorridorNotAvailable)?)
    }

    /// The quote of `remit_out`, after every check of the order.
    pub(crate) async fn abroad_plan(
        &self,
        party: &str,
        once: &Once,
        source: Source,
        order: &TransferAbroad,
        amount: Money,
    ) -> Result<Plan, Fault> {
        if source.end.kind != "wallet" {
            return Err(invalid("source"));
        }
        let corridor = self.corridor(order, amount).await?;
        let mut missing = Names::NONE;
        let fields = listed(order, &corridor, &mut missing)?;
        let codes = [
            ("purpose_code", &order.purpose_code),
            ("relation_code", &order.relation_code),
            ("source_of_funds_code", &order.source_of_funds_code),
        ];
        let [purpose, relation, funds] = codes.map(|(item, code)| {
            if code.is_none() {
                lacking(&mut missing, item);
            }
            code.as_ref().map(|c| c.as_str().to_owned())
        });
        let sender = corridor.required.iter().map(String::as_str);
        for item in self.sender_missing(party, sender).await?.iter() {
            lacking(&mut missing, item);
        }
        let (Some(purpose), Some(relation), Some(funds), true) =
            (purpose, relation, funds, missing.is_empty())
        else {
            return Err(TransferError::SenderReceiverDataMissing { missing }.into());
        };
        let receiver = AbroadReceiver {
            country: corridor.country.clone(),
            method: order.method.as_str().to_owned(),
            fields,
        };
        let key = once.derive(&self.keys, "receiver");
        let reference = self.outside.keep_receiver(party, &receiver, key).await?;
        OutsideAccountId::parse(&reference).map_err(|_| Fault::Damaged("reference"))?;
        Ok(Plan {
            ask: QuoteAsk {
                counter: None,
                own: false,
                network_reference: None,
                movement_type: "remit_out".to_owned(),
                source: source.end,
                destination: Endpoint {
                    kind: "abroad".to_owned(),
                    reference: reference.clone(),
                },
                amount,
            },
            received: corridor.currency,
            payee: None,
            check: None,
            next_batch: None,
            claim: None,
            remit: Some(RemitTerms {
                country: receiver.country,
                method: receiver.method,
                reference,
                purpose,
                relation,
                funds,
            }),
            looked_up: true,
        })
    }

    /// Keeps what a quote abroad was asked for, with the rule shown to the sender.
    pub(crate) async fn record_remit(
        &self,
        ctx: &mut Context,
        quote: &TransferQuote,
        terms: &RemitTerms,
    ) -> Result<(), Fault> {
        let rule = if self.rules().return_at_original_rate {
            "original"
        } else {
            "current"
        };
        let id = quote.quote_id.to_string();
        let row = json!({
            "country": terms.country, "method": terms.method, "ref": terms.reference,
            "purpose": terms.purpose, "relation": terms.relation, "funds": terms.funds,
            "rule": rule, "received": quote.received.minor_units(),
            "currency": quote.received.currency().code(),
        })
        .to_string();
        let (id, row) = (id.as_str(), row.as_str());
        self.boundaries.step_boundary(Boundary::new(
            "transfer.Prepare",
            "record_remit",
            Moment::BeforeChange,
        ));
        ctx.transaction_boxed(Cause::operation("transfer.Prepare"), |tx| {
            Box::pin(async move {
                tx.run::<RemitQuote>((id, row)).await?;
                Ok::<_, Fault>(())
            })
        })
        .await
    }

    pub(crate) async fn corridors_of(&self) -> Result<ListCorridorsResponse, Fault> {
        let open = self.outside.corridors().await?;
        let shown = open.into_iter().filter(|c| c.open).map(|mut c| {
            self.with_law(&mut c, None);
            let codes = |words: &[String]| words.iter().map(|w| code(w)).collect::<Result<_, _>>();
            // The sender is asked only for what is not known from the verified data.
            let asked = c.required.iter().filter(|item| !item.starts_with(SENDER));
            let asked: Vec<String> = asked.cloned().collect();
            Ok::<_, Fault>(TransferCorridor {
                country: Country::parse(&c.country).map_err(|_| Fault::Damaged("country"))?,
                methods: codes(&c.methods)?,
                required: codes(&asked)?,
            })
        });
        Ok(ListCorridorsResponse {
            corridors: shown.collect::<Result<_, _>>()?,
        })
    }

    /// Applies what the partner holds. `true`: it moved the transfer or repeated it.
    async fn apply(
        &self,
        ctx: &mut Context,
        movement: &str,
        partner: Option<&str>,
        amount: Option<Money>,
        status: RemitStatus,
    ) -> Result<bool, Fault> {
        let minor = amount.map(Money::minor_units);
        let currency = amount.map(|a| a.currency().code());
        self.boundaries.step_boundary(Boundary::new(
            "transfer.RemitReport",
            "apply",
            Moment::BeforeChange,
        ));
        let word = ctx
            .transaction_boxed(Cause::operation("transfer.RemitReport"), |tx| {
                Box::pin(async move {
                    let word = tx
                        .optional::<RemitReported>((
                            movement,
                            partner,
                            minor,
                            currency,
                            status.word(),
                        ))
                        .await?;
                    Ok::<_, Fault>(word)
                })
            })
            .await?;
        let taken = matches!(
            word.as_ref().map(|(word,)| word.as_str()),
            Some("changed" | "same")
        );
        if taken && status == RemitStatus::Returned {
            self.credit_return_of(ctx, movement).await?;
        }
        Ok(taken)
    }

    /// A report of the partner about one transfer (TRF-035). A report of another amount or
    /// order, of an unknown movement or against an end changes nothing.
    ///
    /// # Errors
    /// The database did not do the work.
    pub async fn remittance_reported(
        &self,
        ctx: &mut Context,
        report: &RemitReport,
    ) -> Result<bool, TransferRefusal> {
        let movement = MovementId::parse(&report.movement_id);
        let movement = movement.map_err(|_| invalid("movement_id"))?.to_string();
        let partner = Some(report.partner_ref.as_str());
        let amount = Some(report.amount);
        Ok(self
            .apply(ctx, &movement, partner, amount, report.status)
            .await?)
    }

    async fn stands(
        &self,
        ctx: &mut Context,
        movement: &str,
    ) -> Result<(String, TransferRemittanceState), Fault> {
        let row = ctx
            .read_boxed(|rx| Box::pin(rx.optional::<RemitView>((movement,))))
            .await?;
        let (party, state) = row.ok_or_else(not_found)?;
        let state = TransferRemittanceState::of(&state).ok_or(Fault::Damaged("state"))?;
        Ok((party, state))
    }

    async fn shown(
        &self,
        ctx: &mut Context,
        movement: MovementId,
    ) -> Result<TransferRemittance, Fault> {
        let (_, state) = self.stands(ctx, &movement.to_string()).await?;
        // A pick-up code needs a fresh session, which this module cannot tell: none is given.
        Ok(TransferRemittance {
            movement_id: movement,
            state,
            pickup_code: None,
        })
    }

    pub(crate) async fn get_remittance_of(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::GetRemittance>,
        request: GetRemittanceRequest,
    ) -> Result<GetRemittanceResponse, Fault> {
        let party = if admitted.principal().caller() == Caller::Staff {
            if !admitted.holds("wallet.transfer.view") {
                return Err(Fault::General(kit_errors::GeneralError::NotAllowed));
            }
            None
        } else {
            Some(self.party_of(admitted, Touches::default()).await?)
        };
        let movement = request.movement_id.to_string();
        let (owner, state) = self.stands(ctx, &movement).await?;
        if party.is_some_and(|party| party != owner) {
            return Err(not_found());
        }
        // An unanswered cancellation is asked about again (TRF-036).
        if state == TransferRemittanceState::CancelRequested
            && let Ok(Some(report)) = self.outside.remittance(&movement).await
            && report.movement_id == movement
        {
            let partner = Some(report.partner_ref.as_str());
            let amount = Some(report.amount);
            self.apply(ctx, &movement, partner, amount, report.status)
                .await?;
        }
        Ok(GetRemittanceResponse {
            remittance: self.shown(ctx, request.movement_id).await?,
        })
    }

    pub(crate) async fn cancel_remittance_of(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::CancelRemittance>,
        request: CancelRemittanceRequest,
    ) -> Result<CancelRemittanceResponse, Fault> {
        let name = "transfer.CancelRemittance";
        let party = if admitted.principal().caller() == Caller::Staff {
            if !admitted.holds("wallet.transfer.manage") {
                return Err(Fault::General(kit_errors::GeneralError::NotAllowed));
            }
            None
        } else {
            Some(self.party_of(admitted, Touches::default()).await?)
        };
        let once = Once::of(&self.keys, admitted, &request)?;
        self.begin(ctx, &once, name).await?;
        let movement = request.movement_id.to_string();
        let (id, party) = (movement.as_str(), party.as_deref());
        self.boundaries.step_boundary(Boundary::new(
            name,
            "cancel_remittance_of",
            Moment::BeforeChange,
        ));
        let word = ctx
            .transaction_boxed(Cause::operation(name), |tx| {
                Box::pin(async move {
                    let word = tx.optional::<RemitCancel>((id, party)).await?;
                    Ok::<_, Fault>(word)
                })
            })
            .await?;
        match word.as_ref().map(|(word,)| word.as_str()) {
            Some("ask") => {
                let answer = self.outside.cancel_remittance(id).await;
                let status = match answer.unwrap_or(CancelOutcome::Unclear) {
                    CancelOutcome::Cancelled => Some(RemitStatus::Returned),
                    CancelOutcome::PaidOut => Some(RemitStatus::PaidOut),
                    CancelOutcome::Unclear => None,
                };
                if let Some(status) = status {
                    self.apply(ctx, id, None, None, status).await?;
                }
            }
            Some("paid_out") => return Err(TransferError::AlreadyPaidOut.into()),
            Some("returned") => {}
            _ => return Err(not_found()),
        }
        let remittance = self.shown(ctx, request.movement_id).await?;
        if remittance.state == TransferRemittanceState::PaidOut {
            return Err(TransferError::AlreadyPaidOut.into());
        }
        Ok(CancelRemittanceResponse { remittance })
    }
}
