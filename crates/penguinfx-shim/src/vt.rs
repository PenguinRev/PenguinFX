use std::fs::{File, OpenOptions};
use std::io::{Read, Seek, SeekFrom};
use std::os::raw::{c_int, c_void};
use std::os::unix::io::AsRawFd;
use std::sync::atomic::{AtomicI32, AtomicUsize, Ordering};

extern "C" {
    fn write(fd: c_int, buf: *const c_void, n: usize) -> isize;
    fn mmap(
        addr: *mut c_void,
        len: usize,
        prot: c_int,
        flags: c_int,
        fd: c_int,
        off: i64,
    ) -> *mut c_void;
    fn mprotect(addr: *mut c_void, len: usize, prot: c_int) -> c_int;
}

const PROT_R: c_int = 1;
const PROT_W: c_int = 2;
const PROT_X: c_int = 4;
const MAP_PRIVATE_ANON: c_int = 0x22;

static FD: AtomicI32 = AtomicI32::new(-1);
static SL_BASE: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
static COUNT: AtomicUsize = AtomicUsize::new(0);

static mut D403_P: [u8; 128] = [0u8; 128];
static mut D403_HB: [u8; 512] = [0u8; 512];
static mut D403_S: [u8; 64] = [0u8; 64];
static mut D403_SHB: [u8; 256] = [0u8; 256];
static mut D403_V: [u8; 24] = [0u8; 24];
static mut D403_VHB: [u8; 256] = [0u8; 256];
static mut D402_RAW: [u8; 16] = [0u8; 16];
static mut D402_RAW2: [u8; 64] = [0u8; 64];
static mut D402_HB: [u8; 400] = [0u8; 400];
static mut D301_RAW: [u8; 64] = [0u8; 64];
static mut D301_HB: [u8; 400] = [0u8; 400];
static mut D301_RAW2: [u8; 128] = [0u8; 128];
static mut D301_HB2: [u8; 512] = [0u8; 512];

#[no_mangle]
pub extern "C" fn sl_vt_log(idx: u64, a: u64, b: u64, c: u64, d: u64, e: u64, r: u64) {
    let fd = FD.load(Ordering::Relaxed);
    if fd < 0 {
        return;
    }
    if COUNT.fetch_add(1, Ordering::Relaxed) > 20000 {
        return;
    }
    let mut buf = [0u8; 160];
    let mut p = 0usize;
    buf[p] = b'T';
    p += 1;
    for v in [idx, a, b, c, d, e, r] {
        buf[p] = b' ';
        p += 1;
        buf[p] = b'0';
        buf[p + 1] = b'x';
        p += 2;
        let mut started = false;
        for shift in (0..16).rev() {
            let nib = ((v >> (shift * 4)) & 0xf) as u8;
            if nib != 0 {
                started = true;
            }
            if started || shift == 0 {
                buf[p] = if nib < 10 {
                    b'0' + nib
                } else {
                    b'a' + nib - 10
                };
                p += 1;
            }
        }
    }
    buf[p] = b'\n';
    p += 1;
    unsafe {
        write(fd, buf.as_ptr() as *const c_void, p);
    }
    if idx == 0x405 && a > 0x10000 {
        #[repr(C)]
        struct Io6 {
            base: *mut u8,
            len: usize,
        }
        extern "C" {
            fn process_vm_readv(
                pid: i32,
                liov: *const Io6,
                licnt: u64,
                riov: *const Io6,
                ricnt: u64,
                flags: u64,
            ) -> isize;
            fn getpid() -> i32;
        }
        let mut buf = [0u8; 64];
        let li = Io6 {
            base: buf.as_mut_ptr(),
            len: 64,
        };
        let ri = Io6 {
            base: a as *mut u8,
            len: 64,
        };
        let n = unsafe { process_vm_readv(getpid(), &li, 1, &ri, 1, 0) };
        if n > 0 {
            let c = n as usize;
            let mut hb = [0u8; 400];
            let mut w = 0usize;
            hb[w] = b'X';
            w += 1;
            for byte in buf[..c].iter() {
                hb[w] = b' ';
                w += 1;
                let hi = byte >> 4;
                let lo = byte & 0xf;
                hb[w] = if hi < 10 { b'0' + hi } else { b'a' + hi - 10 };
                hb[w + 1] = if lo < 10 { b'0' + lo } else { b'a' + lo - 10 };
                w += 2;
            }
            hb[w] = b'\n';
            w += 1;
            unsafe {
                write(fd, hb.as_ptr() as *const c_void, w);
            }
        }
    }
    if idx == 0x404 && a > 0x10000 {
        #[repr(C)]
        struct Io5 {
            base: *mut u8,
            len: usize,
        }
        extern "C" {
            fn process_vm_readv(
                pid: i32,
                liov: *const Io5,
                licnt: u64,
                riov: *const Io5,
                ricnt: u64,
                flags: u64,
            ) -> isize;
            fn getpid() -> i32;
        }
        let mut buf = [0u8; 64];
        let li = Io5 {
            base: buf.as_mut_ptr(),
            len: 64,
        };
        let ri = Io5 {
            base: a as *mut u8,
            len: 64,
        };
        let n = unsafe { process_vm_readv(getpid(), &li, 1, &ri, 1, 0) };
        if n > 0 {
            let c = n as usize;
            let mut hb = [0u8; 400];
            let mut w = 0usize;
            hb[w] = b'A';
            w += 1;
            for byte in buf[..c].iter() {
                hb[w] = b' ';
                w += 1;
                let hi = byte >> 4;
                let lo = byte & 0xf;
                hb[w] = if hi < 10 { b'0' + hi } else { b'a' + hi - 10 };
                hb[w + 1] = if lo < 10 { b'0' + lo } else { b'a' + lo - 10 };
                w += 2;
            }
            hb[w] = b'\n';
            w += 1;
            unsafe {
                write(fd, hb.as_ptr() as *const c_void, w);
            }
        }
        if b > 0x10000 {
            let mut buf2 = [0u8; 64];
            let li2 = Io5 {
                base: buf2.as_mut_ptr(),
                len: 64,
            };
            let ri2 = Io5 {
                base: b as *mut u8,
                len: 64,
            };
            let n2 = unsafe { process_vm_readv(getpid(), &li2, 1, &ri2, 1, 0) };
            if n2 > 0 {
                let c2 = n2 as usize;
                let mut hb2 = [0u8; 400];
                let mut w2 = 0usize;
                hb2[w2] = b'B';
                w2 += 1;
                for byte in buf2[..c2].iter() {
                    hb2[w2] = b' ';
                    w2 += 1;
                    let hi = byte >> 4;
                    let lo = byte & 0xf;
                    hb2[w2] = if hi < 10 { b'0' + hi } else { b'a' + hi - 10 };
                    hb2[w2 + 1] = if lo < 10 { b'0' + lo } else { b'a' + lo - 10 };
                    w2 += 2;
                }
                hb2[w2] = b'\n';
                w2 += 1;
                unsafe {
                    write(fd, hb2.as_ptr() as *const c_void, w2);
                }
            }
        }
    }
    if idx == 0x403 && e > 0x10000 {
        #[repr(C)]
        struct Io4 {
            base: *mut u8,
            len: usize,
        }
        extern "C" {
            fn process_vm_readv(
                pid: i32,
                liov: *const Io4,
                licnt: u64,
                riov: *const Io4,
                ricnt: u64,
                flags: u64,
            ) -> isize;
            fn getpid() -> i32;
        }
        let rd = |addr: u64, buf: *mut u8, len: usize| -> isize {
            let li = Io4 { base: buf, len };
            let ri = Io4 {
                base: addr as *mut u8,
                len,
            };
            unsafe { process_vm_readv(getpid(), &li, 1, &ri, 1, 0) }
        };
        let pbuf: &mut [u8; 128] = unsafe { &mut *core::ptr::addr_of_mut!(D403_P) };
        let n = rd(e, pbuf.as_mut_ptr(), 128);
        if n > 0 {
            let c = n as usize;
            let hb: &mut [u8; 512] = unsafe { &mut *core::ptr::addr_of_mut!(D403_HB) };
            let mut w = 0usize;
            hb[w] = b'P';
            w += 1;
            for byte in pbuf[..c].iter() {
                hb[w] = b' ';
                w += 1;
                let hi = byte >> 4;
                let lo = byte & 0xf;
                hb[w] = if hi < 10 { b'0' + hi } else { b'a' + hi - 10 };
                hb[w + 1] = if lo < 10 { b'0' + lo } else { b'a' + lo - 10 };
                w += 2;
            }
            hb[w] = b'\n';
            w += 1;
            unsafe {
                write(fd, hb.as_ptr() as *const c_void, w);
            }
        }

        let mut sb = [0u8; 32];
        if rd(e + 0x20, sb.as_mut_ptr(), 32) == 32 {
            let mut len =
                u64::from_le_bytes([sb[8], sb[9], sb[10], sb[11], sb[12], sb[13], sb[14], sb[15]]);
            if len > 64 {
                len = 64;
            }
            let mut data = [0u8; 64];
            if len > 0 {
                let ok = if len <= 15 {
                    data[..len as usize].copy_from_slice(&sb[16..16 + len as usize]);
                    true
                } else {
                    let sp = u64::from_le_bytes([
                        sb[0], sb[1], sb[2], sb[3], sb[4], sb[5], sb[6], sb[7],
                    ]);
                    rd(sp, data.as_mut_ptr(), len as usize) > 0
                };
                if ok {
                    let shb: &mut [u8; 256] = unsafe { &mut *core::ptr::addr_of_mut!(D403_SHB) };
                    let mut w2 = 0usize;
                    shb[w2] = b'S';
                    w2 += 1;
                    for byte in data[..len as usize].iter() {
                        shb[w2] = b' ';
                        w2 += 1;
                        let hi = byte >> 4;
                        let lo = byte & 0xf;
                        shb[w2] = if hi < 10 { b'0' + hi } else { b'a' + hi - 10 };
                        shb[w2 + 1] = if lo < 10 { b'0' + lo } else { b'a' + lo - 10 };
                        w2 += 2;
                    }
                    shb[w2] = b'\n';
                    w2 += 1;
                    unsafe {
                        write(fd, shb.as_ptr() as *const c_void, w2);
                    }
                }
            }
        }

        let mut vp = [0u8; 8];
        if rd(e + 0x38, vp.as_mut_ptr(), 8) == 8 {
            let vec = u64::from_le_bytes(vp);
            if vec > 0x10000 {
                let vb: &mut [u8; 24] = unsafe { &mut *core::ptr::addr_of_mut!(D403_V) };
                if rd(vec, vb.as_mut_ptr(), 24) == 24 {
                    let begin = u64::from_le_bytes([
                        vb[0], vb[1], vb[2], vb[3], vb[4], vb[5], vb[6], vb[7],
                    ]);
                    let end = u64::from_le_bytes([
                        vb[8], vb[9], vb[10], vb[11], vb[12], vb[13], vb[14], vb[15],
                    ]);
                    let mut len = end.saturating_sub(begin);
                    if len > 64 {
                        len = 64;
                    }
                    if begin > 0x10000 && len > 0 {
                        let mut data = [0u8; 64];
                        if rd(begin, data.as_mut_ptr(), len as usize) > 0 {
                            let vhb: &mut [u8; 256] =
                                unsafe { &mut *core::ptr::addr_of_mut!(D403_VHB) };
                            let mut w3 = 0usize;
                            vhb[w3] = b'R';
                            w3 += 1;
                            for byte in data[..len as usize].iter() {
                                vhb[w3] = b' ';
                                w3 += 1;
                                let hi = byte >> 4;
                                let lo = byte & 0xf;
                                vhb[w3] = if hi < 10 { b'0' + hi } else { b'a' + hi - 10 };
                                vhb[w3 + 1] = if lo < 10 { b'0' + lo } else { b'a' + lo - 10 };
                                w3 += 2;
                            }
                            vhb[w3] = b'\n';
                            w3 += 1;
                            unsafe {
                                write(fd, vhb.as_ptr() as *const c_void, w3);
                            }
                        }
                    }
                }
            }
        }
    }
    if idx == 0x402 && b > 0x10000 {
        #[repr(C)]
        struct Io2 {
            base: *mut u8,
            len: usize,
        }
        extern "C" {
            fn process_vm_readv(
                pid: i32,
                liov: *const Io2,
                licnt: u64,
                riov: *const Io2,
                ricnt: u64,
                flags: u64,
            ) -> isize;
            fn getpid() -> i32;
        }
        let raw: &mut [u8; 16] = unsafe { &mut *core::ptr::addr_of_mut!(D402_RAW) };
        let li = Io2 {
            base: raw.as_mut_ptr(),
            len: 16,
        };
        let ri = Io2 {
            base: b as *mut u8,
            len: 16,
        };
        let n = unsafe { process_vm_readv(getpid(), &li, 1, &ri, 1, 0) };
        if n > 0 {
            let mut pv = [0u8; 8];
            pv.copy_from_slice(&raw[..8]);
            let ptr = u64::from_le_bytes(pv);
            if ptr > 0x10000 {
                let raw2: &mut [u8; 64] = unsafe { &mut *core::ptr::addr_of_mut!(D402_RAW2) };
                let li2 = Io2 {
                    base: raw2.as_mut_ptr(),
                    len: 64,
                };
                let ri2 = Io2 {
                    base: ptr as *mut u8,
                    len: 64,
                };
                let n2 = unsafe { process_vm_readv(getpid(), &li2, 1, &ri2, 1, 0) };
                if n2 > 0 {
                    let c2 = n2 as usize;
                    let hb: &mut [u8; 400] = unsafe { &mut *core::ptr::addr_of_mut!(D402_HB) };
                    let mut w = 0usize;
                    hb[w] = b'V';
                    w += 1;
                    for byte in raw2[..c2].iter() {
                        hb[w] = b' ';
                        w += 1;
                        let hi = byte >> 4;
                        let lo = byte & 0xf;
                        hb[w] = if hi < 10 { b'0' + hi } else { b'a' + hi - 10 };
                        hb[w + 1] = if lo < 10 { b'0' + lo } else { b'a' + lo - 10 };
                        w += 2;
                    }
                    hb[w] = b'\n';
                    w += 1;
                    unsafe {
                        write(fd, hb.as_ptr() as *const c_void, w);
                    }
                }
            }
        }
    }
    if idx == 0x301 && b > 0x10000 {
        #[repr(C)]
        struct Io {
            base: *mut u8,
            len: usize,
        }
        extern "C" {
            fn process_vm_readv(
                pid: i32,
                liov: *const Io,
                licnt: u64,
                riov: *const Io,
                ricnt: u64,
                flags: u64,
            ) -> isize;
            fn getpid() -> i32;
        }
        let raw: &mut [u8; 64] = unsafe { &mut *core::ptr::addr_of_mut!(D301_RAW) };
        let li = Io {
            base: raw.as_mut_ptr(),
            len: 64,
        };
        let ri = Io {
            base: b as *mut u8,
            len: 64,
        };
        let n = unsafe { process_vm_readv(getpid(), &li, 1, &ri, 1, 0) };
        if n > 0 {
            let cnt = n as usize;
            let hb: &mut [u8; 400] = unsafe { &mut *core::ptr::addr_of_mut!(D301_HB) };
            let mut q = 0usize;
            hb[q] = b'C';
            q += 1;
            for byte in raw[..cnt].iter() {
                hb[q] = b' ';
                q += 1;
                let hi = byte >> 4;
                let lo = byte & 0xf;
                hb[q] = if hi < 10 { b'0' + hi } else { b'a' + hi - 10 };
                hb[q + 1] = if lo < 10 { b'0' + lo } else { b'a' + lo - 10 };
                q += 2;
            }
            hb[q] = b'\n';
            q += 1;
            unsafe {
                write(fd, hb.as_ptr() as *const c_void, q);
            }
            {
                let mut raw3 = [0u8; 64];
                let li3 = Io {
                    base: raw3.as_mut_ptr(),
                    len: 64,
                };
                let ri3 = Io {
                    base: a as *mut u8,
                    len: 64,
                };
                let n3 = unsafe { process_vm_readv(getpid(), &li3, 1, &ri3, 1, 0) };
                if n3 > 0 {
                    let c3 = n3 as usize;
                    let mut hb3 = [0u8; 400];
                    let mut w3 = 0usize;
                    hb3[w3] = b'E';
                    w3 += 1;
                    for byte in raw3[..c3].iter() {
                        hb3[w3] = b' ';
                        w3 += 1;
                        let hi = byte >> 4;
                        let lo = byte & 0xf;
                        hb3[w3] = if hi < 10 { b'0' + hi } else { b'a' + hi - 10 };
                        hb3[w3 + 1] = if lo < 10 { b'0' + lo } else { b'a' + lo - 10 };
                        w3 += 2;
                    }
                    hb3[w3] = b'\n';
                    w3 += 1;
                    unsafe {
                        write(fd, hb3.as_ptr() as *const c_void, w3);
                    }
                }
            }
            if cnt >= 8 {
                let mut pv = [0u8; 8];
                pv.copy_from_slice(&raw[..8]);
                let ptr = u64::from_le_bytes(pv);
                if ptr > 0x10000 {
                    let raw2: &mut [u8; 128] = unsafe { &mut *core::ptr::addr_of_mut!(D301_RAW2) };
                    let li2 = Io {
                        base: raw2.as_mut_ptr(),
                        len: 128,
                    };
                    let ri2 = Io {
                        base: ptr as *mut u8,
                        len: 128,
                    };
                    let n2 = unsafe { process_vm_readv(getpid(), &li2, 1, &ri2, 1, 0) };
                    if n2 > 0 {
                        let c2 = n2 as usize;
                        let hb2: &mut [u8; 512] =
                            unsafe { &mut *core::ptr::addr_of_mut!(D301_HB2) };
                        let mut w = 0usize;
                        hb2[w] = b'D';
                        w += 1;
                        for byte in raw2[..c2].iter() {
                            hb2[w] = b' ';
                            w += 1;
                            let hi = byte >> 4;
                            let lo = byte & 0xf;
                            hb2[w] = if hi < 10 { b'0' + hi } else { b'a' + hi - 10 };
                            hb2[w + 1] = if lo < 10 { b'0' + lo } else { b'a' + lo - 10 };
                            w += 2;
                        }
                        hb2[w] = b'\n';
                        w += 1;
                        unsafe {
                            write(fd, hb2.as_ptr() as *const c_void, w);
                        }
                    }
                }
            }
        }
    }
    if idx == 0x106 && e > 0x10000 {
        let mut raw = [0u8; 16];
        unsafe {
            std::ptr::copy_nonoverlapping((e + 0x10) as *const u8, raw.as_mut_ptr(), 16);
        }
        let mut hb = [0u8; 64];
        let mut q = 0usize;
        hb[q] = b'C';
        q += 1;
        for b in raw.iter() {
            hb[q] = b' ';
            q += 1;
            let hi = b >> 4;
            let lo = b & 0xf;
            hb[q] = if hi < 10 { b'0' + hi } else { b'a' + hi - 10 };
            hb[q + 1] = if lo < 10 { b'0' + lo } else { b'a' + lo - 10 };
            q += 2;
        }
        hb[q] = b'\n';
        q += 1;
        unsafe {
            write(fd, hb.as_ptr() as *const c_void, q);
        }
    }
}

core::arch::global_asm!(
    r#"
.text
.globl sl_vt_common
.type sl_vt_common,@function
sl_vt_common:
    pop rax
    push rax
    push r11
    push r10
    push r9
    push r8
    push rcx
    push rdx
    push rsi
    push rdi
    sub rsp, 128
    movdqu [rsp], xmm0
    movdqu [rsp+16], xmm1
    movdqu [rsp+32], xmm2
    movdqu [rsp+48], xmm3
    movdqu [rsp+64], xmm4
    movdqu [rsp+80], xmm5
    movdqu [rsp+96], xmm6
    movdqu [rsp+112], xmm7
    mov rdi, [rsp+184]
    mov rsi, [rsp+128]
    mov rdx, [rsp+136]
    mov rcx, [rsp+144]
    mov r8, [rsp+152]
    mov r9, [rsp+160]
    sub rsp, 16
    mov rax, [rsp+216]
    mov [rsp], rax
    call sl_vt_log
    add rsp, 16
    movdqu xmm0, [rsp]
    movdqu xmm1, [rsp+16]
    movdqu xmm2, [rsp+32]
    movdqu xmm3, [rsp+48]
    movdqu xmm4, [rsp+64]
    movdqu xmm5, [rsp+80]
    movdqu xmm6, [rsp+96]
    movdqu xmm7, [rsp+112]
    add rsp, 128
    pop rdi
    pop rsi
    pop rdx
    pop rcx
    pop r8
    pop r9
    pop r10
    pop r11
    pop rax
    jmp r10
.size sl_vt_common, .-sl_vt_common
"#
);

extern "C" {
    fn sl_vt_common();
}

struct Region {
    start: u64,
    end: u64,
    perms: String,
    path: String,
}

fn maps() -> Vec<Region> {
    let mut out = Vec::new();
    let s = match std::fs::read_to_string("/proc/self/maps") {
        Ok(s) => s,
        Err(_) => return out,
    };
    for line in s.lines() {
        let mut it = line.split_whitespace();
        let range = match it.next() {
            Some(r) => r,
            None => continue,
        };
        let perms = match it.next() {
            Some(p) => p.to_string(),
            None => continue,
        };
        let mut parts = range.split('-');
        let a = parts.next().and_then(|x| u64::from_str_radix(x, 16).ok());
        let b = parts.next().and_then(|x| u64::from_str_radix(x, 16).ok());
        if let (Some(a), Some(b)) = (a, b) {
            let path = line.split_whitespace().nth(5).unwrap_or("").to_string();
            out.push(Region {
                start: a,
                end: b,
                perms,
                path,
            });
        }
    }
    out
}

fn read_mem(f: &mut File, addr: u64, len: usize) -> Option<Vec<u8>> {
    if len == 0 || len > 64 * 1024 * 1024 {
        return None;
    }
    let mut buf = vec![0u8; len];
    f.seek(SeekFrom::Start(addr)).ok()?;
    f.read_exact(&mut buf).ok()?;
    Some(buf)
}

fn read_u64(f: &mut File, addr: u64) -> Option<u64> {
    let b = read_mem(f, addr, 8)?;
    let mut a = [0u8; 8];
    a.copy_from_slice(&b);
    Some(u64::from_le_bytes(a))
}

fn find(hay: &[u8], needle: &[u8]) -> Option<usize> {
    if needle.is_empty() || hay.len() < needle.len() {
        return None;
    }
    hay.windows(needle.len()).position(|w| w == needle)
}

pub fn set_base(b: u64) {
    SL_BASE.store(b, Ordering::Relaxed);
}

static ARMED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

pub fn arm() {
    if std::env::var("SLSHIM_VTTRACE").is_err() {
        return;
    }
    if ARMED.swap(true, Ordering::SeqCst) {
        return;
    }
    std::thread::spawn(|| loop {
        if std::path::Path::new("/tmp/slvtrace_on").exists() {
            install();
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(200));
    });
}

fn patch_recv_entry() {
    let base = SL_BASE.load(Ordering::Relaxed);
    if base == 0 {
        crate::log("[slshim] recventry: no sl base\n");
        return;
    }
    let common = sl_vt_common as usize as u64;
    let code = unsafe {
        mmap(
            std::ptr::null_mut(),
            0x2000,
            PROT_R | PROT_W | PROT_X,
            MAP_PRIVATE_ANON,
            -1,
            0,
        )
    };
    if code as isize == -1 {
        return;
    }
    let cb = code as u64;
    let stub = cb;
    let cont = cb + 0x80;
    let mut s = Vec::new();
    s.push(0x49);
    s.push(0xBA);
    s.extend_from_slice(&cont.to_le_bytes());
    s.push(0x41);
    s.push(0xBB);
    s.extend_from_slice(&0x401u32.to_le_bytes());
    s.push(0x4C);
    s.push(0x8B);
    s.push(0x04);
    s.push(0x24);
    s.push(0x50);
    s.push(0x48);
    s.push(0xB8);
    s.extend_from_slice(&common.to_le_bytes());
    s.push(0xFF);
    s.push(0xE0);
    unsafe {
        std::ptr::copy_nonoverlapping(s.as_ptr(), stub as *mut u8, s.len());
    }
    let mut c = Vec::new();
    c.push(0x55);
    c.push(0x41);
    c.push(0x57);
    c.push(0x41);
    c.push(0x56);
    c.push(0x41);
    c.push(0x55);
    c.push(0x41);
    c.push(0x54);
    c.push(0x53);
    c.push(0x48);
    c.push(0x81);
    c.push(0xEC);
    c.push(0xA8);
    c.push(0x00);
    c.push(0x00);
    c.push(0x00);
    c.push(0x49);
    c.push(0xBB);
    c.extend_from_slice(&(base + 0x187c1).to_le_bytes());
    c.push(0x41);
    c.push(0xFF);
    c.push(0xE3);
    unsafe {
        std::ptr::copy_nonoverlapping(c.as_ptr(), cont as *mut u8, c.len());
    }
    let target = base + 0x187b0;
    let page = target & !0xfffu64;
    unsafe {
        mprotect(page as *mut c_void, 0x1000, PROT_R | PROT_W | PROT_X);
    }
    let mut p = Vec::new();
    p.push(0x49);
    p.push(0xBB);
    p.extend_from_slice(&stub.to_le_bytes());
    p.push(0x41);
    p.push(0xFF);
    p.push(0xE3);
    unsafe {
        std::ptr::copy_nonoverlapping(p.as_ptr(), target as *mut u8, p.len());
    }
    unsafe {
        mprotect(page as *mut c_void, 0x1000, PROT_R | PROT_X);
    }
    crate::log(&format!(
        "[slshim] recventry base={:#x} stub={:#x} cont={:#x}\n",
        base, stub, cont
    ));
}

fn patch_conv_entry() {
    let base = SL_BASE.load(Ordering::Relaxed);
    if base == 0 {
        crate::log("[slshim] conventry: no sl base\n");
        return;
    }
    let common = sl_vt_common as usize as u64;
    let code = unsafe {
        mmap(
            std::ptr::null_mut(),
            0x2000,
            PROT_R | PROT_W | PROT_X,
            MAP_PRIVATE_ANON,
            -1,
            0,
        )
    };
    if code as isize == -1 {
        return;
    }
    let cb = code as u64;
    let stub = cb;
    let cont = cb + 0x80;
    let mut s = Vec::new();
    s.push(0x49);
    s.push(0xBA);
    s.extend_from_slice(&cont.to_le_bytes());
    s.push(0x41);
    s.push(0xBB);
    s.extend_from_slice(&0x402u32.to_le_bytes());
    s.push(0x50);
    s.push(0x48);
    s.push(0xB8);
    s.extend_from_slice(&common.to_le_bytes());
    s.push(0xFF);
    s.push(0xE0);
    unsafe {
        std::ptr::copy_nonoverlapping(s.as_ptr(), stub as *mut u8, s.len());
    }
    let mut c = Vec::new();
    c.push(0x55);
    c.push(0x41);
    c.push(0x57);
    c.push(0x41);
    c.push(0x56);
    c.push(0x41);
    c.push(0x55);
    c.push(0x41);
    c.push(0x54);
    c.push(0x53);
    c.push(0x48);
    c.push(0x83);
    c.push(0xEC);
    c.push(0x28);
    c.push(0x49);
    c.push(0xBB);
    c.extend_from_slice(&(base + 0x1996e).to_le_bytes());
    c.push(0x41);
    c.push(0xFF);
    c.push(0xE3);
    unsafe {
        std::ptr::copy_nonoverlapping(c.as_ptr(), cont as *mut u8, c.len());
    }
    let target = base + 0x19960;
    let page = target & !0xfffu64;
    unsafe {
        mprotect(page as *mut c_void, 0x1000, PROT_R | PROT_W | PROT_X);
    }
    let mut p = Vec::new();
    p.push(0x49);
    p.push(0xBB);
    p.extend_from_slice(&stub.to_le_bytes());
    p.push(0x41);
    p.push(0xFF);
    p.push(0xE3);
    unsafe {
        std::ptr::copy_nonoverlapping(p.as_ptr(), target as *mut u8, p.len());
    }
    unsafe {
        mprotect(page as *mut c_void, 0x1000, PROT_R | PROT_X);
    }
    crate::log(&format!(
        "[slshim] conventry base={:#x} stub={:#x} cont={:#x}\n",
        base, stub, cont
    ));
}

#[no_mangle]
pub extern "C" fn sl_conv_hook(a: u64, b: u64) -> u64 {
    let base = SL_BASE.load(Ordering::Relaxed);
    if base == 0 {
        return 0;
    }
    let f: unsafe extern "C" fn(u64, u64) -> u64 = unsafe { std::mem::transmute(base + 0x19960) };
    let ret = unsafe { f(a, b) };
    sl_vt_log(0x403, a, b, 0, 0, ret, 0);
    ret
}

#[no_mangle]
pub extern "C" fn sl_log_ret(p: u64) {
    sl_vt_log(0x403, 0, 0, 0, 0, p, 0);
}

#[no_mangle]
pub extern "C" fn sl_log_ret2(a: u64, b: u64) {
    sl_vt_log(0x404, a, b, 0, 0, 0, 0);
}

#[no_mangle]
pub extern "C" fn sl_log_parse(a: u64, b: u64) {
    sl_vt_log(0x405, a, b, 0, 0, 0, 0);
}

fn patch_call_parse() {
    let base = SL_BASE.load(Ordering::Relaxed);
    if base == 0 {
        return;
    }
    let code = unsafe {
        mmap(
            std::ptr::null_mut(),
            0x2000,
            PROT_R | PROT_W | PROT_X,
            MAP_PRIVATE_ANON,
            -1,
            0,
        )
    };
    if code as isize == -1 {
        return;
    }
    let stub = code as u64;
    let orig = base + 0x17ba0;
    let logf = sl_log_parse as usize as u64;
    let mut c = Vec::new();
    c.push(0x55);
    c.push(0x48);
    c.push(0x89);
    c.push(0xE5);
    c.push(0x57);
    c.push(0x56);
    c.push(0x52);
    c.push(0x53);
    c.push(0x48);
    c.push(0xB8);
    c.extend_from_slice(&orig.to_le_bytes());
    c.push(0xFF);
    c.push(0xD0);
    c.push(0x48);
    c.push(0x8B);
    c.push(0x7D);
    c.push(0xF0);
    c.push(0x48);
    c.push(0x89);
    c.push(0xC6);
    c.push(0x48);
    c.push(0xB8);
    c.extend_from_slice(&logf.to_le_bytes());
    c.push(0xFF);
    c.push(0xD0);
    c.push(0x5B);
    c.push(0x5A);
    c.push(0x5E);
    c.push(0x5F);
    c.push(0xC9);
    c.push(0xC3);
    unsafe {
        std::ptr::copy_nonoverlapping(c.as_ptr(), stub as *mut u8, c.len());
    }
    let target = base + 0x1999f;
    let page = target & !0xfffu64;
    unsafe {
        mprotect(page as *mut c_void, 0x1000, PROT_R | PROT_W | PROT_X);
    }
    let mut p = Vec::new();
    p.push(0xE8);
    let rel = (stub as i64) - (target as i64 + 5);
    p.extend_from_slice(&(rel as i32).to_le_bytes());
    unsafe {
        std::ptr::copy_nonoverlapping(p.as_ptr(), target as *mut u8, p.len());
    }
    unsafe {
        mprotect(page as *mut c_void, 0x1000, PROT_R | PROT_X);
    }
    crate::log(&format!(
        "[slshim] callparse target={:#x} stub={:#x}\n",
        target, stub
    ));
}

fn patch_call_conv() {
    let base = SL_BASE.load(Ordering::Relaxed);
    if base == 0 {
        return;
    }
    let code = unsafe {
        mmap(
            std::ptr::null_mut(),
            0x2000,
            PROT_R | PROT_W | PROT_X,
            MAP_PRIVATE_ANON,
            -1,
            0,
        )
    };
    if code as isize == -1 {
        return;
    }
    let stub = code as u64;
    let orig = base + 0x19960;
    let logf = sl_log_ret as usize as u64;
    let mut c = Vec::new();
    c.push(0x55);
    c.push(0x48);
    c.push(0x89);
    c.push(0xE5);
    c.push(0x57);
    c.push(0x56);
    c.push(0x48);
    c.push(0xB8);
    c.extend_from_slice(&orig.to_le_bytes());
    c.push(0xFF);
    c.push(0xD0);
    c.push(0x48);
    c.push(0x89);
    c.push(0xC2);
    c.push(0x48);
    c.push(0x8B);
    c.push(0x7D);
    c.push(0xF0);
    c.push(0x48);
    c.push(0x89);
    c.push(0xC6);
    c.push(0x48);
    c.push(0xB8);
    c.extend_from_slice(&(sl_log_ret2 as usize as u64).to_le_bytes());
    c.push(0xFF);
    c.push(0xD0);
    c.push(0x5E);
    c.push(0x5F);
    c.push(0xC9);
    c.push(0xC3);
    unsafe {
        std::ptr::copy_nonoverlapping(c.as_ptr(), stub as *mut u8, c.len());
    }
    let target = base + 0x188a9;
    let page = target & !0xfffu64;
    unsafe {
        mprotect(page as *mut c_void, 0x1000, PROT_R | PROT_W | PROT_X);
    }
    let mut p = Vec::new();
    p.push(0xE8);
    let rel = (stub as i64) - (target as i64 + 5);
    p.extend_from_slice(&(rel as i32).to_le_bytes());
    unsafe {
        std::ptr::copy_nonoverlapping(p.as_ptr(), target as *mut u8, p.len());
    }
    unsafe {
        mprotect(page as *mut c_void, 0x1000, PROT_R | PROT_X);
    }
    crate::log(&format!(
        "[slshim] callconv2 target={:#x} stub={:#x}\n",
        target, stub
    ));
}

fn patch_pkt_ret() {
    let base = SL_BASE.load(Ordering::Relaxed);
    if base == 0 {
        return;
    }
    let common = sl_vt_common as usize as u64;
    let code = unsafe {
        mmap(
            std::ptr::null_mut(),
            0x2000,
            PROT_R | PROT_W | PROT_X,
            MAP_PRIVATE_ANON,
            -1,
            0,
        )
    };
    if code as isize == -1 {
        return;
    }
    let cb = code as u64;
    let stub = cb;
    let cont = cb + 0x80;
    let mut s = Vec::new();
    s.push(0x49);
    s.push(0x89);
    s.push(0xC0);
    s.push(0x49);
    s.push(0xBA);
    s.extend_from_slice(&cont.to_le_bytes());
    s.push(0x41);
    s.push(0xBB);
    s.extend_from_slice(&0x403u32.to_le_bytes());
    s.push(0x50);
    s.push(0x48);
    s.push(0xB8);
    s.extend_from_slice(&common.to_le_bytes());
    s.push(0xFF);
    s.push(0xE0);
    unsafe {
        std::ptr::copy_nonoverlapping(s.as_ptr(), stub as *mut u8, s.len());
    }
    let mut c = Vec::new();
    c.push(0x4C);
    c.push(0x39);
    c.push(0xF8);
    let rel = (base + 0x18a9c) as i64 - (cont as i64 + 10);
    let rel32 = rel as i32;
    c.push(0x0F);
    c.push(0x85);
    c.extend_from_slice(&rel32.to_le_bytes());
    c.push(0x49);
    c.push(0xBB);
    c.extend_from_slice(&(base + 0x188b7).to_le_bytes());
    c.push(0x41);
    c.push(0xFF);
    c.push(0xE3);
    unsafe {
        std::ptr::copy_nonoverlapping(c.as_ptr(), cont as *mut u8, c.len());
    }
    let target = base + 0x188ae;
    let page = target & !0xfffu64;
    unsafe {
        mprotect(page as *mut c_void, 0x1000, PROT_R | PROT_W | PROT_X);
    }
    let mut p = Vec::new();
    p.push(0xE9);
    let rel2 = (stub as i64 - (target as i64 + 5)) as i32;
    p.extend_from_slice(&rel2.to_le_bytes());
    unsafe {
        std::ptr::copy_nonoverlapping(p.as_ptr(), target as *mut u8, p.len());
    }
    unsafe {
        mprotect(page as *mut c_void, 0x1000, PROT_R | PROT_X);
    }
    crate::log(&format!(
        "[slshim] pktret base={:#x} stub={:#x} cont={:#x}\n",
        base, stub, cont
    ));
}

fn patch_dispatch_fn() {
    let regs = maps();
    let mut mbase = 0u64;
    for r in &regs {
        if r.path.contains("nnp-resident-dispatch") {
            mbase = r.start;
            break;
        }
    }
    if mbase == 0 {
        crate::log("[slshim] entrypatch: no module\n");
        return;
    }
    let common = sl_vt_common as usize as u64;
    let code = unsafe {
        mmap(
            std::ptr::null_mut(),
            0x4000,
            PROT_R | PROT_W | PROT_X,
            MAP_PRIVATE_ANON,
            -1,
            0,
        )
    };
    if code as isize == -1 {
        return;
    }
    let cb = code as u64;
    let entries: [(u64, u64, u64, u32); 4] = [
        (0x1600, 0x40a0, 0x1610, 0x301),
        (0x1650, 0x40b8, 0x1660, 0x302),
        (0x16a0, 0x40d0, 0x16b0, 0x303),
        (0x16f0, 0x40e8, 0x1700, 0x304),
    ];
    for (i, (off, goff, tgt, idx)) in entries.iter().enumerate() {
        let stub = cb + (i as u64) * 0x100;
        let cont = stub + 0x80;
        let mut s = Vec::new();
        s.push(0x50);
        s.push(0x49);
        s.push(0xBA);
        s.extend_from_slice(&cont.to_le_bytes());
        s.push(0x41);
        s.push(0xBB);
        s.extend_from_slice(&(*idx as u32).to_le_bytes());
        s.push(0x48);
        s.push(0xB8);
        s.extend_from_slice(&common.to_le_bytes());
        s.push(0xFF);
        s.push(0xE0);
        unsafe {
            std::ptr::copy_nonoverlapping(s.as_ptr(), stub as *mut u8, s.len());
        }
        let mut c = Vec::new();
        c.push(0x48);
        c.push(0x83);
        c.push(0xEC);
        c.push(0x08);
        c.push(0x48);
        c.push(0xB8);
        c.extend_from_slice(&(mbase + goff).to_le_bytes());
        c.push(0x48);
        c.push(0x8B);
        c.push(0x00);
        c.push(0x49);
        c.push(0xBB);
        c.extend_from_slice(&(mbase + tgt).to_le_bytes());
        c.push(0x41);
        c.push(0xFF);
        c.push(0xE3);
        unsafe {
            std::ptr::copy_nonoverlapping(c.as_ptr(), cont as *mut u8, c.len());
        }
        let target = mbase + off;
        let page = target & !0xfffu64;
        unsafe {
            mprotect(page as *mut c_void, 0x1000, PROT_R | PROT_W | PROT_X);
        }
        let mut p = Vec::new();
        p.push(0x49);
        p.push(0xBB);
        p.extend_from_slice(&stub.to_le_bytes());
        p.push(0x41);
        p.push(0xFF);
        p.push(0xE3);
        unsafe {
            std::ptr::copy_nonoverlapping(p.as_ptr(), target as *mut u8, p.len());
        }
        unsafe {
            mprotect(page as *mut c_void, 0x1000, PROT_R | PROT_X);
        }
        crate::log(&format!(
            "[slshim] entrypatch idx={:#x} module={:#x} stub={:#x} cont={:#x}\n",
            idx, mbase, stub, cont
        ));
    }
}

pub fn install() {
    if std::env::var("SLSHIM_VTTRACE").is_err() {
        return;
    }
    let f = match OpenOptions::new()
        .create(true)
        .append(true)
        .open("/tmp/slvtrace.log")
    {
        Ok(f) => f,
        Err(_) => return,
    };
    let fd = f.as_raw_fd();
    std::mem::forget(f);
    FD.store(fd, Ordering::Relaxed);

    sl_vt_log(u64::MAX, 0, 0, 0, 0, 0, 0);

    let regs = maps();
    let mut text_lo = u64::MAX;
    let mut text_hi = 0u64;
    let mut others: Vec<(u64, u64)> = Vec::new();
    for r in &regs {
        if !r.path.contains("wrapper.node") {
            continue;
        }
        if r.perms.contains('x') {
            if r.start < text_lo {
                text_lo = r.start;
            }
            if r.end > text_hi {
                text_hi = r.end;
            }
        } else if r.perms.contains('r') {
            others.push((r.start, r.end));
        }
    }
    let text = (text_lo, text_hi);
    if text.0 == 0 {
        crate::log("[slshim] vttrace: no wrapper text\n");
        return;
    }

    let mut mem = match File::open("/proc/self/mem") {
        Ok(f) => f,
        Err(_) => return,
    };

    let needles: [&[u8]; 1] = [b"N2nt23KernelDispatcherDependsE"];
    let mut typeinfos: Vec<u64> = Vec::new();
    let mut vtables: Vec<u64> = Vec::new();
    for needle in needles.iter() {
        let mut name_addrs: Vec<u64> = Vec::new();
        for (s0, e0) in &others {
            if let Some(buf) = read_mem(&mut mem, *s0, (e0 - s0) as usize) {
                let mut i = 0usize;
                while let Some(pos) = find(&buf[i..], needle) {
                    let a = s0 + (i + pos) as u64;
                    if !name_addrs.contains(&a) {
                        name_addrs.push(a);
                    }
                    i += pos + 1;
                }
            }
        }
        if name_addrs.is_empty() {
            continue;
        }
        for name_addr in name_addrs {
            for (s0, e0) in &others {
                if let Some(buf) = read_mem(&mut mem, *s0, (e0 - s0) as usize) {
                    let pat = name_addr.to_le_bytes();
                    let mut i = 0usize;
                    while let Some(pos) = find(&buf[i..], &pat) {
                        let loc = s0 + (i + pos) as u64;
                        let ti = loc.wrapping_sub(8);
                        if let Some(w) = read_u64(&mut mem, ti + 8) {
                            if w == name_addr && !typeinfos.contains(&ti) {
                                typeinfos.push(ti);
                            }
                        }
                        i += pos + 1;
                    }
                }
            }
        }
        for ti in typeinfos.clone() {
            let pat = ti.to_le_bytes();
            for (s0, e0) in &others {
                if let Some(buf) = read_mem(&mut mem, *s0, (e0 - s0) as usize) {
                    let mut i = 0usize;
                    while let Some(pos) = find(&buf[i..], &pat) {
                        let loc = s0 + (i + pos) as u64;
                        let vt = loc.wrapping_sub(8);
                        if let Some(off) = read_u64(&mut mem, vt) {
                            if (off == 0 || off >= u64::MAX - 128) && !vtables.contains(&vt) {
                                vtables.push(vt);
                            }
                        }
                        i += pos + 1;
                    }
                }
            }
        }
    }

    if vtables.is_empty() {
        crate::log("[slshim] vttrace: no vtable\n");
        return;
    }

    let common = sl_vt_common as usize as u64;
    let hint = (common & !0x1f_ffffu64) as *mut c_void;
    let code = unsafe {
        mmap(
            hint,
            0x40000,
            PROT_R | PROT_W | PROT_X,
            MAP_PRIVATE_ANON,
            -1,
            0,
        )
    };
    if code as isize == -1 {
        crate::log("[slshim] vttrace: mmap failed\n");
        return;
    }
    let code_base = code as u64;
    let mut cursor = 0u64;
    let mut patched = 0u32;

    let only_globals = std::env::var("SLSHIM_VT_ONLY_GLOBAL").is_ok();
    for vt in &vtables {
        if only_globals {
            break;
        }
        for i in 0..200u64 {
            let slot = vt + 16 + i * 8;
            let orig = match read_u64(&mut mem, slot) {
                Some(v) => v,
                None => break,
            };
            if orig < text.0 || orig >= text.1 {
                break;
            }
            let stub = code_base + cursor;
            cursor += 32;
            let mut b = [0u8; 32];
            b[0] = 0x49;
            b[1] = 0xBA;
            b[2..10].copy_from_slice(&orig.to_le_bytes());
            b[10] = 0x41;
            b[11] = 0xBB;
            b[12..16].copy_from_slice(&(i as u32).to_le_bytes());
            b[16] = 0x50;
            b[17] = 0x48;
            b[18] = 0xB8;
            b[19..27].copy_from_slice(&common.to_le_bytes());
            b[27] = 0xFF;
            b[28] = 0xE0;
            unsafe {
                std::ptr::copy_nonoverlapping(b.as_ptr(), stub as *mut u8, 32);
            }
            let page = slot & !0xfffu64;
            unsafe {
                mprotect(page as *mut c_void, 0x1000, PROT_R | PROT_W);
                std::ptr::write_unaligned(slot as *mut u64, stub);
                mprotect(page as *mut c_void, 0x1000, PROT_R);
            }
            patched += 1;
        }
    }

    if patched == 0 && !vtables.is_empty() {
        let v0 = vtables[0];
        let s0 = read_u64(&mut mem, v0 + 16).unwrap_or(0);
        crate::log(&format!(
            "[slshim] vttrace dbg text={:#x}-{:#x} vt0={:#x} slot0={:#x}\n",
            text.0, text.1, v0, s0
        ));
    }
    let slb = SL_BASE.load(Ordering::Relaxed);
    let mut gpatch = 0u32;
    if slb != 0 {
        if let Some(buf) = read_mem(&mut mem, slb, 0x6a000) {
            let mut gi = 0u64;
            for off in (0..buf.len() - 8).step_by(8) {
                let mut a = [0u8; 8];
                a.copy_from_slice(&buf[off..off + 8]);
                let v = u64::from_le_bytes(a);
                if v < text.0 || v >= text.1 {
                    continue;
                }
                let stub = code_base + cursor;
                cursor += 32;
                let mut b = [0u8; 32];
                b[0] = 0x49;
                b[1] = 0xBA;
                b[2..10].copy_from_slice(&v.to_le_bytes());
                b[10] = 0x41;
                b[11] = 0xBB;
                b[12..16].copy_from_slice(&((0x100 + gi) as u32).to_le_bytes());
                b[16] = 0x50;
                b[17] = 0x48;
                b[18] = 0xB8;
                b[19..27].copy_from_slice(&common.to_le_bytes());
                b[27] = 0xFF;
                b[28] = 0xE0;
                unsafe {
                    std::ptr::copy_nonoverlapping(b.as_ptr(), stub as *mut u8, 32);
                    let addr = slb + off as u64;
                    std::ptr::write_unaligned(addr as *mut u64, stub);
                }
                gi += 1;
                gpatch += 1;
            }
        }
    }

    if std::path::Path::new("/tmp/slcb_on").exists() {
        patch_dispatch_fn();
    }
    if std::path::Path::new("/tmp/slrecv_on").exists() {
        patch_recv_entry();
    }
    if std::path::Path::new("/tmp/slconv_on").exists() {
        patch_conv_entry();
    }
    if std::path::Path::new("/tmp/slpkt_on").exists() {
        patch_pkt_ret();
    }
    if std::path::Path::new("/tmp/slcall_on").exists() {
        patch_call_conv();
    }
    if std::path::Path::new("/tmp/slparse_on").exists() {
        patch_call_parse();
    }
    let msg = format!(
        "[slshim] vttrace vtables={} typeinfos={} patched={} globals={}\n",
        vtables.len(),
        typeinfos.len(),
        patched,
        gpatch
    );
    crate::log(&msg);
}

extern "C" {
    fn malloc(size: usize) -> *mut u8;
    fn dlopen(f: *const std::os::raw::c_char, flags: i32) -> *mut c_void;
    fn dlsym(h: *mut c_void, s: *const std::os::raw::c_char) -> *mut c_void;
}

fn put64(p: *mut u8, off: usize, v: u64) {
    unsafe { std::ptr::write_unaligned(p.add(off) as *mut u64, v) }
}

fn vi(mut v: u64, out: &mut Vec<u8>) {
    while v >= 0x80 {
        out.push((v as u8) | 0x80);
        v >>= 7;
    }
    out.push(v as u8);
}

fn tg(field: u32, wire: u8, out: &mut Vec<u8>) {
    vi(((field as u64) << 3) | wire as u64, out);
}

fn f_u32(field: u32, v: u32, out: &mut Vec<u8>) {
    tg(field, 0, out);
    vi(v as u64, out);
}

fn f_bytes(field: u32, b: &[u8], out: &mut Vec<u8>) {
    tg(field, 2, out);
    vi(b.len() as u64, out);
    out.extend_from_slice(b);
}

fn enc_body(uin: u32, text: &str, seq: u32, rnd: u32, flag: i32) -> Vec<u8> {
    let mut c2c = Vec::new();
    f_u32(1, uin, &mut c2c);
    let mut rh = Vec::new();
    f_bytes(1, &c2c, &mut rh);

    let mut ch = Vec::new();
    f_u32(1, 1, &mut ch);
    f_u32(2, 0, &mut ch);
    f_u32(3, 11, &mut ch);

    let mut te = Vec::new();
    f_bytes(1, text.as_bytes(), &mut te);
    let mut elem = Vec::new();
    f_bytes(1, &te, &mut elem);
    let mut rt = Vec::new();
    f_bytes(2, &elem, &mut rt);
    let mut mb = Vec::new();
    f_bytes(1, &rt, &mut mb);

    let mut ctrl = Vec::new();
    f_u32(1, flag as u32, &mut ctrl);

    let mut out = Vec::new();
    f_bytes(1, &rh, &mut out);
    f_bytes(2, &ch, &mut out);
    f_bytes(3, &mb, &mut out);
    f_u32(4, seq, &mut out);
    f_u32(5, rnd, &mut out);
    f_bytes(6, &[], &mut out);
    f_u32(8, 0, &mut out);
    f_u32(9, 0, &mut out);
    f_bytes(12, &ctrl, &mut out);
    f_u32(14, 0, &mut out);
    out
}

fn find_msf(mem: &mut File, others: &[(u64, u64)], text: (u64, u64)) -> Option<(u64, u64)> {
    let needle = b"N2nt10MSFServiceE";
    let mut name_addr = 0u64;
    for (s, e) in others {
        if let Some(buf) = read_mem(mem, *s, (e - s) as usize) {
            if let Some(pos) = find(&buf, needle) {
                name_addr = s + pos as u64;
                break;
            }
        }
    }
    if name_addr == 0 {
        return None;
    }
    let mut ti = 0u64;
    for (s, e) in others {
        if let Some(buf) = read_mem(mem, *s, (e - s) as usize) {
            let pat = name_addr.to_le_bytes();
            let mut i = 0usize;
            while let Some(pos) = find(&buf[i..], &pat) {
                let loc = s + (i + pos) as u64;
                let t = loc.wrapping_sub(8);
                if let Some(w) = read_u64(mem, t + 8) {
                    if w == name_addr {
                        ti = t;
                        break;
                    }
                }
                i += pos + 1;
            }
        }
        if ti != 0 {
            break;
        }
    }
    if ti == 0 {
        return None;
    }
    let mut vt = 0u64;
    for (s, e) in others {
        if let Some(buf) = read_mem(mem, *s, (e - s) as usize) {
            let pat = ti.to_le_bytes();
            let mut i = 0usize;
            while let Some(pos) = find(&buf[i..], &pat) {
                let loc = s + (i + pos) as u64;
                let v = loc.wrapping_sub(8);
                if let Some(off) = read_u64(mem, v) {
                    if off == 0 {
                        vt = v;
                        break;
                    }
                }
                i += pos + 1;
            }
        }
        if vt != 0 {
            break;
        }
    }
    if vt == 0 {
        return None;
    }
    let target = vt + 16;
    let pat = target.to_le_bytes();
    for r in maps() {
        if !r.perms.contains('w') || r.path.contains("wrapper.node") {
            continue;
        }
        let chunk = 4 * 1024 * 1024u64;
        let mut base = r.start;
        while base < r.end {
            let len = std::cmp::min(chunk + 8, r.end - base) as usize;
            if let Some(buf) = read_mem(mem, base, len) {
                let mut i = 0usize;
                while let Some(pos) = find(&buf[i..], &pat) {
                    let obj = base + (i + pos) as u64;
                    if let Some(w) = read_u64(mem, obj) {
                        if w == target {
                            let _ = text;
                            return Some((obj, vt));
                        }
                    }
                    i += pos + 1;
                }
            }
            base += chunk;
        }
    }
    None
}

pub fn send_arm() {
    std::thread::spawn(|| loop {
        if std::path::Path::new("/tmp/slsend_on").exists() {
            try_send();
            let _ = std::fs::remove_file("/tmp/slsend_on");
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(200));
    });
}

fn try_send() {
    let regs = maps();
    let mut wrapper_base = 0u64;
    let mut text_lo = u64::MAX;
    let mut text_hi = 0u64;
    let mut others: Vec<(u64, u64)> = Vec::new();
    for r in &regs {
        if !r.path.contains("wrapper.node") {
            continue;
        }
        if r.perms.contains('x') {
            if r.start < text_lo {
                text_lo = r.start;
            }
            if r.end > text_hi {
                text_hi = r.end;
            }
        } else if r.perms.contains('r') {
            others.push((r.start, r.end));
        }
        if r.start < wrapper_base || wrapper_base == 0 {
            wrapper_base = r.start;
        }
    }
    if wrapper_base == 0 || text_lo == u64::MAX {
        crate::log("[slshim] send: wrapper not found\n");
        return;
    }
    let mut mem = match File::open("/proc/self/mem") {
        Ok(f) => f,
        Err(_) => return,
    };
    let (msf, _vt) = match find_msf(&mut mem, &others, (text_lo, text_hi)) {
        Some(v) => v,
        None => {
            crate::log("[slshim] send: msf instance not found\n");
            return;
        }
    };

    crate::log(&format!(
        "[slshim] send: msf={:#x} base={:#x}\n",
        msf, wrapper_base
    ));
    let body = enc_body(3794617396, "rs1", 1, 0x1234, 1735000000);

    let h = unsafe {
        dlopen(
            b"/opt/slhook/libslsend.so\0".as_ptr() as *const std::os::raw::c_char,
            2,
        )
    };
    if h.is_null() {
        crate::log("[slshim] send: dlopen helper failed\n");
        return;
    }
    let p = unsafe { dlsym(h, b"sl_send\0".as_ptr() as *const std::os::raw::c_char) };
    if p.is_null() {
        crate::log("[slshim] send: helper symbol missing\n");
        return;
    }
    let f: extern "C" fn(u64, u64, u64, *const u8, u64) -> i32 = unsafe { std::mem::transmute(p) };
    let r = f(
        msf,
        wrapper_base + 0x352b720,
        wrapper_base,
        body.as_ptr(),
        body.len() as u64,
    );
    crate::log(&format!("[slshim] send: helper ret={}\n", r));
}
