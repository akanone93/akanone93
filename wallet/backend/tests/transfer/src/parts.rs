// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! `parties`, `wallets`, mandates and the parts that are not built here.

use std::future::{Future, ready};

use kit_contract::{Admitted, Code, Halted, PersonalText};
use kit_db::{Cause, DbError};
use kit_errors::GeneralError;
use kit_ids::{PartyId, WalletId};
use parties::{
    FindByValueRequest, GetMaskedRequest, PartyApi, PartyError, PartyNote, PartyNoteKind,
    PartyState, PartyTextLine, PartyValueKind, PutNoteRequest,
};
use payment::context;
use transfers::{
    AbroadReceiver, Answered, Bank, BankAccount, Calendar, CancelOutcome, Checked, CodeTarget,
    Corridor, Down, LinkedAccount, LocalNow, MandateStanding, MandateTerms, Mandated, Mandates,
    Network, Parties, Person, RemitReport, Remittances, Rules, RunAsk, RunQuote, Settings,
    Standing, Wallet, Wallets, op,
};
use wallets::{GetRequest, WalletApi, WalletKind, WalletState};

use crate::{Host, Real};

/// Why a text was not stored; the port tells no more than [`Down`].
enum Stored {
    Refused,
}

impl From<DbError> for Stored {
    fn from(_: DbError) -> Self {
        Self::Refused
    }
}

fn refused() -> Halted {
    Halted::from(GeneralError::NotAllowed)
}

impl<H: Host, F: Send + Sync> Real<H, F> {
    /// The wallet of a customer; nothing for any other wallet or an unknown ID.
    async fn customer_wallet(&self, id: WalletId) -> Answered<Option<Wallet>> {
        let admitted = self.own::<wallets::op::Get>().ok_or(Down)?;
        let mut ctx = context(&self.parts.engine, "transfers").ok_or(Down)?;
        let request = GetRequest { wallet_id: id };
        let answer = self.parts.wallets.get(&mut ctx, &admitted, request).await;
        let found = answer.map_err(|_| Down)?.wallet;
        let Some(owner) = found.party_id else {
            return Ok(None);
        };
        // Another wallet than the one that was asked for is no answer.
        if found.id != id {
            return Err(Down);
        }
        Ok((found.kind == WalletKind::Customer).then(|| Wallet {
            wallet_id: found.id.to_string(),
            owner: owner.to_string(),
            number: found.number.as_str().to_owned(),
            currency: found.currency,
            may_receive: found.state == WalletState::Active,
        }))
    }

    async fn first_wallet(&self, party: PartyId) -> Answered<Option<Wallet>> {
        match self.parts.receivers.wallet_of(party).await {
            Some(id) => self.customer_wallet(id).await,
            None => Ok(None),
        }
    }

    /// The active party with its masked name. `parties` gives no full phone number.
    async fn active(&self, party: PartyId, phones: Vec<String>) -> Answered<Option<Person>> {
        let admitted = self.own::<parties::op::GetMasked>().ok_or(Down)?;
        let mut ctx = context(&self.parts.people, "transfers").ok_or(Down)?;
        let request = GetMaskedRequest { party_id: party };
        let answer = self.parts.parties.get_masked(&mut ctx, &admitted, request);
        let found = match answer.await {
            Ok(found) => found.party,
            Err(kit_contract::Refusal::Module(PartyError::PartyNotFound)) => return Ok(None),
            Err(_) => return Err(Down),
        };
        if found.party_id != party || found.state != PartyState::Active {
            return Ok(None);
        }
        let Some(name) = found.display_name else {
            return Ok(None);
        };
        Ok(Some(Person {
            party_id: party.to_string(),
            name: name.reveal_for(&Shown).to_owned(),
            phones,
            wallet: self.first_wallet(party).await?,
        }))
    }
}

/// Why the module reads a name that `parties` has masked.
struct Shown;

impl kit_class::Purpose for Shown {
    fn name(&self) -> &'static str {
        "transfers.receiver"
    }
}

impl<H: Host, F: Send + Sync> Parties for Real<H, F> {
    async fn by_phone(&self, phone: &str) -> Answered<Option<Person>> {
        let request = FindByValueRequest {
            kind: PartyValueKind::Phone,
            value: PersonalText::new(phone.to_owned()),
            register: None,
            document_type: None,
            issuing_country: None,
            reason_code: Code::parse("payment").map_err(|_| Down)?,
        };
        let admitted = self.own::<parties::op::FindByValue>().ok_or(Down)?;
        let mut ctx = context(&self.parts.people, "transfers").ok_or(Down)?;
        let found = self
            .parts
            .parties
            .find_by_value(&mut ctx, &admitted, request);
        let mut matches = found.await.map_err(|_| Down)?.matches.into_iter();
        // A number that more than one party has names nobody.
        let (Some(one), None) = (matches.next(), matches.next()) else {
            return Ok(None);
        };
        self.active(one.party_id, vec![phone.to_owned()]).await
    }

    async fn person(&self, party: &str) -> Answered<Option<Person>> {
        let id = PartyId::parse(party).map_err(|_| Down)?;
        self.active(id, Vec::new()).await
    }

    fn compare_name(&self, _: &str, _: &str) -> impl Future<Output = Answered<Checked>> + Send {
        // `parties` has no operation that compares a name.
        ready(Ok(Checked::NotOffered))
    }

    fn put_external_account(
        &self,
        _: &str,
        _: &BankAccount,
        _: [u8; 16],
    ) -> impl Future<Output = Answered<String>> + Send {
        ready(Err(Down))
    }

    fn put_phone(
        &self,
        _: &str,
        _: &str,
        _: [u8; 16],
    ) -> impl Future<Output = Answered<String>> + Send {
        // `parties` has no kind of outside account for a phone number.
        ready(Err(Down))
    }

    fn external_account(
        &self,
        _: &str,
    ) -> impl Future<Output = Answered<Option<BankAccount>>> + Send {
        ready(Err(Down))
    }

    async fn put_note(&self, owner: &str, text: &str, key: [u8; 16]) -> Answered<String> {
        // The key goes with the call; `parties` does not yet keep it, so a repeat stores
        // the text again.
        let request = PutNoteRequest {
            owner_id: PartyId::parse(owner).map_err(|_| Down)?,
            notes: vec![PartyNote {
                kind: PartyNoteKind::TransferNote,
                lines: vec![PartyTextLine {
                    text: Some(PersonalText::new(text.to_owned())),
                }],
                expires_at: None,
            }],
            purpose: Code::parse("own_records").map_err(|_| Down)?,
        };
        let admitted = self.own_keyed::<parties::op::PutNote>(key).ok_or(Down)?;
        let mut ctx = context(&self.parts.people, "transfers").ok_or(Down)?;
        let parties = &self.parts.parties;
        let stored = ctx
            .transaction_boxed(Cause::operation("transfers.PutNote"), |tx| {
                let (request, admitted) = (request.clone(), &admitted);
                Box::pin(async move {
                    let stored = parties.put_note(tx, admitted, request).await;
                    stored.map_err(|_| Stored::Refused)
                })
            })
            .await;
        let mut ids = stored.map_err(|_: Stored| Down)?.note_ids.into_iter();
        let (Some(one), None) = (ids.next(), ids.next()) else {
            return Err(Down);
        };
        Ok(one.to_string())
    }

    fn notes(&self, _: &[&str]) -> impl Future<Output = Answered<Vec<Option<String>>>> + Send {
        // `party.GetNote` reads one note; this port asks for many at once.
        ready(Err(Down))
    }
}

impl<H: Host, F: Send + Sync> Wallets for Real<H, F> {
    fn by_number(&self, _: &str) -> impl Future<Output = Answered<Option<Wallet>>> + Send {
        // `wallets` has no operation that finds a wallet by its number.
        ready(Err(Down))
    }

    async fn by_id(&self, wallet: &str) -> Answered<Option<Wallet>> {
        self.customer_wallet(WalletId::parse(wallet).map_err(|_| Down)?)
            .await
    }

    fn linked_account(
        &self,
        _: &str,
        _: &str,
    ) -> impl Future<Output = Answered<Option<LinkedAccount>>> + Send {
        ready(Err(Down))
    }
}

/// Mandates are not wired yet: every schedule is refused.
impl<H: Host, F: Send + Sync> Mandates for Real<H, F> {
    fn put_mandate(
        &self,
        _: &Admitted<op::CreateSchedule>,
        _: &MandateTerms,
    ) -> impl Future<Output = Result<Mandated, Halted>> + Send {
        ready(Err(refused()))
    }

    fn replace_mandate(
        &self,
        _: &Admitted<op::ChangeSchedule>,
        _: &MandateTerms,
        _: &str,
    ) -> impl Future<Output = Result<Mandated, Halted>> + Send {
        ready(Err(refused()))
    }

    fn mandate(&self, _: &str) -> impl Future<Output = Answered<MandateStanding>> + Send {
        ready(Err(Down))
    }

    fn end_mandate(&self, _: &str) -> impl Future<Output = Answered<()>> + Send {
        ready(Err(Down))
    }

    fn quote_run(
        &self,
        _: [u8; 16],
        _: &RunAsk,
    ) -> impl Future<Output = Result<RunQuote, Result<Standing, Halted>>> + Send {
        ready(Err(Err(refused())))
    }

    fn submit_run(
        &self,
        _: [u8; 16],
        _: &RunAsk,
        _: &str,
    ) -> impl Future<Output = Result<Standing, Halted>> + Send {
        ready(Err(refused()))
    }

    fn run_standing(&self, _: &str) -> impl Future<Output = Answered<Option<Standing>>> + Send {
        ready(Err(Down))
    }
}

impl<H: Host, F: Network> Network for Real<H, F> {
    async fn request_return(&self, recall: &str, movement: &str, reason: &str) -> Answered<bool> {
        self.parts
            .foreign
            .request_return(recall, movement, reason)
            .await
    }

    async fn resolve_alias(&self, phone: &str) -> Answered<Option<BankAccount>> {
        self.parts.foreign.resolve_alias(phone).await
    }

    async fn bank(&self, code: &str) -> Answered<Option<Bank>> {
        self.parts.foreign.bank(code).await
    }

    async fn account_fits(&self, account: &BankAccount) -> Answered<bool> {
        self.parts.foreign.account_fits(account).await
    }

    async fn check_payee(&self, account: &BankAccount, name: Option<&str>) -> Answered<Checked> {
        self.parts.foreign.check_payee(account, name).await
    }

    async fn read_code(&self, code: &str) -> Answered<Option<CodeTarget>> {
        self.parts.foreign.read_code(code).await
    }
}

impl<H: Host, F: Remittances> Remittances for Real<H, F> {
    async fn corridors(&self) -> Answered<Vec<Corridor>> {
        self.parts.foreign.corridors().await
    }

    async fn keep_receiver(
        &self,
        owner: &str,
        receiver: &AbroadReceiver,
        key: [u8; 16],
    ) -> Answered<String> {
        self.parts.foreign.keep_receiver(owner, receiver, key).await
    }

    async fn remittance(&self, movement: &str) -> Answered<Option<RemitReport>> {
        self.parts.foreign.remittance(movement).await
    }

    async fn cancel_remittance(&self, movement: &str) -> Answered<CancelOutcome> {
        self.parts.foreign.cancel_remittance(movement).await
    }
}

impl<H: Host, F: Settings> Settings for Real<H, F> {
    fn rules(&self) -> Rules {
        self.parts.foreign.rules()
    }
}

impl<H: Host, F: Calendar> Calendar for Real<H, F> {
    fn local_now(&self) -> LocalNow {
        self.parts.foreign.local_now()
    }

    fn closed_days(&self, near: &[&str]) -> Vec<String> {
        self.parts.foreign.closed_days(near)
    }
}
