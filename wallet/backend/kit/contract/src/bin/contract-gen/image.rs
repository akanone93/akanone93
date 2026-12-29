// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Reads the interfaces from the image that `buf build` writes: every operation with its
//! declaration, messages, codes and events.

use kit_contract::{Assurance, Effect, Value};

use crate::fields::{Codes, Message, Source, codes, list, messages, text, without_personal};

/// Whether a person must have confirmed or signed, as the `.proto` file declares it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Signed {
    /// Nobody.
    None,
    /// One approval, always.
    Required,
    /// A lighter one always, a heavier one by content.
    ByContent,
}

#[derive(Debug)]
pub(crate) struct Method {
    pub(crate) name: String,
    pub(crate) about: String,
    /// Permissions of staff and rights of other persons; one of them opens the operation.
    pub(crate) permissions: Vec<String>,
    /// Permissions and rights that only widen the answer.
    pub(crate) widens: Vec<String>,
    pub(crate) feature: String,
    pub(crate) assurance: Assurance,
    pub(crate) approval: Signed,
    pub(crate) effect: Effect,
    pub(crate) steps: Vec<String>,
    pub(crate) acts: Vec<String>,
    /// The field of the request with the confirmation that a module hands on; empty for none.
    pub(crate) confirmation: String,
}

/// The interface of one module.
#[derive(Debug)]
pub(crate) struct Interface {
    pub(crate) module: String,
    pub(crate) service: String,
    pub(crate) about: String,
    pub(crate) methods: Vec<Method>,
    pub(crate) codes: Vec<Codes>,
    pub(crate) messages: Vec<Message>,
    pub(crate) events: Vec<Message>,
}

fn method(source: &Source, place: usize, value: &Value) -> Result<Method, String> {
    let name = text(value, "name");
    let fault = |what: &str| source.fault(source.service, name, what);
    for (member, end) in [("inputType", "Request"), ("outputType", "Response")] {
        if text(value, member) != format!(".wallet.v1.{}{name}{end}", source.service) {
            return Err(fault(&format!(
                "needs the message {}{name}{end}",
                source.service
            )));
        }
    }
    let options = value
        .get("options")
        .and_then(|o| o.get("[wallet.v1.declaration]"));
    let declaration = options.ok_or(fault("no declaration"))?;
    let words = |member: &str| -> Vec<String> {
        let words = list(declaration, member).iter().filter_map(Value::as_str);
        words.map(str::to_owned).collect()
    };
    let widens = words("widens");
    if widens.iter().any(String::is_empty) {
        return Err(fault("leave widens out where nothing widens"));
    }
    let feature = declaration.get("feature").and_then(Value::as_str);
    let permissions = words("permission");
    if permissions.iter().any(String::is_empty) {
        return Err(fault("leave permission out where none is needed"));
    }
    Ok(Method {
        name: name.to_owned(),
        about: source.about(&[6, 0, 2, place])?,
        permissions,
        widens,
        feature: feature
            .ok_or(fault("the declaration lacks feature"))?
            .to_owned(),
        assurance: match text(declaration, "assurance") {
            "ASSURANCE_LEVEL_AL0" => Assurance::Al0,
            "ASSURANCE_LEVEL_AL1" => Assurance::Al1,
            "ASSURANCE_LEVEL_AL2" => Assurance::Al2,
            "ASSURANCE_LEVEL_AL3" => Assurance::Al3,
            _ => return Err(fault("the declaration lacks assurance")),
        },
        approval: match text(declaration, "approval") {
            "APPROVAL_REQUIREMENT_NONE" => Signed::None,
            "APPROVAL_REQUIREMENT_REQUIRED" => Signed::Required,
            "APPROVAL_REQUIREMENT_BY_CONTENT" => Signed::ByContent,
            _ => return Err(fault("the declaration lacks approval")),
        },
        effect: match text(declaration, "effect") {
            "EFFECT_READS" => Effect::Reads,
            "EFFECT_WRITES" => Effect::Writes,
            "EFFECT_ACTS" => Effect::Acts,
            _ => return Err(fault("the declaration lacks effect")),
        },
        steps: words("steps"),
        acts: words("act"),
        confirmation: text(declaration, "confirmation").to_owned(),
    })
}

fn full_names(file: &Value) -> Vec<String> {
    let all = list(file, "messageType")
        .iter()
        .chain(list(file, "enumType"));
    all.map(|kind| format!(".wallet.v1.{}", text(kind, "name")))
        .collect()
}

fn interface(files: &[Value], file: &Value, module: &str) -> Result<Interface, String> {
    let name = text(file, "name");
    let [service] = list(file, "service") else {
        return Err(format!("{name}: needs exactly one service"));
    };
    let source = Source {
        file,
        name,
        service: text(service, "name"),
    };
    let known = full_names(file);
    let events_name = name.replace(".proto", "_events.proto");
    let events = files.iter().find(|f| text(f, "name") == events_name);
    let events = events.map_or(Ok(Vec::new()), |file| {
        if !list(file, "enumType").is_empty() || !list(file, "service").is_empty() {
            return Err(format!("{events_name}: holds events only"));
        }
        let source = Source {
            file,
            name: &events_name,
            service: source.service,
        };
        messages(&source, &known)
    })?;
    let own = messages(&source, &known)?;
    without_personal(&own, &events)?;
    let enums = list(file, "enumType").iter().enumerate();
    let methods = list(service, "method").iter().enumerate();
    Ok(Interface {
        module: module.to_owned(),
        service: source.service.to_owned(),
        about: source.about(&[6, 0])?,
        methods: methods
            .map(|(n, m)| method(&source, n, m))
            .collect::<Result<_, _>>()?,
        codes: enums
            .map(|(n, e)| codes(&source, n, e))
            .collect::<Result<_, _>>()?,
        messages: own,
        events,
    })
}

/// Reads every interface of the image: each file `wallet/v1/<module>.proto` with a service.
pub(crate) fn read(image: &str) -> Result<Vec<Interface>, String> {
    let image: Value = serde_json::from_str(image).map_err(|e| format!("image: {e}"))?;
    let files = list(&image, "file");
    let mut found = Vec::new();
    for file in files {
        let name = text(file, "name").strip_prefix("wallet/v1/");
        let Some(name) = name.and_then(|n| n.strip_suffix(".proto")) else {
            continue;
        };
        if !list(file, "service").is_empty() {
            found.push(interface(files, file, &name.replace('_', "-"))?);
        }
    }
    if found.is_empty() {
        return Err("image: no interface".to_owned());
    }
    Ok(found)
}
