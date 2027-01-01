//! QQ web CGI support (announcements, essence, cookies, CSRF) implemented in-process.
//!
//! This is the Rust replacement for the former `scripts/notice.py` helper. HTTP,
//! redirects, cookies, form/query encoding and HTML entity decoding are delegated
//! to mature crates; serde derives handle the JSON request/response shapes.

use html_escape::decode_html_entities;
use reqwest::blocking::Client;
use reqwest::cookie::{CookieStore, Jar};
use reqwest::header::USER_AGENT;
use reqwest::Url;
use serde::de::{self, Deserializer, IgnoredAny, MapAccess, SeqAccess, Visitor};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::HashSet;
use std::fmt;
use std::marker::PhantomData;
use std::sync::Arc;
use std::time::Duration;

const UA: &str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) QQ/9.9.0";
const REFERER_MANNOUNCE: &str = "https://web.qun.qq.com/mannounce/index.html?_wv=1031&_bid=148";
const REFERER_DIGEST: &str = "https://qun.qq.com/mannounce/index.html?_wv=1031&_bid=148";
const TIMEOUT: Duration = Duration::from_secs(20);

/// One web-CGI action, with typed parameters so callers pass fields directly.
pub(crate) enum NoticeAction {
    Cookies {
        domain: String,
    },
    Csrf,
    List {
        group_id: u32,
        start: i64,
        count: i64,
    },
    Send {
        group_id: u32,
        content: String,
        pinned: i64,
        notice_type: i64,
    },
    Delete {
        group_id: u32,
        notice_id: String,
    },
    Essence {
        group_id: u32,
        page_index: i64,
        page_size: i64,
    },
}

/// Run one web-CGI action using the session material fetched from the QQ process.
pub(crate) fn execute(
    uin: u64,
    client_key: &str,
    key_index: u32,
    pskey_hint: &str,
    action: NoticeAction,
) -> Result<Value, String> {
    let domain = match &action {
        NoticeAction::Cookies { domain } if !domain.is_empty() => domain.clone(),
        _ => "qun.qq.com".to_string(),
    };
    let session = Session::open(uin, client_key, key_index, pskey_hint, &domain)?;

    match action {
        NoticeAction::Cookies { .. } => {
            let cookie = session
                .jar
                .cookies(&session.cookie_url)
                .and_then(|value| value.to_str().ok().map(str::to_string))
                .unwrap_or_default();
            to_value(CookiesResponse { cookies: cookie })
        }
        NoticeAction::Csrf => {
            require_skey(&session)?;
            to_value(CsrfResponse {
                token: bkn(&session.skey),
            })
        }
        NoticeAction::List {
            group_id,
            start,
            count,
        } => do_list(&session, group_id, start, count),
        NoticeAction::Send {
            group_id,
            content,
            pinned,
            notice_type,
        } => do_send(&session, group_id, content, pinned, notice_type),
        NoticeAction::Delete {
            group_id,
            notice_id,
        } => do_delete(&session, group_id, &notice_id),
        NoticeAction::Essence {
            group_id,
            page_index,
            page_size,
        } => do_essence(&session, group_id, page_index, page_size),
    }
}

/// QQ's bkn calculation (djb2 variant, 31-bit result).
pub(crate) fn bkn(key: &str) -> u32 {
    let mut h: u64 = 5381;
    for ch in key.chars() {
        h = (h + (h << 5) + ch as u64) & 0xffff_ffff;
    }
    (h & 0x7fff_ffff) as u32
}

fn require_skey(session: &Session) -> Result<(), String> {
    if session.skey.is_empty() {
        Err("ptlogin2 jump returned no skey".to_string())
    } else {
        Ok(())
    }
}

fn url_bkn(session: &Session) -> String {
    let key = if session.pskey.is_empty() {
        &session.skey
    } else {
        &session.pskey
    };
    bkn(key).to_string()
}

struct Session {
    client: Client,
    jar: Arc<Jar>,
    cookie_url: Url,
    skey: String,
    pskey: String,
}

fn build_client(jar: Arc<Jar>) -> Result<Client, String> {
    Client::builder()
        .cookie_provider(jar)
        .redirect(reqwest::redirect::Policy::limited(8))
        .timeout(TIMEOUT)
        .build()
        .map_err(|e| format!("build http client failed: {}", e.without_url()))
}

impl Session {
    fn open(
        uin: u64,
        client_key: &str,
        key_index: u32,
        pskey_hint: &str,
        domain: &str,
    ) -> Result<Session, String> {
        let jar = Arc::new(Jar::default());
        let client = build_client(jar.clone())?;

        let cookie_url = Url::parse(&format!("https://{domain}/"))
            .map_err(|e| format!("bad domain {domain}: {e}"))?;
        let mut jump = Url::parse("https://ssl.ptlogin2.qq.com/jump")
            .map_err(|e| format!("bad jump url: {e}"))?;
        let u1 = format!("https://{domain}/{uin}/infocenter");
        jump.query_pairs_mut()
            .append_pair("ptlang", "1033")
            .append_pair("clientuin", &uin.to_string())
            .append_pair("clientkey", client_key)
            .append_pair("u1", &u1)
            .append_pair("keyindex", &key_index.to_string());

        client
            .get(jump.clone())
            .header(USER_AGENT, UA)
            .header("Accept", "*/*")
            .send()
            .map_err(|e| {
                format!(
                    "request {} failed: {}",
                    redact_url(jump.as_str()),
                    e.without_url()
                )
            })?;

        let cookie_header = jar
            .cookies(&cookie_url)
            .and_then(|value| value.to_str().ok().map(str::to_string))
            .unwrap_or_default();
        let skey = cookie_value(&cookie_header, "skey").unwrap_or_default();
        let jar_pskey = cookie_value(&cookie_header, "p_skey").filter(|value| !value.is_empty());
        let pskey = jar_pskey.clone().unwrap_or_else(|| pskey_hint.to_string());
        if jar_pskey.is_none() && !pskey.is_empty() {
            jar.add_cookie_str(&format!("p_skey={pskey}; Path=/"), &cookie_url);
        }

        Ok(Session {
            client,
            jar,
            cookie_url,
            skey,
            pskey,
        })
    }

    fn get(&self, url: Url, referer: Option<&str>) -> Result<String, String> {
        let mut request = self
            .client
            .get(url.clone())
            .header(USER_AGENT, UA)
            .header("Accept", "*/*");
        if let Some(referer) = referer {
            request = request.header("Referer", referer);
        }
        let response = request.send().map_err(|e| {
            format!(
                "request {} failed: {}",
                redact_url(url.as_str()),
                e.without_url()
            )
        })?;
        let status = response.status();
        let body = response.text().map_err(|e| {
            format!(
                "read {} failed: {}",
                redact_url(url.as_str()),
                e.without_url()
            )
        })?;
        if !status.is_success() {
            return Err(format!(
                "HTTP {} for {}",
                status.as_u16(),
                redact_url(url.as_str())
            ));
        }
        Ok(body)
    }

    fn post(
        &self,
        url: Url,
        form: &[(&str, String)],
        referer: Option<&str>,
    ) -> Result<String, String> {
        let mut request = self
            .client
            .post(url.clone())
            .header(USER_AGENT, UA)
            .header("Accept", "*/*")
            .form(form);
        if let Some(referer) = referer {
            request = request.header("Referer", referer);
        }
        let response = request.send().map_err(|e| {
            format!(
                "request {} failed: {}",
                redact_url(url.as_str()),
                e.without_url()
            )
        })?;
        let status = response.status();
        let body = response.text().map_err(|e| {
            format!(
                "read {} failed: {}",
                redact_url(url.as_str()),
                e.without_url()
            )
        })?;
        if !status.is_success() {
            return Err(format!(
                "HTTP {} for {}",
                status.as_u16(),
                redact_url(url.as_str())
            ));
        }
        Ok(body)
    }
}

fn do_list(session: &Session, group_id: u32, start: i64, count: i64) -> Result<Value, String> {
    require_skey(session)?;
    let mut url = Url::parse("https://web.qun.qq.com/cgi-bin/announce/list_announce")
        .map_err(|e| format!("bad list url: {e}"))?;
    let bkn_value = url_bkn(session);
    url.query_pairs_mut().append_pair("bkn", &bkn_value);

    let form = [
        ("qid", group_id.to_string()),
        ("bkn", bkn(&session.skey).to_string()),
        ("ft", "23".to_string()),
        ("s", start.to_string()),
        ("n", count.to_string()),
        ("i", "1".to_string()),
        ("ni", "1".to_string()),
    ];
    let body = session.post(url, &form, Some(REFERER_MANNOUNCE))?;
    let response: AnnounceResponse = parse_json(&body)?;
    if response.ec != 0 {
        return Err(format!(
            "list_announce ec={} em={}",
            response.ec, response.em
        ));
    }
    to_value(AnnouncementsResponse {
        announcements: build_announcements(response),
    })
}

fn do_send(
    session: &Session,
    group_id: u32,
    content: String,
    pinned: i64,
    notice_type: i64,
) -> Result<Value, String> {
    require_skey(session)?;
    let settings = Settings {
        is_show_edit_card: 1,
        tip_window_type: 1,
        confirm_required: 1,
    };
    let settings =
        serde_json::to_string(&settings).map_err(|e| format!("encode settings failed: {e}"))?;
    let endpoint = if notice_type == 20 {
        "add_qun_instruction"
    } else {
        "add_qun_notice"
    };

    let mut url = Url::parse(&format!(
        "https://web.qun.qq.com/cgi-bin/announce/{endpoint}"
    ))
    .map_err(|e| format!("bad send url: {e}"))?;
    let bkn_value = url_bkn(session);
    url.query_pairs_mut().append_pair("bkn", &bkn_value);

    let form = [
        ("qid", group_id.to_string()),
        ("bkn", bkn(&session.skey).to_string()),
        ("text", content),
        ("pinned", pinned.to_string()),
        ("type", notice_type.to_string()),
        ("settings", settings),
    ];
    let body = session.post(url, &form, None)?;
    let response: EcResponse = parse_json(&body)?;
    check_ec(response.ec, &response.em, "send notice")?;
    let notice_id = if truthy(&response.fid) {
        response.fid
    } else {
        Value::String(String::new())
    };
    to_value(SendResponse { notice_id })
}

fn do_delete(session: &Session, group_id: u32, notice_id: &str) -> Result<Value, String> {
    require_skey(session)?;
    let mut url = Url::parse("https://web.qun.qq.com/cgi-bin/announce/del_feed")
        .map_err(|e| format!("bad delete url: {e}"))?;
    let bkn_value = url_bkn(session);
    url.query_pairs_mut().append_pair("bkn", &bkn_value);
    let form = [
        ("qid", group_id.to_string()),
        ("bkn", bkn(&session.skey).to_string()),
        ("fid", notice_id.to_string()),
    ];
    let body = session.post(url, &form, None)?;
    let response: EcResponse = parse_json(&body)?;
    check_ec(response.ec, &response.em, "delete notice")?;
    Ok(Value::Null)
}

fn do_essence(
    session: &Session,
    group_id: u32,
    page_index: i64,
    page_size: i64,
) -> Result<Value, String> {
    require_skey(session)?;
    let page_limit = page_size.clamp(1, 50);
    let bkn_value = url_bkn(session);

    let mut url = Url::parse("https://qun.qq.com/cgi-bin/group_digest/digest_list")
        .map_err(|e| format!("bad essence url: {e}"))?;
    url.query_pairs_mut()
        .append_pair("bkn", &bkn_value)
        .append_pair("page_start", &page_index.to_string())
        .append_pair("page_limit", &page_limit.to_string())
        .append_pair("group_code", &group_id.to_string());

    let body = session.get(url, Some(REFERER_DIGEST))?;
    let response: DigestResponse = parse_json(&body)?;
    if response.retcode != 0 {
        return Err(format!(
            "digest_list retcode={} retmsg={}",
            response.retcode, response.retmsg
        ));
    }
    let data = response.data.unwrap_or_default();
    let is_end = data.is_end;
    to_value(EssenceResponse {
        messages: build_essence(data, group_id),
        is_end,
    })
}

fn check_ec(ec: i64, em: &str, what: &str) -> Result<(), String> {
    if ec == 0 {
        Ok(())
    } else {
        Err(format!("{what} ec={ec} em={em}"))
    }
}

fn build_announcements(response: AnnounceResponse) -> Vec<Announcement> {
    let mut out = Vec::new();
    let mut seen = HashSet::new();
    for (new_members, items) in [(false, response.feeds), (true, response.inst)] {
        for item in items {
            let FeedItem {
                fid,
                u,
                pubt,
                pinned,
                kind,
                msg,
            } = item;
            let msg = msg.unwrap_or_default();
            if fid.is_empty() || !seen.insert(fid.clone()) {
                continue;
            }
            let images = msg
                .pics
                .into_iter()
                .filter(|pic| !pic.id.is_empty())
                .map(|pic| AnnouncementImage {
                    url: notice_image_url(&pic.id),
                    id: pic.id,
                    width: pic.w,
                    height: pic.h,
                })
                .collect();
            out.push(Announcement {
                notice_id: fid,
                sender_id: u,
                publish_time: pubt,
                content: html_unescape(&msg.text),
                images,
                pinned,
                kind,
                send_to_new_members: new_members,
            });
        }
    }
    out
}

fn build_essence(data: DigestData, group_id: u32) -> Vec<EssenceMessage> {
    let mut out = Vec::new();
    for item in data.msg_list {
        let DigestItem {
            group_code,
            msg_seq,
            sender_time,
            sender_uin,
            sender_nick,
            add_digest_uin,
            add_digest_nick,
            add_digest_time,
            msg_content,
        } = item;
        let mut segments = Vec::new();
        for content in msg_content {
            if !content.text.is_empty() {
                segments.push(Segment::Text(TextSegment {
                    text: html_unescape(&content.text),
                }));
            } else if !content.image_url.is_empty() {
                segments.push(Segment::Image(ImageSegment {
                    resource_id: content.image_url.clone(),
                    temp_url: content.image_url,
                    width: 0,
                    height: 0,
                    summary: String::new(),
                    sub_type: "normal".to_string(),
                }));
            } else if !content.file_name.is_empty() {
                segments.push(Segment::File(FileSegment {
                    file_id: content.file_id,
                    file_name: content.file_name,
                    file_size: content.file_size,
                }));
            }
        }
        let group = if group_code == 0 {
            group_id as i64
        } else {
            group_code
        };
        out.push(EssenceMessage {
            group_id: group,
            message_seq: msg_seq,
            message_time: sender_time,
            sender_id: sender_uin,
            sender_name: sender_nick,
            operator_id: add_digest_uin,
            operator_name: add_digest_nick,
            operation_time: add_digest_time,
            segments,
        });
    }
    out
}

fn parse_json<T: serde::de::DeserializeOwned>(body: &str) -> Result<T, String> {
    serde_json::from_str(body).map_err(|e| {
        let mut preview = body.chars().take(200).collect::<String>();
        if body.chars().count() > 200 {
            preview.push('…');
        }
        format!("invalid json response: {e}: {preview}")
    })
}

fn to_value<T: Serialize>(value: T) -> Result<Value, String> {
    serde_json::to_value(value).map_err(|e| format!("encode response failed: {e}"))
}

fn cookie_value(header: &str, name: &str) -> Option<String> {
    cookie::Cookie::split_parse(header)
        .flatten()
        .find(|cookie| cookie.name() == name)
        .map(|cookie| cookie.value().to_string())
}

fn truthy(value: &Value) -> bool {
    match value {
        Value::Bool(value) => *value,
        Value::Number(number) => number.as_f64().map(|f| f != 0.0).unwrap_or(false),
        Value::String(value) => !value.is_empty(),
        Value::Array(values) => !values.is_empty(),
        Value::Object(values) => !values.is_empty(),
        Value::Null => false,
    }
}

fn notice_image_url(id: &str) -> String {
    let mut url = Url::parse("https://gdynamic.qpic.cn").expect("static url");
    url.set_path(&format!("/gdynamic/{id}/0"));
    url.to_string()
}

fn html_unescape(text: &str) -> String {
    decode_html_entities(text).into_owned()
}

fn redact_url(url: &str) -> String {
    url.split('?').next().unwrap_or(url).to_string()
}

fn parse_i64_str(text: &str) -> Option<i64> {
    let text = text.trim();
    text.parse::<i64>()
        .ok()
        .or_else(|| text.parse::<f64>().ok().map(|value| value as i64))
}

fn de_flex_i64<'de, D>(deserializer: D) -> Result<i64, D::Error>
where
    D: Deserializer<'de>,
{
    struct FlexI64;

    impl<'de> Visitor<'de> for FlexI64 {
        type Value = i64;

        fn expecting(&self, formatter: &mut fmt::Formatter) -> fmt::Result {
            formatter.write_str("an integer, float or numeric string")
        }

        fn visit_i64<E>(self, value: i64) -> Result<i64, E> {
            Ok(value)
        }

        fn visit_u64<E>(self, value: u64) -> Result<i64, E> {
            Ok(value as i64)
        }

        fn visit_f64<E>(self, value: f64) -> Result<i64, E> {
            Ok(value as i64)
        }

        fn visit_str<E>(self, value: &str) -> Result<i64, E>
        where
            E: de::Error,
        {
            parse_i64_str(value).ok_or_else(|| E::custom("invalid numeric value"))
        }

        fn visit_string<E>(self, value: String) -> Result<i64, E>
        where
            E: de::Error,
        {
            self.visit_str(&value)
        }

        fn visit_unit<E>(self) -> Result<i64, E> {
            Ok(0)
        }

        fn visit_none<E>(self) -> Result<i64, E> {
            Ok(0)
        }
    }

    deserializer.deserialize_any(FlexI64)
}

fn de_flex_string<'de, D>(deserializer: D) -> Result<String, D::Error>
where
    D: Deserializer<'de>,
{
    struct FlexString;

    impl<'de> Visitor<'de> for FlexString {
        type Value = String;

        fn expecting(&self, formatter: &mut fmt::Formatter) -> fmt::Result {
            formatter.write_str("a string, number or boolean")
        }

        fn visit_str<E>(self, value: &str) -> Result<String, E> {
            Ok(value.to_string())
        }

        fn visit_string<E>(self, value: String) -> Result<String, E> {
            Ok(value)
        }

        fn visit_i64<E>(self, value: i64) -> Result<String, E> {
            Ok(value.to_string())
        }

        fn visit_u64<E>(self, value: u64) -> Result<String, E> {
            Ok(value.to_string())
        }

        fn visit_f64<E>(self, value: f64) -> Result<String, E> {
            Ok(value.to_string())
        }

        fn visit_bool<E>(self, value: bool) -> Result<String, E> {
            Ok(value.to_string())
        }

        fn visit_unit<E>(self) -> Result<String, E> {
            Ok(String::new())
        }

        fn visit_none<E>(self) -> Result<String, E> {
            Ok(String::new())
        }
    }

    deserializer.deserialize_any(FlexString)
}

fn de_truthy<'de, D>(deserializer: D) -> Result<bool, D::Error>
where
    D: Deserializer<'de>,
{
    struct Truthy;

    impl<'de> Visitor<'de> for Truthy {
        type Value = bool;

        fn expecting(&self, formatter: &mut fmt::Formatter) -> fmt::Result {
            formatter.write_str("a truthy JSON value")
        }

        fn visit_bool<E>(self, value: bool) -> Result<bool, E> {
            Ok(value)
        }

        fn visit_i64<E>(self, value: i64) -> Result<bool, E> {
            Ok(value != 0)
        }

        fn visit_u64<E>(self, value: u64) -> Result<bool, E> {
            Ok(value != 0)
        }

        fn visit_f64<E>(self, value: f64) -> Result<bool, E> {
            Ok(value != 0.0)
        }

        fn visit_str<E>(self, value: &str) -> Result<bool, E> {
            Ok(!value.is_empty())
        }

        fn visit_string<E>(self, value: String) -> Result<bool, E> {
            Ok(!value.is_empty())
        }

        fn visit_unit<E>(self) -> Result<bool, E> {
            Ok(false)
        }

        fn visit_none<E>(self) -> Result<bool, E> {
            Ok(false)
        }
    }

    deserializer.deserialize_any(Truthy)
}

fn de_list_or_map<'de, D, T>(deserializer: D) -> Result<Vec<T>, D::Error>
where
    D: Deserializer<'de>,
    T: Deserialize<'de>,
{
    struct ListOrMap<T>(PhantomData<T>);

    impl<'de, T: Deserialize<'de>> Visitor<'de> for ListOrMap<T> {
        type Value = Vec<T>;

        fn expecting(&self, formatter: &mut fmt::Formatter) -> fmt::Result {
            formatter.write_str("a list or map of items")
        }

        fn visit_seq<A>(self, mut sequence: A) -> Result<Vec<T>, A::Error>
        where
            A: SeqAccess<'de>,
        {
            let mut out = Vec::new();
            while let Some(item) = sequence.next_element::<T>()? {
                out.push(item);
            }
            Ok(out)
        }

        fn visit_map<A>(self, mut map: A) -> Result<Vec<T>, A::Error>
        where
            A: MapAccess<'de>,
        {
            let mut out = Vec::new();
            while let Some((_key, item)) = map.next_entry::<IgnoredAny, T>()? {
                out.push(item);
            }
            Ok(out)
        }

        fn visit_unit<E>(self) -> Result<Vec<T>, E> {
            Ok(Vec::new())
        }

        fn visit_none<E>(self) -> Result<Vec<T>, E> {
            Ok(Vec::new())
        }
    }

    deserializer.deserialize_any(ListOrMap(PhantomData))
}

#[derive(Deserialize, Default)]
struct AnnounceResponse {
    #[serde(default, deserialize_with = "de_flex_i64")]
    ec: i64,
    #[serde(default, deserialize_with = "de_flex_string")]
    em: String,
    #[serde(default, deserialize_with = "de_list_or_map")]
    feeds: Vec<FeedItem>,
    #[serde(default, deserialize_with = "de_list_or_map")]
    inst: Vec<FeedItem>,
}

#[derive(Deserialize, Default)]
struct FeedItem {
    #[serde(default, deserialize_with = "de_flex_string")]
    fid: String,
    #[serde(default, deserialize_with = "de_flex_i64")]
    u: i64,
    #[serde(default, deserialize_with = "de_flex_i64")]
    pubt: i64,
    #[serde(default, deserialize_with = "de_flex_i64")]
    pinned: i64,
    #[serde(default, rename = "type", deserialize_with = "de_flex_i64")]
    kind: i64,
    #[serde(default)]
    msg: Option<FeedMessage>,
}

#[derive(Deserialize, Default)]
struct FeedMessage {
    #[serde(default, deserialize_with = "de_flex_string")]
    text: String,
    #[serde(default, deserialize_with = "de_list_or_map")]
    pics: Vec<FeedPic>,
}

#[derive(Deserialize, Default)]
struct FeedPic {
    #[serde(default, deserialize_with = "de_flex_string")]
    id: String,
    #[serde(default, deserialize_with = "de_flex_i64")]
    w: i64,
    #[serde(default, deserialize_with = "de_flex_i64")]
    h: i64,
}

#[derive(Deserialize, Default)]
struct DigestResponse {
    #[serde(default, deserialize_with = "de_flex_i64")]
    retcode: i64,
    #[serde(default, deserialize_with = "de_flex_string")]
    retmsg: String,
    #[serde(default)]
    data: Option<DigestData>,
}

#[derive(Deserialize, Default)]
struct DigestData {
    #[serde(default, deserialize_with = "de_list_or_map")]
    msg_list: Vec<DigestItem>,
    #[serde(default, deserialize_with = "de_truthy")]
    is_end: bool,
}

#[derive(Deserialize, Default)]
struct DigestItem {
    #[serde(default, deserialize_with = "de_flex_i64")]
    group_code: i64,
    #[serde(default, deserialize_with = "de_flex_i64")]
    msg_seq: i64,
    #[serde(default, deserialize_with = "de_flex_i64")]
    sender_time: i64,
    #[serde(default, deserialize_with = "de_flex_i64")]
    sender_uin: i64,
    #[serde(default, deserialize_with = "de_flex_string")]
    sender_nick: String,
    #[serde(default, deserialize_with = "de_flex_i64")]
    add_digest_uin: i64,
    #[serde(default, deserialize_with = "de_flex_string")]
    add_digest_nick: String,
    #[serde(default, deserialize_with = "de_flex_i64")]
    add_digest_time: i64,
    #[serde(default, deserialize_with = "de_list_or_map")]
    msg_content: Vec<DigestContent>,
}

#[derive(Deserialize, Default)]
struct DigestContent {
    #[serde(default, deserialize_with = "de_flex_string")]
    text: String,
    #[serde(default, deserialize_with = "de_flex_string")]
    image_url: String,
    #[serde(default, deserialize_with = "de_flex_string")]
    file_name: String,
    #[serde(default, deserialize_with = "de_flex_string")]
    file_id: String,
    #[serde(default, deserialize_with = "de_flex_i64")]
    file_size: i64,
}

#[derive(Deserialize, Default)]
struct EcResponse {
    #[serde(default, deserialize_with = "de_flex_i64")]
    ec: i64,
    #[serde(default, deserialize_with = "de_flex_string")]
    em: String,
    #[serde(default)]
    fid: Value,
}

#[derive(Serialize)]
struct Settings {
    is_show_edit_card: i64,
    tip_window_type: i64,
    confirm_required: i64,
}

#[derive(Serialize)]
struct CookiesResponse {
    cookies: String,
}

#[derive(Serialize)]
struct CsrfResponse {
    token: u32,
}

#[derive(Serialize)]
struct SendResponse {
    notice_id: Value,
}

#[derive(Serialize)]
struct AnnouncementsResponse {
    announcements: Vec<Announcement>,
}

#[derive(Serialize)]
struct Announcement {
    notice_id: String,
    sender_id: i64,
    publish_time: i64,
    content: String,
    images: Vec<AnnouncementImage>,
    pinned: i64,
    #[serde(rename = "type")]
    kind: i64,
    send_to_new_members: bool,
}

#[derive(Serialize)]
struct AnnouncementImage {
    id: String,
    url: String,
    width: i64,
    height: i64,
}

#[derive(Serialize)]
struct EssenceResponse {
    messages: Vec<EssenceMessage>,
    is_end: bool,
}

#[derive(Serialize)]
struct EssenceMessage {
    group_id: i64,
    message_seq: i64,
    message_time: i64,
    sender_id: i64,
    sender_name: String,
    operator_id: i64,
    operator_name: String,
    operation_time: i64,
    segments: Vec<Segment>,
}

#[derive(Serialize)]
#[serde(tag = "type", content = "data", rename_all = "lowercase")]
enum Segment {
    Text(TextSegment),
    Image(ImageSegment),
    File(FileSegment),
}

#[derive(Serialize)]
struct TextSegment {
    text: String,
}

#[derive(Serialize)]
struct ImageSegment {
    resource_id: String,
    temp_url: String,
    width: i64,
    height: i64,
    summary: String,
    sub_type: String,
}

#[derive(Serialize)]
struct FileSegment {
    file_id: String,
    file_name: String,
    file_size: i64,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bkn_matches_reference_impl() {
        assert_eq!(bkn(""), 5381);
        assert_eq!(bkn("test"), 2_090_756_197);
        assert_eq!(bkn("abc123"), 1_900_538_817);
        assert_eq!(bkn("0123456789abcdef"), 1_426_588_295);
    }

    #[test]
    fn html_unescape_handles_common_entities() {
        assert_eq!(
            html_unescape("hello &amp; &lt;tag&gt; &#39;x&#x27; &quot;q&quot; &nbsp;"),
            "hello & <tag> 'x' \"q\" \u{a0}"
        );
    }

    #[test]
    fn cookie_value_parses_cookie_header() {
        let header = "skey=abc; p_skey=def; p_uin=o123";
        assert_eq!(cookie_value(header, "skey"), Some("abc".to_string()));
        assert_eq!(cookie_value(header, "p_skey"), Some("def".to_string()));
        assert_eq!(cookie_value(header, "missing"), None);
    }

    #[test]
    fn announcement_json_is_deserialized_and_reserialized() {
        let raw = r#"{
            "ec": 0,
            "em": "",
            "feeds": {
                "f1": {
                    "fid": "f1", "u": "10001", "pubt": 1700000000,
                    "pinned": 1, "type": "0",
                    "msg": {
                        "text": "hello &amp; <tag>",
                        "pics": [{ "id": "abc/def", "w": "120.0", "h": 80 }]
                    }
                },
                "f2": {
                    "fid": "f2", "u": 10002, "pubt": 1700000001,
                    "msg": { "text": "second" }
                }
            },
            "inst": {
                "f3": { "fid": "f3", "u": 10003, "pubt": 1700000002, "msg": { "text": "new" } }
            }
        }"#;
        let response: AnnounceResponse = serde_json::from_str(raw).unwrap();
        let value = serde_json::to_value(AnnouncementsResponse {
            announcements: build_announcements(response),
        })
        .unwrap();
        let announcements = value["announcements"].as_array().unwrap();
        assert_eq!(announcements.len(), 3);
        assert_eq!(announcements[0]["notice_id"], "f1");
        assert_eq!(announcements[0]["content"], "hello & <tag>");
        assert_eq!(announcements[0]["images"][0]["width"], 120);
        assert_eq!(
            announcements[0]["images"][0]["url"],
            "https://gdynamic.qpic.cn/gdynamic/abc/def/0"
        );
        assert_eq!(announcements[0]["send_to_new_members"], false);
        assert_eq!(announcements[2]["notice_id"], "f3");
        assert_eq!(announcements[2]["send_to_new_members"], true);
    }

    #[test]
    fn essence_json_is_deserialized_and_reserialized() {
        let raw = r#"{
            "retcode": 0,
            "retmsg": "",
            "data": {
                "msg_list": [{
                    "group_code": 0,
                    "msg_seq": "7",
                    "sender_time": 1700000000,
                    "sender_uin": 123,
                    "sender_nick": "nick",
                    "add_digest_uin": 9,
                    "add_digest_nick": "op",
                    "add_digest_time": 1700000001,
                    "msg_content": [
                        { "text": "hi &amp; bye" },
                        { "image_url": "https://example/img" },
                        { "file_name": "a.txt", "file_id": "fid", "file_size": "12" }
                    ]
                }],
                "is_end": 1
            }
        }"#;
        let response: DigestResponse = serde_json::from_str(raw).unwrap();
        let data = response.data.unwrap_or_default();
        let is_end = data.is_end;
        let value = serde_json::to_value(EssenceResponse {
            messages: build_essence(data, 555),
            is_end,
        })
        .unwrap();
        assert_eq!(value["messages"][0]["group_id"], 555);
        assert_eq!(
            value["messages"][0]["segments"][0]["data"]["text"],
            "hi & bye"
        );
        assert_eq!(
            value["messages"][0]["segments"][1]["data"]["resource_id"],
            "https://example/img"
        );
        assert_eq!(value["messages"][0]["segments"][2]["data"]["file_size"], 12);
        assert_eq!(value["is_end"], true);
    }

    #[test]
    fn notice_image_url_keeps_slash_and_encodes_unicode() {
        assert_eq!(
            notice_image_url("abc/def"),
            "https://gdynamic.qpic.cn/gdynamic/abc/def/0"
        );
        assert_eq!(
            notice_image_url("中文 x"),
            "https://gdynamic.qpic.cn/gdynamic/%E4%B8%AD%E6%96%87%20x/0"
        );
    }

    #[test]
    fn redact_url_drops_query() {
        assert_eq!(
            redact_url("https://ssl.ptlogin2.qq.com/jump?clientkey=secret&u1=x"),
            "https://ssl.ptlogin2.qq.com/jump"
        );
    }

    #[test]
    fn reqwest_client_follows_redirects_and_keeps_cookies() {
        use std::io::{Read, Write};
        use std::net::TcpListener;
        use std::thread;

        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        let server = thread::spawn(move || {
            for index in 0..2 {
                let (mut stream, _) = listener.accept().unwrap();
                let mut buf = [0u8; 4096];
                let _ = stream.read(&mut buf);
                let response = if index == 0 {
                    "HTTP/1.1 302 Found\r\nLocation: /next\r\nSet-Cookie: skey=abc; Path=/\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
                } else {
                    "HTTP/1.1 200 OK\r\nSet-Cookie: p_skey=def; Path=/\r\nContent-Length: 2\r\nConnection: close\r\n\r\nok"
                };
                stream.write_all(response.as_bytes()).unwrap();
            }
        });

        let jar = Arc::new(Jar::default());
        let client = build_client(jar.clone()).unwrap();
        let url = Url::parse(&format!("http://{addr}/jump")).unwrap();
        let response = client.get(url).send().unwrap();
        assert_eq!(response.status(), 200);
        assert_eq!(response.text().unwrap(), "ok");
        let cookie_url = Url::parse(&format!("http://{addr}/")).unwrap();
        let cookies = jar
            .cookies(&cookie_url)
            .and_then(|value| value.to_str().ok().map(str::to_string))
            .unwrap_or_default();
        assert!(cookies.contains("skey=abc"), "{cookies}");
        assert!(cookies.contains("p_skey=def"), "{cookies}");
        server.join().unwrap();
    }
}
