// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! What happens at each boundary of one run: the program goes on, is killed, or loses a
//! service. The judge lives in the test, so that its memory and that of the doubles survive.

use std::io::{BufRead, BufReader, Write};
use std::net::{Shutdown, TcpListener, TcpStream};
use std::panic::Location;
use std::process::Child;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use kit_flow::{Boundary, Watch};

use crate::sample::doubles::Memory;

/// The variable that carries the orders of the child.
pub(crate) const ORDERS: &str = "CRASH_CHILD";

/// What can be lost in place of a stop (`VER-053`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Service {
    Database,
    Guard,
    Connector,
    Keys,
    Pin,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Action {
    Kill,
    Lose(Service),
}

/// What is done at the `at`th boundary of one start of the program, from 1.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Stop {
    pub(crate) at: usize,
    pub(crate) action: Action,
}

/// One run: all starts of the program on one world.
#[derive(Default)]
pub(crate) struct Run {
    plan: Option<Stop>,
    /// The boundaries of the present start, in the order of arrival.
    pub(crate) trace: Vec<String>,
    /// Whether the plan of the present start was carried out.
    pub(crate) struck: bool,
    pub(crate) child: Option<Child>,
    pub(crate) lost: Option<Service>,
    /// The connections through the proxy, to be cut when the database is lost.
    pub(crate) connections: Vec<TcpStream>,
    pub(crate) memory: Memory,
    /// What the program has told the test to hand to its next start.
    pub(crate) said: Option<String>,
}

pub(crate) struct Judge {
    run: Mutex<Run>,
    pub(crate) control_port: u16,
}

impl Run {
    /// Takes the plan of the next start of the program.
    pub(crate) fn start(&mut self, plan: Option<Stop>) {
        (self.plan, self.lost, self.struck) = (plan, None, false);
        self.trace.clear();
        self.connections.clear();
    }

    /// The program is at a boundary. False if it was killed there.
    pub(crate) fn arrive(&mut self, name: &str) -> bool {
        self.trace.push(name.to_owned());
        let Some(stop) = self.plan.filter(|stop| stop.at == self.trace.len()) else {
            return true;
        };
        self.struck = true;
        match stop.action {
            Action::Kill => {
                self.child.as_mut().unwrap().kill().unwrap();
                false
            }
            Action::Lose(service) => {
                self.lost = Some(service);
                if service == Service::Database {
                    for connection in self.connections.drain(..) {
                        // It may be closed already.
                        let _ = connection.shutdown(Shutdown::Both);
                    }
                }
                true
            }
        }
    }

    /// The answer to one message of the program; nothing for a program that was killed.
    fn answer(&mut self, message: &str) -> Option<String> {
        let (kind, rest) = message.split_once(' ').unwrap_or((message, ""));
        match kind {
            "hit" => self.arrive(rest).then(|| "go".to_owned()),
            "do" => Some(self.memory.serve(self.lost, rest)),
            "said" => {
                self.said = Some(rest.to_owned());
                Some("go".to_owned())
            }
            // The program saw the loss; the service is back before it tries again.
            "failed" => {
                self.lost = None;
                Some("go".to_owned())
            }
            _ => panic!("unknown message {message}"),
        }
    }
}

impl Judge {
    /// A judge that listens for the programs of its runs, one after the other.
    pub(crate) fn listen() -> Arc<Self> {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let judge = Arc::new(Self {
            run: Mutex::default(),
            control_port: listener.local_addr().unwrap().port(),
        });
        let served = judge.clone();
        std::thread::spawn(move || {
            for stream in listener.incoming() {
                let (judge, stream) = (served.clone(), stream.unwrap());
                std::thread::spawn(move || judge.serve(stream));
            }
        });
        judge
    }

    fn serve(&self, stream: TcpStream) {
        stream.set_nodelay(true).unwrap();
        let mut writer = stream.try_clone().unwrap();
        for message in BufReader::new(stream).lines() {
            let Ok(message) = message else { return };
            let Some(answer) = self.run().answer(&message) else {
                return;
            };
            // One write for each line: small writes wait for each other on a TCP connection.
            if writer.write_all(format!("{answer}\n").as_bytes()).is_err() {
                return;
            }
        }
    }

    pub(crate) fn run(&self) -> MutexGuard<'_, Run> {
        self.run.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

/// The line of the program to its judge.
pub(crate) struct Line(Mutex<BufReader<TcpStream>>);

impl Line {
    pub(crate) fn to(port: &str) -> Arc<Self> {
        let stream = TcpStream::connect(("127.0.0.1", port.parse::<u16>().unwrap())).unwrap();
        stream.set_nodelay(true).unwrap();
        Arc::new(Self(Mutex::new(BufReader::new(stream))))
    }

    /// Sends a message and waits for the answer. A program that is to be killed waits here.
    pub(crate) fn ask(&self, message: &str) -> String {
        let mut line = self.0.lock().unwrap();
        line.get_mut()
            .write_all(format!("{message}\n").as_bytes())
            .unwrap();
        let mut answer = String::new();
        if line.read_line(&mut answer).unwrap() == 0 {
            loop {
                std::thread::park();
            }
        }
        answer.trim_end().to_owned()
    }
}

impl Watch for Line {
    fn reached(&self, boundary: Boundary, place: &'static Location<'static>) {
        let line = place.line();
        self.ask(&format!(
            "hit {} {} {:?} line {line}",
            boundary.flow, boundary.step, boundary.moment
        ));
    }
}
