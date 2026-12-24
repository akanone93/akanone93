// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! A one-time code to a number without a party: handed over within the request. Neither the
//! code nor the number is stored.

use kit_contract::{Admitted, Declared, Halt, Language, PersonalText};
use kit_db::{Cause, Context, RowId};
use kit_errors::{GeneralError, RecordId, ToRead, UnknownCode, Unresolved};
use kit_ids::{Instant, MessageId};

use crate::content::{self, Filled};
use crate::fault::Fault;
use crate::ports::{Answer, Kind, Parcel, Rule};
use crate::queries::{EndCode, TakeCode};
use crate::{
    MessageChannel, MessageError, MessageModule, MessageTopic, SendRequest, SendResponse, op,
};

const fn invalid(field: &'static str) -> Fault {
    Fault::General(GeneralError::InvalidRequest { field })
}

fn digits(text: &str, shortest: usize, longest: usize) -> bool {
    (shortest..=longest).contains(&text.len()) && text.bytes().all(|b| b.is_ascii_digit())
}

/// A request for a code that has passed every check.
struct Asked {
    key: String,
    content: Vec<u8>,
    destination: Vec<u8>,
    number: String,
    text: String,
}

impl MessageModule {
    fn checked(
        &self,
        admitted: &Admitted<op::Send>,
        request: &SendRequest,
    ) -> Result<Asked, Fault> {
        let key = admitted.key().ok_or_else(|| invalid("key"))?;
        let module = admitted.principal().calling_module();
        let module = module.ok_or(Fault::General(GeneralError::NotAllowed))?;
        if request.party_id.is_some() || !request.document_refs.is_empty() {
            return Err(invalid("party_id"));
        }
        let number = request.number.as_ref().map(crate::seal::text);
        let number = number
            .filter(|n| n.strip_prefix('+').is_some_and(|n| digits(n, 8, 15)))
            .ok_or_else(|| invalid("number"))?;
        let code = request.code.as_ref().map(crate::seal::text);
        let code = code
            .filter(|c| digits(c, 4, 8))
            .ok_or_else(|| invalid("code"))?;
        let rule = self
            .book
            .rule_of(request.template_key.as_str())
            .ok_or(MessageError::TemplateUnknown)?;
        if rule.topic != MessageTopic::Security
            || !rule.senders.iter().any(|sender| sender == module.name())
        {
            return Err(Fault::General(GeneralError::NotAllowed));
        }
        let fallback = self.book.default_language();
        let language = request.language.clone().unwrap_or(fallback);
        let text = self.code_text(&rule, request, &language, code)?;
        let template = rule.template_key.as_str();
        Ok(Asked {
            key: format!("{}:{}:{key}", op::Send::OPERATION.name, module.name()),
            content: self
                .keys
                .hash("code", &[template, &number, language.as_str()]),
            destination: self.keys.hash("number", &[&number]),
            number,
            text,
        })
    }

    fn code_text(
        &self,
        rule: &Rule,
        request: &SendRequest,
        language: &Language,
        code: String,
    ) -> Result<String, Fault> {
        let release = self.book.release();
        let key = rule.template_key.as_str();
        let template = self
            .book
            .text(&release, key, MessageChannel::Sms, language)
            .ok_or(MessageError::TemplateUnknown)?;
        let names = content::names(&template).ok_or(MessageError::PlaceholderInvalid)?;
        if !names.contains(&"code") {
            return Err(MessageError::PlaceholderInvalid.into());
        }
        let mut filled = vec![Filled {
            name: "code".into(),
            kind: Kind::Text,
            text: code,
        }];
        for name in names.into_iter().filter(|name| *name != "code") {
            let value = content::kind_of(rule, name)
                .and_then(|kind| content::filled(name, kind, &request.values, None));
            filled.push(value.ok_or(MessageError::PlaceholderInvalid)?);
        }
        content::render(&template, MessageChannel::Sms, &filled)
            .ok_or(MessageError::PlaceholderInvalid.into())
    }

    pub(crate) async fn code(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::Send>,
        request: &SendRequest,
    ) -> Result<SendResponse, Halt<MessageError>> {
        let asked = self.checked(admitted, request)?;
        let new = MessageId::new(&*self.clock, &*self.random);
        let record = RowId::new(new.to_bytes());
        let timing = self.book.timing();
        let short = i32::try_from(timing.codes_short).unwrap_or(0);
        let day = i32::try_from(timing.codes_day).unwrap_or(0);
        let taken = ctx
            .transaction_boxed(Cause::operation("message.Send"), |tx| {
                let asked = &asked;
                Box::pin(async move {
                    let params = (
                        &*asked.key,
                        &*asked.content,
                        record,
                        &*asked.destination,
                        short,
                        day,
                    );
                    let taken = tx.optional::<TakeCode>(params).await?;
                    taken.ok_or(Fault::Damaged("code"))
                })
            })
            .await?;
        let done = SendResponse { message_id: None };
        let (state, record, retry) = taken;
        match state.as_str() {
            "done" => return Ok(done),
            "failed" => return Err(Fault::from(MessageError::DeliveryUnavailable).into()),
            "reused" => return Err(Fault::General(GeneralError::KeyReused).into()),
            "limit" => {
                let retry_at =
                    Instant::from_unix_millis(retry).map_err(|_| Fault::Damaged("retry_at"))?;
                return Err(Fault::from(MessageError::CodeLimit { retry_at }).into());
            }
            _ => {}
        }
        let sent = self.hand_over_code(&asked, state == "open").await;
        let Some(sent) = sent else {
            let id = MessageId::from_bytes(*record.as_bytes());
            let id = id.map_err(|_| Fault::Damaged("record"))?.to_string();
            let read = RecordId::parse(&id).ok_or(Fault::Damaged("record"))?;
            let unknown = Unresolved::new(UnknownCode::DEADLINE_EXCEEDED, ToRead::from(read));
            return Err(Halt::Unknown(unknown));
        };
        let end = if sent { "done" } else { "failed" };
        ctx.transaction_boxed(Cause::operation("message.Send"), |tx| {
            let key = &asked.key;
            Box::pin(async move {
                tx.run::<EndCode>((key, end)).await?;
                Ok::<_, Fault>(())
            })
        })
        .await?;
        if sent {
            Ok(done)
        } else {
            Err(Fault::from(MessageError::DeliveryUnavailable).into())
        }
    }

    /// Whether a provider has the code; nothing if that is not known. A provider that was
    /// unclear is asked before another one gets the same code.
    async fn hand_over_code(&self, asked: &Asked, repeated: bool) -> Option<bool> {
        for (index, provider) in self.of(MessageChannel::Sms).iter().enumerate() {
            let key = format!("{}:{index}", asked.key);
            let mut answer = if repeated {
                self.bounded(provider.status(&key)).await
            } else {
                Answer::NotReceived
            };
            if answer == Answer::NotReceived {
                let parcel = Parcel {
                    key: key.clone(),
                    party: None,
                    number: Some(PersonalText::new(asked.number.clone())),
                    text: PersonalText::new(asked.text.clone()),
                    again: false,
                };
                answer = self.bounded(provider.send(&parcel)).await;
                if answer == Answer::Unclear {
                    answer = self.bounded(provider.status(&key)).await;
                }
            }
            match answer {
                Answer::Accepted(_) => return Some(true),
                Answer::Unclear => return None,
                Answer::Refused | Answer::NotReceived => {}
            }
        }
        Some(false)
    }
}
