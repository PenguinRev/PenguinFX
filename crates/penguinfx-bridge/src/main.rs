use std::fs::File;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream, ToSocketAddrs};
use std::process::Command;
use std::sync::mpsc::Sender;
use std::sync::Mutex;
use std::thread;
use std::time::Duration;

mod actions;
mod catalog;
mod cmd;
mod compat;
mod config;
mod events;
mod http;
mod inject;
mod milky;
mod mojo;
mod session;
mod state;
mod util;
mod webnotice;
mod ws;

pub(crate) use actions::*;
pub(crate) use catalog::*;
pub(crate) use http::*;
pub(crate) use state::*;
pub(crate) use util::*;

fn main() {
    // Configuration first: `config.toml` with the environment as an explicit
    // override layer. A rejected configuration is fatal before any socket is
    // opened, so a half-valid multi-instance setup never starts.
    let runtime = match config::load() {
        Ok(rt) => rt,
        Err(e) => {
            eprintln!("[bridge] configuration rejected: {e}");
            std::process::exit(2);
        }
    };
    let addr = runtime.addr.clone();
    config::install(runtime);

    // Strict mode: the compatibility manifest has to pass before the bridge
    // opens a socket, so a deployment can pin itself to a known-good QQ build.
    if config::require_manifest_pass() {
        let verdict = compat::gate();
        if !verdict.allow {
            eprintln!("[bridge] {}", verdict.reason);
            std::process::exit(3);
        }
        println!("[bridge] {}", verdict.reason);
    }

    let listener = match TcpListener::bind(&addr) {
        Ok(l) => l,
        Err(e) => {
            eprintln!("bind {} failed: {}", addr, e);
            std::process::exit(1);
        }
    };
    cmd::mark_start();
    pins_load();
    events::init();
    println!("[bridge] listening http://{}", addr);
    match inject::payload_pair() {
        Some((addon, lib)) => {
            println!("[bridge] payload addon {}", addon.display());
            println!("[bridge] payload library {}", lib.display());
        }
        None => println!("[bridge] payload pair not found for this platform"),
    }

    session::bootstrap_async();

    for conn in listener.incoming() {
        if let Ok(s) = conn {
            thread::spawn(move || handle(s));
        }
    }
}

// Keep the SSE sender type referenced so the module boundary stays obvious.
#[allow(dead_code)]
fn _assert_sender(_: Sender<String>) {}
