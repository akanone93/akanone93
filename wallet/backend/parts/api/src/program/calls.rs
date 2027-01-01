// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! One sealed call from its arrival to its sealed answer.

use std::net::IpAddr;
use std::sync::Arc;

use api::{ASSERTION_HEADER, Api, Arrival, Forward, PublishedKeys, Request as Forwarded, Shared};
use hyper::Method;
use kit_edge::onward::{Handed, Onward, refused};
use kit_errors::GeneralError;
use kit_request::{Asker, Floods, Reply as Done};
use kit_wire::public::{Arrived, Handler, Reply};

/// The longest path that is hashed for the assertion.
const LONGEST_PATH: usize = 256;

/// By which entrance a call comes.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Entrance {
    /// The line of the gateway, which has shown its certificate.
    Gateway,
    /// The second address, open to everybody.
    Second,
}

/// What both entrances share.
pub(crate) struct Calls<K, S> {
    pub(crate) api: Api<K, S>,
    pub(crate) onward: Onward,
    pub(crate) floods: Floods,
    /// The largest call.
    pub(crate) most: usize,
}

/// One entrance.
pub(crate) struct Door<K, S> {
    pub(crate) calls: Arc<Calls<K, S>>,
    pub(crate) entrance: Entrance,
}

impl<K: PublishedKeys, S: Shared> Calls<K, S> {
    /// Hands the call to the part that acts, unchanged. Behind the gateway the address is that of
    /// the gateway and says nothing of a customer.
    async fn act(&self, forward: &Forward, from: Option<IpAddr>) -> Done {
        let Ok(pass) = core::str::from_utf8(&forward.inner.pass) else {
            return refused(GeneralError::NotAuthenticated);
        };
        let headers = [
            ("wallet-pass", pass),
            ("wallet-key", &forward.inner.key),
            ("wallet-approval", &forward.inner.approval),
        ];
        let handed = Handed {
            operation: forward.operation,
            role: forward.role,
            headers: &headers,
            content: &forward.inner.content,
            from,
        };
        self.onward.act(handed).await
    }

    /// Counts the call for its phone and the cell. The listener has counted the address of the
    /// second entrance; that of the gateway is the same for everybody and is not counted.
    fn admitted(&self, forward: &Forward, arrived: &Arrived) -> Result<(), GeneralError> {
        let from = arrived.from.to_string();
        let phone = forward.phone.as_deref().or(forward.device.as_deref());
        let phone = phone.unwrap_or(&from);
        let asker = Asker {
            address: phone,
            device: Some(phone),
            person: forward.signed_in.then_some(phone),
            institution: "cell",
        };
        self.floods.admit(&asker, arrived.at)
    }

    async fn sealed(&self, arrived: &Arrived, entrance: Entrance) -> Vec<u8> {
        let path = match &arrived.query {
            None => arrived.path.clone(),
            Some(query) => format!("{}?{query}", arrived.path),
        };
        let request = Forwarded {
            method: arrived.method.as_str(),
            path: &path,
            body: &arrived.body,
        };
        let assertion = arrived.headers.get(ASSERTION_HEADER);
        let assertion = assertion.and_then(|value| value.to_str().ok());
        let arrival = match entrance {
            Entrance::Second => Arrival::Second {
                body: &arrived.body,
            },
            Entrance::Gateway => Arrival::Gateway {
                assertion: assertion.unwrap_or_default(),
                request,
            },
        };
        let mut forward = match self.api.decide(arrival, arrived.at).await {
            Ok(forward) => forward,
            Err(refused) => return refused.body,
        };
        let Some(key) = forward.answer.take() else {
            return Vec::new();
        };
        let customer = (entrance == Entrance::Second).then_some(arrived.from);
        let done = match self.admitted(&forward, arrived) {
            Ok(()) => self.act(&forward, customer).await,
            Err(error) => refused(error),
        };
        self.api.answer(key, &done)
    }
}

impl<K, S> Handler for Door<K, S>
where
    K: PublishedKeys + 'static,
    S: Shared + 'static,
{
    /// A sealed call says nothing of itself, so the path is not looked at.
    fn most(&self, method: &Method, path: &str) -> Option<usize> {
        (method == Method::POST && path.len() <= LONGEST_PATH).then_some(self.calls.most)
    }

    async fn answer(&self, arrived: Arrived) -> Reply {
        let body = self.calls.sealed(&arrived, self.entrance).await;
        Reply {
            status: 200,
            headers: vec![(
                "content-type".to_owned(),
                "application/octet-stream".to_owned(),
            )],
            body,
        }
    }
}

#[cfg(test)]
mod through;
