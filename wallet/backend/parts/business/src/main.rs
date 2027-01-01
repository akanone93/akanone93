// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The program `business`: the origin of the portal for companies and merchants, with the sign-in of
//! customers. It shares no origin, session or key with the portal of the staff.

use std::process::ExitCode;

use kit_contract::Channel;
use kit_edge::browser::{Browser, Kind};
use kit_request::{EdgePart, ListOwner};
use kit_sandbox::Rules;
use kit_wire::run::{Program, StartFault, main as run};

struct Business(Browser);

impl Program for Business {
    fn configure() -> Result<Self, StartFault> {
        Browser::configure(Kind {
            edge: EdgePart::Business,
            channel: Channel::Business,
            owner: ListOwner::Identity,
        })
        .map(Self)
    }

    fn rules(&self) -> Rules {
        self.0.rules()
    }

    async fn serve(self) -> Result<(), StartFault> {
        self.0.serve().await
    }
}

fn main() -> ExitCode {
    run::<Business>()
}
