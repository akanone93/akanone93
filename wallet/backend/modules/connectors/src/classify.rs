// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Every attempt ends in exactly one class (`CNX-013`), and from it follows the state of the
//! call (`CNX-014`, `CNX-025`). What does not fit the contract is `unknown`.

use kit_class::Purpose;

use crate::outside::Reply;
use crate::registry::OperationKind;
use crate::{
    ConnectorAnswerClass as Class, ConnectorCallState as State, ConnectorDetail as Detail,
};

/// Why the content of an answer is looked at.
pub(crate) struct Passing;

impl Purpose for Passing {
    fn name(&self) -> &'static str {
        "connector.pass_on"
    }
}

/// Whether the detail may stand with the class (contract §5).
fn belongs(class: Class, detail: Detail) -> bool {
    match detail {
        Detail::AuthenticationFailed => matches!(class, Class::NotSent | Class::Busy),
        Detail::ExternalBusy => class == Class::Busy,
        Detail::Timeout
        | Detail::ConnectionLost
        | Detail::ServerError
        | Detail::AnswerUnreadable
        | Detail::AnswerDiffers
        | Detail::NotKnownYet => class == Class::Unknown,
        _ => class == Class::NotSent,
    }
}

/// The class and detail that an answer counts as. No answer, one that is too long and one
/// that contradicts itself is `unknown`.
pub(crate) fn judged(
    reply: Option<&Reply>,
    kind: OperationKind,
    enquiry: bool,
    limit: usize,
) -> (Class, Option<Detail>) {
    let unreadable = (Class::Unknown, Some(Detail::AnswerUnreadable));
    let Some(reply) = reply else {
        return (Class::Unknown, Some(Detail::ConnectionLost));
    };
    let size = reply.content.iter().fold(0_usize, |sum, part| {
        sum.saturating_add(part.reveal_for(&Passing).len())
    });
    let longer = |text: &Option<String>, most: usize| {
        text.as_ref()
            .is_some_and(|t| t.is_empty() || t.len() > most)
    };
    if size > limit
        || longer(&reply.external_ref, 64)
        || reply
            .external_code
            .as_deref()
            .is_some_and(|c| !crate::foreign::plain_code(c))
        || longer(&reply.statement, 8192)
    {
        return unreadable;
    }
    let fits = match (reply.class, reply.detail) {
        (Class::Done, None) => kind == OperationKind::Reading || reply.external_ref.is_some(),
        (Class::Refused, None) => reply.external_code.is_some(),
        (Class::Accepted, None) => true,
        (Class::Done | Class::Accepted | Class::Refused, Some(_)) | (_, None) => false,
        (class, Some(detail)) => belongs(class, detail) && (enquiry || detail != Detail::NotKnown),
    };
    if fits {
        (reply.class, reply.detail)
    } else {
        unreadable
    }
}

/// What a call was when an answer came.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Before {
    pub(crate) state: State,
    pub(crate) stored: bool,
    pub(crate) value: bool,
    /// An accepted call whose final result is overdue.
    pub(crate) overdue: bool,
}

/// What an answer does to a call.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum After {
    Stays,
    Becomes(State),
    /// The answer claims the opposite of the final state, which is kept (`CNX-020`).
    Contradicts(Class),
}

/// The state that follows. A call leaves `unknown` only for a proven result, and never goes
/// back to the queue from there.
pub(crate) fn after(
    before: Before,
    enquiry: bool,
    (class, detail): (Class, Option<Detail>),
    repeat_useful: bool,
) -> After {
    use After::{Becomes, Contradicts, Stays};
    match (before.state, class) {
        (State::Sending | State::Accepted | State::Unknown, Class::Done) => Becomes(State::Done),
        (State::Sending | State::Accepted | State::Unknown, Class::Refused) => {
            Becomes(State::Refused)
        }
        (State::Sending | State::Unknown, Class::Accepted) => Becomes(State::Accepted),
        (state, Class::Unknown)
            if state == State::Sending
                || (state == State::Accepted && enquiry && before.overdue) =>
        {
            Becomes(State::Unknown)
        }
        (State::Sending, Class::NotSent) => {
            let again = before.stored && repeat_useful && detail != Some(Detail::PermitInvalid);
            Becomes(if again {
                State::Waiting
            } else {
                State::NotExecuted
            })
        }
        (State::Sending, Class::Busy) => {
            let again = before.stored && !before.value;
            Becomes(if again {
                State::Waiting
            } else {
                State::NotExecuted
            })
        }
        (State::Unknown, Class::NotSent) if enquiry && detail == Some(Detail::NotKnown) => {
            Becomes(State::NotExecuted)
        }
        (State::Refused | State::NotExecuted | State::GivenUp, Class::Done)
        | (State::Done, Class::Refused) => Contradicts(class),
        _ => Stays,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // Verifies: CNX-014, CNX-025.
    #[test]
    fn an_unknown_call_is_never_queued_again_and_money_is_sent_again_only_if_nothing_left() {
        let classes = [
            Class::Done,
            Class::Refused,
            Class::Accepted,
            Class::NotSent,
            Class::Unknown,
            Class::Busy,
        ];
        for state in [State::Unknown, State::Accepted] {
            for class in classes {
                for enquiry in [false, true] {
                    let before = Before {
                        state,
                        stored: true,
                        value: true,
                        overdue: true,
                    };
                    let found = after(before, enquiry, (class, None), true);
                    assert_ne!(found, After::Becomes(State::Waiting), "{state:?} {class:?}");
                    assert_ne!(found, After::Becomes(State::Sending), "{state:?} {class:?}");
                }
            }
        }
        let sent = Before {
            state: State::Sending,
            stored: true,
            value: true,
            overdue: false,
        };
        let busy = after(sent, false, (Class::Busy, None), true);
        assert_eq!(busy, After::Becomes(State::NotExecuted));
        let lost = after(sent, false, (Class::Unknown, None), true);
        assert_eq!(lost, After::Becomes(State::Unknown));
    }
}
