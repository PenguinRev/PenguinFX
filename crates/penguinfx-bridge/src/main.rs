use std::env;
use std::fs::File;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream, ToSocketAddrs};
use std::process::{Command, Stdio};
use std::sync::mpsc::Sender;
use std::sync::{mpsc, Mutex};
use std::thread;
use std::time::Duration;

mod actions;
mod catalog;
mod cmd;
mod events;
mod http;
mod inject;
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
    let addr = env::var("BRIDGE_ADDR").unwrap_or_else(|_| "127.0.0.1:8080".to_string());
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
