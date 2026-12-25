// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! What the module needs from other parts. An answer that is absent is never a yes: the
//! module then refuses or leaves the work for later.

use core::future::{Future, ready};
use core::time::Duration;

use kit_contract::{Caller, Code, Language, Token, UuidText};
use kit_ids::{Instant, MovementId, PartyId, ServiceNoticeId, StaffId};

use crate::{AssistantAnswer, AssistantQuestion, SecretWords, SupportNotice};

/// The released settings of the module (support.md §9).
#[derive(Clone, Debug)]
pub struct Settings {
    /// `support.mode` is `external`.
    pub external_desk: bool,
    /// The teams; the first takes new conversations.
    pub teams: Vec<Team>,
    /// `support.assistant`; off unless the institution switched it on.
    pub assistant: bool,
    /// `support.assistantTimeout`.
    pub assistant_timeout: Duration,
    /// The number of the institution that `StartCall` gives; nothing while none is set.
    pub call_number: Option<Token>,
    /// `support.callCodeLifetime`.
    pub call_code_lifetime: Duration,
    /// `support.confirmLifetime`.
    pub confirm_lifetime: Duration,
    /// `support.outgoingCallLifetime`.
    pub outgoing_call_lifetime: Duration,
    /// `support.openConversations`.
    pub open_conversations: u32,
    /// `support.conversationIdle`.
    pub conversation_idle: Duration,
    /// `support.conversationReopen`.
    pub conversation_reopen: Duration,
    /// `support.fileMaxSize` in bytes.
    pub file_max_bytes: u64,
    /// `support.voiceMaxLength`.
    pub voice_max: Duration,
    /// `support.filesPerCase`.
    pub files_per_case: u32,
    /// `support.scanTimeout`.
    pub scan_timeout: Duration,
    /// `support.deskDelayAlert`.
    pub desk_delay_alert: Duration,
    /// `support.claimIdle`.
    pub claim_idle: Duration,
    /// `support.offlineArticles`.
    pub offline_articles: u32,
    /// `support.waitSample`.
    pub wait_sample: u32,
}

/// A team with its opening hours (`support.openingHours`).
#[derive(Clone, Debug)]
pub struct Team {
    /// The code of the team.
    pub code: Code,
    /// Minutes of the day when it opens and closes, Monday first; nothing on a closed day.
    pub week: [Option<(u16, u16)>; 7],
    /// Offset of the local time from UTC in minutes.
    pub utc_offset: i32,
    /// Days that are not worked, as days since 1970-01-01 in local time.
    pub holidays: Vec<i64>,
}

/// One released help article in one language (support.md §2.1).
#[derive(Clone, Debug)]
pub struct Article {
    /// Stable identifier.
    pub code: Code,
    /// Version of the release.
    pub version: u32,
    /// Language of the texts.
    pub language: Language,
    /// Title.
    pub title: String,
    /// Markdown.
    pub body: String,
    /// Short spoken help.
    pub audio: Option<Token>,
    /// Page names, error codes and movement types.
    pub links: Vec<Code>,
    /// Readable before sign-in.
    pub public: bool,
    /// Who is meant to read it.
    pub audience: Vec<Caller>,
    /// Order among the articles kept on the device.
    pub offline_rank: Option<u32>,
}

/// What a member of staff may see.
#[derive(Clone, Debug, Default)]
pub struct StaffView {
    /// The own teams.
    pub teams: Vec<Code>,
    /// The parties of an open customer view.
    pub views: Vec<PartyId>,
}

/// What the scanner said of exactly the bytes with `sha256`.
#[derive(Clone, Debug)]
pub struct Verdict {
    /// Nothing if clean, else why not.
    pub finding: Option<Finding>,
    /// Hash of what was scanned.
    pub sha256: [u8; 32],
}

/// Why a file is not accepted.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Finding {
    /// Malware or active content.
    Infected,
    /// Damaged or encrypted.
    Unreadable,
    /// Too large when unpacked.
    TooLarge,
}

impl Finding {
    pub(crate) const fn code(self) -> &'static str {
        match self {
            Self::Infected => "infected",
            Self::Unreadable => "unreadable",
            Self::TooLarge => "too_large",
        }
    }

    pub(crate) fn of(code: &str) -> Option<Self> {
        [Self::Infected, Self::Unreadable, Self::TooLarge]
            .into_iter()
            .find(|f| f.code() == code)
    }
}

/// What staff must be told.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Alert {
    /// Files wait longer than `support.scanTimeout`.
    ScanOverdue(usize),
    /// A member of staff entered this many wrong call codes within a day.
    WrongCallCodes(StaffId, u32),
    /// Notices whose expected end has passed without a change.
    NoticesOverdue(usize),
    /// Calls back that were not made in time.
    CallbacksMissed(usize),
    /// Messages wait longer than `support.deskDelayAlert` for the external desk.
    DeskDelayed(usize),
}

/// A call back that staff are to make.
#[derive(Clone, Debug)]
pub struct CallbackWanted {
    /// The request; the same one may be handed over again.
    pub request: UuidText,
    /// Who is to be called, on the registered number.
    pub party: PartyId,
    /// From when.
    pub from: Instant,
    /// Until when.
    pub to: Instant,
    /// What about.
    pub topic: String,
}

/// A message on its way to the external desk (connector `support_desk`).
pub struct DeskMessage<'a> {
    /// `conversation_key`.
    pub conversation: &'a str,
    /// The pseudonym of the customer.
    pub customer: &'a str,
    /// The team as topic.
    pub topic: &'a str,
    /// `position` of the message.
    pub position: i32,
    /// Whether staff wrote it.
    pub by_staff: bool,
    /// The text.
    pub text: &'a str,
    /// A clean file: media type and content.
    pub file: Option<(&'a str, &'a [u8])>,
}

/// Everything that the module needs from others. Every method answers "not known" until the
/// program joins it.
pub trait Ports: Send + Sync + 'static {
    /// The released settings.
    fn settings(&self) -> impl Future<Output = Option<Settings>> + Send {
        ready(None)
    }
    /// The words for a PIN or code in a language, from the released text pack.
    fn secret_words(
        &self,
        _language: &Language,
    ) -> impl Future<Output = Option<SecretWords>> + Send {
        ready(None)
    }
    /// The released help articles of a language.
    fn articles(&self, _language: &Language) -> impl Future<Output = Option<Vec<Article>>> + Send {
        ready(None)
    }
    /// Whether the movement is one of the owner.
    fn owns_movement(
        &self,
        _owner: &str,
        _movement: MovementId,
    ) -> impl Future<Output = Option<bool>> + Send {
        ready(None)
    }
    /// Whether the card is one of the owner.
    fn owns_card(&self, _owner: &str, _card: &str) -> impl Future<Output = Option<bool>> + Send {
        ready(None)
    }
    /// The teams and open customer views of a member of staff.
    fn staff_view(&self, _staff: StaffId) -> impl Future<Output = Option<StaffView>> + Send {
        ready(None)
    }
    /// Whether the party is the member of staff or somebody related.
    fn conflicted(
        &self,
        _staff: StaffId,
        _party: PartyId,
    ) -> impl Future<Output = Option<bool>> + Send {
        ready(None)
    }
    /// The pseudonym under which the external desk knows the party.
    fn pseudonym(&self, _party: PartyId) -> impl Future<Output = Option<String>> + Send {
        ready(None)
    }
    /// Whether the connector `assistant` runs its model under the control of the institution.
    /// No other one is asked: texts are not yet stripped of personal data for a supplier.
    fn assistant_at_institution(&self) -> impl Future<Output = Option<bool>> + Send {
        ready(None)
    }
    /// `assistant.Answer`.
    fn assistant_answer(
        &self,
        _question: AssistantQuestion<'_>,
    ) -> impl Future<Output = Option<AssistantAnswer>> + Send {
        ready(None)
    }
    /// The state of a movement of the owner, as a code.
    fn movement_state(
        &self,
        _owner: &str,
        _movement: MovementId,
    ) -> impl Future<Output = Option<Code>> + Send {
        ready(None)
    }
    /// Puts a call back into the queue of staff.
    fn queue_callback(&self, _callback: CallbackWanted) -> impl Future<Output = Option<()>> + Send {
        ready(None)
    }
    /// The languages of the institution.
    fn languages(&self) -> impl Future<Output = Option<Vec<Language>>> + Send {
        ready(None)
    }
    /// Planned work that `configuration` announces, in this language.
    fn planned_work(
        &self,
        _language: &Language,
    ) -> impl Future<Output = Option<Vec<SupportNotice>>> + Send {
        ready(None)
    }
    /// Tells a person who asked that a fault is over.
    fn notice_over(
        &self,
        _party: PartyId,
        _notice: ServiceNoticeId,
    ) -> impl Future<Output = Option<()>> + Send {
        ready(None)
    }
    /// `file_scan.Scan`.
    fn scan(
        &self,
        _file: &str,
        _kind: &str,
        _content: &[u8],
    ) -> impl Future<Output = Option<Verdict>> + Send {
        ready(None)
    }
    /// Tells the sender that a file was not accepted.
    fn file_rejected(
        &self,
        _party: PartyId,
        _conversation: &str,
        _finding: Finding,
    ) -> impl Future<Output = Option<()>> + Send {
        ready(None)
    }
    /// Alerts staff.
    fn alert(&self, _alert: Alert) -> impl Future<Output = Option<()>> + Send {
        ready(None)
    }
    /// `support_desk.CreateTicket`; answers the reference of the ticket. A repeat with the same
    /// conversation answers the first reference.
    fn create_ticket(
        &self,
        _message: DeskMessage<'_>,
    ) -> impl Future<Output = Option<String>> + Send {
        ready(None)
    }
    /// `support_desk.AddMessage`; a repeat with the same position adds nothing.
    fn add_message(
        &self,
        _ticket: &str,
        _message: DeskMessage<'_>,
    ) -> impl Future<Output = Option<()>> + Send {
        ready(None)
    }
    /// `support_desk.CloseTicket`.
    fn close_ticket(&self, _ticket: &str) -> impl Future<Output = Option<()>> + Send {
        ready(None)
    }
}

/// Nothing is joined: every operation that needs an answer is refused.
#[derive(Clone, Copy, Debug, Default)]
pub struct Unjoined;

impl Ports for Unjoined {}
