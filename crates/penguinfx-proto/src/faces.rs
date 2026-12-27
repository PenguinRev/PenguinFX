//! System face (SysFace) list decoding.

use crate::*;

pub fn encode_sys_faces_request() -> Vec<u8> {
    let mut inner = Vec::new();
    uint32(1, 0, &mut inner);
    uint32(2, 7, &mut inner);
    uint32(3, 0, &mut inner);
    encode_envelope(OidbCmd::SysFaces, 1, &inner)
}

pub struct SysFace {
    pub qsid: String,
    pub em_code: String,
    pub pack_id: i32,
    pub sticker_id: i32,
    pub sticker_type: i32,
}

pub(crate) fn decode_face_entry(b: &[u8]) -> Option<SysFace> {
    let mut f = SysFace {
        qsid: String::new(),
        em_code: String::new(),
        pack_id: 0,
        sticker_id: 0,
        sticker_type: 0,
    };
    let mut i = 0usize;
    while i < b.len() {
        let k = rd_varint(b, &mut i)?;
        let fn_ = (k >> 3) as u32;
        match (k & 7) as u8 {
            0 => {
                let v = rd_varint(b, &mut i)?;
                match fn_ {
                    5 => f.sticker_type = v as i32,
                    6 => f.pack_id = v as i32,
                    7 => f.sticker_id = v as i32,
                    _ => {}
                }
            }
            2 => {
                let l = rd_varint(b, &mut i)? as usize;
                if i + l > b.len() {
                    return None;
                }
                if fn_ == 1 {
                    f.qsid = String::from_utf8_lossy(&b[i..i + l]).to_string();
                }
                if fn_ == 3 {
                    f.em_code = String::from_utf8_lossy(&b[i..i + l]).to_string();
                }
                i += l;
            }
            1 => i += 8,
            5 => i += 4,
            _ => return None,
        }
    }
    Some(f)
}

pub(crate) fn decode_face_list(b: &[u8], out: &mut Vec<SysFace>) -> Option<()> {
    let mut i = 0usize;
    while i < b.len() {
        let k = rd_varint(b, &mut i)?;
        let fn_ = (k >> 3) as u32;
        match (k & 7) as u8 {
            0 => {
                rd_varint(b, &mut i)?;
            }
            2 => {
                let l = rd_varint(b, &mut i)? as usize;
                if i + l > b.len() {
                    return None;
                }
                let sub = &b[i..i + l];
                i += l;
                if fn_ == 1 {
                    let mut j = 0usize;
                    while j < sub.len() {
                        let k2 = rd_varint(sub, &mut j)?;
                        let f2 = (k2 >> 3) as u32;
                        match (k2 & 7) as u8 {
                            0 => {
                                rd_varint(sub, &mut j)?;
                            }
                            2 => {
                                let l2 = rd_varint(sub, &mut j)? as usize;
                                if j + l2 > sub.len() {
                                    return None;
                                }
                                if f2 == 2 {
                                    if let Some(e) = decode_face_entry(&sub[j..j + l2]) {
                                        out.push(e);
                                    }
                                }
                                j += l2;
                            }
                            1 => j += 8,
                            5 => j += 4,
                            _ => return None,
                        }
                    }
                }
            }
            _ => return None,
        }
    }
    Some(())
}

pub fn decode_sys_faces(b: &[u8]) -> Vec<SysFace> {
    let mut out = Vec::new();
    let mut i = 0usize;
    while i < b.len() {
        let k = match rd_varint(b, &mut i) {
            Some(v) => v,
            None => break,
        };
        let fn_ = (k >> 3) as u32;
        match (k & 7) as u8 {
            0 => {
                if rd_varint(b, &mut i).is_none() {
                    break;
                }
            }
            2 => {
                let l = match rd_varint(b, &mut i) {
                    Some(v) => v as usize,
                    None => break,
                };
                if i + l > b.len() {
                    break;
                }
                if fn_ == 2 || fn_ == 3 || fn_ == 4 {
                    let _ = decode_face_list(&b[i..i + l], &mut out);
                }
                i += l;
            }
            _ => break,
        }
    }
    out
}
