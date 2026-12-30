// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Containers (MOV-080, MOV-081): `movement.SubmitContainer` keeps what several persons of a
//! company have confirmed as one, `movement.GetContainer` says where each item stands, and the
//! company stops the rest with `movement.Cancel`. The engine writes every leaf itself, from the
//! number and the name that it knows for the receiver: a root over anything else is refused. The
//! items are paid one by one by the job (`container_run.rs`).

use crate::container_read::container;
use kit_contract::{Admitted, Code, Module, Strength};
use kit_db::{Cause, Context, DbError, Digest, RowId, Tx};
use kit_errors::GeneralError;
use kit_flow::{Boundary, Moment};
use kit_ids::{
    ApprovalId, Instant, MovementId, MovementReference, OutsideAccountId, PartyId, QuoteId,
    WalletId,
};
use kit_money::Money;

use crate::company::company;
use crate::content::{Whom, canonical_for, is_name, value};
use crate::debit::destination_of;
use crate::engine::{Fault, outbound, row, wallet_of};
use crate::persons::{Persons, Same};
use crate::queries::{CloseContainer, ContainerOf, KeepContainer, OrderContainer, StopContainer};

use crate::{
    CancelRequest, CancelResponse, ContainerLeaf, Engine, MovementError, MovementEvidence,
    MovementItem, SubmitContainerRequest, SubmitContainerResponse, container_tree, op,
};

/// The type of the movement of a container.
pub(crate) const CONTAINER: &str = "bulk_payment";

/// The module that submits containers and knows the rules of companies.
pub(crate) const MODULE: &str = "business";

/// The act that the persons confirm.
const ACT: &str = "payment_file";

/// Comparing what a company has confirmed with what the engine knows (MOV-051).
pub(crate) struct Confirming;

impl kit_class::Purpose for Confirming {
    fn name(&self) -> &'static str {
        "confirm_container"
    }
}

/// The items in the columns of the database, each with its leaf.
struct Plan {
    leaves: Vec<Vec<u8>>,
    types: Vec<String>,
    destinations: Vec<RowId>,
    references: Vec<Option<String>>,
}

/// The machine form of a destination (proofs.md §1.3): the number of a wallet, or the account
/// outside from the text that a person confirms.
pub(crate) fn machine_form(movement_type: &str, account: &str) -> Option<String> {
    if !outbound(movement_type) {
        return Some(format!("number:{account}"));
    }
    let (at, number) = account.split_once(' ')?;
    let kind = if number.starts_with('+') {
        "wallet"
    } else {
        "bank"
    };
    Some(format!("{kind}:{at}:{number}"))
}

/// Whether an item of this type can stand in a container.
fn carried(name: &str) -> bool {
    name == "p2p_transfer" || crate::debit::carries_out(MODULE, name)
}

/// The items, in the order of their numbers from 1, all above zero and of one currency.
fn in_order(items: &[MovementItem], total: Money, most: u32) -> Result<(), Fault> {
    let count = u32::try_from(items.len()).unwrap_or(u32::MAX);
    if count == 0 || count > most {
        return Err(Fault::invalid("items"));
    }
    let mut sum = Money::new(total.currency(), 0);
    for (place, item) in (1_u32..).zip(items) {
        item.amount.require_positive()?;
        sum = sum.checked_add(item.amount)?;
        if item.number != place || !carried(item.movement_type.as_str()) {
            return Err(Fault::invalid("items"));
        }
    }
    if sum != total {
        return Err(Fault::invalid("total"));
    }
    Ok(())
}

/// What the persons were shown of the file: its name and the end of the confirmation. Both come
/// from the evidence, and the engine writes the content anew around them.
fn file_of(evidence: &MovementEvidence) -> Result<(&str, Instant), Fault> {
    let rows = &evidence.content.rows;
    let named = rows.iter().find(|row| row.key.as_str() == "file");
    let name = named.map(|row| row.value.reveal_for(&Confirming).as_str());
    let name = name.filter(|name| is_name(name));
    let name = name.ok_or(MovementError::ApprovalInvalid)?;
    Ok((name, evidence.content.until))
}

impl Engine {
    /// Keeps a container that enough persons of the company have confirmed, and begins it. A
    /// repeat answers how it stands now.
    ///
    /// # Errors
    /// `TypeNotAvailable` for any caller but `business`, `ApprovalInvalid` for a root or content
    /// that is not that of these items, and for persons who may not confirm it, a reused ID,
    /// and a receiver or source that cannot be used.
    pub async fn submit_container(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::SubmitContainer>,
        request: SubmitContainerRequest,
    ) -> Result<SubmitContainerResponse, Fault> {
        if admitted.principal().calling_module() != Some(Module::Business) {
            return Err(MovementError::TypeNotAvailable.into());
        }
        let key = crate::submit::key_of(admitted.key())?;
        let most = self.parts.configuration.container_items();
        in_order(&request.items, request.total, most)?;
        let rules = self
            .parts
            .configuration
            .rules(CONTAINER, request.total.currency());
        rules.ok_or(MovementError::TypeNotAvailable)?;
        let source = wallet_of(&request.source, "source")?;
        let shown = request.evidence.first();
        let shown = shown.ok_or(Fault::invalid("evidence"))?;
        let mut named = vec![source];
        named.extend(
            request
                .items
                .iter()
                .filter_map(|item| wallet_of(&item.destination, "items").ok()),
        );
        let directory = &self.parts.directory;
        directory
            .learn(ctx, "movement.SubmitContainer", &named)
            .await?;
        let cause = Cause::operation("movement.SubmitContainer");
        let asked = &request;
        self.boundaries.step_boundary(Boundary::new(
            "movement.SubmitContainer",
            "store_container",
            Moment::BeforeChange,
        ));
        let (whom, plan) = ctx
            .transaction_boxed(cause, |tx| Box::pin(self.planned(tx, source, asked)))
            .await?;
        let (root, paths) = container_tree(&plan.leaves).ok_or(Fault::invalid("items"))?;
        if crate::submit::bytes(request.root.as_str()).as_ref() != Some(root.as_bytes()) {
            return Err(MovementError::ApprovalInvalid.into());
        }
        let (file, until) = file_of(shown)?;
        let content = file_content(whom, &request, file, until);
        let same = Same {
            act: ACT,
            content: &content,
            strength: Strength::ApprovePlus,
            operation: "movement.SubmitContainer",
        };
        let persons = self.persons(ctx, &same, None, &request.evidence).await?;
        self.learn_ends(ctx).await?;
        self.boundaries.step_boundary(Boundary::new(
            "movement.SubmitContainer",
            "store_container",
            Moment::BeforeStoring,
        ));
        let whole = Whole {
            company: whom,
            source,
            plan,
            root: *root.as_bytes(),
            paths,
            persons,
            until,
            key,
        };
        let whole = &whole;
        let container = ctx
            .transaction_boxed(cause, |tx| {
                Box::pin(async move {
                    self.keep_whole(tx, asked, whole).await?;
                    let id = row(asked.container_id.to_bytes());
                    let (_, container) = container(tx, id).await?;
                    Ok::<_, Fault>(container)
                })
            })
            .await?;
        self.point()?;
        Ok(SubmitContainerResponse { container })
    }

    /// The company that pays, and what each item is with its leaf.
    async fn planned(
        &self,
        tx: &mut Tx<'_>,
        source: WalletId,
        request: &SubmitContainerRequest,
    ) -> Result<(PartyId, Plan), Fault> {
        let directory = &self.parts.directory;
        let from = directory.wallet(tx, source).await?;
        let from = from.ok_or(MovementError::SourceNotUsable)?;
        let count = request.items.len();
        let mut plan = Plan {
            leaves: Vec::with_capacity(count),
            types: Vec::with_capacity(count),
            destinations: Vec::with_capacity(count),
            references: Vec::with_capacity(count),
        };
        let mut wallets = Vec::new();
        for item in &request.items {
            let kind = item.movement_type.as_str();
            let destination = destination_of(kind, &item.destination)?;
            if !outbound(kind) {
                wallets.push(crate::stored::wallet(destination)?);
            }
            plan.types.push(kind.to_owned());
            plan.destinations.push(destination);
            let reference = item.structured_reference.as_ref().map(Code::as_str);
            plan.references.push(reference.map(str::to_owned));
        }
        let mut facts = directory.wallets(tx, &wallets).await?.into_iter();
        for (item, destination) in request.items.iter().zip(&plan.destinations) {
            let kind = item.movement_type.as_str();
            let to = if outbound(kind) {
                let account = OutsideAccountId::from_bytes(*destination.as_bytes());
                let account = account.map_err(|_| Fault::invalid("items"))?;
                let payee = self.payee_of(tx, kind, from.owner, account).await?;
                payee.map(|payee| (payee.account, payee.name))
            } else {
                facts.next().flatten().map(|to| (to.number, to.name))
            };
            let (account, name) = to.ok_or(MovementError::DestinationNotUsable)?;
            // What the company has confirmed must be who gets it.
            if &name != item.to_name.reveal_for(&Confirming) {
                return Err(MovementError::ApprovalInvalid.into());
            }
            let to = machine_form(kind, &account).ok_or(MovementError::DestinationNotUsable)?;
            plan.leaves.push(leaf(item, &to, &name)?);
        }
        Ok((from.owner, plan))
    }

    /// Items, approvals and movement of the container, together or not at all.
    async fn keep_whole(
        &self,
        tx: &mut Tx<'_>,
        request: &SubmitContainerRequest,
        whole: &Whole,
    ) -> Result<(), Fault> {
        self.may_all(tx, whole.company, &whole.persons).await?;
        self.enough_persons(tx, whole.company, &whole.persons)
            .await?;
        let id = row(request.container_id.to_bytes());
        let hash = Digest::new(whole.persons.hash);
        if let Some(kept) = tx.optional::<ContainerOf>((id,)).await? {
            if kept.2 != hash || kept.0 != whole.company.to_string() {
                return Err(Fault::General(GeneralError::KeyReused));
            }
            return Ok(());
        }
        if whole.until.unix_millis() <= self.now() {
            return Err(MovementError::ApprovalInvalid.into());
        }
        let count = i32::try_from(request.items.len()).map_err(|_| Fault::invalid("items"))?;
        let now = self.now();
        let asked = (
            id,
            request.total.currency().code(),
            count,
            request.total.minor_units(),
            Digest::new(whole.root),
            &whole.plan.leaves[..],
            &whole.paths[..],
            now,
        );
        tx.optional::<KeepContainer>(asked).await?;
        self.point()?;
        let (clock, random) = (&*self.parts.clock, &*self.parts.random);
        let ids = [
            id,
            row(MovementId::new(clock, random).to_bytes()),
            row(QuoteId::new(clock, random).to_bytes()),
            row(ApprovalId::new(clock, random).to_bytes()),
            whole.key,
            row(whole.source.to_bytes()),
        ];
        let reference = MovementReference::new(random).to_string();
        let company = whole.company.to_string();
        let asked = (
            &ids[..],
            reference.as_str(),
            company.as_str(),
            hash,
            whole.until.unix_millis(),
            &whole.plan.types[..],
            &whole.plan.destinations[..],
            &whole.plan.references[..],
            &whole.persons.ids[..],
            &whole.persons.parties[..],
            &whole.persons.keys[..],
            now,
        );
        match tx.optional::<OrderContainer>(asked).await {
            Ok(_) => Ok(()),
            // The same key carried another file.
            Err(DbError::Refused { name, .. }) if name == "movement_key" => {
                Err(Fault::General(GeneralError::KeyReused))
            }
            Err(DbError::Refused { .. }) => Err(MovementError::ApprovalInvalid.into()),
            Err(other) => Err(other.into()),
        }
    }

    /// Stops what has not begun of a container of the company for which the person acts. What
    /// was sent goes on as its own movement (BUS-045).
    pub(crate) async fn stop_container(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::Cancel>,
        request: &CancelRequest,
    ) -> Result<CancelResponse, Fault> {
        let whom = admitted.principal().acting_for();
        let whom = whom.ok_or(MovementError::TypeNotAvailable)?;
        let company = company(whom.whom())?.to_string();
        if request.stop_id.is_some() {
            return Err(Fault::invalid("stop_id"));
        }
        let id = request.movement_id;
        let now = self.now();
        self.boundaries.step_boundary(Boundary::new(
            "movement.Cancel",
            "cancel_movement",
            Moment::BeforeChange,
        ));
        ctx.transaction_boxed(Cause::operation("movement.Cancel"), |tx| {
            let company = company.as_str();
            Box::pin(async move {
                let asked = (row(id.to_bytes()), company, now);
                let stopped = tx.optional::<StopContainer>(asked).await?;
                let container = stopped.and_then(|(container,)| container);
                let container = container.ok_or(Fault::General(GeneralError::NotFound))?;
                tx.optional::<CloseContainer>((container, now)).await?;
                Ok::<_, Fault>(())
            })
        })
        .await?;
        let movement = self.movement(ctx, id).await?;
        Ok(CancelResponse { movement })
    }
}

/// The content that every person of the company has confirmed (proofs.md §2.1).
fn file_content(
    company: PartyId,
    request: &SubmitContainerRequest,
    file: &str,
    until: Instant,
) -> String {
    let root = crate::submit::bytes(request.root.as_str()).unwrap_or_default();
    let hash = proofs::Word::write(&proofs::Hash::from(root));
    let company = company.to_string();
    let whom = Whom {
        party: Some(&company),
        hash: Some(&hash),
    };
    let rows = [
        ("count", "number", request.items.len().to_string()),
        ("total", "amount", value(request.total)),
        ("file", "text", file.to_owned()),
    ];
    let reference = request.container_id.to_string();
    canonical_for(whom, ACT, &reference, &rows, &until.to_string())
}

/// Everything of a container that is about to be kept.
struct Whole {
    company: PartyId,
    source: WalletId,
    plan: Plan,
    root: [u8; 32],
    paths: Vec<Vec<u8>>,
    persons: Persons,
    until: Instant,
    key: RowId,
}

fn leaf(item: &MovementItem, to: &str, name: &str) -> Result<Vec<u8>, Fault> {
    let leaf = ContainerLeaf {
        n: item.number,
        amount: u64::try_from(item.amount.minor_units()).map_err(|_| Fault::invalid("items"))?,
        currency: item.amount.currency().code(),
        to,
        name,
        salt: item.salt.as_str(),
    };
    leaf.bytes().map_err(|_| Fault::invalid("items"))
}
