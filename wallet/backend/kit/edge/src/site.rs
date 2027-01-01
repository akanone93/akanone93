// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! One origin for browsers: its pages, and the calls that they make (`SCR-070`, `SCR-071`).
//!
//! A call counts only if it comes from a page of this origin and carries a pass that the key of
//! the browser has signed. No cookie is read or set: what a browser adds by itself gives nothing.

use std::sync::Arc;

use hyper::{HeaderMap, Method};
use kit_contract::{Access, Caller, Channel, Operation};
use kit_errors::{Class, GeneralError};
use kit_request::{Asker, Checker, Floods, Followed, Received, Reply as Done, Setup};
use kit_wire::public::{Arrived, Handler, Reply};

use crate::onward::{Handed, Onward, refused};
use crate::pages::Pages;

/// The headers that go on, as the part that acts reads them.
const PASSED: [&str; 5] = [
    "wallet-pass",
    "wallet-key",
    "wallet-approval",
    "wallet-signatures",
    "wallet-reason",
];

/// An origin.
pub struct Site {
    /// Scheme and host, as a browser writes them: `https://portal.bank.test`.
    pub origin: String,
    /// Its pages.
    pub pages: Pages,
    /// How its persons come: `Ops` or `Business`.
    pub channel: Channel,
    /// What it can hand on.
    pub operations: Vec<&'static Operation>,
    /// What checks passes.
    pub setup: Setup,
    /// What has ended.
    pub copy: Arc<Followed>,
    /// The way to the parts.
    pub onward: Onward,
    /// The limits.
    pub floods: Floods,
    /// The largest call.
    pub most: usize,
}

fn header<'a>(headers: &'a HeaderMap, name: &str) -> Option<&'a str> {
    let mut all = headers.get_all(name).iter();
    let one = all.next()?;
    // Two values of one header are none: nobody can say which one counts.
    all.next().is_none().then(|| one.to_str().ok()).flatten()
}

fn told(done: Done) -> Reply {
    Reply {
        status: done.class.map_or(200, Class::http),
        headers: vec![("content-type".to_owned(), "application/json".to_owned())],
        body: done.body,
    }
}

impl Site {
    /// The operation of a path such as `/wallet.v1.StaffService/GetPerson`.
    fn operation(&self, path: &str) -> Option<&'static Operation> {
        let (service, name) = path.strip_prefix('/')?.split_once('/')?;
        let mut all = kit_declared::SERVICES.iter();
        let service = all.find(|known| known.name == service)?;
        let operation = service.operations.iter().find(|known| known.name == name)?;
        let mut own = self.operations.iter();
        own.any(|known| known.full_name == operation.full_name)
            .then_some(operation)
    }

    /// A page of this origin has made the call, and the browser says so itself.
    fn own(&self, headers: &HeaderMap) -> bool {
        let same = header(headers, "origin") == Some(self.origin.as_str());
        let host = self.origin.strip_prefix("https://");
        let told = headers.get("sec-fetch-site").is_none()
            || header(headers, "sec-fetch-site") == Some("same-origin");
        same && told && host.is_some() && header(headers, "host") == host
    }

    /// The role of the person, whose pass is checked here as the part that acts checks it
    /// again. Without a pass only what everybody may ask goes on.
    fn person(
        &self,
        operation: &'static Operation,
        arrived: &Arrived,
    ) -> Result<Option<(Caller, String)>, GeneralError> {
        let missing = GeneralError::NotAuthenticated;
        if !arrived.headers.contains_key("wallet-pass") {
            let open = |access: &Access| access.caller == Caller::Public;
            let open = operation.access.iter().any(open);
            return if open { Ok(None) } else { Err(missing) };
        }
        let pass = header(&arrived.headers, "wallet-pass").ok_or(missing)?;
        let keys = self.copy.token_keys().ok_or(missing)?;
        let checker = Checker {
            setup: &self.setup,
            keys: &keys,
            registers: self.copy.as_ref(),
        };
        let received = Received {
            pass: pass.as_bytes(),
            operation,
            content: &arrived.body,
            edge: Some(self.channel),
            assertion: None,
        };
        let passed = checker.check(&received, arrived.at)?;
        let person = passed.session().map(|session| session.to_string());
        Ok(Some((passed.role(), person.unwrap_or_default())))
    }

    async fn called(&self, arrived: &Arrived) -> Result<Done, GeneralError> {
        let operation = self
            .operation(&arrived.path)
            .ok_or(GeneralError::NotFound)?;
        let json = header(&arrived.headers, "content-type") == Some("application/json");
        if !json || arrived.query.is_some() {
            return Err(GeneralError::InvalidRequest { field: "request" });
        }
        if !self.own(&arrived.headers) {
            return Err(GeneralError::NotAllowed);
        }
        let person = self.person(operation, arrived)?;
        let session = person.as_ref().map(|(_, session)| session.as_str());
        let session = session.filter(|session| !session.is_empty());
        let asker = Asker {
            address: &arrived.from.to_string(),
            device: session,
            person: session,
            institution: "cell",
        };
        self.floods.admit(&asker, arrived.at)?;
        let given = PASSED.iter();
        let headers: Vec<(&str, &str)> = given
            .filter(|name| arrived.headers.contains_key(**name))
            .map(|name| {
                let value = header(&arrived.headers, name);
                let field = "request";
                let value = value.ok_or(GeneralError::InvalidRequest { field })?;
                Ok((*name, value))
            })
            .collect::<Result<_, GeneralError>>()?;
        let handed = Handed {
            operation,
            role: person.as_ref().map(|(role, _)| *role),
            headers: &headers,
            content: &arrived.body,
            from: Some(arrived.from),
        };
        Ok(self.onward.act(handed).await)
    }
}

impl Handler for Site {
    fn most(&self, method: &Method, path: &str) -> Option<usize> {
        if method == Method::GET {
            return Some(0);
        }
        (method == Method::POST && self.operation(path).is_some()).then_some(self.most)
    }

    async fn answer(&self, arrived: Arrived) -> Reply {
        if arrived.method == Method::GET {
            return self.pages.get(&arrived.path);
        }
        told(self.called(&arrived).await.unwrap_or_else(refused))
    }
}
