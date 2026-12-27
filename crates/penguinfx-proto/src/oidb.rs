//! OIDB command enum and envelope encoding/decoding, plus clientKey/psKey helpers.

use crate::*;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[repr(u32)]
pub enum OidbCmd {
    GroupDetail = 0x88d,
    GroupList = 0xfe5,
    GroupName = 0x89a,
    GroupMemberBan = 0x1253,
    GroupCard = 0x8fc,
    GroupAdmin = 0x1096,
    GroupMemberList = 0xfe7,
    SysFaces = 0x9154,
    GroupKick = 0x8a0,
    GroupEssence = 0xeac,
    GroupReaction = 0x9082,
    Poke = 0xed3,
    GroupFile = 0x6d6,
    GroupFolder = 0x6d7,
    GroupFileView = 0x6d8,
    GroupSendFile = 0x6d9,
    PrivateFile = 0xe37,
    ClientKey = 0x102a,
    FriendList = 0xfd4,
    UserProfile = 0xfe1,
    DoubtFriend = 0xd69,
    DoubtApprove = 0xd72,
    FriendRequest = 0xb5d,
    DeleteFriend = 0x126b,
    ProfileLike = 0x7e5,
    GroupRequest = 0x10c0,
    GroupRequestAction = 0x10c8,
    QuitGroup = 0x1097,
    SetProfile = 0x112a,
}

impl OidbCmd {
    pub fn code(self) -> u32 {
        self as u32
    }

    pub fn wire_name(self, sub: u32) -> String {
        format!("OidbSvcTrpcTcp.0x{:x}_{}", self as u32, sub)
    }
}

pub fn encode_envelope(cmd: OidbCmd, sub: u32, body: &[u8]) -> Vec<u8> {
    let mut env = Vec::new();
    uint32(1, cmd.code(), &mut env);
    uint32(2, sub, &mut env);
    bytes(4, body, &mut env);
    env
}

pub struct OidbEnvelope {
    pub command: u32,
    pub sub_command: u32,
    pub error_code: u32,
    pub body: Vec<u8>,
}

pub fn decode_envelope(b: &[u8]) -> Option<OidbEnvelope> {
    let mut e = OidbEnvelope {
        command: 0,
        sub_command: 0,
        error_code: 0,
        body: Vec::new(),
    };
    let mut i = 0usize;
    while i < b.len() {
        let k = rd_varint(b, &mut i)?;
        let f = (k >> 3) as u32;
        match (k & 7) as u8 {
            0 => {
                let v = rd_varint(b, &mut i)?;
                match f {
                    1 => e.command = v as u32,
                    2 => e.sub_command = v as u32,
                    3 => e.error_code = v as u32,
                    _ => {}
                }
            }
            2 => {
                let l = rd_varint(b, &mut i)? as usize;
                if i + l > b.len() {
                    return None;
                }
                if f == 4 {
                    e.body = b[i..i + l].to_vec();
                }
                i += l;
            }
            1 => i += 8,
            5 => i += 4,
            _ => return None,
        }
    }
    Some(e)
}

pub(crate) fn envelope_reserved(cmd: OidbCmd, sub: u32, body: &[u8], reserved: u32) -> Vec<u8> {
    let mut env = Vec::new();
    uint32(1, cmd.code(), &mut env);
    uint32(2, sub, &mut env);
    bytes(4, body, &mut env);
    uint32(12, reserved, &mut env);
    env
}

pub fn encode_client_key_request() -> Vec<u8> {
    envelope_reserved(OidbCmd::ClientKey, 1, &[], 0)
}

pub fn decode_client_key(b: &[u8]) -> Option<(String, u32, u32)> {
    let mut client_key = String::new();
    let mut key_index = 19u32;
    let mut expire = 1800u32;
    for_each_field(b, |f, w, v, d| match (f, w) {
        (2, 0) => key_index = v as u32,
        (3, 2) => client_key = String::from_utf8_lossy(d).to_string(),
        (4, 0) => expire = v as u32,
        _ => {}
    });
    if client_key.is_empty() {
        None
    } else {
        Some((client_key, key_index, expire))
    }
}

pub fn encode_pskey_request(domain: &str) -> Vec<u8> {
    let mut body = Vec::new();
    string(1, domain, &mut body);
    envelope_reserved(OidbCmd::ClientKey, 0, &body, 0)
}

pub fn decode_pskey(b: &[u8]) -> Option<String> {
    let mut found: Option<String> = None;
    for_each_field(b, |f, w, _v, d| {
        if f == 1 && w == 2 {
            let mut domain = String::new();
            let mut pskey = String::new();
            for_each_field(d, |f2, w2, _v2, d2| {
                if w2 == 2 {
                    if f2 == 1 {
                        domain = String::from_utf8_lossy(d2).to_string();
                    } else if f2 == 2 {
                        pskey = String::from_utf8_lossy(d2).to_string();
                    }
                }
            });
            if !pskey.is_empty() && (domain.is_empty() || domain.contains("qun.qq.com")) {
                found = Some(pskey);
            }
        }
    });
    found
}

pub(crate) fn encode_envelope_reserved(
    cmd: OidbCmd,
    sub: u32,
    reserved: u32,
    body: &[u8],
) -> Vec<u8> {
    let mut env = Vec::new();
    uint32(1, cmd.code(), &mut env);
    uint32(2, sub, &mut env);
    bytes(4, body, &mut env);
    if reserved != 0 {
        uint32(12, reserved, &mut env);
    }
    env
}
