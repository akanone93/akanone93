// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The signals of security §5, a closed list.

/// How fast a person starts work.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Severity {
    /// In the daily review.
    Low,
    /// On the same business day.
    Medium,
    /// Within 15 minutes.
    High,
    /// Within 5 minutes, and software has acted before.
    Highest,
}

macro_rules! signals {
    ($($name:ident = $code:literal, $severity:ident $(, high from $from:literal)?;)+) => {
        /// What a part noticed. The code and severity are those of security §5.
        #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
        pub enum Signal {
            $(
                #[doc = concat!("`", $code, "`.")]
                $name,
            )+
        }

        impl Signal {
            /// Every signal.
            pub const ALL: &'static [Self] = &[$(Self::$name),+];

            /// The code.
            #[must_use]
            pub const fn code(self) -> &'static str {
                match self { $(Self::$name => $code),+ }
            }

            /// The severity of the table.
            #[must_use]
            pub const fn severity(self) -> Severity {
                match self { $(Self::$name => Severity::$severity),+ }
            }

            /// The count in the window of the table from which the severity is high.
            #[must_use]
            pub const fn high_from(self) -> Option<u64> {
                match self { $(Self::$name => signals!(@from $($from)?)),+ }
            }
        }
    };
    (@from) => { None };
    (@from $from:literal) => { Some($from) };
}

signals! {
    CallRefused = "call_refused", Medium, high from 20;
    CallReplayed = "call_replayed", High;
    PartRefused = "part_refused", Highest;
    TokenMisused = "token_misused", High;
    ContentDiffers = "content_differs", High;
    ConfirmationReused = "confirmation_reused", High;
    PinLockedMany = "pin_locked_many", Highest;
    SigninRefusedBurst = "signin_refused_burst", High;
    CodeGuessing = "code_guessing", High;
    ForeignObjectAccess = "foreign_object_access", High;
    CellMismatch = "cell_mismatch", Highest;
    RateLimitBurst = "rate_limit_burst", Medium;
    StaffSignatureFailed = "staff_signature_failed", High;
    StaffRevealLimit = "staff_reveal_limit", High;
    StaffOwnParty = "staff_own_party", Medium;
    MassExport = "mass_export", High;
    ExclusiveRightsAttempt = "exclusive_rights_attempt", High;
    ChangeObjected = "change_objected", High;
    EmergencyAccessStarted = "emergency_access_started", High;
    StateDiffers = "state_differs", Highest;
    AbilityRefused = "ability_refused", Highest;
    DatabaseRefused = "database_refused", Highest;
    KeyRefused = "key_refused", Highest;
    DevelopmentKeyRefused = "development_key_refused", High;
    RulesSignatureInvalid = "rules_signature_invalid", Highest;
    FileRefused = "file_refused", Medium, high from 5;
    CallbackRefused = "callback_refused", Medium, high from 10;
    ConnectionRefused = "connection_refused", Highest;
    UnknownService = "unknown_service", High;
    ImageRefused = "image_refused", Highest;
    SecretFound = "secret_found", Highest;
    PersonalDataInLog = "personal_data_in_log", High;
    ClockDifference = "clock_difference", High;
    CopyFailed = "copy_failed", High;
    CopyChangeAttempt = "copy_change_attempt", Highest;
    PagePolicyViolation = "page_policy_violation", Medium;
    AppDiffers = "app_differs", Highest;
    NameImitated = "name_imitated", Medium;
}

impl Signal {
    /// The signal with this code.
    #[must_use]
    pub fn of(code: &str) -> Option<Self> {
        Self::ALL.iter().copied().find(|one| one.code() == code)
    }

    /// The severity when it has been seen this often in the window of the table.
    #[must_use]
    pub fn severity_at(self, count: u64) -> Severity {
        match self.high_from() {
            Some(from) if count >= from => Severity::High,
            _ => self.severity(),
        }
    }
}
