#include <cstdint>
#include <cstring>
#include <cstdio>
#include <cstdlib>
#include <string>
#include <vector>
#include <mutex>
#include <condition_variable>
#include <chrono>
#include <functional>
#include <memory>
#include <cerrno>
#include <limits>
#include <new>
#include <fcntl.h>
#include <unistd.h>
#include <stdarg.h>
#include "../../penguinfx-core-abi/include/pfx_core.h"

namespace {

struct Region { uint64_t start, end; char perms[5]; };

std::vector<Region> self_maps() {
    std::vector<Region> out;
    FILE* f = fopen("/proc/self/maps", "r");
    if (!f) return out;
    char line[1024];
    while (fgets(line, sizeof(line), f)) {
        Region r{};
        if (sscanf(line, "%lx-%lx %4s", &r.start, &r.end, r.perms) >= 3) out.push_back(r);
    }
    fclose(f);
    return out;
}

bool mem_read(int fd, uint64_t addr, void* buf, size_t n) {
    return pread(fd, buf, n, (off_t)addr) == (ssize_t)n;
}

uint64_t find_bytes(int fd, const std::vector<Region>& regs, const char* needle, size_t nl, uint64_t limit) {
    for (auto& r : regs) {
        if (r.perms[0] != 'r') continue;
        uint64_t len = r.end - r.start;
        if (len > limit) continue;
        std::vector<uint8_t> buf(len);
        if (!mem_read(fd, r.start, buf.data(), len)) continue;
        for (size_t i = 0; i + nl <= len; ++i)
            if (memcmp(buf.data() + i, needle, nl) == 0) return r.start + i;
    }
    return 0;
}

uint64_t find_qword(int fd, const std::vector<Region>& regs, uint64_t value, uint64_t limit) {
    uint8_t pat[8]; memcpy(pat, &value, 8);
    for (auto& r : regs) {
        if (r.perms[0] != 'r') continue;
        uint64_t len = r.end - r.start;
        if (len > limit) continue;
        std::vector<uint8_t> buf(len);
        if (!mem_read(fd, r.start, buf.data(), len)) continue;
        for (size_t i = 0; i + 8 <= len; i += 8)
            if (memcmp(buf.data() + i, pat, 8) == 0) return r.start + i;
    }
    return 0;
}

void clog(const char* fmt, ...) {
    char b[512]; va_list ap; va_start(ap, fmt);
    int n = vsnprintf(b, sizeof(b), fmt, ap); va_end(ap);
    if (n <= 0) return;
    char p[64]; snprintf(p, sizeof(p), "/tmp/pfx-core-%d.log", (int)getpid());
    int fd = open(p, O_WRONLY|O_CREAT|O_APPEND, 0644);
    if (fd < 0) return;
    const size_t used = static_cast<size_t>(n) < sizeof(b) ? static_cast<size_t>(n) : sizeof(b) - 1;
    const ssize_t written = write(fd, b, used);
    (void)written;
    close(fd);
}

uint64_t find_qword_w(int fd, const std::vector<Region>& regs, uint64_t value, uint64_t limit) {
    uint8_t pat[8]; memcpy(pat, &value, 8);
    for (auto& r : regs) {
        if (r.perms[0] != 'r' || r.perms[1] != 'w') continue;
        uint64_t len = r.end - r.start;
        if (len > limit) continue;
        std::vector<uint8_t> buf(len);
        if (!mem_read(fd, r.start, buf.data(), len)) continue;
        for (size_t i = 0; i + 8 <= len; i += 8)
            if (memcmp(buf.data() + i, pat, 8) == 0) return r.start + i;
    }
    return 0;
}

std::mutex g_mu;
uint64_t g_inst = 0;
uint64_t g_slot = 0;
bool g_ready = false;

bool locate() {
    std::lock_guard<std::mutex> lock(g_mu);
    if (g_ready) return true;
    int fd = open("/proc/self/mem", O_RDONLY);
    if (fd < 0) return false;
    auto regs = self_maps();
    constexpr char type_name[] = "N2nt13KernelDependsE";
    uint64_t name = find_bytes(fd, regs, type_name, sizeof(type_name) - 1, 256ull * 1024 * 1024);
    uint64_t np = name ? find_qword(fd, regs, name, 256ull * 1024 * 1024) : 0;
    uint64_t ti = np ? np - 8 : 0;
    uint64_t tip = ti ? find_qword(fd, regs, ti, 256ull * 1024 * 1024) : 0;
    uint64_t vt = tip ? tip - 8 : 0;
    uint64_t inst = vt ? find_qword_w(fd, regs, vt + 16, 256ull * 1024 * 1024) : 0;
    clog("locate name=%llx np=%llx ti=%llx tip=%llx vt=%llx inst=%llx\n",
         (unsigned long long)name,(unsigned long long)np,(unsigned long long)ti,
         (unsigned long long)tip,(unsigned long long)vt,(unsigned long long)inst);
    uint8_t slot[8] = {0};
    bool ok = inst && mem_read(fd, vt + 26 * 8, slot, 8);
    close(fd);
    if (!ok) return false;
    uint64_t candidate_slot = 0;
    memcpy(&candidate_slot, slot, 8);
    if (!candidate_slot) return false;
    g_slot = candidate_slot;
    g_inst = inst;
    g_ready = true;
    return true;
}

using OidbCb = std::function<void(int, const std::string&, const std::vector<uint8_t>&)>;

struct Wait {
    std::mutex mu;
    std::condition_variable cv;
    bool done = false;
    int status = 1;
    std::string msg;
    std::vector<uint8_t> body;
};

bool experimental_native_enabled() {
    const char* value = getenv("PENGUINFX_EXPERIMENTAL_NATIVE_OIDB");
    return value && strcmp(value, "1") == 0;
}

// EXPERIMENTAL ONLY: native ownership of both pointer arguments is unknown.
// Shared state fixes only a dangling Wait capture if native copies the callback.
// It does NOT validate request/callback object lifetimes, ABI, ownership transfer,
// or the discovered function pointer. Retaining &moved or &cb remains unsafe.
// Disabled by default; no process-lifetime leaks are used to mask this risk.
void call_oidb(uint32_t cmd, uint32_t sub, const std::vector<uint8_t>& body, int timeout_ms,
               int* status, std::string* msg, std::vector<uint8_t>* out) {
    using Fn = void (*)(void*, unsigned, unsigned, std::vector<uint8_t>*, OidbCb*);
    Fn fn = reinterpret_cast<Fn>(g_slot);
    std::vector<uint8_t> moved = body;
    auto w = std::make_shared<Wait>();
    OidbCb cb = [w](int code, const std::string& m, const std::vector<uint8_t>& d) {
        std::lock_guard<std::mutex> lk(w->mu);
        if (w->done) return;
        try {
            w->msg = m; w->body = d; w->status = code;
        } catch (...) {
            w->msg.clear(); w->body.clear(); w->status = -ENOMEM;
        }
        w->done = true;
        w->cv.notify_all();
    };
    // After native invocation, all outcomes are completions, not rejection.
    try {
        fn(reinterpret_cast<void*>(g_inst), cmd, sub, &moved, &cb);
        std::unique_lock<std::mutex> lk(w->mu);
        if (!w->cv.wait_for(lk, std::chrono::milliseconds(timeout_ms), [&]{ return w->done; })) {
            w->done = true;
            *status = -ETIMEDOUT;
            return;
        }
        *status = w->status; msg->swap(w->msg); out->swap(w->body);
    } catch (...) {
        *status = -EIO;
    }
}

}

extern "C" int pfx_core_ready(void) {
    if (!experimental_native_enabled()) return 0;
    try { return locate() ? 1 : 0; } catch (...) { return 0; }
}

extern "C" uint64_t pfx_core_uin(void) {
    const char* v = getenv("PENGUINFX_UIN");
    if (!v || !*v) return 0;
    uint64_t value = 0;
    for (; *v; ++v) {
        if (*v < '0' || *v > '9') return 0;
        const uint64_t digit = static_cast<uint64_t>(*v - '0');
        if (value > (std::numeric_limits<uint64_t>::max() - digit) / 10) return 0;
        value = value * 10 + digit;
    }
    return value;
}

extern "C" const char* pfx_core_version(void) { return "penguinfx-core/0.2.0"; }

extern "C" int pfx_core_send_oidb(uint32_t cmd, uint32_t sub, const uint8_t* body, size_t len,
                                   pfx_reply_cb cb, void* user) {
    if (!cb || (!body && len)) return -EINVAL;
    if (len > PFX_CORE_MAX_BODY_SIZE) return -EMSGSIZE;
    if (!experimental_native_enabled()) return -ENOSYS;
    int status = -EIO; std::string msg; std::vector<uint8_t> out;
    try {
        if (!locate()) return -ENODEV;
        std::vector<uint8_t> in;
        if (len) in.assign(body, body + len);
        call_oidb(cmd, sub, in, 5000, &status, &msg, &out);
    } catch (const std::bad_alloc&) { return -ENOMEM; }
      catch (...) { return -EIO; }
    cb(status, msg.c_str(), out.empty() ? nullptr : out.data(), out.size(), user);
    return 0;
}

extern "C" int pfx_core_send_cmd(const char* cmd, const uint8_t* body, size_t len,
                                 pfx_reply_cb cb, void* user) {
    (void)user;
    if (!cmd || !*cmd || !cb || (!body && len)) return -EINVAL;
    if (len > PFX_CORE_MAX_BODY_SIZE) return -EMSGSIZE;
    return -ENOSYS;
}

extern "C" int pfx_core_subscribe(pfx_event_cb cb, void* user) {
    (void)user;
    return cb ? -ENOSYS : -EINVAL;
}

extern "C" int pfx_core_unsubscribe(void) { return -ENOSYS; }
