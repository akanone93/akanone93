// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The hard bounds of `modules/guard.md` §9. They are part of the program: a policy outside of
//! them is refused, whoever has signed it.

use proofs::{Exit, Money, ProofClass};

use super::{Cap, CapKind, CapOf, CapValue, PolicyContent};
use crate::time::{HOUR, MINUTE, SECOND};

/// How often the value of the first policy a cap may be.
const MOST_TIMES: u64 = 5;

/// Whether a policy lies within the bounds. `first` is the first policy of the cell, whose caps
/// are the measure; for the first policy itself there is none.
#[must_use]
pub fn hold(content: &PolicyContent, first: Option<&PolicyContent>) -> bool {
    let measure = first.unwrap_or(content);
    times_hold(content)
        && caps_hold(content, measure)
        && steps_hold(content, measure)
        && two_proofs_hold(content)
        && sign_rate_holds(content)
}

fn times_hold(content: &PolicyContent) -> bool {
    (24 * HOUR..=168 * HOUR).contains(&content.quiet_period)
        && (4 * HOUR..=168 * HOUR).contains(&content.destination_wait)
        && (24 * HOUR..=168 * HOUR).contains(&content.loosen_wait)
        && (SECOND..=10 * SECOND).contains(&content.cover_wait)
        && (MINUTE..=15 * MINUTE).contains(&content.watch_silence)
        && (15 * MINUTE..=120 * MINUTE).contains(&content.watch_silence_stop)
        && content.watch_silence < content.watch_silence_stop
        && (100..=800).contains(&content.card_deadline)
}

/// Every cap has its subject and one unit, stands once, is not reduced to more than its value, and
/// lies between the reduced value and five times the value of the first policy.
fn caps_hold(content: &PolicyContent, first: &PolicyContent) -> bool {
    content.caps.iter().enumerate().all(|(place, cap)| {
        let subject = matches!(
            (cap.kind, cap.of),
            (CapKind::Single, CapOf::Class(_))
                | (
                    CapKind::ExitMinute | CapKind::ExitHour | CapKind::ExitDay,
                    CapOf::Exit(_)
                )
                | (CapKind::RuleDay, CapOf::Type(_))
        ) || (cap.of == CapOf::All
            && !matches!(
                cap.kind,
                CapKind::Single
                    | CapKind::ExitMinute
                    | CapKind::ExitHour
                    | CapKind::ExitDay
                    | CapKind::RuleDay
            ));
        let counted = matches!(cap.value, CapValue::Count(_));
        let unit = match cap.kind {
            CapKind::NewKeysHour => counted,
            CapKind::ExitMinute | CapKind::ExitHour | CapKind::ExitDay => true,
            _ => !counted,
        };
        let once = content
            .caps
            .iter()
            .take(place)
            .all(|other| !other.same_place(cap));
        let measure = first.caps.iter().find(|other| other.same_place(cap));
        let within = measure.is_some_and(|first| {
            let most = first.value.number().saturating_mul(MOST_TIMES);
            cap.value.number() >= first.reduced.number() && cap.value.number() <= most
        });
        subject
            && unit
            && once
            && within
            && cap.reduced.same_unit(&cap.value)
            && cap.reduced.number() <= cap.value.number()
    })
}

/// Step and allowance are measured by the daily product limit. The guard does not know it; the cap
/// `party_day` of the first policy is 120% of it.
fn steps_hold(content: &PolicyContent, first: &PolicyContent) -> bool {
    let limit = |money: &Money| {
        let caps = first.caps(CapKind::PartyDay, CapOf::All);
        let same = |cap: &&Cap| cap.value.same_unit(&CapValue::Amount((*money).clone()));
        let day = { caps }.find(same)?.value.number();
        day.checked_mul(5)?.checked_div(6)
    };
    let within = |amounts: &[Money], times: u64, parts: u64| {
        amounts.iter().enumerate().all(|(place, money)| {
            let most = limit(money)
                .and_then(|limit| limit.checked_mul(times)?.checked_div(parts))
                .is_some_and(|most| money.minor_units() <= most);
            let once = amounts
                .iter()
                .take(place)
                .all(|other| other.currency() != money.currency());
            most && once
        })
    };
    within(&content.staff_step, 10, 1) && within(&content.cover_allowance, 1, 10)
}

/// One amount for each class and currency, and only for a class in which a person confirms.
fn two_proofs_hold(content: &PolicyContent) -> bool {
    let amounts = &content.two_proofs_from;
    amounts.iter().enumerate().all(|(place, (class, money))| {
        let confirms = matches!(
            class,
            ProofClass::Person | ProofClass::Company | ProofClass::Code
        );
        let once = amounts
            .iter()
            .take(place)
            .all(|(other, before)| other != class || before.currency() != money.currency());
        confirms && once
    })
}

/// Between once and five times the number of permits that all exits together may have in a minute.
fn sign_rate_holds(content: &PolicyContent) -> bool {
    use proofs::Closed as _;
    let minute = |exit: &Exit| {
        content
            .caps(CapKind::ExitMinute, CapOf::Exit(*exit))
            .find(|cap| matches!(cap.value, CapValue::Count(_)))
            .map_or(0, |cap| cap.value.number())
    };
    let number = Exit::ALL.iter().map(minute).fold(0, u64::saturating_add);
    let rate = u64::from(content.sign_rate);
    number > 0 && rate >= number && rate <= number.saturating_mul(MOST_TIMES)
}

/// Whether the new policy lets anything through that the old one holds back: a cap that is higher,
/// new or left out, a waiting time that is shorter, a silence that is longer.
#[must_use]
pub fn loosens(new: &PolicyContent, old: &PolicyContent) -> bool {
    let higher = new.caps.iter().any(|cap| {
        let before = old.caps.iter().find(|other| other.same_place(cap));
        before.is_none_or(|before| {
            cap.value.number() > before.value.number()
                || cap.reduced.number() > before.reduced.number()
        })
    });
    let left_out = old
        .caps
        .iter()
        .any(|cap| !new.caps.iter().any(|other| other.same_place(cap)));
    // A missing step or allowance is zero.
    let raised = |new: &[Money], old: &[Money]| {
        new.iter().any(|money| {
            let before = PolicyContent::amount_of(old, money.currency());
            money.minor_units() > before.unwrap_or(0)
        })
    };
    higher
        || left_out
        || raised(&new.staff_step, &old.staff_step)
        || raised(&new.cover_allowance, &old.cover_allowance)
        || raises_two_proofs(new, old)
        || new.quiet_period < old.quiet_period
        || new.destination_wait < old.destination_wait
        || new.loosen_wait < old.loosen_wait
        || new.cover_wait < old.cover_wait
        || new.watch_silence > old.watch_silence
        || new.watch_silence_stop > old.watch_silence_stop
        || new.sign_rate > old.sign_rate
}

/// Raising the amount of two proofs lets one proof do more; so does naming one where none stood.
fn raises_two_proofs(new: &PolicyContent, old: &PolicyContent) -> bool {
    new.two_proofs_from.iter().any(|(class, money)| {
        let before = old
            .two_proofs_from
            .iter()
            .find(|(other, amount)| other == class && amount.currency() == money.currency());
        before.is_none_or(|(_, before)| money.minor_units() > before.minor_units())
    })
}
