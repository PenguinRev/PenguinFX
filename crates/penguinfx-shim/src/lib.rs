use std::ffi::{CStr, CString};
use std::os::raw::{c_char, c_int, c_void};
use std::sync::atomic::{AtomicBool, Ordering};

mod vt;

extern "C" {
    fn dlsym(handle: *mut c_void, symbol: *const c_char) -> *mut c_void;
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
    fn unsetenv(name: *const c_char) -> c_int;
}

const RTLD_NEXT: *mut c_void = -1isize as *mut c_void;
const RTLD_NOW: c_int = 2;
const RTLD_GLOBAL: c_int = 0x100;

const PROT_R: c_int = 1;
const PROT_W: c_int = 2;
const PROT_X: c_int = 4;
const MAP_PRIVATE_ANON: c_int = 0x22;

fn so_path() -> String {
    std::env::var("PENGUINFX_HOOK_SO").unwrap_or_else(|_| "/opt/slhook/sl.so".to_string())
}

type DlopenFn = unsafe extern "C" fn(*const c_char, c_int) -> *mut c_void;

static DONE: AtomicBool = AtomicBool::new(false);

pub(crate) fn log(s: &str) {
    unsafe {
        write(2, s.as_ptr() as *const c_void, s.len());
    }
}

unsafe fn real_dlopen() -> Option<DlopenFn> {
    let name = CString::new("dlopen").unwrap();
    let p = dlsym(RTLD_NEXT, name.as_ptr());
    if p.is_null() {
        None
    } else {
        Some(std::mem::transmute::<*mut c_void, DlopenFn>(p))
    }
}

unsafe fn sym_in(handle: *mut c_void, name: &str) -> u64 {
    let c = CString::new(name).unwrap();
    dlsym(handle, c.as_ptr()) as u64
}

#[derive(Clone, Copy, Default)]
struct Phdr {
    p_type: u32,
    p_flags: u32,
    p_offset: u64,
    p_vaddr: u64,
    p_filesz: u64,
    p_memsz: u64,
}

#[derive(Clone, Copy, Default)]
struct Sym {
    st_name: u32,
    st_value: u64,
    st_shndx: u16,
}

struct Elf<'a> {
    data: &'a [u8],
    phdrs: Vec<Phdr>,
}

impl<'a> Elf<'a> {
    fn parse(data: &'a [u8]) -> Option<Elf<'a>> {
        if data.len() < 0x40 || &data[0..4] != b"\x7fELF" || data[4] != 2 || data[5] != 1 {
            return None;
        }
        let phoff = u64::from_le_bytes(data[0x20..0x28].try_into().ok()?);
        let phentsize = u16::from_le_bytes(data[0x36..0x38].try_into().ok()?) as usize;
        let phnum = u16::from_le_bytes(data[0x38..0x3a].try_into().ok()?) as usize;
        let mut phdrs = Vec::new();
        for i in 0..phnum {
            let o = phoff as usize + i * phentsize;
            if o + 56 > data.len() {
                break;
            }
            let g = |x: usize| u64::from_le_bytes(data[o + x..o + x + 8].try_into().unwrap());
            phdrs.push(Phdr {
                p_type: u32::from_le_bytes(data[o..o + 4].try_into().unwrap()),
                p_flags: u32::from_le_bytes(data[o + 4..o + 8].try_into().unwrap()),
                p_offset: g(8),
                p_vaddr: g(16),
                p_filesz: g(32),
                p_memsz: g(40),
            });
        }
        Some(Elf { data, phdrs })
    }

    fn v2o(&self, vaddr: u64) -> Option<usize> {
        for p in &self.phdrs {
            if p.p_type == 1 && vaddr >= p.p_vaddr && vaddr < p.p_vaddr + p.p_filesz {
                return Some((vaddr - p.p_vaddr + p.p_offset) as usize);
            }
        }
        None
    }

    fn dynamic(&self) -> Vec<(i64, u64)> {
        let mut out = Vec::new();
        let mut off = None;
        let mut size = 0u64;
        for p in &self.phdrs {
            if p.p_type == 2 {
                off = Some(p.p_offset as usize);
                size = p.p_filesz;
            }
        }
        let start = match off {
            Some(o) => o,
            None => return out,
        };
        for i in 0..(size / 16) as usize {
            let o = start + i * 16;
            if o + 16 > self.data.len() {
                break;
            }
            let tag = i64::from_le_bytes(self.data[o..o + 8].try_into().unwrap());
            let val = u64::from_le_bytes(self.data[o + 8..o + 16].try_into().unwrap());
            if tag == 0 {
                break;
            }
            out.push((tag, val));
        }
        out
    }

    fn strtab(&self) -> u64 {
        for (t, v) in self.dynamic() {
            if t == 5 {
                return v;
            }
        }
        0
    }

    fn symtab(&self) -> Vec<Sym> {
        let dyns = self.dynamic();
        let mut symtab = 0u64;
        let mut syment = 24u64;
        for (t, v) in &dyns {
            match *t {
                6 => symtab = *v,
                11 => syment = *v,
                _ => {}
            }
        }
        let mut out = Vec::new();
        if symtab == 0 {
            return out;
        }
        for i in 0..200000usize {
            let o = match self.v2o(symtab + i as u64 * syment) {
                Some(o) => o,
                None => break,
            };
            if o + 24 > self.data.len() {
                break;
            }
            let st_name = u32::from_le_bytes(self.data[o..o + 4].try_into().unwrap());
            let st_shndx = u16::from_le_bytes(self.data[o + 6..o + 8].try_into().unwrap());
            let st_value = u64::from_le_bytes(self.data[o + 8..o + 16].try_into().unwrap());
            if st_name == 0 && st_value == 0 && st_shndx == 0 && i > 0 {
                break;
            }
            out.push(Sym {
                st_name,
                st_value,
                st_shndx,
            });
        }
        out
    }

    fn sym_name(&self, off: u32) -> Option<String> {
        let strtab = self.strtab();
        let o = self.v2o(strtab + off as u64)?;
        let end = self.data[o..].iter().position(|&c| c == 0)?;
        Some(String::from_utf8_lossy(&self.data[o..o + end]).to_string())
    }

    fn needed(&self) -> Vec<String> {
        let strtab = self.strtab();
        let mut out = Vec::new();
        for (t, v) in self.dynamic() {
            if t == 1 {
                if let Some(o) = self.v2o(strtab + v) {
                    if let Some(e) = self.data[o..].iter().position(|&c| c == 0) {
                        out.push(String::from_utf8_lossy(&self.data[o..o + e]).to_string());
                    }
                }
            }
        }
        out
    }
}

unsafe fn manual_load() -> Option<u64> {
    let data = match std::fs::read(so_path()) {
        Ok(d) => d,
        Err(e) => {
            log(&format!("[slshim] read so failed: {}\n", e));
            return None;
        }
    };
    let elf = match Elf::parse(&data) {
        Some(e) => e,
        None => {
            log("[slshim] elf parse failed\n");
            return None;
        }
    };

    let mut handles: Vec<*mut c_void> = Vec::new();
    if let Some(dl) = real_dlopen() {
        for dep in elf.needed() {
            let c = CString::new(dep.clone()).unwrap();
            let h = dl(c.as_ptr(), RTLD_NOW | RTLD_GLOBAL);
            if !h.is_null() {
                handles.push(h);
            }
        }
    }

    let page = 0x1000u64;
    let mut lo = u64::MAX;
    let mut hi = 0u64;
    for p in &elf.phdrs {
        if p.p_type == 1 {
            lo = lo.min(p.p_vaddr);
            hi = hi.max(p.p_vaddr + p.p_memsz);
        }
    }
    if lo == u64::MAX {
        return None;
    }
    let lo_page = lo & !(page - 1);
    let span = (hi - lo_page + page - 1) & !(page - 1);
    let base = mmap(
        std::ptr::null_mut(),
        span as usize,
        PROT_R | PROT_W | PROT_X,
        MAP_PRIVATE_ANON,
        -1,
        0,
    );
    if base as isize == -1 {
        log("[slshim] mmap failed\n");
        return None;
    }
    let base = base as u64;

    for p in &elf.phdrs {
        if p.p_type != 1 || p.p_memsz == 0 {
            continue;
        }
        let dst = base + (p.p_vaddr - lo_page);
        if p.p_filesz > 0 {
            let s = p.p_offset as usize;
            let e = s + p.p_filesz as usize;
            if e > data.len() {
                continue;
            }
            std::ptr::copy_nonoverlapping(data[s..e].as_ptr(), dst as *mut u8, p.p_filesz as usize);
        }
    }

    let dyns = elf.dynamic();
    let (mut rela, mut relasz, mut relaent) = (0u64, 0u64, 24u64);
    let (mut jmprel, mut pltrelsz) = (0u64, 0u64);
    for (t, v) in &dyns {
        match *t {
            7 => rela = *v,
            8 => relasz = *v,
            9 => relaent = *v,
            23 => jmprel = *v,
            2 => pltrelsz = *v,
            _ => {}
        }
    }
    let syms = elf.symtab();
    let mut cache: std::collections::HashMap<String, u64> = std::collections::HashMap::new();

    let mut resolve = |name: &str| -> u64 {
        if name == "__gmon_start__" {
            return 0;
        }
        if let Some(v) = cache.get(name) {
            return *v;
        }
        let mut addr = 0u64;
        for h in &handles {
            addr = sym_in(*h, name);
            if addr != 0 {
                break;
            }
        }
        if addr == 0 {
            addr = sym_in(std::ptr::null_mut(), name);
        }
        cache.insert(name.to_string(), addr);
        addr
    };

    let mut unresolved = 0;
    let mut apply = |off: u64, rtype: u32, symidx: u32, addend: i64| {
        let dst = base + (off - lo_page);
        let val: u64 = match rtype {
            8 => base.wrapping_add(addend as u64),
            6 | 7 => {
                let s = syms.get(symidx as usize).copied().unwrap_or_default();
                let name = elf.sym_name(s.st_name).unwrap_or_default();
                let a = resolve(&name);
                if a == 0 {
                    unresolved += 1;
                }
                a
            }
            1 => {
                let s = syms.get(symidx as usize).copied().unwrap_or_default();
                let name = elf.sym_name(s.st_name).unwrap_or_default();
                let a = resolve(&name);
                if a == 0 {
                    unresolved += 1;
                }
                a.wrapping_add(addend as u64)
            }
            _ => {
                unresolved += 1;
                0
            }
        };
        std::ptr::write_unaligned(dst as *mut u64, val);
    };

    for (start, size) in [(rela, relasz), (jmprel, pltrelsz)] {
        if start == 0 {
            continue;
        }
        for i in 0..(size / relaent) as usize {
            let o = match elf.v2o(start + i as u64 * relaent) {
                Some(o) => o,
                None => break,
            };
            let r_offset = u64::from_le_bytes(data[o..o + 8].try_into().unwrap());
            let r_info = u64::from_le_bytes(data[o + 8..o + 16].try_into().unwrap());
            let r_addend = i64::from_le_bytes(data[o + 16..o + 24].try_into().unwrap());
            apply(
                r_offset,
                (r_info & 0xffffffff) as u32,
                (r_info >> 32) as u32,
                r_addend,
            );
        }
    }
    log(&format!(
        "[slshim] manual map base={:#x} span={:#x} unresolved={}\n",
        base, span, unresolved
    ));

    for p in &elf.phdrs {
        if p.p_type != 1 {
            continue;
        }
        let f = p.p_flags;
        let prot = (if f & 4 != 0 { PROT_R } else { 0 })
            | (if f & 2 != 0 { PROT_W } else { 0 })
            | (if f & 1 != 0 { PROT_X } else { 0 });
        mprotect(
            (base + (p.p_vaddr - lo_page)) as *mut c_void,
            p.p_memsz as usize,
            prot,
        );
    }

    let (mut dt_init, mut init_array, mut init_arraysz) = (0u64, 0u64, 0u64);
    for (t, v) in &dyns {
        match *t {
            12 => dt_init = *v,
            0x19 => init_array = *v,
            0x1b => init_arraysz = *v,
            _ => {}
        }
    }
    if dt_init != 0 {
        let f: unsafe extern "C" fn() = std::mem::transmute(base + (dt_init - lo_page));
        f();
    }
    if init_array != 0 {
        for i in 0..(init_arraysz / 8) as usize {
            let slot = (base + (init_array - lo_page) + i as u64 * 8) as *const u64;
            let f = std::ptr::read_unaligned(slot);
            if f != 0 {
                let fun: unsafe extern "C" fn() = std::mem::transmute(f);
                fun();
            }
        }
    }

    let mut entry = 0u64;
    for s in elf.symtab() {
        if s.st_shndx == 0 {
            continue;
        }
        if let Some(n) = elf.sym_name(s.st_name) {
            if n == "snowluma_linux_hook_start_dynamic" {
                entry = base + s.st_value;
            }
        }
    }
    if entry == 0 {
        log("[slshim] start_dynamic missing\n");
        return None;
    }
    let start: unsafe extern "C" fn() -> c_int = std::mem::transmute(entry);
    let r = start();
    log(&format!("[slshim] manual start_dynamic -> {}\n", r));
    load_trans();
    vt::set_base(base);
    Some(base)
}

unsafe fn load_trans() {
    let p = match std::env::var("PENGUINFX_TRANS_SO") {
        Ok(v) => v,
        Err(_) => return,
    };
    let dl = match real_dlopen() {
        Some(f) => f,
        None => return,
    };
    let c = CString::new(p).unwrap();
    let h = dl(c.as_ptr(), RTLD_NOW | RTLD_GLOBAL);
    if h.is_null() {
        log("[slshim] trans dlopen failed\n");
        return;
    }
    let f = sym_in(h, "pfx_trans_start");
    if f == 0 {
        log("[slshim] trans start missing\n");
        return;
    }
    let start: unsafe extern "C" fn() -> c_int = std::mem::transmute(f);
    log(&format!("[slshim] trans start -> {}\n", start()));
}

unsafe fn dlopen_load() {
    let dl = match real_dlopen() {
        Some(f) => f,
        None => return,
    };
    let path = CString::new(so_path()).unwrap();
    let sl = dl(path.as_ptr(), RTLD_NOW | RTLD_GLOBAL);
    if sl.is_null() {
        log("[slshim] dlopen so failed\n");
        return;
    }
    let p = sym_in(sl, "snowluma_linux_hook_start_dynamic");
    if p == 0 {
        log("[slshim] start_dynamic absent; continuing with trans\n");
    } else {
        let start: unsafe extern "C" fn() -> c_int = std::mem::transmute(p);
        let r = start();
        log(&format!("[slshim] dlopen start_dynamic -> {}\n", r));
    }
    load_trans();
}

#[no_mangle]
pub unsafe extern "C" fn dlopen(filename: *const c_char, flags: c_int) -> *mut c_void {
    let real = match real_dlopen() {
        Some(f) => f,
        None => return std::ptr::null_mut(),
    };
    let h = real(filename, flags);
    if h.is_null() || filename.is_null() || DONE.load(Ordering::Acquire) {
        return h;
    }
    let name = CStr::from_ptr(filename).to_string_lossy().to_string();
    if !name.contains("wrapper.node") {
        return h;
    }
    DONE.store(true, Ordering::Release);
    log("[slshim] wrapper.node loaded\n");
    // Legacy sl.so is mapped manually. PFXCore/PFXTrans are a split pair: the
    // dynamic loader must resolve trans -> core, so use real dlopen when a
    // transport library is configured.
    let manual =
        std::env::var("SLSHIM_DLOPEN").is_err() && std::env::var("PENGUINFX_TRANS_SO").is_err();
    if manual {
        manual_load();
    } else {
        dlopen_load();
    }
    vt::arm();
    vt::send_arm();

    let k = CString::new("LD_PRELOAD").unwrap();
    unsetenv(k.as_ptr());
    h
}
