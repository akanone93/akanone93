// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The program `portal`: the only origin of the operations portal, for staff. It gives the pages of
//! the release and hands signed calls on; the parts that act decide.

use std::process::ExitCode;

use kit_contract::Channel;
use kit_edge::browser::{Browser, Kind};
use kit_request::{EdgePart, ListOwner};
use kit_sandbox::Rules;
use kit_wire::run::{Program, StartFault, main as run};

struct Portal(Browser);

impl Program for Portal {
    fn configure() -> Result<Self, StartFault> {
        Browser::configure(Kind {
            edge: EdgePart::Portal,
            channel: Channel::Ops,
            owner: ListOwner::Staff,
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
    run::<Portal>()
}
