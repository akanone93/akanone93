// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! What a content belongs to, and what makes one confirmation count once.

use alloc::string::String;

use crate::words::{ApplicationId, ApprovalId, ContainerId, MandateId, QuoteId, SessionId, Word};

/// The member `ref` of a content. An ID of another entity is refused.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Reference {
    /// A quote.
    Quote(QuoteId),
    /// A container of payments.
    Container(ContainerId),
    /// A mandate.
    Mandate(MandateId),
    /// An approval, also a recovery.
    Approval(ApprovalId),
    /// A session.
    Session(SessionId),
    /// A registration.
    Registration(ApplicationId),
}

/// Which entity a reference names.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum ReferenceKind {
    Quote,
    Container,
    Mandate,
    Approval,
    Session,
    Registration,
}

impl Reference {
    pub(super) const fn kind(&self) -> ReferenceKind {
        match self {
            Self::Quote(_) => ReferenceKind::Quote,
            Self::Container(_) => ReferenceKind::Container,
            Self::Mandate(_) => ReferenceKind::Mandate,
            Self::Approval(_) => ReferenceKind::Approval,
            Self::Session(_) => ReferenceKind::Session,
            Self::Registration(_) => ReferenceKind::Registration,
        }
    }
}

impl Word for Reference {
    fn guess(text: &str) -> Option<Self> {
        QuoteId::guess(text)
            .map(Self::Quote)
            .or_else(|| ContainerId::guess(text).map(Self::Container))
            .or_else(|| MandateId::guess(text).map(Self::Mandate))
            .or_else(|| ApprovalId::guess(text).map(Self::Approval))
            .or_else(|| SessionId::guess(text).map(Self::Session))
            .or_else(|| ApplicationId::guess(text).map(Self::Registration))
    }

    fn write(&self) -> String {
        match self {
            Self::Quote(id) => id.write(),
            Self::Container(id) => id.write(),
            Self::Mandate(id) => id.write(),
            Self::Approval(id) => id.write(),
            Self::Session(id) => id.write(),
            Self::Registration(id) => id.write(),
        }
    }
}
