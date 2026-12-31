//! Protocol-buffer wire primitives shared by every encoder/decoder.

pub(crate) fn varint(mut v: u64, out: &mut Vec<u8>) {
    while v >= 0x80 {
        out.push((v as u8) | 0x80);
        v >>= 7;
    }
    out.push(v as u8);
}

pub(crate) fn tag(field: u32, wire: u8, out: &mut Vec<u8>) {
    varint(((field as u64) << 3) | wire as u64, out);
}

pub(crate) fn uint32(field: u32, v: u32, out: &mut Vec<u8>) {
    tag(field, 0, out);
    varint(v as u64, out);
}

pub(crate) fn bytes(field: u32, b: &[u8], out: &mut Vec<u8>) {
    tag(field, 2, out);
    varint(b.len() as u64, out);
    out.extend_from_slice(b);
}

pub(crate) fn string(field: u32, s: &str, out: &mut Vec<u8>) {
    bytes(field, s.as_bytes(), out);
}

pub(crate) fn put_bool(field: u32, v: bool, out: &mut Vec<u8>) {
    if v {
        tag(field, 0, out);
        varint(1, out);
    }
}

pub(crate) fn put_empty_string(field: u32, out: &mut Vec<u8>) {
    tag(field, 2, out);
    varint(0, out);
}

pub(crate) fn rd_varint(b: &[u8], i: &mut usize) -> Option<u64> {
    let mut v = 0u64;
    let mut sh = 0u32;
    while *i < b.len() {
        let c = b[*i];
        *i += 1;
        v |= ((c & 0x7f) as u64) << sh;
        if c & 0x80 == 0 {
            return Some(v);
        }
        sh += 7;
        if sh > 63 {
            return None;
        }
    }
    None
}

pub(crate) fn put_true(field: u32, out: &mut Vec<u8>) {
    tag(field, 0, out);
    varint(1, out);
}

pub(crate) fn uint64(field: u32, v: u64, out: &mut Vec<u8>) {
    tag(field, 0, out);
    varint(v, out);
}

/// Materialised field list: (number, wire type, varint value, payload bytes).
/// Decoding nested messages is far clearer over this than over the callback form.
pub(crate) fn fields(b: &[u8]) -> Vec<(u32, u8, u64, Vec<u8>)> {
    let mut out = Vec::new();
    for_each_field(b, |f, w, v, d| out.push((f, w, v, d.to_vec())));
    out
}

pub(crate) fn for_each_field<'a, F: FnMut(u32, u8, u64, &'a [u8])>(b: &'a [u8], mut f: F) {
    let mut i = 0usize;
    while i < b.len() {
        let k = match rd_varint(b, &mut i) {
            Some(v) => v,
            None => return,
        };
        let num = (k >> 3) as u32;
        let wire = (k & 7) as u8;
        match wire {
            0 => {
                let v = match rd_varint(b, &mut i) {
                    Some(v) => v,
                    None => return,
                };
                f(num, wire, v, &[]);
            }
            1 => {
                if i + 8 > b.len() {
                    return;
                }
                let mut a = [0u8; 8];
                a.copy_from_slice(&b[i..i + 8]);
                f(num, wire, u64::from_le_bytes(a), &b[i..i + 8]);
                i += 8;
            }
            2 => {
                let l = match rd_varint(b, &mut i) {
                    Some(v) => v as usize,
                    None => return,
                };
                if i + l > b.len() {
                    return;
                }
                f(num, wire, 0, &b[i..i + l]);
                i += l;
            }
            5 => {
                if i + 4 > b.len() {
                    return;
                }
                let mut a = [0u8; 4];
                a.copy_from_slice(&b[i..i + 4]);
                f(num, wire, u32::from_le_bytes(a) as u64, &b[i..i + 4]);
                i += 4;
            }
            _ => return,
        }
    }
}

pub(crate) fn number_list(nums: &[u32]) -> Vec<u8> {
    let mut out = Vec::new();
    for n in nums {
        uint32(1, *n, &mut out);
    }
    out
}
