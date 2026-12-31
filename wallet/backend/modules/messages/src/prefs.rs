// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Choices of a person, push addresses and the confirmation of an email address. Nobody sees
//! or changes those of another person: the party is always that of the session.

use kit_contract::{Admitted, Language, PersonalText, Token};
use kit_db::{Cause, Context, RowId, Tx};
use kit_errors::GeneralError;
use kit_flow::{Boundary, Moment};
use kit_ids::{DeviceId, PartyId};

use crate::fault::Fault;
use crate::ports::{Answer, Parcel};
use crate::queries::{
    BumpVersion, ConfirmAddress, DropPush, NextVersion, PreferenceVersion, Preferences,
    PutEmailCode, PutPreference, RegisterPush, TryEmail,
};
use crate::{
    ConfirmEmailRequest, ConfirmEmailResponse, GetPreferencesResponse, MessageChannel,
    MessageEmailState, MessageError, MessageModule, MessagePreference, MessageTopic,
    RegisterPushAddressRequest, RegisterPushAddressResponse, SetPreferencesRequest,
    SetPreferencesResponse, op,
};

const fn invalid(field: &'static str) -> Fault {
    Fault::General(GeneralError::InvalidRequest { field })
}

/// The party of the session, as a key.
pub(crate) fn owner(party: Option<PartyId>) -> Result<(PartyId, RowId), Fault> {
    let party = party.ok_or(Fault::General(GeneralError::NotFound))?;
    Ok((party, RowId::new(party.to_bytes())))
}

const OUTSIDE: [MessageChannel; 3] = [
    MessageChannel::Push,
    MessageChannel::Sms,
    MessageChannel::Email,
];

/// Security keeps one outside channel and money keeps push or SMS. The inbox is always
/// written and cannot be switched off.
fn allowed(choice: &MessagePreference) -> bool {
    let has = |wanted: &[MessageChannel]| choice.channels.iter().any(|c| wanted.contains(c));
    match choice.topic {
        MessageTopic::Security => has(&OUTSIDE),
        MessageTopic::Money => has(&[MessageChannel::Push, MessageChannel::Sms]),
        MessageTopic::Service | MessageTopic::Offers => true,
    }
}

fn etag(version: i64) -> Result<Token, Fault> {
    Token::parse(&version.to_string()).map_err(|_| Fault::Damaged("etag"))
}

/// Every topic with the stored choice, or what holds without one.
fn all(rows: &[(String, Vec<String>, bool, bool)]) -> Vec<MessagePreference> {
    MessageTopic::ALL
        .iter()
        .map(|topic| {
            let row = rows.iter().find(|row| row.0 == topic.code());
            MessagePreference {
                topic: *topic,
                channels: row.map_or_else(
                    || OUTSIDE.to_vec(),
                    |row| row.1.iter().filter_map(|c| MessageChannel::of(c)).collect(),
                ),
                marketing_on: row.is_none_or(|row| row.2),
                lock_screen_detail: row.is_some_and(|row| row.3),
            }
        })
        .collect()
}

impl MessageModule {
    pub(crate) async fn preferences(
        &self,
        ctx: &mut Context,
        party: Option<PartyId>,
    ) -> Result<GetPreferencesResponse, Fault> {
        let (_, id) = owner(party)?;
        let (rows, state) = ctx
            .read_boxed(|tx| {
                Box::pin(async move {
                    let rows = tx.all::<Preferences>((id,)).await?;
                    let state = tx.optional::<PreferenceVersion>((id,)).await?;
                    Ok::<_, Fault>((rows, state))
                })
            })
            .await?;
        let (version, email) = state.ok_or(Fault::Damaged("version"))?;
        Ok(GetPreferencesResponse {
            preferences: all(&rows),
            email_state: email.as_deref().and_then(MessageEmailState::of),
            etag: etag(version)?,
        })
    }

    pub(crate) async fn choose(
        &self,
        tx: &mut Tx<'_>,
        admitted: &Admitted<op::SetPreferences>,
        request: &SetPreferencesRequest,
    ) -> Result<SetPreferencesResponse, Fault> {
        let (_, id) = owner(admitted.principal().party())?;
        let mut choices: Vec<&MessagePreference> = request.preferences.iter().collect();
        choices.sort_by_key(|choice| choice.topic);
        let count = choices.len();
        choices.dedup_by_key(|choice| choice.topic);
        if choices.len() != count {
            return Err(invalid("preferences"));
        }
        if !choices.iter().all(|choice| allowed(choice)) {
            return Err(MessageError::ChoiceNotAllowed.into());
        }
        let old: i64 = request.etag.as_str().parse().map_err(|_| invalid("etag"))?;
        let next = if old == 0 {
            tx.optional::<NextVersion>((id, old)).await?
        } else {
            tx.optional::<BumpVersion>((id, old)).await?
        };
        let (version,) = next.ok_or(Fault::General(GeneralError::ChangedMeanwhile))?;
        // At most one row for each of the four topics, in the order of the topics.
        for choice in choices {
            let mut channels: Vec<&str> = choice.channels.iter().map(|c| c.code()).collect();
            channels.sort_unstable();
            channels.dedup();
            let params = (
                id,
                choice.topic.code(),
                &channels[..],
                choice.marketing_on,
                choice.lock_screen_detail,
            );
            tx.run::<PutPreference>(params).await?;
        }
        let rows = tx.all::<Preferences>((id,)).await?;
        Ok(SetPreferencesResponse {
            preferences: all(&rows),
            etag: etag(version)?,
        })
    }

    async fn keep_push(
        &self,
        tx: &mut Tx<'_>,
        party: PartyId,
        device: DeviceId,
        token: &str,
        platform: &str,
    ) -> Result<(), Fault> {
        let device = RowId::new(device.to_bytes());
        let sealed = self.keys.seal_bytes(device, token.as_bytes().to_vec())?;
        let hash = self.keys.hash("push", &[token]);
        let party = RowId::new(party.to_bytes());
        tx.optional::<RegisterPush>((party, device, &sealed, &hash, platform))
            .await?;
        Ok(())
    }

    pub(crate) async fn register(
        &self,
        tx: &mut Tx<'_>,
        admitted: &Admitted<op::RegisterPushAddress>,
        request: &RegisterPushAddressRequest,
    ) -> Result<RegisterPushAddressResponse, Fault> {
        let (party, _) = owner(admitted.principal().party())?;
        let device = admitted.principal().device();
        let device = device.ok_or(Fault::General(GeneralError::NotAllowed))?;
        let token = crate::seal::text(&request.push_token);
        if token.is_empty() || token.len() > 4096 {
            return Err(invalid("push_token"));
        }
        let platform = request.platform.as_str();
        self.keep_push(tx, party, device.id, &token, platform)
            .await?;
        Ok(RegisterPushAddressResponse {})
    }

    /// Stores the push address of a device; an earlier one of the device or of the token goes.
    ///
    /// # Errors
    /// A database error.
    pub async fn add_push_address(
        &self,
        ctx: &mut Context,
        party: PartyId,
        device: DeviceId,
        token: &PersonalText,
        platform: &str,
    ) -> Result<(), kit_contract::Refusal<MessageError>> {
        let token = crate::seal::text(token);
        let boundary = Boundary::new("message.AddPushAddress", "store", Moment::BeforeChange);
        self.boundaries.step_boundary(boundary);
        ctx.transaction_boxed(Cause::operation("message.RegisterPushAddress"), |tx| {
            let token = &token;
            Box::pin(async move { self.keep_push(tx, party, device, token, platform).await })
        })
        .await?;
        Ok(())
    }

    /// Removes the address of a device: its session ended or it was removed (`MSG-044`).
    ///
    /// # Errors
    /// A database error.
    pub async fn remove_push_address(
        &self,
        ctx: &mut Context,
        device: DeviceId,
    ) -> Result<(), kit_contract::Refusal<MessageError>> {
        let device = RowId::new(device.to_bytes());
        let boundary = Boundary::new("message.RemovePushAddress", "store", Moment::BeforeChange);
        self.boundaries.step_boundary(boundary);
        ctx.transaction_boxed(Cause::operation("message.RegisterPushAddress"), |tx| {
            Box::pin(async move {
                tx.run::<DropPush>((device,)).await?;
                Ok::<_, Fault>(())
            })
        })
        .await?;
        Ok(())
    }

    /// Sends the code that confirms an email address. Neither the address nor the code is
    /// stored, and the address counts as unconfirmed until the code is entered.
    ///
    /// # Errors
    /// `WLT-2262` without a passed domain check, `WLT-2258` if it cannot be handed over.
    pub async fn send_email_code(
        &self,
        ctx: &mut Context,
        party: PartyId,
        address: &PersonalText,
        language: &Language,
    ) -> Result<(), kit_contract::Refusal<MessageError>> {
        Ok(self.email_code(ctx, party, address, language).await?)
    }

    async fn email_code(
        &self,
        ctx: &mut Context,
        party: PartyId,
        address: &PersonalText,
        language: &Language,
    ) -> Result<(), Fault> {
        let provider = self.of(MessageChannel::Email).into_iter().next();
        let provider = provider.ok_or(MessageError::DeliveryUnavailable)?;
        if !self.domain_ok(ctx, &provider).await? {
            return Err(MessageError::DomainNotAuthenticated.into());
        }
        let mut bytes = [0_u8; 4];
        self.random.fill(&mut bytes);
        let code = u32::from_be_bytes(bytes).checked_rem(1_000_000);
        let code = format!("{:06}", code.ok_or(Fault::Damaged("code"))?);
        let release = self.book.release();
        let channel = MessageChannel::Email;
        let template = self.book.text(&release, "email_code", channel, language);
        let open = self.book.text(&release, "open_app", channel, language);
        let (Some(template), Some(open)) = (template, open) else {
            return Err(MessageError::TemplateUnknown.into());
        };
        let id = party.to_string();
        let lower = crate::seal::text(address).to_lowercase();
        let address_hash = self.keys.hash("email", &[&lower]);
        let code_hash = self.keys.hash("email-code", &[&id, &code]);
        let timing = self.book.timing();
        let seconds = i64::try_from(timing.email_code_lifetime.as_secs()).unwrap_or(0);
        let tries = i32::try_from(timing.email_code_tries).unwrap_or(0);
        let row = RowId::new(party.to_bytes());
        let boundary = Boundary::new("message.EmailCode", "store2", Moment::BeforeChange);
        self.boundaries.step_boundary(boundary);
        ctx.transaction_boxed(Cause::operation("message.Send"), |tx| {
            let (address, code) = (&address_hash, &code_hash);
            Box::pin(async move {
                tx.run::<PutEmailCode>((row, address, code, seconds, tries))
                    .await?;
                Ok::<_, Fault>(())
            })
        })
        .await?;
        let text = format!("{}\n{open}", template.replace("{code}", &code));
        let parcel = Parcel {
            key: format!("email_code:{id}:{}", self.clock.now().unix_millis()),
            party: Some(party),
            number: Some(address.clone()),
            text: PersonalText::new(text),
            again: false,
            push_token: None,
            previous: false,
            cash: false,
            code: true,
            until: self.within(MessageTopic::Security),
        };
        let boundary = Boundary::new("message.EmailCode", "send", Moment::BeforeSending);
        self.boundaries.step_boundary(boundary);
        match self.bounded(provider.send(&parcel)).await {
            Answer::Accepted(_) => Ok(()),
            _ => Err(MessageError::DeliveryUnavailable.into()),
        }
    }

    /// The try is counted and committed apart from the operation, so that a refusal does not
    /// take it back.
    pub(crate) async fn confirm(
        &self,
        tx: &mut Tx<'_>,
        admitted: &Admitted<op::ConfirmEmail>,
        request: &ConfirmEmailRequest,
    ) -> Result<ConfirmEmailResponse, Fault> {
        let (party, id) = owner(admitted.principal().party())?;
        let counter = self.counter.as_ref();
        let counter = counter.ok_or(Fault::General(GeneralError::FeatureDisabled))?;
        let code = crate::seal::text(&request.code);
        let hash = self.keys.hash("email-code", &[&party.to_string(), &code]);
        let boundary = Boundary::new("message.Confirm", "store", Moment::BeforeChange);
        self.boundaries.step_boundary(boundary);
        let right = counter
            .lock()
            .await
            .transaction_boxed(Cause::operation("message.ConfirmEmail"), |tx| {
                let hash = &hash;
                Box::pin(async move {
                    let found = tx.optional::<TryEmail>((id, hash)).await?;
                    Ok::<_, Fault>(found == Some((true,)))
                })
            })
            .await?;
        if !right || tx.optional::<ConfirmAddress>((id, &hash)).await?.is_none() {
            return Err(MessageError::EmailCodeInvalid.into());
        }
        Ok(ConfirmEmailResponse {
            email_state: MessageEmailState::Confirmed,
        })
    }
}
