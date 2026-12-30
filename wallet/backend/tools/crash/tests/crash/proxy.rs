// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Between the program and its database. It cuts the connection when the database is lost, and,
//! for a flow that does not register its boundaries itself, takes every commit as two: before
//! it reaches the server, and after the server has done it, before the program hears of it.

use std::io::{Read, Write};
use std::net::{Shutdown, TcpListener, TcpStream};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering::SeqCst};

use crate::judge::{Judge, Service};

/// Asks the server for no encryption; the answer is one byte and no message.
const ENCRYPTION: [u8; 8] = [0, 0, 0, 8, 4, 210, 22, 47];

/// Listens for the program and carries its connections to the server on `upstream`.
pub(crate) fn listen(judge: Arc<Judge>, upstream: u16, commits: bool) -> u16 {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    std::thread::spawn(move || {
        for client in listener.incoming() {
            let client = client.unwrap();
            if judge.run().lost == Some(Service::Database) {
                continue;
            }
            let server = TcpStream::connect(("127.0.0.1", upstream)).unwrap();
            client.set_nodelay(true).unwrap();
            server.set_nodelay(true).unwrap();
            judge.run().connections.push(client.try_clone().unwrap());
            let pending = Arc::new(AtomicBool::new(false));
            let down = (server.try_clone().unwrap(), client.try_clone().unwrap());
            let (up_judge, up_pending) = (judge.clone(), pending.clone());
            std::thread::spawn(move || up(client, server, &up_judge, &up_pending, commits));
            let judge = judge.clone();
            std::thread::spawn(move || answers(down.0, down.1, &judge, &pending));
        }
    });
    port
}

fn cut(one: &TcpStream, other: &TcpStream) {
    // Either may be closed already.
    let _ = one.shutdown(Shutdown::Both);
    let _ = other.shutdown(Shutdown::Both);
}

/// One message with its head of `tag` bytes before the length.
fn message(from: &mut TcpStream, tag: usize) -> Option<Vec<u8>> {
    let mut all = vec![0; tag + 4];
    from.read_exact(&mut all).ok()?;
    let length = u32::from_be_bytes(all[tag..].try_into().unwrap());
    all.resize(tag + usize::try_from(length).unwrap(), 0);
    from.read_exact(&mut all[tag + 4..]).ok()?;
    Some(all)
}

/// Whether the boundary is passed and the database still there.
fn passed(judge: &Judge, name: &str) -> bool {
    let mut run = judge.run();
    run.arrive(name) && run.lost != Some(Service::Database)
}

fn up(
    mut client: TcpStream,
    mut server: TcpStream,
    judge: &Judge,
    pending: &AtomicBool,
    commits: bool,
) {
    let mut started = false;
    while let Some(sent) = message(&mut client, usize::from(started)) {
        if !started && sent == ENCRYPTION {
            if client.write_all(b"N").is_err() {
                break;
            }
            continue;
        }
        let commit = started && sent.first() == Some(&b'Q') && sent.ends_with(b"COMMIT\0");
        started = true;
        if commit && commits {
            if !passed(judge, "statement before commit") {
                break;
            }
            pending.store(true, SeqCst);
        }
        if server.write_all(&sent).is_err() {
            break;
        }
    }
    // The server ends the transaction of a program that is gone.
    cut(&client, &server);
}

fn answers(mut server: TcpStream, mut client: TcpStream, judge: &Judge, pending: &AtomicBool) {
    while let Some(answer) = message(&mut server, 1) {
        // `Z`: the server has done what was asked.
        let done = answer.first() == Some(&b'Z') && pending.swap(false, SeqCst);
        if done && !passed(judge, "statement after commit") {
            break;
        }
        if client.write_all(&answer).is_err() {
            break;
        }
    }
    cut(&client, &server);
}
