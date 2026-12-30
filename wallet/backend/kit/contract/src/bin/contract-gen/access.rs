// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Who may call an operation and what each caller has to show, from the columns `Caller` and
//! `Approval` (`docs/conventions.md` §4.2).

use kit_contract::{Approval, Caller};

use crate::map::{EVERY, Map};
use crate::tables::{parts, terms, without_links};

/// The words for an approval that counts wherever the lighter one does not.
const OTHERWISE: &str = "in every other case";

/// One kind of caller of an operation, as the document names it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Access {
    pub(crate) caller: Caller,
    /// The modules that may call.
    pub(crate) modules: Vec<String>,
    /// Modules that may call only if the operation reads.
    pub(crate) readers: Vec<String>,
    /// The only connectors that may call; empty for no limit.
    pub(crate) connectors: Vec<String>,
    /// Words about single modules, which only the module can check.
    pub(crate) condition: Option<String>,
    /// What is demanded before the module sees the call.
    pub(crate) needs: Vec<Approval>,
    /// What the module demands, with the words that say when.
    pub(crate) heavier: Vec<(Vec<Approval>, String)>,
    /// The operations named behind `session` of: only their passes are taken.
    pub(crate) passes: Vec<String>,
}

/// One approval of a row.
#[derive(Debug)]
struct Item {
    set: Vec<Approval>,
    text: String,
    /// When it counts; empty for the one without words.
    words: String,
    /// The only caller to whom it belongs.
    only_for: Option<Caller>,
    /// The operations behind `of`.
    passes: Vec<String>,
}

fn is_staff(set: &[Approval]) -> bool {
    let words = [Approval::Permission, Approval::FourEyes, Approval::Reason];
    set.iter().any(|word| words.contains(word))
}

fn is_none(set: &[Approval]) -> bool {
    set == [Approval::None]
}

fn is_session(set: &[Approval]) -> bool {
    set == [Approval::Session]
}

/// Holds staff to their two forms: a signature of a person with a permission, or nothing but the
/// session, which only an operation of the row for every person signed in has.
fn of_staff(access: &Access, signed_in: bool) -> Result<(), String> {
    let heavier = access.heavier.iter().map(|(set, _)| set);
    let mut sets = core::iter::once(&access.needs).chain(heavier);
    let fits = if signed_in {
        is_session(&access.needs) && access.heavier.is_empty()
    } else {
        !sets.any(|set| is_session(set))
    };
    let wanted = if signed_in {
        "an operation of the row for every person signed in has the approval `session`"
    } else {
        "`session` for staff needs the row for every person signed in"
    };
    fits.then_some(()).ok_or_else(|| wanted.to_owned())
}

/// The weight of an approval: signatures, then the reason. Nothing for words that do not go
/// together.
fn weight(set: &[Approval]) -> Option<(u8, u8)> {
    use Approval as A;
    match set {
        [A::None] => Some((0, 0)),
        [A::Session] => Some((1, 0)),
        [A::Approve] => Some((2, 0)),
        [A::ApprovePlus] => Some((3, 0)),
        [A::Permission] => Some((0, 1)),
        [A::Permission, A::Reason] => Some((0, 2)),
        [A::FourEyes] => Some((1, 1)),
        [A::FourEyes, A::Reason] => Some((1, 2)),
        _ => None,
    }
}

/// Whether the first is lighter: less in one respect, and not more in the other.
fn is_lighter(one: &Item, other: &Item) -> bool {
    let both = weight(&one.set).zip(weight(&other.set));
    both.is_some_and(|(a, b)| a != b && a.0 <= b.0 && a.1 <= b.1)
}

/// Reads `` `approve` or `approve+` above a limit ``: every approval with the words behind it.
fn items(part: &str) -> Result<Vec<Item>, String> {
    let joined = part.replace("`+`", "+");
    let mut rest = joined.as_str();
    let mut found = Vec::new();
    loop {
        let term = rest.strip_prefix('`').and_then(|r| r.split_once('`'));
        let (text, behind) = term.ok_or(format!("unknown approval {part}"))?;
        let set = Approval::set(text).filter(|set| weight(set).is_some());
        found.push((
            set.ok_or(format!("unknown approval {text}"))?,
            text.to_owned(),
        ));
        match behind.strip_prefix(" or ") {
            Some(next) if next.starts_with('`') => rest = next,
            _ => {
                rest = behind.trim();
                break;
            }
        }
    }
    let (passes, rest) = passes_of(&found, rest)?;
    let named = rest.strip_prefix("for `").and_then(|r| r.strip_suffix('`'));
    let only_for = named.and_then(Caller::named);
    if !passes.is_empty() && !rest.is_empty() && only_for != Some(Caller::System) {
        return Err(format!("`of` belongs to the caller system, not {rest}"));
    }
    let only_for = only_for.or_else(|| (!passes.is_empty()).then_some(Caller::System));
    let words = if only_for.is_some() { "" } else { rest };
    let item = |(set, text)| Item {
        set,
        text,
        words: without_links(words),
        only_for,
        passes: passes.clone(),
    };
    Ok(found.into_iter().map(item).collect())
}

/// Reads `of` and the operations behind `session`; what stands after them is returned.
fn passes_of<'a>(
    found: &[(Vec<Approval>, String)],
    rest: &'a str,
) -> Result<(Vec<String>, &'a str), String> {
    let Some(mut behind) = rest.strip_prefix("of ") else {
        return Ok((Vec::new(), rest));
    };
    if !matches!(found, [(set, _)] if is_session(set)) {
        return Err("only `session` names operations with `of`".to_owned());
    }
    let mut names = Vec::new();
    while let Some((name, after)) = behind.strip_prefix('`').and_then(|r| r.split_once('`'))
        && name.contains('.')
    {
        names.push(name.to_owned());
        behind = after.trim_start_matches([',', ' ']);
    }
    if names.is_empty() {
        return Err("`of` without an operation".to_owned());
    }
    Ok((names, behind))
}

/// The parts of the column, with the names behind `of` kept together.
fn columns(approvals: &str) -> Vec<String> {
    let mut found: Vec<String> = Vec::new();
    for part in parts(approvals) {
        let name = part.strip_prefix('`').and_then(|r| r.split_once('`'));
        let goes_on = name.is_some_and(|(name, _)| name.contains('.'));
        match found.last_mut() {
            Some(last) if goes_on && last.contains(" of `") => {
                last.push_str(", ");
                last.push_str(&part);
            }
            _ => found.push(part),
        }
    }
    found
}

/// Refuses a pass of an operation that does not exist, or whose module may not call.
pub(crate) fn check_passes(
    operation: &str,
    access: &[Access],
    map: &Map,
    purposes: &[Vec<String>],
) -> Result<(), String> {
    for one in access {
        for name in &one.passes {
            let fault = |why: &str| Err(format!("{operation}: the pass of {name} {why}"));
            if !purposes.iter().flatten().any(|known| known == name) {
                return fault("names no operation");
            }
            let package = name.split_once('.').map_or("", |(package, _)| package);
            let owner = map.modules().iter().find(|m| m.package == package);
            if !owner.is_some_and(|owner| one.modules.contains(&owner.name)) {
                return fault("is of a module that may not call");
            }
        }
    }
    Ok(())
}

/// The approvals of a row that belong to one kind of caller.
fn own(caller: Caller, signed_in: bool, programs_only: bool, all: &[Item]) -> Vec<&Item> {
    let named: Vec<&Item> = all.iter().filter(|i| i.only_for == Some(caller)).collect();
    if !named.is_empty() {
        return named;
    }
    let open = all.iter().filter(|item| item.only_for.is_none());
    let confirmed = |set: &[Approval]| !is_staff(set) && weight(set) >= Some((2, 0));
    match caller {
        // A module hands on the confirmation of a person only where no person calls.
        Caller::System if programs_only => open.filter(|i| confirmed(&i.set)).collect(),
        Caller::System | Caller::Connector => Vec::new(),
        Caller::Public => open.filter(|i| is_none(&i.set)).collect(),
        Caller::Staff if signed_in => open.filter(|i| is_session(&i.set)).collect(),
        Caller::Staff => open.filter(|i| is_staff(&i.set)).collect(),
        _ => {
            let own: Vec<&Item> = open.filter(|i| !is_staff(&i.set)).collect();
            let plain = |i: &&&Item| i.words.is_empty();
            // Beside another one without words, `none` belongs to the programs.
            let several = own.iter().filter(plain).count() > 1;
            let kept = |i: &&Item| !(several && i.words.is_empty() && is_none(&i.set));
            own.into_iter().filter(kept).collect()
        }
    }
}

/// What is demanded always, and what only by content.
type Needs = (Vec<Approval>, Vec<(Vec<Approval>, String)>);

fn needs(caller: Caller, mut own: Vec<&Item>) -> Result<Needs, String> {
    let word = caller.word();
    if own.is_empty() && [Caller::System, Caller::Connector].contains(&caller) {
        return Ok((vec![Approval::None], Vec::new()));
    }
    if own.iter().filter(|item| item.words.is_empty()).count() > 1 {
        return Err(format!("two approvals without words for the caller {word}"));
    }
    own.sort_by_key(|item| weight(&item.set));
    let mut all = own.into_iter();
    let first = all.next();
    let first = first.ok_or(format!("no approval for the caller {word}"))?;
    let heavier: Vec<&Item> = all.collect();
    if !heavier.iter().all(|item| is_lighter(first, item)) {
        return Err(format!("no approval is the lightest for the caller {word}"));
    }
    if heavier.is_empty() && !first.words.is_empty() {
        let text = &first.text;
        return Err(format!(
            "{text} has words, but the caller {word} has no other"
        ));
    }
    let when = |item: &Item| match item.words.as_str() {
        "" => OTHERWISE.to_owned(),
        words => words.to_owned(),
    };
    let heavier = heavier.iter().map(|item| (item.set.clone(), when(item)));
    Ok((first.set.clone(), heavier.collect()))
}

/// What stands in the brackets behind `system`: modules, parts, or every one of them.
fn listed(module: &str, note: &str, map: &Map) -> Result<(Vec<String>, Vec<String>), String> {
    if ["every module", "every part"].contains(&note) {
        let all = map.modules().iter().map(|m| m.name.clone());
        return Ok((all.collect(), Vec::new()));
    }
    if note == EVERY {
        // The watch stands outside the cell and changes nothing in it (SAF-061).
        let inside = map.modules().iter().filter(|m| m.name != "watch");
        return Ok((inside.map(|m| m.name.clone()).collect(), Vec::new()));
    }
    let callers = map.callers(module);
    let (mut modules, mut conditions) = (Vec::new(), Vec::new());
    for part in parts(note) {
        let term = part.strip_prefix('`').and_then(|rest| rest.split_once('`'));
        let (name, words) = term.ok_or(format!(
            "\"{part}\" is no module: brackets behind `system` hold names of modules or parts"
        ))?;
        let known = |name: &str| {
            let called = callers.iter().any(|c| c.module == name);
            called || name == module || map.reads_of(name, module)
        };
        if map.module(name).is_some() {
            if !known(name) {
                return Err(format!("the module map does not let {name} call {module}"));
            }
            modules.push(name.to_owned());
        } else {
            let of_part = map.of_part(name).into_iter();
            let own: Vec<String> = of_part.filter(|name| known(name)).collect();
            if own.is_empty() {
                return Err(format!("{name} is no module, and no part with a caller"));
            }
            modules.extend(own);
        }
        if !words.trim().is_empty() {
            conditions.push(without_links(&part));
        }
    }
    modules.sort();
    modules.dedup();
    Ok((modules, conditions))
}

fn programs(module: &str, caller: Caller, note: &str, map: &Map) -> Result<Access, String> {
    let mut access = Access {
        caller,
        modules: Vec::new(),
        readers: Vec::new(),
        connectors: Vec::new(),
        condition: None,
        needs: Vec::new(),
        heavier: Vec::new(),
        passes: Vec::new(),
    };
    match caller {
        Caller::System if note.is_empty() => {
            let callers = map.callers(module);
            let own = callers.iter().filter(|c| !c.with_pass);
            for one in own {
                let list = if one.reads {
                    &mut access.readers
                } else {
                    &mut access.modules
                };
                list.push(one.module.clone());
            }
            access.modules.push(module.to_owned());
        }
        Caller::System => {
            let (modules, conditions) = listed(module, note, map)?;
            access.modules = modules;
            let words = conditions.join("; ");
            access.condition = Some(words).filter(|words| !words.is_empty());
        }
        Caller::Connector => access.connectors = terms(note),
        _ => {}
    }
    let limits = [Caller::System, Caller::Connector].contains(&caller);
    if !note.is_empty() && (!limits || caller == Caller::Connector && terms(note).is_empty()) {
        return Err(format!("\"{note}\" behind the caller {}", caller.word()));
    }
    Ok(access)
}

/// Reads both columns. Refuses whatever the vocabulary does not hold, two approvals of one kind
/// of caller without words, and an approval that belongs to no caller. `signed_in` says that the
/// row for every person signed in names the operations: then, and only then, staff need nothing
/// but their session.
pub(crate) fn read(
    module: &str,
    callers: &str,
    approvals: &str,
    signed_in: bool,
    map: &Map,
) -> Result<Vec<Access>, String> {
    let all: Vec<Vec<Item>> = columns(approvals)
        .iter()
        .map(|part| items(part))
        .collect::<Result<_, _>>()?;
    let all: Vec<Item> = all.into_iter().flatten().collect();
    let mut found = Vec::new();
    for part in parts(callers) {
        let word = terms(&part).into_iter().next();
        let caller = word.and_then(|word| Caller::named(&word));
        let caller = caller.ok_or(format!("unknown caller {part}"))?;
        let note = part.split_once('(').map_or("", |(_, rest)| rest);
        let note = note.strip_suffix(')').unwrap_or(note);
        found.push(programs(module, caller, note, map)?);
    }
    let is_program = |c: Caller| [Caller::System, Caller::Connector].contains(&c);
    let programs_only = found.iter().all(|a| is_program(a.caller));
    let for_programs = found
        .iter()
        .any(|a| is_program(a.caller) || a.caller == Caller::Public);
    if signed_in && !found.iter().any(|a| a.caller == Caller::Staff) {
        return Err("the row for every person signed in names what staff do not call".to_owned());
    }
    let mut used: Vec<&str> = Vec::new();
    for access in &mut found {
        let own = own(access.caller, signed_in, programs_only, &all);
        used.extend(own.iter().map(|item| item.text.as_str()));
        let named = own.iter().flat_map(|item| item.passes.clone());
        access.passes = named.collect();
        (access.needs, access.heavier) = needs(access.caller, own)?;
        if access.caller == Caller::Staff {
            of_staff(access, signed_in)?;
        }
    }
    let is_used =
        |item: &&Item| used.contains(&item.text.as_str()) || is_none(&item.set) && for_programs;
    match all.iter().find(|item| !is_used(item)) {
        Some(item) => Err(format!("{} belongs to no caller of the row", item.text)),
        None => Ok(found),
    }
}

#[cfg(test)]
#[path = "access_tests.rs"]
mod tests;
