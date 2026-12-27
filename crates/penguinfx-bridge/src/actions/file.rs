//! Group and private file actions plus highway upload helpers.

use crate::*;
use serde_json::{json, Value};

pub(crate) fn act_get_group_files(body: &str) -> Option<Value> {
    let gid: u32 = extract(body, "group_id")?.trim_matches('"').parse().ok()?;
    let dir = extract(body, "target_directory")
        .or_else(|| extract(body, "folder_id"))
        .unwrap_or_else(|| "/".to_string());
    let pid: u32 = qq_pid().parse().ok()?;
    let mut m = mojo::Mojo::connect(pid, "control").ok()?;
    let mut start = 0u32;
    let mut all = Vec::new();
    for _ in 0..20 {
        let req = penguinfx_proto::encode_group_file_list(gid, &dir, start, 50);
        let (st, _msg, resp) = m.send("OidbSvcTrpcTcp.0x6d8_1", &req).ok()?;
        if st != 0 {
            break;
        }
        let env = penguinfx_proto::decode_envelope(&resp)?;
        let (items, is_end) = penguinfx_proto::decode_group_file_list(&env.body);
        if items.is_empty() {
            break;
        }
        start += items.len() as u32;
        all.extend(items);
        if is_end {
            break;
        }
    }
    let items: Vec<Value> = all
        .iter()
        .map(|x| {
            json!({
                "type": x.kind,
                "id": &x.id,
                "name": &x.name,
                "size": x.size,
                "bus_id": x.bus_id,
                "uploader": &x.uploader,
            })
        })
        .collect();
    Some(json!({ "files": items }))
}

pub(crate) fn act_create_folder(body: &str) -> bool {
    let gid: u32 = match extract(body, "group_id").and_then(|v| v.trim_matches('"').parse().ok()) {
        Some(v) => v,
        None => return false,
    };
    let parent = extract(body, "parent_directory").unwrap_or_else(|| "/".to_string());
    let name = match extract(body, "folder_name").or_else(|| extract(body, "name")) {
        Some(v) => v,
        None => return false,
    };
    let pid: u32 = match qq_pid().parse() {
        Ok(v) => v,
        Err(_) => return false,
    };
    oidb_ok(
        pid,
        "OidbSvcTrpcTcp.0x6d7_0",
        &penguinfx_proto::encode_create_group_folder(gid, &parent, &name),
    )
}

pub(crate) fn act_group_file_count(body: &str) -> Option<Value> {
    let gid: u32 = extract(body, "group_id")?.trim_matches('"').parse().ok()?;
    let pid: u32 = qq_pid().parse().ok()?;
    let env = oidb_env(
        pid,
        "OidbSvcTrpcTcp.0x6d8_2",
        &penguinfx_proto::encode_group_file_count(gid),
    )?;
    if env.error_code != 0 {
        return None;
    }
    let (count, max) = penguinfx_proto::decode_group_file_count(&env.body)?;
    Some(json!({ "file_count": count, "max_file_count": max }))
}

pub(crate) fn act_group_file_space(body: &str) -> Option<Value> {
    let gid: u32 = extract(body, "group_id")?.trim_matches('"').parse().ok()?;
    let pid: u32 = qq_pid().parse().ok()?;
    let env = oidb_env(
        pid,
        "OidbSvcTrpcTcp.0x6d8_3",
        &penguinfx_proto::encode_group_file_space(gid),
    )?;
    if env.error_code != 0 {
        return None;
    }
    let (used, total) = penguinfx_proto::decode_group_file_space(&env.body)?;
    Some(json!({ "used_space": used, "total_space": total }))
}

pub(crate) fn act_group_file_url(body: &str) -> Option<Value> {
    let gid: u32 = extract(body, "group_id")?.trim_matches('"').parse().ok()?;
    let file_id = extract(body, "file_id")?.trim_matches('"').to_string();
    let bus_id: u32 = extract(body, "bus_id")
        .and_then(|v| v.trim_matches('"').parse().ok())
        .unwrap_or(102);
    let pid: u32 = qq_pid().parse().ok()?;
    let env = oidb_env(
        pid,
        "OidbSvcTrpcTcp.0x6d6_2",
        &penguinfx_proto::encode_group_file_download(gid, bus_id, &file_id),
    )?;
    if env.error_code != 0 {
        return None;
    }
    let d = penguinfx_proto::decode_group_file_download(&env.body)?;
    if d.ret_code != 0 {
        return None;
    }
    let dns = if !d.download_dns.is_empty() {
        d.download_dns
    } else {
        d.download_ip
    };
    if dns.is_empty() || d.download_url.is_empty() {
        return None;
    }
    let mut file_name = extract(body, "file_name")
        .map(|v| v.trim().trim_matches('"').to_string())
        .unwrap_or_else(|| d.save_file_name.clone());
    if file_name.is_empty() {
        let parent = extract(body, "parent_directory")
            .map(|v| v.trim().trim_matches('"').to_string())
            .unwrap_or_else(|| "/".to_string());
        if let Some(list_env) = oidb_env(
            pid,
            "OidbSvcTrpcTcp.0x6d8_1",
            &penguinfx_proto::encode_group_file_list(gid, &parent, 0, 200),
        ) {
            if list_env.error_code == 0 {
                let (items, _) = penguinfx_proto::decode_group_file_list(&list_env.body);
                if let Some(item) = items.into_iter().find(|x| x.id == file_id) {
                    file_name = item.name;
                }
            }
        }
    }
    Some(json!({
        "url": format!(
            "https://{}/ftn_handler/{}/?fname={}",
            dns,
            hex_upper(&d.download_url),
            file_id
        ),
        "file_name": file_name,
    }))
}

pub(crate) fn act_group_file_delete(body: &str) -> bool {
    let gid: u32 = match extract(body, "group_id").and_then(|v| v.trim_matches('"').parse().ok()) {
        Some(v) => v,
        None => return false,
    };
    let file_id = match extract(body, "file_id") {
        Some(v) => v.trim_matches('"').to_string(),
        None => return false,
    };
    let bus_id: u32 = extract(body, "bus_id")
        .and_then(|v| v.trim_matches('"').parse().ok())
        .unwrap_or(102);
    let pid: u32 = match qq_pid().parse() {
        Ok(v) => v,
        Err(_) => return false,
    };
    let env = match oidb_env(
        pid,
        "OidbSvcTrpcTcp.0x6d6_3",
        &penguinfx_proto::encode_group_file_delete(gid, bus_id, &file_id),
    ) {
        Some(v) => v,
        None => return false,
    };
    if env.error_code != 0 {
        return false;
    }
    penguinfx_proto::decode_group_file_ret(&env.body, 4)
        .map(|r| r.ret_code == 0)
        .unwrap_or(false)
}

pub(crate) fn act_group_file_rename(body: &str) -> bool {
    let gid: u32 = match extract(body, "group_id").and_then(|v| v.trim_matches('"').parse().ok()) {
        Some(v) => v,
        None => return false,
    };
    let file_id = match extract(body, "file_id") {
        Some(v) => v.trim_matches('"').to_string(),
        None => return false,
    };
    let parent = extract(body, "parent_directory")
        .or_else(|| extract(body, "parent_folder"))
        .unwrap_or_else(|| "/".to_string());
    let new_name = match extract(body, "new_name").or_else(|| extract(body, "file_name")) {
        Some(v) => v,
        None => return false,
    };
    let bus_id: u32 = extract(body, "bus_id")
        .and_then(|v| v.trim_matches('"').parse().ok())
        .unwrap_or(102);
    let pid: u32 = match qq_pid().parse() {
        Ok(v) => v,
        Err(_) => return false,
    };
    let env = match oidb_env(
        pid,
        "OidbSvcTrpcTcp.0x6d6_4",
        &penguinfx_proto::encode_group_file_rename(gid, bus_id, &file_id, &parent, &new_name),
    ) {
        Some(v) => v,
        None => return false,
    };
    if env.error_code != 0 {
        return false;
    }
    penguinfx_proto::decode_group_file_ret(&env.body, 5)
        .map(|r| r.ret_code == 0)
        .unwrap_or(false)
}

pub(crate) fn act_group_file_move(body: &str) -> bool {
    let gid: u32 = match extract(body, "group_id").and_then(|v| v.trim_matches('"').parse().ok()) {
        Some(v) => v,
        None => return false,
    };
    let file_id = match extract(body, "file_id") {
        Some(v) => v.trim_matches('"').to_string(),
        None => return false,
    };
    let parent = extract(body, "parent_directory").unwrap_or_else(|| "/".to_string());
    let target = match extract(body, "target_directory") {
        Some(v) => v,
        None => return false,
    };
    let bus_id: u32 = extract(body, "bus_id")
        .and_then(|v| v.trim_matches('"').parse().ok())
        .unwrap_or(102);
    let pid: u32 = match qq_pid().parse() {
        Ok(v) => v,
        Err(_) => return false,
    };
    let env = match oidb_env(
        pid,
        "OidbSvcTrpcTcp.0x6d6_5",
        &penguinfx_proto::encode_group_file_move(gid, bus_id, &file_id, &parent, &target),
    ) {
        Some(v) => v,
        None => return false,
    };
    if env.error_code != 0 {
        return false;
    }
    penguinfx_proto::decode_group_file_ret(&env.body, 6)
        .map(|r| r.ret_code == 0)
        .unwrap_or(false)
}

pub(crate) fn act_folder_rename(body: &str) -> bool {
    let gid: u32 = match extract(body, "group_id").and_then(|v| v.trim_matches('"').parse().ok()) {
        Some(v) => v,
        None => return false,
    };
    let folder_id = match extract(body, "folder_id") {
        Some(v) => v.trim_matches('"').to_string(),
        None => return false,
    };
    let new_name = match extract(body, "new_name").or_else(|| extract(body, "folder_name")) {
        Some(v) => v,
        None => return false,
    };
    let pid: u32 = match qq_pid().parse() {
        Ok(v) => v,
        Err(_) => return false,
    };
    let env = match oidb_env(
        pid,
        "OidbSvcTrpcTcp.0x6d7_2",
        &penguinfx_proto::encode_group_folder_rename(gid, &folder_id, &new_name),
    ) {
        Some(v) => v,
        None => return false,
    };
    if env.error_code != 0 {
        return false;
    }
    penguinfx_proto::decode_group_folder_ret(&env.body, 3)
        .map(|r| r.ret_code == 0)
        .unwrap_or(false)
}

pub(crate) fn act_folder_delete(body: &str) -> bool {
    let gid: u32 = match extract(body, "group_id").and_then(|v| v.trim_matches('"').parse().ok()) {
        Some(v) => v,
        None => return false,
    };
    let folder_id = match extract(body, "folder_id") {
        Some(v) => v.trim_matches('"').to_string(),
        None => return false,
    };
    let pid: u32 = match qq_pid().parse() {
        Ok(v) => v,
        Err(_) => return false,
    };
    let env = match oidb_env(
        pid,
        "OidbSvcTrpcTcp.0x6d7_1",
        &penguinfx_proto::encode_group_folder_delete(gid, &folder_id),
    ) {
        Some(v) => v,
        None => return false,
    };
    if env.error_code != 0 {
        return false;
    }
    penguinfx_proto::decode_group_folder_ret(&env.body, 2)
        .map(|r| r.ret_code == 0)
        .unwrap_or(false)
}

pub(crate) fn highway_post(host: &str, port: u32, path: &str, frame: &[u8]) -> Option<Vec<u8>> {
    let addr = format!("{}:{}", host, port);
    let sock = addr.to_socket_addrs().ok()?.next()?;
    let mut stream = TcpStream::connect_timeout(&sock, Duration::from_secs(10)).ok()?;
    stream
        .set_read_timeout(Some(Duration::from_secs(60)))
        .ok()?;
    stream
        .set_write_timeout(Some(Duration::from_secs(60)))
        .ok()?;
    let head = format!(
        "POST {} HTTP/1.1\r\nHost: {}\r\nConnection: close\r\nAccept-Encoding: identity\r\nUser-Agent: Mozilla/5.0 (compatible; MSIE 10.0; Windows NT 6.2)\r\nContent-Length: {}\r\n\r\n",
        path, host, frame.len()
    );
    stream.write_all(head.as_bytes()).ok()?;
    stream.write_all(frame).ok()?;
    let mut raw = Vec::new();
    let mut buf = [0u8; 8192];
    let mut header_end = None;
    let mut content_len = None;
    loop {
        let n = match stream.read(&mut buf) {
            Ok(0) => break,
            Ok(n) => n,
            Err(_) => break,
        };
        raw.extend_from_slice(&buf[..n]);
        if header_end.is_none() {
            if let Some(pos) = raw.windows(4).position(|w| w == b"\r\n\r\n") {
                header_end = Some(pos);
                let headers = String::from_utf8_lossy(&raw[..pos]);
                for line in headers.lines() {
                    if let Some((k, v)) = line.split_once(':') {
                        if k.eq_ignore_ascii_case("content-length") {
                            content_len = v.trim().parse::<usize>().ok();
                        }
                    }
                }
            }
        }
        if let (Some(pos), Some(n)) = (header_end, content_len) {
            if raw.len() >= pos + 4 + n {
                return Some(raw[pos + 4..pos + 4 + n].to_vec());
            }
        }
    }
    let pos = header_end?;
    Some(raw[pos + 4..].to_vec())
}

pub(crate) fn unpack_highway_frame(frame: &[u8]) -> Option<(Vec<u8>, Vec<u8>)> {
    if frame.len() < 10 || frame[0] != 0x28 || frame[frame.len() - 1] != 0x29 {
        return None;
    }
    let hl = u32::from_be_bytes([frame[1], frame[2], frame[3], frame[4]]) as usize;
    let bl = u32::from_be_bytes([frame[5], frame[6], frame[7], frame[8]]) as usize;
    if 9 + hl + bl > frame.len() {
        return None;
    }
    Some((
        frame[9..9 + hl].to_vec(),
        frame[9 + hl..9 + hl + bl].to_vec(),
    ))
}

pub(crate) fn act_upload_group_file(body: &str) -> Option<Value> {
    let gid: u32 = extract(body, "group_id")?.trim_matches('"').parse().ok()?;
    let path = extract(body, "file_path")
        .or_else(|| extract(body, "path"))
        .or_else(|| extract(body, "file"))?
        .trim_matches('"')
        .to_string();
    let file_name = extract(body, "name")
        .or_else(|| extract(body, "file_name"))
        .map(|v| v.trim_matches('"').to_string())
        .unwrap_or_else(|| path.rsplit('/').next().unwrap_or("file.bin").to_string());
    let folder = extract(body, "folder_id")
        .or_else(|| extract(body, "folder"))
        .map(|v| v.trim_matches('"').to_string())
        .unwrap_or_else(|| "/".to_string());
    let bus_id: u32 = extract(body, "bus_id")
        .and_then(|v| v.trim_matches('"').parse().ok())
        .unwrap_or(102);
    let pid: u32 = qq_pid().parse().ok()?;
    let mut m = mojo::Mojo::connect(pid, "control").ok()?;
    let uin = m.wait_login()?;
    if uin == 0 {
        return None;
    }
    let size = std::fs::metadata(&path).ok()?.len();
    if size == 0 {
        eprintln!("upload: empty file");
        return None;
    }
    let sha1 = hash_file("sha1sum", &path)?;
    let md5 = hash_file("md5sum", &path)?;
    eprintln!(
        "upload: size={} sha1={} md5={}",
        size,
        hex_upper(&sha1),
        hex_upper(&md5)
    );
    let pre = oidb_env(
        pid,
        "OidbSvcTrpcTcp.0x6d6_0",
        &penguinfx_proto::encode_group_file_upload_preflight(
            gid, bus_id, &folder, &file_name, size, &sha1, &md5,
        ),
    )?;
    eprintln!("upload: pre envelope error={}", pre.error_code);
    if pre.error_code != 0 {
        return None;
    }
    let up = penguinfx_proto::decode_group_file_upload(&pre.body)?;
    eprintln!(
        "upload: pre ret={} msg={} exist={} file_id={} ip={} dns={} port={}",
        up.ret_code,
        up.ret_msg,
        up.file_exist,
        up.file_id,
        up.upload_ip,
        up.server_dns,
        up.upload_port
    );
    if up.ret_code != 0 {
        return None;
    }
    if !up.file_exist {
        let sess_body = match raw_send(
            pid,
            "HttpConn.0x6ff_501",
            &penguinfx_proto::encode_highway_session_request(),
        ) {
            Some(v) => v,
            None => {
                eprintln!("upload: session request failed");
                return None;
            }
        };
        eprintln!("upload: session body={}", sess_body.len());
        let session = penguinfx_proto::decode_highway_session(&sess_body)?;
        eprintln!(
            "upload: session sig={} servers={:?}",
            session.sig_session.len(),
            session.servers
        );
        let host = if !up.upload_ip.is_empty() {
            up.upload_ip.clone()
        } else {
            up.server_dns.clone()
        };
        if host.is_empty() || up.upload_port == 0 {
            eprintln!("upload: bad host");
            return None;
        }
        let (conn_host, conn_port) = session.servers[0].clone();
        let ext = penguinfx_proto::encode_file_upload_ext(
            uin,
            gid as u64,
            bus_id,
            &file_name,
            size,
            &md5,
            &up.file_id,
            &up.file_key,
            &up.check_key,
            &host,
            up.upload_port,
        );
        let mut f = File::open(&path).ok()?;
        let mut offset = 0u64;
        while offset < size {
            let n = std::cmp::min(1024 * 1024, (size - offset) as usize);
            let mut chunk = vec![0u8; n];
            f.read_exact(&mut chunk).ok()?;
            let chunk_md5 = hash_bytes("md5sum", &chunk)?;
            let head = penguinfx_proto::encode_highway_head(
                &uin.to_string(),
                71,
                size,
                offset,
                n as u32,
                &chunk_md5,
                &md5,
                &session.sig_session,
                &ext,
            );
            let frame = penguinfx_proto::pack_highway_frame(&head, &chunk);
            let path_str = format!("/cgi-bin/httpconn?htcmd=0x6FF0087&uin={}", uin);
            let resp = highway_post(&conn_host, conn_port, &path_str, &frame)?;
            let (rhead, _rbody) = unpack_highway_frame(&resp)?;
            let (ec, seg) = penguinfx_proto::decode_highway_response_head(&rhead)?;
            if ec != 0 || seg != 0 {
                eprintln!("highway: ec={} seg={} offset={}", ec, seg, offset);
                return None;
            }
            offset += n as u64;
        }
    }
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .ok()?
        .as_secs() as u32;
    let random = (now ^ (gid.rotate_left(5))) & 0x7fffffff;
    let pubreq = penguinfx_proto::encode_group_file_publish(gid, &up.file_id, bus_id, random);
    let pubresp = oidb_env(pid, "OidbSvcTrpcTcp.0x6d9_4", &pubreq)?;
    eprintln!("upload: publish error={}", pubresp.error_code);
    if pubresp.error_code != 0 {
        return None;
    }
    Some(json!({
        "file_id": up.file_id,
        "file_name": file_name,
        "file_size": size,
        "bus_id": bus_id,
    }))
}

pub(crate) fn resolve_uid_any(pid: u32, target_uin: u32) -> Option<String> {
    let mut m = mojo::Mojo::connect(pid, "control").ok()?;
    let (st, _msg, resp) = m
        .send(
            "OidbSvcTrpcTcp.0xfe5_2",
            &penguinfx_proto::encode_group_list_request(),
        )
        .ok()?;
    if st != 0 {
        return None;
    }
    let env = penguinfx_proto::decode_envelope(&resp)?;
    let groups = penguinfx_proto::decode_group_list(&env.body);
    for g in groups.iter().take(30) {
        let mut token = String::new();
        for _ in 0..10 {
            let req = penguinfx_proto::encode_member_list_request(g.group_uin, &token);
            let (st2, _m2, resp2) = m.send("OidbSvcTrpcTcp.0xfe7_3", &req).ok()?;
            if st2 != 0 {
                break;
            }
            let env2 = penguinfx_proto::decode_envelope(&resp2)?;
            let page = penguinfx_proto::decode_member_list(&env2.body);
            for x in page.members {
                if x.uin == target_uin {
                    return Some(x.uid);
                }
            }
            if page.token.is_empty() {
                break;
            }
            token = page.token;
        }
    }
    None
}

pub(crate) fn hash_head_md5(path: &str, limit: usize) -> Option<Vec<u8>> {
    let mut f = File::open(path).ok()?;
    let mut buf = vec![0u8; limit];
    let mut got = 0usize;
    loop {
        let n = f.read(&mut buf[got..]).ok()?;
        if n == 0 {
            break;
        }
        got += n;
        if got >= limit {
            break;
        }
    }
    hash_bytes("md5sum", &buf[..got])
}

pub(crate) fn act_upload_private_file(body: &str) -> Option<Value> {
    let peer: u32 = extract(body, "user_id")?.trim_matches('"').parse().ok()?;
    let path = extract(body, "file_path")
        .or_else(|| extract(body, "path"))
        .or_else(|| extract(body, "file"))?
        .trim_matches('"')
        .to_string();
    let file_name = extract(body, "name")
        .or_else(|| extract(body, "file_name"))
        .map(|v| v.trim_matches('"').to_string())
        .unwrap_or_else(|| path.rsplit('/').next().unwrap_or("file.bin").to_string());
    let pid: u32 = qq_pid().parse().ok()?;
    let mut m = mojo::Mojo::connect(pid, "control").ok()?;
    let self_uin = m.wait_login()?;
    if self_uin == 0 {
        return None;
    }
    let self_uid = resolve_uid_any(pid, self_uin as u32)?;
    let target_uid = resolve_uid_any(pid, peer)?;
    let size = std::fs::metadata(&path).ok()?.len();
    if size == 0 {
        return None;
    }
    let sha1 = hash_file("sha1sum", &path)?;
    let md5 = hash_file("md5sum", &path)?;
    let md5_10m = hash_head_md5(&path, 10 * 1024 * 1024)?;
    let pre = oidb_env(
        pid,
        "OidbSvcTrpcTcp.0xe37_1700",
        &penguinfx_proto::encode_private_file_upload_preflight(
            &self_uid,
            &target_uid,
            &file_name,
            size,
            &sha1,
            &md5,
            &md5_10m,
        ),
    )?;
    if pre.error_code != 0 {
        eprintln!("private upload: pre error={}", pre.error_code);
        return None;
    }
    let up = penguinfx_proto::decode_private_file_upload(&pre.body)?;
    eprintln!(
        "private upload: ret={} msg={} uuid={} exist={} rtp={}:{} ip={} port={}",
        up.ret_code,
        up.ret_msg,
        up.uuid,
        up.file_exist,
        up.rtp_in_ip,
        up.rtp_in_port,
        up.upload_ip,
        up.upload_port
    );
    if up.ret_code != 0 {
        return None;
    }
    let file_id = up.uuid.clone();
    if file_id.is_empty() {
        return None;
    }
    let file_hash = up.file_addon.clone();
    eprintln!("private upload: file_hash={:?}", file_hash);
    if !up.file_exist {
        let host = if !up.rtp_in_ip.is_empty() {
            up.rtp_in_ip.clone()
        } else if !up.upload_ip.is_empty() {
            up.upload_ip.clone()
        } else if !up.upload_domain.is_empty() {
            up.upload_domain.clone()
        } else if !up.upload_ip_list.is_empty() {
            up.upload_ip_list[0].clone()
        } else {
            up.upload_dns.clone()
        };
        let port = if up.rtp_in_port > 0 {
            up.rtp_in_port
        } else if up.upload_port > 0 {
            up.upload_port
        } else {
            up.upload_https_port
        };
        if host.is_empty() || port == 0 {
            eprintln!("private upload: bad host");
            return None;
        }
        let sess_body = raw_send(
            pid,
            "HttpConn.0x6ff_501",
            &penguinfx_proto::encode_highway_session_request(),
        )?;
        let session = penguinfx_proto::decode_highway_session(&sess_body)?;
        let key = if !up.media_platform_upload_key.is_empty() {
            up.media_platform_upload_key.clone()
        } else {
            up.upload_key.clone()
        };
        let ext = penguinfx_proto::encode_private_file_upload_ext(
            self_uin, &file_name, size, &md5, &sha1, &file_id, &key, &host, port,
        );
        let mut f = File::open(&path).ok()?;
        let mut offset = 0u64;
        while offset < size {
            let n = std::cmp::min(1024 * 1024, (size - offset) as usize);
            let mut chunk = vec![0u8; n];
            f.read_exact(&mut chunk).ok()?;
            let chunk_md5 = hash_bytes("md5sum", &chunk)?;
            let head = penguinfx_proto::encode_highway_head(
                &self_uin.to_string(),
                95,
                size,
                offset,
                n as u32,
                &chunk_md5,
                &md5,
                &session.sig_session,
                &ext,
            );
            let frame = penguinfx_proto::pack_highway_frame(&head, &chunk);
            let path_str = format!("/cgi-bin/httpconn?htcmd=0x6FF0087&uin={}", self_uin);
            let resp = highway_post(
                &session.servers[0].0,
                session.servers[0].1,
                &path_str,
                &frame,
            )?;
            let (rhead, _rbody) = unpack_highway_frame(&resp)?;
            let (ec, seg) = penguinfx_proto::decode_highway_response_head(&rhead)?;
            if ec != 0 || seg != 0 {
                eprintln!("private highway: ec={} seg={}", ec, seg);
                return None;
            }
            offset += n as u64;
        }
    }
    let meta = oidb_env(
        pid,
        "OidbSvcTrpcTcp.0xe37_800",
        &penguinfx_proto::encode_private_file_finalize(
            &self_uid,
            &target_uid,
            &file_id,
            &file_hash,
        ),
    )
    .and_then(|e| {
        eprintln!(
            "private upload: finalize error={} body={}",
            e.error_code,
            e.body.len()
        );
        if e.error_code == 0 {
            penguinfx_proto::decode_private_file_finalize(&e.body)
        } else {
            None
        }
    });
    eprintln!(
        "private upload: meta={:?}",
        meta.as_ref().map(|m| (
            m.field3,
            m.field110,
            m.timestamp1,
            m.field100.len(),
            m.field101.len()
        ))
    );
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .ok()?
        .as_secs() as u32;
    let random = (now ^ (peer.rotate_left(7))) & 0x7fffffff;
    let req = penguinfx_proto::encode_c2c_file_message(
        &target_uid,
        &file_id,
        &file_name,
        size,
        &md5,
        &file_hash,
        meta.as_ref(),
        &self_uid,
        now & 0x7fffffff,
        random,
        now as i32,
    );
    let mut m2 = mojo::Mojo::connect(pid, "control").ok()?;
    let (st, _msg, resp) = m2.send("MessageSvc.PbSendMsg", &req).ok()?;
    if st != 0 {
        return None;
    }
    let r = penguinfx_proto::decode_send_response(&resp);
    eprintln!("private upload: send result={} err={}", r.result, r.err_msg);
    if r.result != 0 {
        return None;
    }
    Some(json!({
        "file_id": file_id,
        "file_hash": file_hash,
        "file_name": file_name,
        "file_size": size,
    }))
}

pub(crate) fn act_private_file_url(body: &str) -> Option<Value> {
    let file_id = extract(body, "file_id")?.trim_matches('"').to_string();
    let file_hash = extract(body, "file_hash")
        .unwrap_or_default()
        .trim_matches('"')
        .to_string();
    let pid: u32 = qq_pid().parse().ok()?;
    let mut m = mojo::Mojo::connect(pid, "control").ok()?;
    let self_uin = m.wait_login()?;
    if self_uin == 0 {
        return None;
    }
    let self_uid = resolve_uid_any(pid, self_uin as u32)?;
    let env = oidb_env(
        pid,
        "OidbSvcTrpcTcp.0xe37_1200",
        &penguinfx_proto::encode_private_file_download(&self_uid, &file_id, &file_hash),
    )?;
    if env.error_code != 0 {
        return None;
    }
    let (server, port, url) = penguinfx_proto::decode_private_file_download(&env.body)?;
    Some(json!({ "url": format!("http://{}:{}{}&isthumb=0", server, port, url) }))
}
