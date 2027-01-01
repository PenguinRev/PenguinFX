//! Push packet decoding for Milky event mapping.
//!
//! Everything QQ pushes through OlPush `MsgPush` lands here first: the message
//! head tells us what kind of push it is, and the per-kind body is reduced to
//! the few fields a Milky event actually carries.

use crate::*;

pub const PKG_GROUP_MESSAGE: u32 = 82;
pub const PKG_TEMP_MESSAGE: u32 = 141;
pub const PKG_EVENT_0X210: u32 = 528;
pub const PKG_EVENT_0X2DC: u32 = 732;
pub const PKG_GROUP_JOIN_REQUEST: u32 = 84;
pub const PKG_GROUP_INVITATION: u32 = 525;
pub const PKG_GROUP_INVITE: u32 = 87;
pub const PKG_GROUP_MEMBER_INCREASE: u32 = 33;
pub const PKG_GROUP_MEMBER_DECREASE: u32 = 34;
pub const PKG_GROUP_SELF_JOINED: u32 = 85;

/// Friend-side message pushes: plain, fake-forward, record and file.
pub const PKG_FRIEND_MESSAGES: &[u32] = &[9, 166, 208, 529];

/// 0x210 sub types we map.
pub const SUB_0X210_FRIEND_REQUEST: u32 = 35;
pub const SUB_0X210_FRIEND_RECALL: u32 = 138;
pub const SUB_0X210_FRIEND_RECALL_SELF: u32 = 139;

/// 0x2DC sub types we map.
pub const SUB_0X2DC_GREY_TIP: u32 = 20;
pub const SUB_0X2DC_REACTION: u32 = 16;
pub const SUB_0X2DC_GROUP_RECALL: u32 = 17;

/// 0x2DC payloads carry a fixed 7-byte prefix before the protobuf body.
pub const PREFIX_0X2DC: usize = 7;
/// Reaction payloads are only interesting when field 13 says so.
pub const REACTION_DISCRIMINATOR: u32 = 35;
/// Grey tips with this busiType are avatar pokes.
pub const GREY_TIP_POKE: u32 = 12;

pub fn is_friend_message(t: u32) -> bool {
    PKG_FRIEND_MESSAGES.contains(&t)
}

#[derive(Default, Clone)]
pub struct PushEvent {
    pub msg_type: u32,
    pub sub_type: u32,
    pub msg_id: u32,
    pub seq: u32,
    pub timestamp: u32,
    pub from_uin: u64,
    pub from_uid: String,
    pub to_uin: u64,
    pub to_uid: String,
    pub group_id: u32,
    pub sender_uid: String,
    pub rich: Vec<u8>,
    pub content: Vec<u8>,
}

/// Decode the OlPush body: response head, content head and body.
pub fn decode_push_event(b: &[u8]) -> Option<PushEvent> {
    let mut message: Option<&[u8]> = None;
    for_each_field(b, |f, w, _v, d| {
        if f == 1 && w == 2 {
            message = Some(d);
        }
    });
    let message = message?;

    let mut out = PushEvent::default();
    let mut sender: Option<&[u8]> = None;
    let mut head: Option<&[u8]> = None;
    let mut body: Option<&[u8]> = None;

    for_each_field(message, |f, w, _v, d| {
        if w != 2 {
            return;
        }
        match f {
            1 => sender = Some(d),
            2 => head = Some(d),
            3 => body = Some(d),
            _ => {}
        }
    });

    if let Some(sender) = sender {
        for_each_field(sender, |f, w, v, d| match (f, w) {
            (1, 0) => out.from_uin = v,
            (2, 2) => out.from_uid = String::from_utf8_lossy(d).to_string(),
            (5, 0) => out.to_uin = v,
            (6, 2) => out.to_uid = String::from_utf8_lossy(d).to_string(),
            (8, 2) => {
                for_each_field(d, |f2, w2, v2, _d2| {
                    if f2 == 1 && w2 == 0 {
                        out.group_id = v2 as u32;
                    }
                });
            }
            _ => {}
        });
    }

    let head = head?;
    for_each_field(head, |f, w, v, _d| {
        if w != 0 {
            return;
        }
        match f {
            1 => out.msg_type = v as u32,
            2 => out.sub_type = v as u32,
            4 => out.msg_id = v as u32,
            5 => out.seq = v as u32,
            6 => out.timestamp = v as u32,
            _ => {}
        }
    });

    if let Some(body) = body {
        for_each_field(body, |f, w, _v, d| {
            if w != 2 {
                return;
            }
            match f {
                1 => out.rich = d.to_vec(),
                2 => out.content = d.to_vec(),
                _ => {}
            }
        });
    }

    Some(out)
}

/// Segment array of a live message push, as Milky IncomingSegment JSON.
pub fn segments_json(rich: &[u8]) -> String {
    let elems: Vec<Vec<u8>> = fields(rich)
        .into_iter()
        .filter(|(f, w, _, _)| *f == 2 && *w == 2)
        .map(|(_, _, _, d)| d)
        .collect();
    // A bot markdown message carries its readable copy as a sibling text; the
    // markdown element wins, mirroring the reference implementation.
    let has_markdown = elems.iter().any(|e| is_markdown_elem(e));
    let mut out: Vec<serde_json::Value> = Vec::new();
    let mut i = 0;
    while i < elems.len() {
        let elem = &elems[i];
        // Reply first: the wire pads it with non-content metadata, an
        // auto-mention of the quoted sender and a separator space.
        if let Some(src) = elem_bytes(elem, 45) {
            decode_elem(elem, &mut out);
            let sender = f_u64(&src, 2).unwrap_or(0);
            let sender_uid = f_bytes(&src, 6)
                .and_then(|r| f_str(&r, 3))
                .unwrap_or_default();
            i += 1;
            while i < elems.len() && is_non_content_elem(&elems[i]) {
                i += 1;
            }
            if i < elems.len() && is_companion_mention(&elems[i], sender, &sender_uid) {
                i += 1;
                if i < elems.len() && is_separator_space(&elems[i]) {
                    i += 1;
                }
            }
            continue;
        }
        let is_text = elem_bytes(elem, 1).is_some();
        if is_text && has_markdown {
            i += 1;
            continue;
        }
        let before = out.len();
        decode_elem(elem, &mut out);
        if out.len() > before {
            let seg = &out[before];
            match seg.get("type").and_then(|t| t.as_str()) {
                Some("market_face") => {
                    let summary = seg
                        .pointer("/data/summary")
                        .and_then(|v| v.as_str())
                        .unwrap_or("")
                        .to_string();
                    if i + 1 < elems.len()
                        && elem_bytes(&elems[i + 1], 1).is_some()
                        && text_of(&elems[i + 1]) == summary
                    {
                        i += 1;
                    }
                }
                Some("light_app") | Some("forward") | Some("xml") => {
                    if i + 1 < elems.len() && elem_bytes(&elems[i + 1], 1).is_some() {
                        i += 1;
                    }
                }
                Some("face") => {
                    let large = seg
                        .pointer("/data/is_large")
                        .and_then(|v| v.as_bool())
                        .unwrap_or(false);
                    if large && i + 1 < elems.len() && elem_bytes(&elems[i + 1], 1).is_some() {
                        i += 1;
                    }
                }
                _ => {}
            }
        }
        i += 1;
    }
    serde_json::to_string(&out).unwrap_or_else(|_| "[]".to_string())
}

fn elem_bytes(elem: &[u8], field: u32) -> Option<Vec<u8>> {
    fields(elem)
        .into_iter()
        .find(|(f, w, _, _)| *f == field && *w == 2)
        .map(|(_, _, _, d)| d)
}

fn text_of(elem: &[u8]) -> String {
    elem_bytes(elem, 1)
        .and_then(|t| f_str(&t, 1))
        .unwrap_or_default()
}

fn attr6_uin(text: &[u8]) -> Option<u64> {
    let buf = f_bytes(text, 3).unwrap_or_default();
    if buf.len() < 11 || buf[6] != 0 {
        return None;
    }
    Some(
        ((buf[7] as u64) << 24)
            | ((buf[8] as u64) << 16)
            | ((buf[9] as u64) << 8)
            | (buf[10] as u64),
    )
}

fn is_markdown_elem(elem: &[u8]) -> bool {
    match elem_bytes(elem, 53) {
        Some(ce) => f_u64(&ce, 1).unwrap_or(0) == 45 && f_u64(&ce, 3).unwrap_or(0) == 1,
        None => false,
    }
}

fn is_non_content_elem(elem: &[u8]) -> bool {
    !fields(elem).iter().any(|(f, w, _, _)| {
        *w == 2 && matches!(*f, 1 | 2 | 3 | 4 | 5 | 6 | 8 | 12 | 13 | 19 | 45 | 51 | 53)
    })
}

fn is_companion_mention(elem: &[u8], sender: u64, sender_uid: &str) -> bool {
    let text = match elem_bytes(elem, 1) {
        Some(t) => t,
        None => return false,
    };
    let reserve = f_bytes(&text, 12).unwrap_or_default();
    if !reserve.is_empty() {
        if f_u64(&reserve, 3).unwrap_or(0) != 2 {
            return false;
        }
        let uin = f_u64(&reserve, 4).unwrap_or(0);
        let uid = f_str(&reserve, 9).unwrap_or_default();
        if sender != 0 && uin == sender {
            return true;
        }
        if !sender_uid.is_empty() && uid == sender_uid {
            return true;
        }
        if uin == 0 && uid.is_empty() && sender != 0 {
            return attr6_uin(&text) == Some(sender);
        }
        return false;
    }
    sender != 0 && attr6_uin(&text) == Some(sender)
}

fn is_separator_space(elem: &[u8]) -> bool {
    let text = match elem_bytes(elem, 1) {
        Some(t) => t,
        None => return false,
    };
    f_bytes(&text, 12).map(|b| b.is_empty()).unwrap_or(true)
        && f_bytes(&text, 3).map(|b| b.is_empty()).unwrap_or(true)
        && f_str(&text, 1).unwrap_or_default() == " "
}

fn xml_unescape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    while let Some(i) = rest.find('&') {
        out.push_str(&rest[..i]);
        let tail = &rest[i..];
        let semi = match tail.find(';') {
            Some(e) => e,
            None => {
                out.push_str(tail);
                return out;
            }
        };
        let entity = &tail[1..semi];
        let decoded = match entity {
            "amp" => Some('&'),
            "lt" => Some('<'),
            "gt" => Some('>'),
            "quot" => Some('"'),
            "apos" => Some('\''),
            "nbsp" => Some(' '),
            _ if entity.starts_with("#x") || entity.starts_with("#X") => {
                u32::from_str_radix(&entity[2..], 16)
                    .ok()
                    .and_then(char::from_u32)
            }
            _ if entity.starts_with('#') => {
                entity[1..].parse::<u32>().ok().and_then(char::from_u32)
            }
            _ => None,
        };
        match decoded {
            Some(c) => out.push(c),
            None => out.push_str(&tail[..=semi]),
        }
        rest = &tail[semi + 1..];
    }
    out.push_str(rest);
    out
}

fn collect_tag(block: &str, tag: &str, out: &mut Vec<String>) {
    let open = format!("<{}", tag);
    let close = format!("</{}>", tag);
    let mut rest = block;
    while let Some(i) = rest.find(&open) {
        let after = &rest[i..];
        let gt = match after.find('>') {
            Some(g) => g,
            None => break,
        };
        let content = &after[gt + 1..];
        let end = match content.find(&close) {
            Some(e) => e,
            None => break,
        };
        let mut v = content[..end].trim().to_string();
        if v.starts_with("<![CDATA[") && v.ends_with("]]>") {
            v = v[9..v.len() - 3].to_string();
        }
        let v = xml_unescape(&v);
        if !v.is_empty() {
            out.push(v);
        }
        rest = &content[end + close.len()..];
    }
}

fn xml_items(xml: &str) -> (Vec<String>, Vec<String>) {
    let mut titles = Vec::new();
    let mut summaries = Vec::new();
    let mut rest = xml;
    while let Some(i) = rest.find("<item") {
        let after = &rest[i..];
        let gt = match after.find('>') {
            Some(g) => g,
            None => break,
        };
        let body = &after[gt + 1..];
        let end = body.find("</item>").unwrap_or(body.len());
        let block = &body[..end];
        collect_tag(block, "title", &mut titles);
        collect_tag(block, "summary", &mut summaries);
        if end >= body.len() {
            break;
        }
        rest = &body[end..];
    }
    (titles, summaries)
}

fn f_str(b: &[u8], field: u32) -> Option<String> {
    fields(b)
        .into_iter()
        .find(|(f, w, _, _)| *f == field && *w == 2)
        .map(|(_, _, _, d)| String::from_utf8_lossy(&d).to_string())
}

fn f_u64(b: &[u8], field: u32) -> Option<u64> {
    fields(b)
        .into_iter()
        .find(|(f, w, _, _)| *f == field && *w == 0)
        .map(|(_, _, v, _)| v)
}

fn f_bytes(b: &[u8], field: u32) -> Option<Vec<u8>> {
    fields(b)
        .into_iter()
        .find(|(f, w, _, _)| *f == field && *w == 2)
        .map(|(_, _, _, d)| d)
}

fn hex_lower(b: &[u8]) -> String {
    let mut s = String::with_capacity(b.len() * 2);
    for x in b {
        s.push_str(&format!("{:02x}", x));
    }
    s
}

fn decode_elem(elem: &[u8], out: &mut Vec<serde_json::Value>) {
    for (f, w, _v, d) in fields(elem) {
        if w != 2 {
            continue;
        }
        match f {
            1 => decode_text(&d, out),
            2 => {
                if let Some(idx) = f_u64(&d, 1) {
                    out.push(serde_json::json!({
                        "type": "face",
                        "data": { "face_id": idx.to_string(), "is_large": false }
                    }));
                }
            }
            3 => {
                let guid = f_bytes(&d, 1).unwrap_or_default();
                out.push(serde_json::json!({
                    "type": "image",
                    "data": {
                        "resource_id": hex_lower(&guid),
                        "temp_url": "", "width": 0, "height": 0,
                        "summary": "", "sub_type": "normal"
                    }
                }));
            }
            4 => decode_not_online_image(&d, out),
            5 => decode_trans_elem(&d, out),
            6 => decode_market_face(&d, out),
            8 => decode_custom_face(&d, out),
            12 => decode_rich_msg(&d, out),
            13 => decode_group_file(&d, out),
            19 => decode_video_file(&d, out),
            45 => decode_src_msg(&d, out),
            51 => decode_light_app(&d, out),
            53 => decode_common(&d, out),
            _ => {}
        }
    }
}

fn decode_text(t: &[u8], out: &mut Vec<serde_json::Value>) {
    let s = f_str(t, 1).unwrap_or_default();
    let attr6 = f_bytes(t, 3).unwrap_or_default();
    let reserve = f_bytes(t, 12).unwrap_or_default();
    let mut target_uin: u64 = 0;
    if attr6.len() > 10 {
        target_uin = ((attr6[7] as u64) << 24)
            | ((attr6[8] as u64) << 16)
            | ((attr6[9] as u64) << 8)
            | (attr6[10] as u64);
    }
    let mut mtype = 0u64;
    let mut muin = 0u64;
    let mut muid = String::new();
    if !reserve.is_empty() {
        mtype = f_u64(&reserve, 3).unwrap_or(0);
        muin = f_u64(&reserve, 4).unwrap_or(0);
        muid = f_str(&reserve, 9).unwrap_or_default();
    }
    let has_mention = mtype == 1 || mtype == 2;
    if has_mention || attr6.len() > 10 {
        if target_uin == 0 {
            target_uin = muin;
        }
        if mtype == 1 || muid == "all" || target_uin == 0 {
            out.push(serde_json::json!({ "type": "mention_all", "data": {} }));
        } else {
            let name = s.trim().trim_start_matches('@').trim().to_string();
            out.push(serde_json::json!({
                "type": "mention",
                "data": { "user_id": target_uin as i64, "name": name }
            }));
        }
        return;
    }
    if !s.is_empty() {
        out.push(serde_json::json!({ "type": "text", "data": { "text": s } }));
    }
}

fn decode_not_online_image(img: &[u8], out: &mut Vec<serde_json::Value>) {
    let md5 = f_bytes(img, 7).unwrap_or_default();
    let md5_hex = if md5.len() == 16 {
        hex_lower(&md5)
    } else {
        String::new()
    };
    let file_path = f_str(img, 1).unwrap_or_default();
    let res_id = f_str(img, 10).unwrap_or_default();
    let resource_id = if !res_id.is_empty() {
        res_id
    } else if !file_path.is_empty() {
        file_path.clone()
    } else {
        md5_hex.clone()
    };
    let width = f_u64(img, 9).unwrap_or(0);
    let height = f_u64(img, 8).unwrap_or(0);
    let sub = f_bytes(img, 29)
        .map(|r| f_u64(&r, 1).unwrap_or(0))
        .unwrap_or(0);
    let summary = f_bytes(img, 29)
        .and_then(|r| f_str(&r, 8))
        .filter(|v| !v.is_empty())
        .unwrap_or_else(|| {
            if sub == 1 {
                "[动画表情]".to_string()
            } else {
                "[图片]".to_string()
            }
        });
    let sub_type = if sub == 1 { "sticker" } else { "normal" };
    out.push(serde_json::json!({
        "type": "image",
        "data": {
            "resource_id": resource_id, "temp_url": "",
            "width": width, "height": height,
            "summary": summary, "sub_type": sub_type
        }
    }));
}

fn decode_custom_face(img: &[u8], out: &mut Vec<serde_json::Value>) {
    let md5 = f_bytes(img, 13).unwrap_or_default();
    let md5_hex = if md5.len() == 16 {
        hex_lower(&md5)
    } else {
        String::new()
    };
    let file_path = f_str(img, 2).unwrap_or_default();
    let resource_id = if file_path.is_empty() {
        md5_hex
    } else {
        file_path
    };
    let width = f_u64(img, 22).unwrap_or(0);
    let height = f_u64(img, 23).unwrap_or(0);
    let sub = f_bytes(img, 34)
        .map(|r| f_u64(&r, 1).unwrap_or(0))
        .unwrap_or(0);
    let summary = f_bytes(img, 34)
        .and_then(|r| f_str(&r, 9))
        .filter(|v| !v.is_empty())
        .unwrap_or_else(|| {
            if sub == 1 {
                "[动画表情]".to_string()
            } else {
                "[图片]".to_string()
            }
        });
    let sub_type = if sub == 1 { "sticker" } else { "normal" };
    out.push(serde_json::json!({
        "type": "image",
        "data": {
            "resource_id": resource_id, "temp_url": "",
            "width": width, "height": height,
            "summary": summary, "sub_type": sub_type
        }
    }));
}

fn decode_market_face(mf: &[u8], out: &mut Vec<serde_json::Value>) {
    let face_id = f_bytes(mf, 4).unwrap_or_default();
    if face_id.len() != 16 {
        return;
    }
    let summary = f_str(mf, 1).unwrap_or_default();
    let key = f_str(mf, 7).unwrap_or_default();
    let package = f_u64(mf, 5).unwrap_or(0);
    let emoji_id = hex_lower(&face_id);
    let url = format!(
        "https://gxh.vip.qq.com/club/item/parcel/item/{}/{}/raw300.gif",
        &emoji_id[..2],
        emoji_id
    );
    out.push(serde_json::json!({
        "type": "market_face",
        "data": {
            "emoji_package_id": package, "emoji_id": emoji_id,
            "key": key, "summary": summary, "url": url
        }
    }));
}

fn decompress_text(data: &[u8]) -> Option<String> {
    use std::io::Read;
    if data.is_empty() {
        return None;
    }
    if data[0] == 0x01 && data.len() > 1 {
        let mut out = Vec::new();
        if flate2::read::DeflateDecoder::new(&data[1..])
            .read_to_end(&mut out)
            .is_ok()
            && !out.is_empty()
        {
            if let Ok(s) = String::from_utf8(out) {
                return Some(s);
            }
        }
        let mut out2 = Vec::new();
        if flate2::read::ZlibDecoder::new(&data[1..])
            .read_to_end(&mut out2)
            .is_ok()
            && !out2.is_empty()
        {
            if let Ok(s) = String::from_utf8(out2) {
                return Some(s);
            }
        }
        return None;
    }
    String::from_utf8(data.to_vec()).ok()
}

fn xml_attr(s: &str, key: &str) -> Option<String> {
    let pat = format!("{}=\"", key);
    let i = s.find(&pat)? + pat.len();
    let rest = &s[i..];
    let j = rest.find('"')?;
    Some(rest[..j].to_string())
}

fn decode_rich_msg(rm: &[u8], out: &mut Vec<serde_json::Value>) {
    let raw = f_bytes(rm, 1).unwrap_or_default();
    let svc = f_u64(rm, 2).unwrap_or(0);
    let text = match decompress_text(&raw) {
        Some(v) => v,
        None => return,
    };
    let trimmed = text.trim().to_string();
    if trimmed.is_empty() {
        return;
    }
    if svc == 35 || svc == 0 {
        if let Some(res) = xml_attr(&trimmed, "m_resid") {
            let (titles, summaries) = xml_items(&trimmed);
            let title = titles.first().cloned().unwrap_or_default();
            let preview: Vec<String> = titles.iter().skip(1).cloned().collect();
            let summary = summaries
                .first()
                .cloned()
                .or_else(|| xml_attr(&trimmed, "tSum"))
                .unwrap_or_default();
            out.push(serde_json::json!({
                "type": "forward",
                "data": {
                    "forward_id": res, "title": title,
                    "preview": preview, "summary": summary
                }
            }));
            return;
        }
    }
    out.push(serde_json::json!({
        "type": "xml",
        "data": { "service_id": svc, "xml_payload": text }
    }));
}

fn decode_trans_elem(trans: &[u8], out: &mut Vec<serde_json::Value>) {
    let elem_type = f_u64(trans, 1).unwrap_or(0);
    if elem_type != 24 {
        return;
    }
    let val = match f_bytes(trans, 2) {
        Some(v) => v,
        None => return,
    };
    if val.len() < 4 {
        return;
    }
    let len = ((val[1] as usize) << 8) | (val[2] as usize);
    if val.len() < 3 + len {
        return;
    }
    let payload = &val[3..3 + len];
    let extra = payload;
    let inner = f_bytes(extra, 7).unwrap_or_default();
    let info = if inner.is_empty() {
        Vec::new()
    } else {
        f_bytes(&inner, 2).unwrap_or_default()
    };
    if info.is_empty() {
        return;
    }
    let mut file_name = String::new();
    let mut file_size = 0u64;
    let mut file_id = String::new();
    let mut file_hash = String::new();
    for (f, w, v, d) in fields(&info) {
        match (f, w) {
            (2, 2) => file_id = String::from_utf8_lossy(&d).to_string(),
            (3, 0) => file_size = v,
            (4, 2) => file_name = String::from_utf8_lossy(&d).to_string(),
            (57, 2) => file_hash = String::from_utf8_lossy(&d).to_string(),
            _ => {}
        }
    }
    if file_hash.is_empty() {
        file_hash = f_str(extra, 57).unwrap_or_default();
    }
    if file_name.is_empty() {
        return;
    }
    out.push(serde_json::json!({
        "type": "file",
        "data": {
            "file_id": file_id, "file_name": file_name,
            "file_size": file_size, "file_hash": file_hash
        }
    }));
}

fn decode_group_file(gf: &[u8], out: &mut Vec<serde_json::Value>) {
    let file_id = f_str(gf, 3).unwrap_or_default();
    let file_name = f_str(gf, 1).unwrap_or_default();
    let file_size = f_u64(gf, 2).unwrap_or(0);
    out.push(serde_json::json!({
        "type": "file",
        "data": {
            "file_id": file_id, "file_name": file_name,
            "file_size": file_size, "file_hash": ""
        }
    }));
}

fn decode_video_file(v: &[u8], out: &mut Vec<serde_json::Value>) {
    let resource_id = f_str(v, 1).unwrap_or_default();
    let width = f_u64(v, 16).unwrap_or(0);
    let height = f_u64(v, 17).unwrap_or(0);
    let duration = f_u64(v, 5).unwrap_or(0);
    out.push(serde_json::json!({
        "type": "video",
        "data": {
            "resource_id": resource_id, "temp_url": "",
            "width": width, "height": height, "duration": duration
        }
    }));
}

fn decode_src_msg(s: &[u8], out: &mut Vec<serde_json::Value>) {
    let seq = f_u64(s, 1).unwrap_or(0);
    let sender = f_u64(s, 2).unwrap_or(0);
    let time = f_u64(s, 3).unwrap_or(0);
    let mut segs: Vec<serde_json::Value> = Vec::new();
    for (f, w, _v, d) in fields(s) {
        if f == 5 && w == 2 {
            decode_elem(&d, &mut segs);
        }
    }
    // The quoted message's own routing head carries the display name QQ used
    // (group card first, then the C2C remark/name).
    let name = f_bytes(s, 9)
        .and_then(|src| {
            let head = f_bytes(&src, 1)?;
            if let Some(group) = f_bytes(&head, 8) {
                let card = f_str(&group, 4).unwrap_or_default();
                if !card.is_empty() {
                    return Some(card);
                }
            }
            if let Some(c2c) = f_bytes(&head, 7) {
                let n = f_str(&c2c, 6).unwrap_or_default();
                if !n.is_empty() {
                    return Some(n);
                }
            }
            None
        })
        .unwrap_or_default();
    out.push(serde_json::json!({
        "type": "reply",
        "data": {
            "message_seq": seq, "sender_id": sender,
            "sender_name": name, "time": time, "segments": segs
        }
    }));
}

fn decode_light_app(la: &[u8], out: &mut Vec<serde_json::Value>) {
    let raw = f_bytes(la, 1).unwrap_or_default();
    let text = match decompress_text(&raw) {
        Some(v) => v,
        None => return,
    };
    if let Ok(v) = serde_json::from_str::<serde_json::Value>(&text) {
        let app = v
            .get("app")
            .and_then(|x| x.as_str())
            .unwrap_or("")
            .to_string();
        if app == "com.tencent.multimsg" {
            let resid = v
                .pointer("/meta/detail/resid")
                .and_then(|x| x.as_str())
                .unwrap_or("");
            let source = v
                .pointer("/meta/detail/source")
                .and_then(|x| x.as_str())
                .unwrap_or("");
            let summary = v
                .pointer("/meta/detail/summary")
                .and_then(|x| x.as_str())
                .unwrap_or("");
            let preview: Vec<String> = v
                .pointer("/meta/detail/news")
                .and_then(|x| x.as_array())
                .map(|a| {
                    a.iter()
                        .filter_map(|n| n.get("text").and_then(|t| t.as_str()))
                        .map(|t| t.to_string())
                        .collect()
                })
                .unwrap_or_default();
            if !resid.is_empty() {
                out.push(serde_json::json!({
                    "type": "forward",
                    "data": {
                        "forward_id": resid, "title": source,
                        "preview": preview, "summary": summary
                    }
                }));
                return;
            }
        }
        out.push(serde_json::json!({
            "type": "light_app",
            "data": { "app_name": app, "json_payload": text }
        }));
    } else {
        out.push(serde_json::json!({
            "type": "light_app",
            "data": { "app_name": "", "json_payload": text }
        }));
    }
}

fn decode_common(ce: &[u8], out: &mut Vec<serde_json::Value>) {
    let svc = f_u64(ce, 1).unwrap_or(0);
    let biz = f_u64(ce, 3).unwrap_or(0);
    let pb = f_bytes(ce, 2).unwrap_or_default();
    match svc {
        33 => {
            if let Some(id) = f_u64(&pb, 1) {
                out.push(serde_json::json!({
                    "type": "face",
                    "data": { "face_id": id.to_string(), "is_large": false }
                }));
            }
        }
        37 => {
            let qsid = f_u64(&pb, 3).unwrap_or(0);
            if qsid > 0 {
                out.push(serde_json::json!({
                    "type": "face",
                    "data": { "face_id": qsid.to_string(), "is_large": true }
                }));
            }
        }
        45 if biz == 1 => {
            let content = f_str(&pb, 1).unwrap_or_default();
            if !content.is_empty() {
                out.push(serde_json::json!({
                    "type": "markdown",
                    "data": { "content": content }
                }));
            }
        }
        _ => {
            if matches!(biz, 10 | 20 | 11 | 21 | 12 | 22) {
                decode_msg_info(&pb, biz, out);
            }
        }
    }
}

fn decode_msg_info(pb: &[u8], biz: u64, out: &mut Vec<serde_json::Value>) {
    let body = match f_bytes(pb, 1) {
        Some(v) => v,
        None => return,
    };
    let index = match f_bytes(&body, 1) {
        Some(v) => v,
        None => return,
    };
    let info = match f_bytes(&index, 1) {
        Some(v) => v,
        None => return,
    };
    let file_name = f_str(&info, 4).unwrap_or_default();
    let width = f_u64(&info, 6).unwrap_or(0);
    let height = f_u64(&info, 7).unwrap_or(0);
    let duration = f_u64(&info, 8).unwrap_or(0);
    let uuid = f_str(&index, 2).unwrap_or_default();
    let resource_id = if uuid.is_empty() {
        file_name.clone()
    } else {
        uuid
    };
    let ext = f_bytes(pb, 2).unwrap_or_default();
    let pic = f_bytes(&ext, 1).unwrap_or_default();
    let pic_biz = f_u64(&pic, 1).unwrap_or(0);
    let pic_summary = f_str(&pic, 2).unwrap_or_default();
    let sub_type = if pic_biz == 1 { "sticker" } else { "normal" };
    let summary = if !pic_summary.is_empty() {
        pic_summary
    } else if pic_biz == 1 {
        "[动画表情]".to_string()
    } else {
        "[图片]".to_string()
    };
    match biz {
        10 | 20 => out.push(serde_json::json!({
            "type": "image",
            "data": {
                "resource_id": resource_id, "temp_url": "",
                "width": width, "height": height,
                "summary": summary, "sub_type": sub_type
            }
        })),
        12 | 22 => out.push(serde_json::json!({
            "type": "record",
            "data": { "resource_id": resource_id, "temp_url": "", "duration": duration }
        })),
        11 | 21 => out.push(serde_json::json!({
            "type": "video",
            "data": {
                "resource_id": resource_id, "temp_url": "",
                "width": width, "height": height, "duration": duration
            }
        })),
        _ => {}
    }
}

fn sub_body(content: &[u8]) -> &[u8] {
    if content.len() > PREFIX_0X2DC {
        &content[PREFIX_0X2DC..]
    } else {
        &[]
    }
}

fn u32_field(b: &[u8], field: u32) -> u32 {
    let mut out = 0;
    for_each_field(b, |f, w, v, _d| {
        if f == field && w == 0 {
            out = v as u32;
        }
    });
    out
}

fn bytes_field<'a>(b: &'a [u8], field: u32) -> &'a [u8] {
    let mut out: &[u8] = &[];
    for_each_field(b, |f, w, _v, d| {
        if f == field && w == 2 {
            out = d;
        }
    });
    out
}

// ---------------------------------------------------------------------------
// Group member change (33 / 34 / 85)
// ---------------------------------------------------------------------------

#[derive(Default)]
pub struct GroupChange {
    pub group_id: u32,
    pub member_uid: String,
    pub operator_uid: String,
    pub decrease_type: u32,
    pub increase_type: u32,
}

fn operator_uid_of(bytes: &[u8]) -> String {
    if bytes.is_empty() {
        return String::new();
    }
    // Nested OperatorInfo starts with tag 10 (field 1, length delimited).
    if bytes[0] == 10 {
        let mut uid = String::new();
        for_each_field(bytes, |f, w, _v, d| {
            if f != 1 || w != 2 {
                return;
            }
            for_each_field(d, |f2, w2, _v2, d2| {
                if f2 == 1 && w2 == 2 {
                    uid = String::from_utf8_lossy(d2).to_string();
                }
            });
        });
        return uid;
    }
    String::from_utf8_lossy(bytes).to_string()
}

pub fn decode_group_change(b: &[u8]) -> GroupChange {
    let mut out = GroupChange::default();
    for_each_field(b, |f, w, v, d| match (f, w) {
        (1, 0) => out.group_id = v as u32,
        (3, 2) => out.member_uid = String::from_utf8_lossy(d).to_string(),
        (4, 0) => out.decrease_type = v as u32,
        (5, 2) => out.operator_uid = operator_uid_of(d),
        (6, 0) => out.increase_type = v as u32,
        _ => {}
    });
    out
}

// ---------------------------------------------------------------------------
// Self join (85): its own message, operator UID sits on field 3
// ---------------------------------------------------------------------------

pub fn decode_self_join(b: &[u8]) -> GroupChange {
    let mut out = GroupChange::default();
    for_each_field(b, |f, w, v, d| match (f, w) {
        (1, 0) => out.group_id = v as u32,
        (3, 2) => out.operator_uid = String::from_utf8_lossy(d).to_string(),
        _ => {}
    });
    out
}

// ---------------------------------------------------------------------------
// Group join / invitation / invite (84 / 525 / 87)
// ---------------------------------------------------------------------------

#[derive(Default)]
pub struct GroupInviteInfo {
    pub group_id: u32,
    pub uid: String,
    pub target_uid: String,
}

pub fn decode_group_join(b: &[u8]) -> GroupInviteInfo {
    let mut out = GroupInviteInfo::default();
    for_each_field(b, |f, w, v, d| match (f, w) {
        (1, 0) => out.group_id = v as u32,
        (3, 2) => out.uid = String::from_utf8_lossy(d).to_string(),
        _ => {}
    });
    out
}

pub fn decode_group_invite(b: &[u8]) -> GroupInviteInfo {
    let mut out = GroupInviteInfo::default();
    for_each_field(b, |f, w, v, d| match (f, w) {
        (1, 0) => out.group_id = v as u32,
        (5, 2) => out.uid = String::from_utf8_lossy(d).to_string(),
        _ => {}
    });
    out
}

/// 525: invitation wrapper carries the real invite in `info.inner`.
///
/// `InvitationInner` is its own message: 1 groupUin, 5 targetUid, 6 invitorUid.
pub fn decode_group_invitation(b: &[u8]) -> GroupInviteInfo {
    let mut out = GroupInviteInfo::default();
    for_each_field(b, |f, w, _v, d| {
        if f != 2 || w != 2 {
            return;
        }
        let mut inner: &[u8] = &[];
        for_each_field(d, |f2, w2, _v2, d2| {
            if f2 == 1 && w2 == 2 {
                inner = d2;
            }
        });
        if inner.is_empty() {
            inner = d;
        }
        for_each_field(inner, |f2, w2, v2, d2| match (f2, w2) {
            (1, 0) => out.group_id = v2 as u32,
            (5, 2) => out.target_uid = String::from_utf8_lossy(d2).to_string(),
            (6, 2) => out.uid = String::from_utf8_lossy(d2).to_string(),
            _ => {}
        });
    });
    out
}

// ---------------------------------------------------------------------------
// Friend request / friend recall (0x210)
// ---------------------------------------------------------------------------

#[derive(Default)]
pub struct PushFriendRequest {
    pub uid: String,
    pub message: String,
}

pub fn decode_friend_request(b: &[u8]) -> PushFriendRequest {
    let mut out = PushFriendRequest::default();
    let mut info: &[u8] = &[];
    for_each_field(b, |f, w, _v, d| {
        if f == 1 && w == 2 {
            info = d;
        }
    });
    if info.is_empty() {
        return out;
    }
    // FriendRequestInfo: 2 sourceUid, 5 newSource, 10 message.
    let mut source = String::new();
    let mut new_source = String::new();
    for_each_field(info, |f, w, _v, d| match (f, w) {
        (2, 2) => source = String::from_utf8_lossy(d).to_string(),
        (5, 2) => new_source = String::from_utf8_lossy(d).to_string(),
        (10, 2) => out.message = String::from_utf8_lossy(d).to_string(),
        _ => {}
    });
    out.uid = if new_source.is_empty() {
        source
    } else {
        new_source
    };
    out
}

#[derive(Default)]
pub struct FriendRecallInfo {
    pub peer_uid: String,
    pub seq: u32,
    pub msg_id: u32,
    pub time: u32,
}

pub fn decode_friend_recall(b: &[u8], by_self: bool) -> FriendRecallInfo {
    let mut out = FriendRecallInfo::default();
    let mut info: &[u8] = &[];
    let mut head: &[u8] = &[];
    for_each_field(b, |f, w, _v, d| {
        if f == 1 && w == 2 {
            info = d;
        }
        if f == 2 && w == 2 {
            head = d;
        }
    });
    if info.is_empty() {
        return out;
    }
    for_each_field(info, |f, w, v, d| match (f, w) {
        (1, 2) => {
            if !by_self {
                out.peer_uid = String::from_utf8_lossy(d).to_string();
            }
        }
        (2, 2) => {
            if by_self {
                out.peer_uid = String::from_utf8_lossy(d).to_string();
            }
        }
        (3, 0) | (5, 0) => {
            if out.time == 0 {
                out.time = v as u32;
            }
        }
        (4, 0) | (6, 0) => {
            let id = (v & 0xFFFF_FFFF) as u32;
            if out.msg_id == 0 {
                out.msg_id = id;
            }
        }
        _ => {}
    });
    // The recalled message's own head follows as field 2: field 5 is the
    // conversation sequence, field 6 the original timestamp. The content
    // block carries the recall notice alone; the sequence sits in the head.
    for_each_field(head, |f, w, v, _d| match (f, w) {
        (5, 0) => out.seq = v as u32,
        (6, 0) => {
            if out.time == 0 {
                out.time = v as u32;
            }
        }
        _ => {}
    });
    out
}

// ---------------------------------------------------------------------------
// 0x2DC: recall / reaction / poke
// ---------------------------------------------------------------------------

#[derive(Default)]
pub struct GroupRecallInfo {
    pub group_id: u32,
    pub operator_uid: String,
    pub author_uid: String,
    pub seq: u32,
    pub time: u32,
}

pub fn decode_group_recall(content: &[u8]) -> GroupRecallInfo {
    let mut out = GroupRecallInfo::default();
    let payload = sub_body(content);
    if payload.is_empty() {
        return out;
    }
    out.group_id = u32_field(payload, 4);
    let recall = bytes_field(payload, 11);
    if recall.is_empty() {
        return out;
    }
    for_each_field(recall, |f, w, _v, d| match (f, w) {
        (1, 2) => out.operator_uid = String::from_utf8_lossy(d).to_string(),
        (3, 2) => {
            for_each_field(d, |f2, w2, v2, d2| match (f2, w2) {
                (1, 0) => out.seq = v2 as u32,
                (2, 0) => out.time = v2 as u32,
                (6, 2) => out.author_uid = String::from_utf8_lossy(d2).to_string(),
                _ => {}
            });
        }
        _ => {}
    });
    out
}

#[derive(Default)]
pub struct GroupReactionInfo {
    pub group_id: u32,
    pub operator_uid: String,
    pub code: String,
    pub count: u32,
    pub is_add: bool,
    pub seq: u32,
}

pub fn decode_group_reaction(content: &[u8]) -> GroupReactionInfo {
    let mut out = GroupReactionInfo::default();
    out.is_add = true;
    let payload = sub_body(content);
    if payload.is_empty() || u32_field(payload, 13) != REACTION_DISCRIMINATOR {
        return out;
    }
    out.group_id = u32_field(payload, 4);
    let mut data: &[u8] = &[];
    for_each_field(payload, |f, w, _v, d| {
        if f == 44 && w == 2 {
            data = d;
        }
    });
    if data.is_empty() {
        return out;
    }
    // 44 -> 1 -> 1 -> { 2: target, 3: content }
    let mut inner: &[u8] = &[];
    for_each_field(data, |f, w, _v, d| {
        if f == 1 && w == 2 {
            for_each_field(d, |f2, w2, _v2, d2| {
                if f2 == 1 && w2 == 2 {
                    inner = d2;
                }
            });
        }
    });
    if inner.is_empty() {
        return out;
    }
    for_each_field(inner, |f, w, _v, d| match (f, w) {
        (2, 2) => out.seq = u32_field(d, 1),
        (3, 2) => {
            for_each_field(d, |f2, w2, v2, d2| match (f2, w2) {
                (1, 2) => out.code = String::from_utf8_lossy(d2).to_string(),
                (2, 0) => out.count = v2 as u32,
                (3, 0) => out.is_add = v2 == 1,
                (4, 2) => out.operator_uid = String::from_utf8_lossy(d2).to_string(),
                _ => {}
            });
        }
        _ => {}
    });
    out
}

#[derive(Default)]
pub struct GroupNudgeInfo {
    pub group_id: u32,
    pub sender_uin: u64,
    pub target_uin: u64,
    pub action: String,
    pub suffix: String,
    pub action_img: String,
}

pub fn decode_group_nudge(content: &[u8]) -> GroupNudgeInfo {
    let mut out = GroupNudgeInfo::default();
    let payload = sub_body(content);
    if payload.is_empty() {
        return out;
    }
    out.group_id = u32_field(payload, 4);
    let tip = bytes_field(payload, 26);
    if tip.is_empty() || u32_field(tip, 1) != GREY_TIP_POKE {
        return out;
    }
    for_each_field(tip, |f, w, _v, d| {
        if f != 7 || w != 2 {
            return;
        }
        let mut name = String::new();
        let mut value = String::new();
        for_each_field(d, |f2, w2, _v2, d2| match (f2, w2) {
            (1, 2) => name = String::from_utf8_lossy(d2).to_string(),
            (2, 2) => value = String::from_utf8_lossy(d2).to_string(),
            _ => {}
        });
        match name.as_str() {
            "uin_str1" => out.sender_uin = value.trim().parse().unwrap_or(0),
            "uin_str2" => out.target_uin = value.trim().parse().unwrap_or(0),
            "action_str" => out.action = value,
            "suffix_str" => out.suffix = value,
            "action_img_url" => out.action_img = value,
            _ => {}
        }
    });
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hex(s: &str) -> Vec<u8> {
        (0..s.len())
            .step_by(2)
            .map(|i| u8::from_str_radix(&s[i..i + 2], 16).unwrap())
            .collect()
    }

    // Live 0x2DC subType=16 (emoji reaction) from group 1141584193.
    const REACTION: &str = "440b3141100051082420c1e2aca0046823e2023e0a3c0a3a0802120c0828100118042204080410011a280a063132383531321002180128012218755f59326e714e6642563435665a664133674e5754704551880300b00300";
    // Live 0x2DC subType=17 (group recall) for sequence 40.
    const RECALL: &str = "440b3141110088080720c1e2aca0045a670a18755f59326e714e6642563435665a664133674e57547045511a28082810c6e7d7d9061800200028003218755f59326e714e6642563435665a664133674e57547045512a020800300038004a1908011215e5b9b6e59d8fe7ac91e4ba86e4b880e4b88be38082a80228b802f7eecaf90880032e880300b003c6e7d7d906";
    // Live 0x2DC subType=20 grey tip carrying a poke.
    const NUDGE: &str = "438393ad1402cd081420ada78e9c046813d201a005080c10a508180730ec083a0d0a096e69636b5f7374723112003a0d0a096e69636b5f7374723212003a160a0875696e5f73747231120a333635353137363231373a160a0875696e5f73747232120a333739343631373339363a0e0a09747970655f737472321201303a270a0a7375666669785f7374721219e79a84e280a6e280a6e59d8fe89b8be4b88de8aeb8e68b8d213a170a0a616374696f6e5f7374721209e68b8de4ba86e68b8d3a4c0a0e616374696f6e5f696d675f75726c123a687474703a2f2f7469616e7175616e2e6774696d672e636e2f6e75646765616374696f6e2f6974656d2f312f65787072657373696f6e2e6a70673a480a076a705f73747231123d68747470733a2f2f7a622e7669702e71712e636f6d2f76322f70616765732f6e756467654d616c6c3f5f77763d3226616d703b616374696f6e49643d3142d5023c6774697020616c69676e3d2263656e746572223e203c71712075696e3d22755f54324435394c5154356763772d365737744f546b44772220636f6c3d223122206e6d3d2222202f3e203c696d67207372633d22687474703a2f2f7469616e7175616e2e6774696d672e636e2f6e75646765616374696f6e2f6974656d2f312f65787072657373696f6e2e6a706722206a703d2268747470733a2f2f7a622e7669702e71712e636f6d2f76322f70616765732f6e756467654d616c6c3f5f77763d3226616d703b616374696f6e49643d3122202f3e203c6e6f72207478743d22e68b8de4ba86e68b8d222f3e203c71712075696e3d22755f59326e714e6642563435665a664133674e57547045512220636f6c3d223122206e6d3d22222074703d2230222f3e203c6e6f72207478743d22e79a84e280a6e280a6e59d8fe89b8be4b88de8aeb8e68b8d21222f3e203c2f677469703e50c9c085dc03a802bb25b802b7dba95c8003fb168803009003c9c085dc03b003cfaed7d906";

    #[test]
    fn decodes_group_reaction() {
        let r = decode_group_reaction(&hex(REACTION));
        assert_eq!(r.group_id, 1141584193);
        assert_eq!(r.code, "128512");
        assert_eq!(r.count, 2);
        assert!(r.is_add);
        assert_eq!(r.seq, 40);
        assert_eq!(r.operator_uid, "u_Y2nqNfBV45fZfA3gNWTpEQ");
    }

    #[test]
    fn decodes_group_recall() {
        let r = decode_group_recall(&hex(RECALL));
        assert_eq!(r.group_id, 1141584193);
        assert_eq!(r.seq, 40);
        assert_eq!(r.time, 1798697926);
        assert_eq!(r.operator_uid, "u_Y2nqNfBV45fZfA3gNWTpEQ");
        assert_eq!(r.author_uid, "u_Y2nqNfBV45fZfA3gNWTpEQ");
    }

    #[test]
    fn decodes_group_file_elem() {
        // Live transElem payload from a real group file upload.
        let payload = hex("01008f0806120970726f62652e7478741a063131427974653a781276086612252f63653738303462362d653435392d343333332d613439322d333561386431633731383233180b220970726f62652e74787428003a00422035393462343261356139386439653034633066333636653737623462323139644a18080012147eb2beec85869c04c0ab10d57d7fae4fc17199dc");
        let mut trans = Vec::new();
        bytes(2, &payload, &mut trans);
        let mut elem = Vec::new();
        bytes(5, &trans, &mut elem);
        let mut rich = Vec::new();
        bytes(2, &elem, &mut rich);
        let file = decode_group_file_elem(&rich).expect("file elem");
        assert_eq!(file.file_name, "probe.txt");
        assert_eq!(file.file_size, 11);
        assert_eq!(file.file_id, "/ce7804b6-e459-4333-a492-35a8d1c71823");
    }

    #[test]
    fn decodes_group_nudge() {
        let n = decode_group_nudge(&hex(NUDGE));
        assert_eq!(n.group_id, 1132696493);
        assert_eq!(n.sender_uin, 3655176217);
        assert_eq!(n.target_uin, 3794617396);
        assert_eq!(n.action, "拍了拍");
        assert!(n
            .action_img
            .starts_with("http://tianquan.gtimg.cn/nudgeaction/"));
    }
}

// ---------------------------------------------------------------------------
// Remaining Milky event sources
// ---------------------------------------------------------------------------

pub const PKG_GROUP_ADMIN_CHANGED: u32 = 44;
pub const PKG_PRIVATE_FILE_MESSAGE: u32 = 529;
pub const SUB_0X210_FRIEND_POKE: u32 = 290;
pub const SUB_0X2DC_GROUP_MUTE: u32 = 12;
pub const SUB_0X2DC_GROUP_ESSENCE: u32 = 21;
pub const SUBTYPE16_GROUP_NAME_CHANGE: u32 = 12;

/// field 13 of a 0x2DC payload tells subtype 16 apart (title / name / reaction).
pub fn notify_discriminator(content: &[u8]) -> u32 {
    u32_field(sub_body(content), 13)
}

#[derive(Default)]
pub struct GroupMuteInfo {
    pub group_id: u32,
    pub target_uid: String,
    pub operator_uid: String,
    pub duration: u32,
    pub timestamp: u32,
}

fn parse_group_mute(b: &[u8]) -> GroupMuteInfo {
    let mut out = GroupMuteInfo::default();
    for_each_field(b, |f, w, v, d| match (f, w) {
        (1, 0) => out.group_id = v as u32,
        (4, 2) => out.operator_uid = String::from_utf8_lossy(d).to_string(),
        (5, 2) => {
            for_each_field(d, |f2, w2, v2, d2| match (f2, w2) {
                (1, 0) => out.timestamp = v2 as u32,
                (3, 2) => {
                    for_each_field(d2, |f3, w3, v3, d3| match (f3, w3) {
                        (1, 2) => out.target_uid = String::from_utf8_lossy(d3).to_string(),
                        (2, 0) => out.duration = v3 as u32,
                        _ => {}
                    });
                }
                _ => {}
            });
        }
        _ => {}
    });
    out
}

/// Subtype 12 is parsed from the raw content; other layouts carry the 7-byte
/// prefix, so try both layouts in order.
pub fn decode_group_mute(content: &[u8]) -> GroupMuteInfo {
    let direct = parse_group_mute(content);
    if direct.group_id > 0 {
        return direct;
    }
    parse_group_mute(sub_body(content))
}

#[derive(Default)]
pub struct GroupNameInfo {
    pub group_id: u32,
    pub operator_uid: String,
    pub name: String,
}

pub fn decode_group_name_change(content: &[u8]) -> GroupNameInfo {
    let payload = sub_body(content);
    let mut out = GroupNameInfo::default();
    out.group_id = u32_field(payload, 4);
    out.operator_uid = String::from_utf8_lossy(bytes_field(payload, 21)).to_string();
    let param = bytes_field(payload, 5);
    if !param.is_empty() {
        out.name = String::from_utf8_lossy(bytes_field(param, 2)).to_string();
    }
    out
}

#[derive(Default)]
pub struct GroupEssenceInfo {
    pub group_id: u32,
    pub operator_uin: u64,
    pub sender_uin: u64,
    pub msg_seq: u64,
    pub is_set: bool,
}

pub fn decode_group_essence(content: &[u8]) -> GroupEssenceInfo {
    let payload = sub_body(content);
    let mut out = GroupEssenceInfo::default();
    out.group_id = u32_field(payload, 4);
    let ess = bytes_field(payload, 33);
    if ess.is_empty() {
        return out;
    }
    let mut set_flag = 0u32;
    let mut set_flag2 = 0u32;
    let mut seq = 0u64;
    let mut seq2 = 0u64;
    for_each_field(ess, |f, w, v, _d| {
        if w != 0 {
            return;
        }
        match f {
            1 => out.group_id = v as u32,
            2 => seq = v,
            4 => set_flag = v as u32,
            5 => out.sender_uin = v,
            6 => out.operator_uin = v,
            8 => seq2 = v,
            11 => set_flag2 = v as u32,
            _ => {}
        }
    });
    out.msg_seq = if seq > 0 { seq } else { seq2 };
    out.is_set = if set_flag > 0 {
        set_flag == 1
    } else {
        set_flag2 == 1
    };
    out
}

#[derive(Default)]
pub struct GroupAdminInfo {
    pub group_id: u32,
    pub admin_uid: String,
    pub is_set: bool,
}

pub fn decode_group_admin(content: &[u8]) -> GroupAdminInfo {
    let mut out = GroupAdminInfo::default();
    for_each_field(content, |f, w, v, d| match (f, w) {
        (1, 0) => out.group_id = v as u32,
        (4, 2) => {
            for_each_field(d, |f2, w2, _v2, d2| match (f2, w2) {
                (1, 2) => {
                    out.admin_uid = String::from_utf8_lossy(bytes_field(d2, 1)).to_string();
                    out.is_set = false;
                }
                (2, 2) => {
                    out.admin_uid = String::from_utf8_lossy(bytes_field(d2, 1)).to_string();
                    out.is_set = true;
                }
                _ => {}
            });
        }
        _ => {}
    });
    out
}

#[derive(Default)]
pub struct GroupFileInfo {
    pub file_name: String,
    pub file_size: u64,
    pub file_id: String,
}

/// A group message that carries a file element.
///
/// Live layout: elem field 5 (transElem) -> field 2 payload, prefixed with four
/// bytes, then `GroupFileExtra` (2 fileName, 3 display, 7 inner) whose inner
/// field 2 holds the file info (2 fileId, 3 size, 4 name, 8 hash).
pub fn decode_group_file_elem(rich: &[u8]) -> Option<GroupFileInfo> {
    let mut out: Option<GroupFileInfo> = None;
    for_each_field(rich, |f, w, _v, d| {
        if f != 2 || w != 2 {
            return;
        }
        let trans = bytes_field(d, 5);
        if trans.is_empty() {
            return;
        }
        let payload = bytes_field(trans, 2);
        if payload.len() <= 6 {
            return;
        }
        // The payload carries a short header before `GroupFileExtra`; its
        // length is not documented, so try the plausible offsets and keep the
        // first one that yields a file name.
        let mut found: Option<GroupFileInfo> = None;
        for skip in [5usize, 4, 6, 3, 7, 0] {
            if payload.len() <= skip + 2 {
                continue;
            }
            let extra = &payload[skip..];
            let mut file = GroupFileInfo {
                file_name: String::from_utf8_lossy(bytes_field(extra, 2)).to_string(),
                ..Default::default()
            };
            let inner = bytes_field(extra, 7);
            let info = if inner.is_empty() {
                &[][..]
            } else {
                bytes_field(inner, 2)
            };
            if !info.is_empty() {
                for_each_field(info, |f2, w2, v2, d2| match (f2, w2) {
                    (2, 2) => file.file_id = String::from_utf8_lossy(d2).to_string(),
                    (3, 0) => file.file_size = v2,
                    (4, 2) => {
                        if file.file_name.is_empty() {
                            file.file_name = String::from_utf8_lossy(d2).to_string();
                        }
                    }
                    _ => {}
                });
            }
            let plausible = file.file_name.contains('.')
                && file
                    .file_name
                    .chars()
                    .all(|c| c.is_ascii_graphic() || c == ' ');
            if plausible {
                found = Some(file);
                break;
            }
        }
        if let Some(file) = found {
            out = Some(file);
        }
    });
    out
}

#[derive(Default)]
pub struct PrivateFileInfo {
    pub file_name: String,
    pub file_id: String,
    pub file_hash: String,
    pub file_size: u64,
}

pub fn decode_private_file(content: &[u8]) -> PrivateFileInfo {
    let mut out = PrivateFileInfo::default();
    // Live layout: content field 1 -> {3 fileId, 5 name, 6 size, 57 hash}
    let info = bytes_field(content, 1);
    if info.is_empty() {
        return out;
    }
    for_each_field(info, |f, w, v, d| match (f, w) {
        (3, 2) => out.file_id = String::from_utf8_lossy(d).to_string(),
        (5, 2) => out.file_name = String::from_utf8_lossy(d).to_string(),
        (6, 0) => out.file_size = v,
        (57, 2) => out.file_hash = String::from_utf8_lossy(d).to_string(),
        _ => {}
    });
    out
}

#[derive(Default)]
pub struct FriendPokeInfo {
    pub sender_uin: u64,
    pub target_uin: u64,
    pub action: String,
    pub suffix: String,
    pub action_img: String,
}

pub fn decode_friend_poke(content: &[u8]) -> FriendPokeInfo {
    let mut out = FriendPokeInfo::default();
    if u32_field(content, 1) != GREY_TIP_POKE {
        return out;
    }
    for_each_field(content, |f, w, _v, d| {
        if f != 7 || w != 2 {
            return;
        }
        let mut name = String::new();
        let mut value = String::new();
        for_each_field(d, |f2, w2, _v2, d2| match (f2, w2) {
            (1, 2) => name = String::from_utf8_lossy(d2).to_string(),
            (2, 2) => value = String::from_utf8_lossy(d2).to_string(),
            _ => {}
        });
        match name.as_str() {
            "uin_str1" => out.sender_uin = value.trim().parse().unwrap_or(0),
            "uin_str2" => out.target_uin = value.trim().parse().unwrap_or(0),
            "action_str" => out.action = value,
            "suffix_str" => out.suffix = value,
            "action_img_url" => out.action_img = value,
            _ => {}
        }
    });
    out
}
