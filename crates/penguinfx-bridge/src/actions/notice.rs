//! qun.qq.com announcement CGI bridge.

use crate::*;
use serde_json::Value;

pub(crate) fn notice_session(pid: u32) -> Option<(u64, String, u32, String)> {
    let mut m = mojo::Mojo::connect(pid, "control").ok()?;
    let uin = m.wait_login()?;
    if uin == 0 {
        return None;
    }
    let env = oidb_env(
        pid,
        "OidbSvcTrpcTcp.0x102a_1",
        &penguinfx_proto::encode_client_key_request(),
    )?;
    if env.error_code != 0 {
        return None;
    }
    let (client_key, key_index, _expire) = penguinfx_proto::decode_client_key(&env.body)?;
    let pskey = oidb_env(
        pid,
        "OidbSvcTrpcTcp.0x102a_0",
        &penguinfx_proto::encode_pskey_request("qun.qq.com"),
    )
    .and_then(|e| {
        if e.error_code == 0 {
            penguinfx_proto::decode_pskey(&e.body)
        } else {
            None
        }
    })
    .unwrap_or_default();
    Some((uin, client_key, key_index, pskey))
}

pub(crate) fn notice_request(pid: u32, action: webnotice::NoticeAction) -> Option<Value> {
    let (uin, client_key, key_index, pskey) = notice_session(pid)?;
    match webnotice::execute(uin, &client_key, key_index, &pskey, action) {
        Ok(data) => Some(data),
        Err(err) => {
            eprintln!("notice: {err}");
            None
        }
    }
}

pub(crate) fn act_notice_list(body: &str) -> Option<Value> {
    let gid: u32 = extract(body, "group_id")?.trim_matches('"').parse().ok()?;
    let pid: u32 = qq_pid().parse().ok()?;
    let start = extract(body, "start")
        .and_then(|v| v.trim_matches('"').parse::<i64>().ok())
        .unwrap_or(-1);
    let count = extract(body, "count")
        .and_then(|v| v.trim_matches('"').parse::<u32>().ok())
        .unwrap_or(20);
    let action = webnotice::NoticeAction::List {
        group_id: gid,
        start,
        count: count as i64,
    };
    notice_request(pid, action)
}

pub(crate) fn act_notice_send(body: &str) -> Option<Value> {
    let gid: u32 = extract(body, "group_id")?.trim_matches('"').parse().ok()?;
    let content = extract(body, "content").or_else(|| extract(body, "text"))?;
    let pinned = extract(body, "pinned")
        .and_then(|v| v.trim_matches('"').parse::<u32>().ok())
        .unwrap_or(0);
    let ntype = extract(body, "type")
        .and_then(|v| v.trim_matches('"').parse::<u32>().ok())
        .unwrap_or(1);
    let pid: u32 = qq_pid().parse().ok()?;
    let action = webnotice::NoticeAction::Send {
        group_id: gid,
        content,
        pinned: pinned as i64,
        notice_type: ntype as i64,
    };
    notice_request(pid, action)
}

pub(crate) fn act_notice_delete(body: &str) -> Option<Value> {
    let gid: u32 = extract(body, "group_id")?.trim_matches('"').parse().ok()?;
    let notice_id = extract(body, "notice_id")
        .or_else(|| extract(body, "fid"))?
        .trim_matches('"')
        .to_string();
    let pid: u32 = qq_pid().parse().ok()?;
    let action = webnotice::NoticeAction::Delete {
        group_id: gid,
        notice_id,
    };
    notice_request(pid, action)
}
