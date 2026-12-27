use std::env;
use std::fs::File;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream, ToSocketAddrs};
use std::os::unix::net::UnixStream;
use std::process::{Command, Stdio};
use std::sync::{mpsc, Mutex};
use std::thread;
use std::time::Duration;

mod actions;
mod catalog;
mod http;
mod mojo;
mod state;
mod util;
mod webnotice;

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
    pins_load();
    println!("[bridge] listening http://{}", addr);
    println!("[bridge] payload socket {}", payload_sock());
    for conn in listener.incoming() {
        if let Ok(s) = conn {
            thread::spawn(move || handle(s));
        }
    }
}
