// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Opening a wallet, the answer to an invitation and who must approve (WAL-001 to WAL-005,
//! WAL-040 to WAL-043).

use kit_contract::{Code, EntityRef, UuidText};
use kit_db::{RowId, Tx};
use kit_errors::GeneralError;
use kit_ids::{LedgerAccountId, PartyId, RelationId, WalletId};
use kit_money::Currency;
use ledger::{CloseAccountRequest, ModuleName, OpenAccountRequest};

use crate::number::new_number;
use crate::queries::{
    Answer, Gone, HoldersWaiting, Open, SetAccount, SetHolders, SetSigning, SweepPending,
};
use crate::{
    About, Fault, WalletClosed, WalletError, WalletEvent, WalletHolderRight, WalletKind,
    WalletOpened, WalletPurpose, WalletSigning, Wallets,
};

/// What the caller has checked before the opening (§15.1).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Evidence {
    /// The class of the opening.
    pub class: Code,
    /// SHA-256 of the evidence.
    pub hash: [u8; 32],
    /// The person who has confirmed; absent for an opening without a person.
    pub confirmed_by: Option<PartyId>,
}

/// Which holders a joint wallet has beside its owner after a change.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum HolderChange {
    /// These; an empty list leaves the holders as they are.
    Listed(Vec<Proposed>),
    /// None.
    NoOther,
}

/// A person who is to hold the wallet beside its owner.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Proposed {
    /// The person.
    pub party_id: PartyId,
    /// `joint_holder` or `guardian`.
    pub right: WalletHolderRight,
    /// The relation that proves the right; needed for a guardian.
    pub relation_id: Option<RelationId>,
}

/// A wallet that is asked for.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Opening {
    /// The key of the opening.
    pub key: UuidText,
    /// The kind.
    pub kind: WalletKind,
    /// The purpose.
    pub purpose: WalletPurpose,
    /// The currency, for the whole life of the wallet.
    pub currency: Currency,
    /// The one owner, who never changes.
    pub owner: EntityRef,
    /// Who must approve a debit of a joint wallet; absent for every other.
    pub signing: Option<WalletSigning>,
    /// Holders beside the owner.
    pub holders: Vec<Proposed>,
    /// What the caller has checked.
    pub evidence: Evidence,
}

/// What the opening led to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Opened {
    /// The wallet, new or existing.
    pub wallet_id: WalletId,
    /// Whether this request made it.
    pub new: bool,
}

#[derive(Default)]
struct Holders {
    parties: Vec<String>,
    rights: Vec<String>,
    relations: Vec<Option<String>>,
    states: Vec<String>,
}

impl Holders {
    fn add(&mut self, party: PartyId, right: &str, relation: Option<RelationId>, accepted: bool) {
        self.parties.push(party.to_string());
        self.rights.push(right.to_owned());
        self.relations.push(relation.map(|id| id.to_string()));
        let state = if accepted { "active" } else { "asked" };
        self.states.push(state.to_owned());
    }
}

fn refused(reason: &str) -> Fault {
    Code::parse(reason).map_or(Fault::Damaged("reason"), |reason| {
        WalletError::OpeningRefused { reason }.into()
    })
}

/// The holders of the opening, or why the evidence does not allow it (WAL-003). An owner who is
/// a person has confirmed personally, except a child, for whom a guardian has; every joint
/// holder confirms personally.
fn holders(opening: &Opening) -> Result<Holders, Fault> {
    let confirmed = opening.evidence.confirmed_by;
    let mut all = Holders::default();
    let owner = PartyId::parse(&opening.owner.to_string()).ok();
    let child = opening.purpose == WalletPurpose::Child;
    let joint = opening.purpose == WalletPurpose::Joint;
    // The contract is the evidence of a deposit: the agent has confirmed it, and two of the staff.
    let deposit = opening.purpose == WalletPurpose::Deposit;
    for (nth, proposed) in opening.holders.iter().enumerate() {
        let twice = opening.holders.iter().take(nth);
        let fits = match proposed.right {
            WalletHolderRight::JointHolder => joint,
            WalletHolderRight::Guardian => child && proposed.relation_id.is_some(),
            WalletHolderRight::Owner => false,
        };
        let other = Some(proposed.party_id) != owner;
        if !fits || !other || twice.into_iter().any(|p| p.party_id == proposed.party_id) {
            return Err(refused("holders"));
        }
        let accepted = confirmed == Some(proposed.party_id);
        let right = proposed.right.code();
        all.add(proposed.party_id, right, proposed.relation_id, accepted);
    }
    if joint && opening.holders.is_empty() {
        return Err(refused("holders"));
    }
    let by_guardian = child
        && opening
            .holders
            .iter()
            .any(|p| p.right == WalletHolderRight::Guardian && confirmed == Some(p.party_id));
    if child && !by_guardian {
        return Err(refused("evidence"));
    }
    if let Some(owner) = owner {
        if !child && !deposit && confirmed != Some(owner) {
            return Err(refused("evidence"));
        }
        all.add(owner, "owner", None, true);
    }
    Ok(all)
}

/// The code of the account and whether the kind is offered here.
pub(crate) fn account_code(kind: WalletKind) -> Result<&'static str, Fault> {
    match kind {
        WalletKind::Customer => Ok("2000"),
        WalletKind::Pot => Ok("2010"),
        WalletKind::Group => Ok("2020"),
        WalletKind::AgentFloat => Ok("2100"),
        WalletKind::Merchant => Ok("2200"),
        WalletKind::Company => Ok("2300"),
        // Points and test wallets have rules of their own that are not built.
        WalletKind::Points | WalletKind::Technical => Err(refused("kind")),
    }
}

impl Wallets {
    /// Stores wallet, number, holders, ledger account and event in the transaction of the
    /// caller, or nothing (`WAL-001`). A repeat, and a second opening where one wallet is
    /// allowed, answer the wallet that exists (`WAL-002`).
    ///
    /// # Errors
    /// `OpeningRefused`, `WalletLimitReached`, `KeyReused`. After a fault the transaction must
    /// not be completed.
    pub async fn open(&self, tx: &mut Tx<'_>, opening: &Opening) -> Result<Opened, Fault> {
        self.not_reduced(tx).await?;
        let code = account_code(opening.kind)?;
        if !self.settings.currencies.contains(&opening.currency) {
            return Err(refused("currency"));
        }
        if opening.signing.is_some() != (opening.purpose == WalletPurpose::Joint)
            || opening.signing == Some(WalletSigning::Single)
        {
            return Err(Fault::invalid("signing"));
        }
        let holders = holders(opening)?;
        let about = About {
            party: Some(opening.owner.to_string()),
            wallet: None,
            class: Some(opening.kind.code().to_owned()),
        };
        self.not_stopped(tx, &about).await?;
        let mut persons = holders.parties.clone();
        persons.push(opening.owner.to_string());
        if tx.optional::<Gone>((&persons,)).await?.is_some() {
            return Err(refused("owner"));
        }
        let waits = holders.states.iter().any(|state| state == "asked");
        let (id, new) = self.insert(tx, opening, &holders).await?;
        let wallet_id = WalletId::from_bytes(*id.as_bytes()).map_err(|_| Fault::Damaged("id"))?;
        if new {
            self.open_account(tx, code, wallet_id, opening.currency)
                .await?;
            if !waits {
                self.tell_opened(tx, wallet_id).await?;
            }
        }
        Ok(Opened { wallet_id, new })
    }

    async fn insert(
        &self,
        tx: &mut Tx<'_>,
        opening: &Opening,
        holders: &Holders,
    ) -> Result<(RowId, bool), Fault> {
        let key = UuidText::as_str(&opening.key);
        let key = kit_db::IdempotencyKey::parse(key)
            .map_err(Fault::General)?
            .row();
        let signing = opening.signing.map_or("single", WalletSigning::code);
        let owner = opening.owner.to_string();
        // A number that is taken already is drawn again.
        for _ in 0..8 {
            let id = WalletId::new(&*self.clock, &*self.random);
            let number = new_number(&*self.random, self.settings.number_digits)?;
            let answer = tx
                .optional::<Open>((
                    RowId::new(id.to_bytes()),
                    opening.kind.code(),
                    opening.purpose.code(),
                    &owner,
                    opening.currency.code(),
                    &number,
                    signing,
                    key,
                    opening.evidence.class.as_str(),
                    &opening.evidence.hash,
                    i32::from(self.settings.max_per_party),
                    &holders.parties,
                    &holders.rights,
                    &holders.relations,
                    &holders.states,
                ))
                .await?;
            match answer.as_ref().map(|(word, id)| (word.as_str(), *id)) {
                Some(("done", Some(id))) => return Ok((id, true)),
                Some(("existing", Some(id))) => return Ok((id, false)),
                Some(("key_reused", _)) => return Err(Fault::General(GeneralError::KeyReused)),
                Some(("limit", _)) => return Err(WalletError::WalletLimitReached.into()),
                Some(("number", _)) => {}
                _ => return Err(Fault::Damaged("answer")),
            }
        }
        Err(Fault::Damaged("number"))
    }

    /// The account of a wallet is owned by the wallet itself: the ledger gives one account for
    /// each owner, code and currency, and a person can have several wallets.
    pub(crate) async fn open_account(
        &self,
        tx: &mut Tx<'_>,
        code: &str,
        wallet: WalletId,
        currency: Currency,
    ) -> Result<LedgerAccountId, Fault> {
        let owner = EntityRef::parse(&wallet.to_string()).map_err(|_| Fault::Damaged("id"))?;
        let request = OpenAccountRequest {
            code: Code::parse(code).map_err(|_| Fault::Damaged("code"))?,
            currency,
            owner_ref: Some(owner),
            policy: None,
            overdraft_limit: None,
            busy: false,
        };
        let account = self.ledger.open_account(tx, &request).await?.account;
        let ids = (
            RowId::new(wallet.to_bytes()),
            RowId::new(account.id.to_bytes()),
        );
        tx.optional::<SetAccount>(ids).await?;
        Ok(account.id)
    }

    async fn tell_opened(&self, tx: &mut Tx<'_>, wallet: WalletId) -> Result<(), Fault> {
        let row = self.find(tx, RowId::new(wallet.to_bytes())).await?;
        let event = WalletOpened {
            wallet_id: wallet,
            kind: WalletKind::of(&row.kind).ok_or(Fault::Damaged("kind"))?,
            purpose: WalletPurpose::of(&row.purpose).ok_or(Fault::Damaged("purpose"))?,
            owner_ref: EntityRef::parse(&row.owner).ok(),
            party_id: PartyId::parse(&row.owner).ok(),
            currency: Currency::parse(&row.currency).map_err(|_| Fault::Damaged("currency"))?,
        };
        self.tell(tx, wallet, WalletEvent::Opened(event)).await
    }

    /// Accepts or declines a place as holder (`WAL-040`). The last acceptance activates the
    /// wallet, one refusal closes it and its account.
    ///
    /// # Errors
    /// `NotFound` for a person who is not asked, and after `wallet.pendingMax`.
    pub async fn answer_invitation(
        &self,
        tx: &mut Tx<'_>,
        wallet: WalletId,
        party: PartyId,
        accept: bool,
    ) -> Result<(), Fault> {
        self.not_reduced(tx).await?;
        let id = RowId::new(wallet.to_bytes());
        let age = i64::from(self.settings.pending_max_seconds);
        self.wallet_not_stopped(tx, wallet).await?;
        let answer = tx
            .optional::<Answer>((id, &party.to_string(), accept, age))
            .await?;
        match answer.as_ref().map(|(word,)| word.as_str()) {
            Some("activated") => self.tell_opened(tx, wallet).await,
            Some("waiting" | "joined") => Ok(()),
            Some("closed") => {
                let row = self.find(tx, id).await?;
                let party = PartyId::parse(&row.owner).ok();
                self.close_account_of(tx, wallet, party, row.account, "declined")
                    .await
            }
            Some("not_found") => Err(Fault::not_found()),
            _ => Err(Fault::Damaged("answer")),
        }
    }

    /// Closes pending wallets whose time has passed, at most `most` (`WAL-004`).
    /// A wallet of `skip` is passed by. Where a stop order holds one, the round is refused with
    /// `WLT-0018`, and `skip` names it for the next round.
    ///
    /// # Errors
    /// Those of the database and the ledger.
    pub async fn sweep_pending(
        &self,
        tx: &mut Tx<'_>,
        most: u16,
        skip: &mut Vec<RowId>,
    ) -> Result<usize, Fault> {
        self.not_reduced(tx).await?;
        let age = i64::from(self.settings.pending_max_seconds);
        let swept = tx
            .all::<SweepPending>((age, i32::from(most), skip.as_slice()))
            .await?;
        let round: Vec<_> = swept.iter().map(|row| row.0).collect();
        self.round_not_stopped(tx, &round, skip).await?;
        for (wallet, account, owner) in &swept {
            let wallet = WalletId::from_bytes(*wallet.as_bytes());
            let wallet = wallet.map_err(|_| Fault::Damaged("id"))?;
            let account = account.ok_or(Fault::Damaged("account"))?;
            let party = PartyId::parse(owner).ok();
            self.close_account_of(tx, wallet, party, account, "pending_expired")
                .await?;
        }
        Ok(swept.len())
    }

    pub(crate) async fn close_account_of(
        &self,
        tx: &mut Tx<'_>,
        wallet_id: WalletId,
        party_id: Option<PartyId>,
        account: RowId,
        reason: &str,
    ) -> Result<(), Fault> {
        let by = ModuleName::parse("wallet").map_err(|_| Fault::Damaged("module"))?;
        let account_id = LedgerAccountId::from_bytes(*account.as_bytes())
            .map_err(|_| Fault::Damaged("account"))?;
        self.ledger
            .close_account(tx, &by, &CloseAccountRequest { account_id })
            .await?;
        let event = WalletClosed {
            wallet_id,
            party_id,
            reason_code: Code::parse(reason).map_err(|_| Fault::Damaged("reason"))?,
        };
        self.tell(tx, wallet_id, WalletEvent::Closed(event)).await
    }

    /// Changes the holders of a joint wallet beside its owner and who must approve, at the
    /// state `etag` (`WAL-042`). An empty list leaves the holders as they are; `NoOther` ends
    /// all of them. A person who is added holds nothing until this person has accepted.
    ///
    /// Answers the holders who still have to confirm the same change; until then only the
    /// confirmation of `party` is kept, for `wallet.pendingMax`. Nobody is left to be waited
    /// for once the change is made.
    ///
    /// # Errors
    /// `NotFound` for who is no holder; `ChangedMeanwhile`; `InvalidRequest` for holders that this wallet cannot have.
    pub async fn set_holders(
        &self,
        tx: &mut Tx<'_>,
        wallet: WalletId,
        party: PartyId,
        etag: i64,
        change: &HolderChange,
        signing: WalletSigning,
    ) -> Result<Vec<PartyId>, Fault> {
        let holders = match change {
            HolderChange::Listed(holders) => holders.as_slice(),
            HolderChange::NoOther => &[],
        };
        // Guardians are named by relations that this module cannot prove.
        if holders
            .iter()
            .any(|one| one.right != WalletHolderRight::JointHolder)
        {
            return Err(Fault::invalid("holders"));
        }
        self.wallet_not_stopped(tx, wallet).await?;
        let parties: Vec<String> = holders.iter().map(|one| one.party_id.to_string()).collect();
        let relations: Vec<Option<String>> = holders
            .iter()
            .map(|one| one.relation_id.map(|id| id.to_string()))
            .collect();
        if tx.optional::<Gone>((&parties,)).await?.is_some() {
            return Err(Fault::invalid("holders"));
        }
        let (id, name) = (RowId::new(wallet.to_bytes()), party.to_string());
        let age = i64::from(self.settings.pending_max_seconds);
        let answer = tx
            .optional::<SetHolders>((
                id,
                &name,
                etag,
                &parties,
                &relations,
                signing.code(),
                matches!(change, HolderChange::NoOther),
                age,
            ))
            .await?;
        match answer.as_ref().map(|(word,)| word.as_str()) {
            Some("done") => Ok(Vec::new()),
            Some("waiting") => {
                let left = tx.all::<HoldersWaiting>((id, &name, age)).await?;
                let read = |(party,): &(String,)| PartyId::parse(party);
                let left: Result<Vec<_>, _> = left.iter().map(read).collect();
                left.map_err(|_| Fault::Damaged("party"))
            }
            Some("changed") => Err(Fault::General(GeneralError::ChangedMeanwhile)),
            Some("holders") => Err(Fault::invalid("holders")),
            Some("not_found") => Err(Fault::not_found()),
            _ => Err(Fault::Damaged("answer")),
        }
    }

    /// Changes who must approve a debit of a joint wallet: any one holder raises to `all`,
    /// lowering needs the confirmation of all (`WAL-042`).
    ///
    /// # Errors
    /// `NotFound` for who is no holder; `HolderApprovalMissing`.
    pub async fn set_signing(
        &self,
        tx: &mut Tx<'_>,
        wallet: WalletId,
        party: PartyId,
        signing: WalletSigning,
        approved_by: &[PartyId],
    ) -> Result<(), Fault> {
        if signing == WalletSigning::Single {
            return Err(Fault::invalid("signing"));
        }
        let approvers: Vec<String> = approved_by.iter().map(ToString::to_string).collect();
        let id = RowId::new(wallet.to_bytes());
        self.wallet_not_stopped(tx, wallet).await?;
        let answer = tx
            .optional::<SetSigning>((id, &party.to_string(), signing.code(), &approvers))
            .await?;
        match answer.as_ref().map(|(word,)| word.as_str()) {
            Some("done") => Ok(()),
            Some("approval") => Err(WalletError::HolderApprovalMissing.into()),
            Some("not_found") => Err(Fault::not_found()),
            _ => Err(Fault::Damaged("answer")),
        }
    }
}
