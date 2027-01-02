// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Block, allow and watch lists (`RSK-040` to `RSK-043`). Two persons and the end are also
//! held by the database.

use aws_lc_rs::hmac;
use kit_contract::{Admitted, Approval, Code, Token, UuidText};
use kit_db::{At, Context, RowId, Tx};
use kit_errors::GeneralError;
use kit_ids::{CaseId, PrivateTextId, StaffId};

use crate::fault::Fault;
use crate::fraud_register::ToReport;
use crate::once::{Once, row, uuid};
use crate::queries::{
    AddListEntry, EntriesByList, EntriesByOwner, EntriesBySubject, EntryRow, FindListEntry,
    LockListEntry, SetListState,
};
use crate::{
    ConfirmListEntryRequest, ConfirmListEntryResponse, EndListEntryRequest, EndListEntryResponse,
    FindListEntriesRequest, FindListEntriesResponse, PutListEntryRequest, PutListEntryResponse,
    RiskError, RiskList, RiskListEntry, RiskListState, RiskModule, RiskSubjectKind, Settings, op,
};

/// Bytes as the letters `a` to `p`: a code has no long run of digits.
pub(crate) fn letters(bytes: &[u8]) -> String {
    let letter = |n: u8| char::from(b'a'.saturating_add(n));
    bytes
        .iter()
        .flat_map(|b| [letter(b >> 4), letter(b & 15)])
        .collect()
}

/// Why an account number is read: to hash it for a list.
struct Listing;

impl kit_class::Purpose for Listing {
    fn name(&self) -> &'static str {
        "risk.PutListEntry"
    }
}

const fn invalid() -> Fault {
    Fault::Own(RiskError::ListEntryInvalid)
}

fn staff(name: &str) -> Result<StaffId, Fault> {
    StaffId::parse(name).map_err(|_| Fault::General(GeneralError::NotAllowed))
}

/// The entry as it is shown. After its end, or unconfirmed after its time, it has ended.
fn shown(row: EntryRow, now: At) -> Result<RiskListEntry, Fault> {
    let (
        id,
        list,
        kind,
        subject,
        exempts,
        most,
        currency,
        state,
        reason,
        note,
        owner,
        by,
        from,
        to,
        runs,
    ) = row;
    let code = |text: &str| Code::parse(text).map_err(|_| Fault::Damaged);
    let ended = state != "ended" && (to <= now || (state != "active" && !runs));
    let state = if ended { "ended" } else { &state };
    let amount_max = match (most, currency) {
        (Some(most), Some(currency)) => {
            let currency = kit_money::Currency::parse(&currency).map_err(|_| Fault::Damaged)?;
            Some(kit_money::Money::new(currency, most))
        }
        _ => None,
    };
    Ok(RiskListEntry {
        entry_id: UuidText::parse(&uuid(id)).map_err(|_| Fault::Damaged)?,
        list: RiskList::of(&list).ok_or(Fault::Damaged)?,
        subject_kind: RiskSubjectKind::of(&kind).ok_or(Fault::Damaged)?,
        subject: code(&subject)?,
        exempts: exempts.iter().map(|e| code(e)).collect::<Result<_, _>>()?,
        amount_max,
        state: RiskListState::of(state).ok_or(Fault::Damaged)?,
        reason_code: code(&reason)?,
        note_ref: note
            .map(|n| PrivateTextId::parse(&n))
            .transpose()
            .map_err(|_| Fault::Damaged)?,
        owner: StaffId::parse(&owner).map_err(|_| Fault::Damaged)?,
        confirmed_by: by
            .map(|b| StaffId::parse(&b))
            .transpose()
            .map_err(|_| Fault::Damaged)?,
        starts_at: from.0,
        expires_at: to.0,
    })
}

/// By what entries are searched.
enum Which {
    Subject(String),
    Owner(String),
    List,
}

/// What a new entry is made of, after its checks (`RSK-040`).
struct Draft {
    kind: RiskSubjectKind,
    subject: String,
    reason: String,
    start: Option<At>,
    end: At,
}

impl RiskModule {
    /// The keyed hash of the normal form of an account number.
    pub(crate) fn account_key(&self, account: &str) -> String {
        let normal = crate::fraud_register::normal(account);
        let tag = hmac::sign(&self.hash, normal.as_bytes());
        format!("acct/{}", letters(tag.as_ref()))
    }

    fn draft(&self, settings: &Settings, request: &PutListEntryRequest) -> Result<Draft, Fault> {
        let kind = request.subject_kind.ok_or_else(invalid)?;
        let subject = match (kind, &request.subject, &request.account) {
            (RiskSubjectKind::Account, None, Some(account)) => {
                self.account_key(account.reveal_for(&Listing))
            }
            (RiskSubjectKind::Account, ..) | (_, None, _) | (_, _, Some(_)) => {
                return Err(invalid());
            }
            (_, Some(subject), None) => subject.as_str().to_owned(),
        };
        let reason = request.reason_code.as_ref().ok_or_else(invalid)?;
        let now = At(self.clock.now());
        let start = request.starts_at.map(At);
        let end = At(request.expires_at.ok_or_else(invalid)?);
        let [block, allow, watch] = settings.list_life_seconds;
        let life = match request.list {
            RiskList::Block => block,
            RiskList::Allow => allow,
            RiskList::Watch => watch,
        };
        let from = start.unwrap_or(now);
        let latest = from.later(core::time::Duration::from_secs(life));
        if end <= from || end <= now || end > latest {
            return Err(invalid());
        }
        let allows = request.list == RiskList::Allow;
        let money = request
            .amount_max
            .is_some_and(|m| m.minor_units() >= 0 && m.currency().code() == settings.currency);
        let bounded = !request.exempts.is_empty() && money;
        let unbounded = request.exempts.is_empty() && request.amount_max.is_none();
        if (allows && !bounded) || (!allows && !unbounded) {
            return Err(invalid());
        }
        Ok(Draft {
            kind,
            subject,
            reason: reason.as_str().to_owned(),
            start,
            end,
        })
    }

    /// The report to the register that the request asks for; only a block of an account has one.
    fn asked_report(&self, request: &PutListEntryRequest) -> Result<Option<ToReport>, Fault> {
        let Some(institution) = &request.institution else {
            return Ok(None);
        };
        let account = request.account.as_ref();
        let account = account.filter(|_| request.list == RiskList::Block);
        let account = account.ok_or_else(invalid)?.reveal_for(&Listing);
        self.to_report(institution.as_str(), account).map(Some)
    }

    pub(crate) async fn put_entry(
        &self,
        tx: &mut Tx<'_>,
        admitted: &Admitted<op::PutListEntry>,
        request: PutListEntryRequest,
    ) -> Result<PutListEntryResponse, Fault> {
        let once = Once::of(admitted, &request)?;
        if let Some(first) = once.first(tx).await? {
            return Ok(first);
        }
        let owner = staff(admitted.principal().name().as_str())?.to_string();
        let settings = self.ports.settings();
        let draft = self.draft(&settings, &request)?;
        let report = self.asked_report(&request)?;
        let id = RowId::new(CaseId::new(&*self.clock, &*self.random).to_bytes());
        let allows = request.list == RiskList::Allow;
        let (state, within) = if allows {
            ("proposed", 7 * 86_400)
        } else {
            ("provisional", settings.block_confirm_seconds)
        };
        let exempts: Vec<String> = request
            .exempts
            .iter()
            .map(|c| c.as_str().to_owned())
            .collect();
        let most = request.amount_max.map(kit_money::Money::minor_units);
        let currency = request.amount_max.map(|m| m.currency().code());
        let note = request.note_ref.map(|n| n.to_string());
        let params = (
            id,
            request.list.code(),
            draft.kind.code(),
            &*draft.subject,
            &*exempts,
            most,
            currency,
            state,
            &*draft.reason,
            note.as_deref(),
            &*owner,
            i64::from(within),
            draft.start,
            draft.end,
        );
        tx.run::<AddListEntry>(params).await?;
        if let Some(report) = &report {
            self.keep_report(tx, (id, &draft.reason), report).await?;
        }
        let found = tx
            .optional::<FindListEntry>((id,))
            .await?
            .ok_or(Fault::Damaged)?;
        let entry = shown(found, At(self.clock.now()))?;
        let response = PutListEntryResponse { entry };
        once.keep(tx, &response).await?;
        Ok(response)
    }

    /// The entry, locked, as it now counts.
    async fn locked(&self, tx: &mut Tx<'_>, id: &str) -> Result<(RowId, RiskListEntry), Fault> {
        let id = row(id).ok_or(Fault::invalid("entry_id"))?;
        let found = tx.lock::<LockListEntry>(&[id]).await?.into_iter().next();
        let found = found.ok_or(Fault::General(GeneralError::NotFound))?;
        Ok((id, shown(found, At(self.clock.now()))?))
    }

    pub(crate) async fn confirm_entry(
        &self,
        tx: &mut Tx<'_>,
        admitted: &Admitted<op::ConfirmListEntry>,
        request: ConfirmListEntryRequest,
    ) -> Result<ConfirmListEntryResponse, Fault> {
        let once = Once::of(admitted, &request)?;
        if let Some(first) = once.first(tx).await? {
            return Ok(first);
        }
        let actor = staff(admitted.principal().name().as_str())?;
        let (id, mut entry) = self.locked(tx, request.entry_id.as_str()).await?;
        if entry.owner == actor {
            return Err(Fault::Own(RiskError::ConflictOfInterest));
        }
        if !matches!(
            entry.state,
            RiskListState::Proposed | RiskListState::Provisional
        ) {
            return Err(invalid());
        }
        entry.state = if request.confirm {
            entry.confirmed_by = Some(actor);
            RiskListState::Active
        } else {
            RiskListState::Ended
        };
        let by = entry.confirmed_by.map(|b| b.to_string());
        tx.run::<SetListState>((id, entry.state.code(), by.as_deref()))
            .await?;
        let response = ConfirmListEntryResponse { entry };
        once.keep(tx, &response).await?;
        Ok(response)
    }

    pub(crate) async fn end_entry(
        &self,
        tx: &mut Tx<'_>,
        admitted: &Admitted<op::EndListEntry>,
        request: EndListEntryRequest,
    ) -> Result<EndListEntryResponse, Fault> {
        let once = Once::of(admitted, &request)?;
        if let Some(first) = once.first(tx).await? {
            return Ok(first);
        }
        let (id, mut entry) = self.locked(tx, request.entry_id.as_str()).await?;
        if entry.state == RiskListState::Ended {
            return Err(invalid());
        }
        // Ending a block or a watch takes protection away: two persons (`risk.md` §6).
        if entry.list != RiskList::Allow {
            let needs = [Approval::FourEyes, Approval::Reason];
            admitted.demand(&needs).map_err(Fault::General)?;
        }
        entry.state = RiskListState::Ended;
        tx.run::<SetListState>((id, entry.state.code(), None))
            .await?;
        let response = EndListEntryResponse { entry };
        once.keep(tx, &response).await?;
        Ok(response)
    }

    pub(crate) async fn find_entries(
        &self,
        ctx: &mut Context,
        _: &Admitted<op::FindListEntries>,
        request: FindListEntriesRequest,
    ) -> Result<FindListEntriesResponse, Fault> {
        let size = self.ports.settings().page(request.page_size);
        let after = request
            .page_token
            .as_ref()
            .map(|t| row(t.as_str()).ok_or(Fault::invalid("page_token")));
        let after = after.transpose()?;
        let account = request
            .account
            .as_ref()
            .map(|a| self.account_key(a.reveal_for(&Listing)));
        let subject = account.or_else(|| request.subject.as_ref().map(|s| s.as_str().to_owned()));
        let list = request.list.map(RiskList::code);
        let owner = request.owner.map(|o| o.to_string());
        let most = size.saturating_add(1);
        let which = match (subject, owner, list) {
            (Some(subject), None, _) => Which::Subject(subject),
            (None, Some(owner), _) => Which::Owner(owner),
            (None, None, Some(_)) => Which::List,
            _ => return Err(Fault::invalid("subject")),
        };
        let which = &which;
        let mut rows = ctx
            .read_boxed(|rx| {
                Box::pin(async move {
                    match which {
                        Which::Subject(of) => {
                            rx.all::<EntriesBySubject>((of, after, list, most)).await
                        }
                        Which::Owner(of) => rx.all::<EntriesByOwner>((of, after, list, most)).await,
                        Which::List => {
                            let of = list.unwrap_or_default();
                            rx.all::<EntriesByList>((of, after, list, most)).await
                        }
                    }
                })
            })
            .await?;
        let more = rows.len() > usize::try_from(size).unwrap_or(usize::MAX);
        rows.truncate(usize::try_from(size).unwrap_or(usize::MAX));
        let next_page_token = match rows.last() {
            Some(end) if more => Some(Token::parse(&uuid(end.0)).map_err(|_| Fault::Damaged)?),
            _ => None,
        };
        let now = At(self.clock.now());
        let entries = rows
            .into_iter()
            .map(|r| shown(r, now))
            .collect::<Result<_, _>>()?;
        Ok(FindListEntriesResponse {
            entries,
            next_page_token,
            as_of: now.0,
        })
    }
}
