// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The items of containers, paid one by one (MOV-081). Taking an item, its quote and its
//! movement are one transaction: an item is either still waiting or has its one movement. From
//! there on it is a movement like any other. An item that is refused leaves the others alone.

use kit_db::{Cause, Context, RowId, Tx};
use kit_flow::{Boundary, Moment};
use kit_ids::{ApprovalId, MovementId, PartyId, WalletId};
use kit_money::{Currency, Money};

use crate::containers::{Confirming, MODULE, machine_form};
use crate::engine::{Asker, Fault, outbound, row};
use crate::exchange::act;
use crate::queries::{BeginItem, BindItem, CloseContainer, ContainersOpen, ItemsDue, RefuseItem};
use crate::quote::code;
use crate::reason::reason;
use crate::stored::{endpoint, outside, wallet};
use crate::submit::Proof;
use crate::{
    ContainerLeaf, Engine, MovementAmountMode, MovementEndpointKind, MovementError, QuoteRequest,
    QuoteResponse, SubmitRequest,
};

/// The most containers that one page of work looks at.
const CONTAINERS: i64 = 20;

/// An item as the database hands it over.
struct Item {
    leaf: String,
    company: PartyId,
    request: QuoteRequest,
}

type Begun = <BeginItem as kit_db::Query>::Row;

impl Item {
    fn read(begun: Begun) -> Option<Self> {
        let (_, leaf, kind, destination, reference, company, source, currency, amount) = begun;
        let (kind, destination) = (kind?, destination?);
        let to = if outbound(&kind) {
            outside(MovementEndpointKind::ExternalAccount, destination)
        } else {
            wallet(destination).and_then(endpoint)
        };
        let request = QuoteRequest {
            movement_type: code(&kind).ok()?,
            source: endpoint(wallet(source?).ok()?).ok()?,
            destination: to.ok()?,
            amount_mode: MovementAmountMode::Send,
            amount: Money::new(Currency::parse(&currency?).ok()?, amount?),
            parts: Vec::new(),
            structured_reference: reference.as_deref().map(code).transpose().ok()?,
            second_person: None,
            service_step: false,
            parent_id: None,
            relation: None,
            mandate: None,
            counter: None,
            counter_receiver: None,
        };
        Some(Self {
            leaf: leaf?,
            company: PartyId::parse(&company?).ok()?,
            request,
        })
    }

    /// Whether the leaf that the company has confirmed says exactly what the quote says now:
    /// the receiver may have another number or name than then.
    fn is(&self, n: i32, quoted: &QuoteResponse) -> bool {
        let content = quoted.quote.content.as_ref();
        let rows = content.map_or(&[][..], |content| &content.rows);
        let shown = |key: &str| {
            let row = rows.iter().find(|row| row.key.as_str() == key);
            row.map(|row| row.value.reveal_for(&Confirming).as_str())
        };
        let to = shown("to_account");
        let to = to.and_then(|to| machine_form(self.request.movement_type.as_str(), to));
        let salt = self.leaf.split_once("\"salt\":\"");
        let salt = salt.and_then(|(_, rest)| rest.split_once('"'));
        let (Some(to), Some(name), Some((salt, _))) = (to, shown("to_name"), salt) else {
            return false;
        };
        let amount = self.request.amount;
        let (Ok(n), Ok(units)) = (u32::try_from(n), u64::try_from(amount.minor_units())) else {
            return false;
        };
        let leaf = ContainerLeaf {
            n,
            amount: units,
            currency: amount.currency().code(),
            to: &to,
            name,
            salt,
        };
        leaf.bytes().is_ok_and(|leaf| leaf == self.leaf.as_bytes())
    }
}

impl Engine {
    /// Pays the next items of every open container, at most `page` of each, and closes what is
    /// finished. The first fault is answered after all others have had their turn.
    pub(crate) async fn run_containers(&self, ctx: &mut Context, page: u16) -> Result<(), Fault> {
        let most = i64::from(page.max(1));
        let mut first = None;
        let mut after = row([0; 16]);
        loop {
            let asked = (after, CONTAINERS);
            let open = ctx
                .read_boxed(|rx| Box::pin(rx.all::<ContainersOpen>(asked)))
                .await?;
            let Some(&(last,)) = open.last() else {
                return first.map_or(Ok(()), Err);
            };
            let asked = (after, CONTAINERS, most);
            let due = ctx
                .read_boxed(|rx| Box::pin(rx.all::<ItemsDue>(asked)))
                .await?;
            for (container, n, source, kind, destination) in due {
                let ends = [Some(source), (!outbound(&kind)).then_some(destination)];
                let done = self.run_item(ctx, (container, n), ends).await;
                first = first.or(done.err());
            }
            let now = self.now();
            for (container,) in open {
                self.boundaries.step_boundary(Boundary::new(
                    "movement.SubmitContainer",
                    "send_items",
                    Moment::BeforeChange,
                ));
                ctx.transaction_boxed(Cause::job("movement.Resume"), |tx| {
                    Box::pin(async move {
                        tx.optional::<CloseContainer>((container, now)).await?;
                        Ok::<_, Fault>(())
                    })
                })
                .await?;
            }
            after = last;
        }
    }

    async fn run_item(
        &self,
        ctx: &mut Context,
        (container, n): (RowId, i32),
        ends: [Option<RowId>; 2],
    ) -> Result<(), Fault> {
        let ends = ends.into_iter().flatten().map(wallet);
        let ends: Vec<WalletId> = ends.collect::<Result<_, _>>()?;
        let directory = &self.parts.directory;
        directory.learn(ctx, "movement.Quote", &ends).await?;
        let cause = Cause::job("movement.Resume");
        self.boundaries.step_boundary(Boundary::new(
            "movement.SubmitContainer",
            "send_items",
            Moment::BeforeChange,
        ));
        let begun = ctx
            .transaction_boxed(cause, |tx| Box::pin(self.begin_item(tx, container, n)))
            .await;
        let refused = match begun {
            Ok(Some(id)) => {
                self.point()?;
                return self.carry_out(ctx, id, cause, None).await;
            }
            Ok(None) => return Ok(()),
            Err(fault) => reason(&fault).ok_or(fault)?,
        };
        self.boundaries.step_boundary(Boundary::new(
            "movement.SubmitContainer",
            "send_items",
            Moment::BeforeChange,
        ));
        ctx.transaction_boxed(cause, |tx| {
            let refused = refused.as_str();
            Box::pin(async move {
                tx.optional::<RefuseItem>((container, n, refused)).await?;
                Ok::<_, Fault>(())
            })
        })
        .await
    }

    /// Takes an item and stores its movement; nothing for one that no longer waits or that no
    /// longer leads to the root.
    async fn begin_item(
        &self,
        tx: &mut Tx<'_>,
        container: RowId,
        n: i32,
    ) -> Result<Option<MovementId>, Fault> {
        let begun = tx.optional::<BeginItem>((container, n)).await?;
        let Some(begun) = begun.filter(|begun| begun.0 == Some(true)) else {
            return Ok(None);
        };
        let item = Item::read(begun).ok_or(Fault::Damaged("item"))?;
        let asker = Asker {
            party: item.company,
            session: container,
            device: MODULE.to_owned(),
            channel: "system",
            principal: format!("module:{MODULE}"),
            key: None,
            via: None,
            acting: None,
            helper: None,
            program: false,
            counter: None,
        };
        let quoted = self.quote_in(tx, &asker, &item.request, None).await?;
        if !item.is(n, &quoted) {
            return Err(MovementError::ApprovalInvalid.into());
        }
        let quote = quoted.quote.quote_id;
        let bound = tx
            .optional::<BindItem>((row(quote.to_bytes()), container, n))
            .await?;
        let (hash,) = bound.ok_or(Fault::Damaged("quote"))?;
        // The approvals stand with the container; the ID that stands for them is new.
        let proof = Proof {
            id: ApprovalId::new(&*self.parts.clock, &*self.parts.random),
            hash: *hash.as_bytes(),
            act: act(item.request.movement_type.as_str()).to_owned(),
            plus: true,
            approved: None,
        };
        let submit = SubmitRequest {
            quote_id: quote,
            proofs: Vec::new(),
            // Two equal lines of one file were both confirmed.
            confirm_duplicate: true,
            note_ref: None,
        };
        let id = MovementId::new(&*self.parts.clock, &*self.parts.random);
        // The item is taken once, so the key only has to be new.
        let intent = (id, asker.principal.as_str(), row(id.to_bytes()));
        self.receive(tx, &asker, &proof, intent, &submit)
            .await
            .map(Some)
    }
}
