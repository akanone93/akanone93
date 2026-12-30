// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Checking, lists and reported use.

use kit_contract::{Admitted, Caller, Token};
use kit_db::{At, Context, Tx};
use kit_ids::PartyId;

use crate::fault::{Fault, read};
use crate::give::word;
use crate::module::ConsentModule;
use crate::ports::Person;
use crate::queries::{
    Allowed, ListRecords, LiveRecord, MarkUsed, NoteAttempt, Partners, PendingTerms, PublishTerms,
};
use crate::{
    CheckRequest, CheckResponse, ConsentError, ConsentEvent, ConsentTermsMode,
    ConsentTermsPublished, ConsentTermsRequirement, ListPartnerAccessRequest,
    ListPartnerAccessResponse, ListRequest, ListResponse, ReportUseRequest,
};

const PAGE: u32 = 50;
const LARGEST_PAGE: u32 = 100;

/// The size of a page and the row to ask for beyond it, to know whether there is more.
pub(crate) fn page(wanted: Option<u32>) -> (usize, i64) {
    let size = wanted.filter(|w| *w > 0).unwrap_or(PAGE).min(LARGEST_PAGE);
    let size_rows = usize::try_from(size).unwrap_or_default();
    (size_rows, i64::from(size).saturating_add(1))
}

pub(crate) fn token(text: &str) -> Result<Token, Fault> {
    Token::parse(text).map_err(|_| Fault::Damaged("page token"))
}

impl ConsentModule {
    /// A customer reads only the own data and that of a minor in their care.
    pub(crate) fn own<O>(&self, admitted: &Admitted<O>, party: PartyId) -> Result<(), Fault>
    where
        O: kit_contract::Declared,
    {
        let caller = admitted.principal();
        if caller.caller() != Caller::Customer {
            return Ok(());
        }
        let allowed = caller.party().is_some_and(|own| {
            own == party
                || matches!(self.ports.person(party),
                    Some(Person::Minor(guardians)) if guardians.contains(&own))
        });
        allowed
            .then_some(())
            .ok_or_else(|| ConsentError::RecordNotFound.into())
    }

    /// §4: yes only for a record that covers everything that is asked. Nothing is written.
    pub(crate) async fn allowed(
        &self,
        ctx: &mut Context,
        request: &CheckRequest,
    ) -> Result<CheckResponse, Fault> {
        let party = request.party_id.to_string();
        let purpose = word(&request.purpose, "CONSENT_PURPOSE_")?;
        let receiver = request
            .receiver
            .as_ref()
            .map_or("", |r| r.as_str())
            .to_owned();
        let scope: Vec<String> = request
            .scope
            .iter()
            .map(|s| s.as_str().to_owned())
            .collect();
        let found = ctx
            .read_boxed(|rx| {
                let (party, purpose, receiver, scope) = (&party, &purpose, &receiver, &scope);
                Box::pin(async move {
                    let params = (&**party, &**purpose, &**receiver, &**scope);
                    Ok::<_, Fault>(rx.optional::<Allowed>(params).await?)
                })
            })
            .await?;
        let record_id = found
            .map(|(id,)| id.parse().map_err(|_| Fault::Damaged("record")))
            .transpose()?;
        Ok(CheckResponse {
            allowed: record_id.is_some(),
            record_id,
        })
    }

    pub(crate) async fn records(
        &self,
        ctx: &mut Context,
        request: &ListRequest,
    ) -> Result<ListResponse, Fault> {
        let party = request.party_id.to_string();
        let purpose = request
            .purpose
            .map(|p| word(&p, "CONSENT_PURPOSE_"))
            .transpose()?;
        let state = request
            .state
            .map(|s| word(&s, "CONSENT_STATE_"))
            .transpose()?;
        let after = request.page_token.as_ref().map(|t| t.as_str().to_owned());
        let (size, limit) = page(request.page_size);
        let now = self.clock.now();
        let (rows, terms) = ctx
            .read_boxed(|rx| {
                let (party, purpose, state, after) = (&party, &purpose, &state, &after);
                Box::pin(async move {
                    let params = (
                        &**party,
                        purpose.as_deref(),
                        state.as_deref(),
                        after.as_deref(),
                        limit,
                    );
                    let rows = rx.all::<ListRecords>(params).await?;
                    let terms = rx.all::<PendingTerms>((party,)).await?;
                    Ok::<_, Fault>((rows, terms))
                })
            })
            .await?;
        let more = rows.len() > size;
        let records = rows
            .iter()
            .take(size)
            .map(|(row,)| read(row))
            .collect::<Result<Vec<crate::ConsentRecord>, _>>()?;
        let last = records.last().filter(|_| more);
        Ok(ListResponse {
            next_page_token: last.map(|r| token(&r.id.to_string())).transpose()?,
            pending_terms: terms
                .iter()
                .map(|(row,)| read(row))
                .collect::<Result<Vec<ConsentTermsRequirement>, _>>()?,
            records,
            as_of: now,
        })
    }

    pub(crate) async fn partners(
        &self,
        ctx: &mut Context,
        request: &ListPartnerAccessRequest,
    ) -> Result<ListPartnerAccessResponse, Fault> {
        let party = request.party_id.to_string();
        let after = request.page_token.as_ref().map(|t| t.as_str().to_owned());
        let (size, limit) = page(request.page_size);
        let now = self.clock.now();
        let rows = ctx
            .read_boxed(|rx| {
                let (party, after) = (&party, &after);
                Box::pin(async move {
                    let params = (&**party, after.as_deref(), limit);
                    Ok::<_, Fault>(rx.all::<Partners>(params).await?)
                })
            })
            .await?;
        let last = rows
            .iter()
            .take(size)
            .next_back()
            .filter(|_| rows.len() > size);
        Ok(ListPartnerAccessResponse {
            next_page_token: last.map(|(_, id)| token(id)).transpose()?,
            partners: rows
                .iter()
                .take(size)
                .map(|(row, _)| read(row))
                .collect::<Result<_, _>>()?,
            as_of: now,
        })
    }

    /// CNS-023: a use after the end is answered with no, kept and reported.
    pub(crate) async fn report(
        &self,
        tx: &mut Tx<'_>,
        request: &ReportUseRequest,
    ) -> Result<bool, Fault> {
        let id = request.record_id.to_string();
        let used_at = At(request.used_at);
        let live = tx.optional::<LiveRecord>((&id,)).await?;
        let (live,) = live.ok_or(ConsentError::RecordNotFound)?;
        if live {
            if used_at.0 > self.clock.now() {
                return Err(Fault::invalid("usedAt"));
            }
            // Nothing is marked where the record ended in the meantime.
            if tx.run::<MarkUsed>((&id, used_at)).await? == 1 {
                return Ok(true);
            }
        }
        if tx.run::<NoteAttempt>((&id, used_at)).await? == 1 {
            crate::jobs::alert(tx, "use_after_end", &id).await?;
        }
        Ok(false)
    }

    /// Takes a version of terms that `configuration` has put into force (§2.2).
    ///
    /// # Errors
    ///
    /// A date that does not fit the mode, or that the database did not do the work.
    pub async fn publish_terms(
        &self,
        tx: &mut Tx<'_>,
        terms: &ConsentTermsRequirement,
    ) -> Result<(), kit_errors::GeneralError> {
        let published = async {
            let purpose = word(&terms.purpose, "CONSENT_PURPOSE_")?;
            let mode = word(&terms.mode, "CONSENT_TERMS_MODE_")?;
            if (terms.mode == ConsentTermsMode::MustAccept) != terms.accept_by.is_some() {
                return Err(Fault::invalid("acceptBy"));
            }
            let (text, version) = (terms.text_id.as_str(), terms.text_version.as_str());
            let params = (
                &*purpose,
                text,
                version,
                &*mode,
                At(terms.effective_from),
                terms.accept_by.map(At),
            );
            if tx.run::<PublishTerms>(params).await? == 1 {
                let event = ConsentEvent::TermsPublished(ConsentTermsPublished {
                    text_id: terms.text_id.clone(),
                    version: terms.text_version.clone(),
                    mode: terms.mode,
                    accept_by: terms.accept_by,
                });
                // The stream of one kind of terms, in the form of a numbered subject.
                let subject = match terms.purpose {
                    crate::ConsentPurpose::Terms => "terms:1",
                    _ => "terms:2",
                };
                kit_events::write(tx, subject, &event).await?;
            }
            Ok(())
        };
        published.await.map_err(|fault| match fault {
            Fault::General(error) => error,
            _ => kit_errors::GeneralError::DependencyUnavailable {
                after: core::time::Duration::from_secs(1),
            },
        })
    }
}
