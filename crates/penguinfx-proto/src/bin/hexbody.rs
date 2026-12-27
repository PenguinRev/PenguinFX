use penguinfx_proto::{encode_private_text, SendParams};
use std::env;

fn main() {
    let a: Vec<String> = env::args().collect();
    if a.len() < 3 {
        eprintln!("usage: hexbody <uin> <text> [client_seq] [random] [msg_flag]");
        std::process::exit(2);
    }
    let p = SendParams {
        uin: a[1].parse().unwrap(),
        text: a[2].clone(),
        client_seq: a.get(3).and_then(|v| v.parse().ok()).unwrap_or(1),
        random: a.get(4).and_then(|v| v.parse().ok()).unwrap_or(0x1234),
        msg_flag: a.get(5).and_then(|v| v.parse().ok()).unwrap_or(1735000000),
    };
    let b = encode_private_text(&p);
    let hex: String = b.iter().map(|x| format!("{x:02x}")).collect();
    println!("{hex}");
}
