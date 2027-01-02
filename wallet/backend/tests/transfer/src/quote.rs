// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! `movement` as the port `Payments`.

use crate::missing;
use std::fmt::Write as _;
use std::future::{Future, ready};

use kit_contract::{Admitted, Call, Code, EntityRef, Halted, Principal, UuidText};
use kit_errors::GeneralError;
use kit_ids::{CalendarDate, Instant};
use movement::{
    MovementAmountMode, MovementApi, MovementApprovalLevel, MovementEndpoint, MovementEndpointKind,
    MovementPayer, MovementQuote, QuoteRequest,
};
use payment::context;
use transfers::{
    Answered, Credited, Down, Endpoint, Payments, QuoteAsk, Quoted, ReturnCredit, TransferCharge,
    TransferContent, TransferContentRow, TransferQuote, TransferSecondPerson, TransferVersion, op,
};

use crate::{Host, Real};

pub(crate) fn failed() -> Halted {
    Halted::from(GeneralError::NotAllowed)
}

pub(crate) fn key_text(key: [u8; 16]) -> Option<UuidText> {
    let mut text = String::with_capacity(36);
    for (at, byte) in key.iter().enumerate() {
        // The version and the variant of a random UUID.
        let byte = match at {
            6 => (byte & 0x0f) | 0x40,
            8 => (byte & 0x3f) | 0x80,
            _ => *byte,
        };
        if matches!(at, 4 | 6 | 8 | 10) {
            text.push('-');
        }
        write!(text, "{byte:02x}").ok()?;
    }
    UuidText::parse(&text).ok()
}

pub(crate) fn endpoint(of: &Endpoint) -> Option<MovementEndpoint> {
    let kind = match of.kind.as_str() {
        "wallet" => MovementEndpointKind::Wallet,
        "linked_account" => MovementEndpointKind::LinkedAccount,
        "bank_account" | "external_account" => MovementEndpointKind::ExternalAccount,
        _ => return None,
    };
    Some(MovementEndpoint {
        kind,
        reference: Some(EntityRef::parse(&of.reference).ok()?),
        account_id: None,
        account_code: None,
    })
}

const fn level(of: MovementApprovalLevel) -> &'static str {
    match of {
        MovementApprovalLevel::Session => "session",
        MovementApprovalLevel::Approve => "approve",
        MovementApprovalLevel::ApprovePlus => "approve_plus",
    }
}

/// The quote as `transfers` shows it. Nothing that cannot be carried over unchanged.
fn shown(quote: MovementQuote) -> Option<TransferQuote> {
    let charge = |c: movement::MovementCharge| {
        let payer = match c.payer {
            MovementPayer::Source => "source",
            MovementPayer::Receiver => "receiver",
            MovementPayer::Institution => return None,
        };
        Some(TransferCharge {
            code: c.code,
            tax: c.tax,
            amount: c.amount,
            payer: Code::parse(payer).ok()?,
        })
    };
    let content = match quote.content {
        None => None,
        Some(c) => Some(TransferContent {
            version: c.v,
            act: c.act,
            rows: c
                .rows
                .into_iter()
                .map(|row| TransferContentRow {
                    key: row.key,
                    r#type: row.r#type,
                    value: row.value,
                })
                .collect(),
            r#ref: Code::parse(&c.r#ref.to_string()).ok()?,
            hash: c.hash,
            until: c.until,
        }),
    };
    let executes_on = match quote.executes_on {
        None => None,
        Some(day) => Some(CalendarDate::parse(&day.to_string()).ok()?),
    };
    Some(TransferQuote {
        quote_id: quote.quote_id,
        movement_type: quote.movement_type,
        amount: quote.amount,
        received: quote.received,
        charges: quote
            .charges
            .into_iter()
            .map(charge)
            .collect::<Option<_>>()?,
        total: quote.total,
        rate: quote.rate,
        route: quote.route,
        arrives_from: quote.arrives_from,
        arrives_to: quote.arrives_to,
        executes_on,
        approval_level: Code::parse(level(quote.approval_level)).ok()?,
        content,
        warnings: quote.warnings,
        expires_at: quote.expires_at,
        commission: quote.commission,
        second_person: quote.second_person.map(|s| TransferSecondPerson {
            rule: s.rule,
            approvers: s.approvers,
            set_by: s.set_by,
        }),
        service_step: quote.service_step,
        structured_reference: quote.structured_reference,
        versions: quote
            .versions
            .into_iter()
            .map(|v| TransferVersion {
                kind: v.kind,
                code: v.code,
                version: v.version,
            })
            .collect(),
    })
}

impl<H: Host, F: Send + Sync> Real<H, F> {
    /// `movement.Quote` for the customer who was admitted here.
    async fn quoted(
        &self,
        principal: &Principal,
        deadline: Instant,
        key: [u8; 16],
        ask: &QuoteAsk,
    ) -> Result<Quoted, Halted> {
        // `movement.Quote` takes no network reference: nothing is dropped silently.
        if ask.network_reference.is_some() {
            return Err(failed());
        }
        if let Some(kept) = self.quotes.find(key, ask) {
            return Ok(kept);
        }
        let request = QuoteRequest {
            movement_type: Code::parse(&ask.movement_type).map_err(|_| failed())?,
            source: endpoint(&ask.source).ok_or_else(failed)?,
            destination: endpoint(&ask.destination).ok_or_else(failed)?,
            amount_mode: MovementAmountMode::Send,
            amount: ask.amount,
            parts: Vec::new(),
            structured_reference: None,
            second_person: None,
            service_step: false,
            parent_id: None,
            relation: None,
            mandate: None,
            counter: None,
            counter_receiver: None,
        };
        let call =
            Call::new(principal.clone(), deadline).with_key(key_text(key).ok_or_else(failed)?);
        let admitted = Admitted::<movement::op::Quote>::check(&call)?;
        let mut ctx = context(&self.parts.engine, "movement").ok_or_else(failed)?;
        let engine = self.parts.host.engine();
        let answer = MovementApi::quote(engine, &mut ctx, &admitted, request).await?;
        let quote = answer.quote;
        // An answer about another payment is no answer.
        if quote.amount != ask.amount || quote.movement_type.as_str() != ask.movement_type {
            return Err(failed());
        }
        (self.parts.quoted)(&quote);
        let quoted = Quoted {
            source: ask.source.clone(),
            destination: ask.destination.clone(),
            quote: shown(quote).ok_or_else(failed)?,
        };
        self.quotes.keep(key, ask.clone(), missing::again(&quoted));
        Ok(quoted)
    }
}

impl<H: Host, F: Send + Sync> Payments for Real<H, F>
where
    Self: Send + Sync,
{
    fn credit_return(
        &self,
        _: &ReturnCredit,
    ) -> impl Future<Output = Answered<Option<Credited>>> + Send {
        // `movement` offers no credit of a returned transfer abroad.
        ready(Err(Down))
    }

    async fn quote(
        &self,
        admitted: &Admitted<op::Prepare>,
        key: [u8; 16],
        ask: &QuoteAsk,
    ) -> Result<Quoted, Halted> {
        self.quoted(admitted.principal(), admitted.deadline(), key, ask)
            .await
    }

    async fn quote_answer(
        &self,
        admitted: &Admitted<op::AnswerRequest>,
        key: [u8; 16],
        ask: &QuoteAsk,
    ) -> Result<Quoted, Halted> {
        self.quoted(admitted.principal(), admitted.deadline(), key, ask)
            .await
    }

    async fn quote_return(
        &self,
        admitted: &Admitted<op::AnswerRecall>,
        key: [u8; 16],
        ask: &QuoteAsk,
    ) -> Result<Quoted, Halted> {
        self.quoted(admitted.principal(), admitted.deadline(), key, ask)
            .await
    }
}
