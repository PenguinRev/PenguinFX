// Offline only: never enable real native OIDB or call locate().
#include "../crates/penguinfx-hook/src/hook.cpp"
#include <cassert>
#include <iostream>

namespace {
struct SavedEnv {
    const char* key;
    bool present;
    std::string value;
    explicit SavedEnv(const char* name) : key(name), present(getenv(name) != nullptr),
        value(present ? getenv(name) : "") {}
    ~SavedEnv() { if (present) setenv(key, value.c_str(), 1); else unsetenv(key); }
};
void reply(int, const char*, const uint8_t*, size_t, void* user) {
    ++*static_cast<int*>(user);
}
void event(const char*, const uint8_t*, size_t, void*) { assert(false); }

// This fake deliberately COPIES the callback; it does not validate real native
// ownership of the original callback/request pointers or the real native ABI.
OidbCb copied_callback;
void fake_delayed(void* instance, unsigned cmd, unsigned sub,
                  std::vector<uint8_t>* body, OidbCb* cb) {
    assert(instance == nullptr && cmd == 1 && sub == 2);
    assert(*body == std::vector<uint8_t>({42}));
    copied_callback = *cb;
}
void fake_sync(void* instance, unsigned cmd, unsigned sub,
               std::vector<uint8_t>* body, OidbCb* cb) {
    fake_delayed(instance, cmd, sub, body, cb);
    (*cb)(7, "first", {10, 20});
    (*cb)(8, "duplicate", {99});
}
void test_copied_callback_lifetime() {
    assert(!experimental_native_enabled());
    assert(!g_ready && g_inst == 0 && g_slot == 0);
    g_slot = reinterpret_cast<uintptr_t>(&fake_delayed);
    int status = 0;
    std::string msg;
    std::vector<uint8_t> output;
    call_oidb(1, 2, {42}, 1, &status, &msg, &output);
    assert(status == -ETIMEDOUT && msg.empty() && output.empty());
    assert(copied_callback);
    // The original stack callback and request no longer exist at this point.
    copied_callback(0, "late", {1, 2, 3});
    copied_callback(0, "late duplicate", {4});
    assert(status == -ETIMEDOUT && msg.empty() && output.empty());
    copied_callback = {};

    g_slot = reinterpret_cast<uintptr_t>(&fake_sync);
    call_oidb(1, 2, {42}, 1, &status, &msg, &output);
    assert(status == 7 && msg == "first" && output == std::vector<uint8_t>({10, 20}));
    copied_callback(9, "after return", {30});
    assert(status == 7 && msg == "first" && output == std::vector<uint8_t>({10, 20}));
    copied_callback = {};
    g_slot = 0;
    assert(!g_ready && g_inst == 0);
}
}

int main() {
    SavedEnv native("PENGUINFX_EXPERIMENTAL_NATIVE_OIDB"), uin("PENGUINFX_UIN");
    unsetenv(native.key);
    assert(!g_ready && g_inst == 0 && g_slot == 0);
    assert(pfx_core_ready() == 0);
    int calls = 0;
    const uint8_t byte = 42;
    assert(pfx_core_send_oidb(1, 2, nullptr, 0, reply, &calls) == -ENOSYS);
    assert(pfx_core_send_oidb(1, 2, &byte, 0, reply, &calls) == -ENOSYS);
    assert(pfx_core_send_oidb(1, 2, &byte, 1, reply, &calls) == -ENOSYS);
    assert(pfx_core_send_oidb(1, 2, nullptr, 1, reply, &calls) == -EINVAL);
    assert(pfx_core_send_oidb(1, 2, nullptr, 0, nullptr, &calls) == -EINVAL);
    assert(pfx_core_send_oidb(1, 2, &byte, PFX_CORE_MAX_BODY_SIZE + 1u, reply, &calls) == -EMSGSIZE);
    assert(pfx_core_send_oidb(1, 2, &byte, SIZE_MAX, reply, &calls) == -EMSGSIZE);
    assert(pfx_core_send_cmd("test", nullptr, 0, reply, &calls) == -ENOSYS);
    assert(pfx_core_send_cmd("test", &byte, 0, reply, &calls) == -ENOSYS);
    assert(pfx_core_send_cmd("test", &byte, 1, reply, &calls) == -ENOSYS);
    assert(pfx_core_send_cmd(nullptr, nullptr, 0, reply, &calls) == -EINVAL);
    assert(pfx_core_send_cmd("", nullptr, 0, reply, &calls) == -EINVAL);
    assert(pfx_core_send_cmd("test", nullptr, 1, reply, &calls) == -EINVAL);
    assert(pfx_core_send_cmd("test", nullptr, 0, nullptr, &calls) == -EINVAL);
    assert(pfx_core_send_cmd("test", &byte, PFX_CORE_MAX_BODY_SIZE + 1u, reply, &calls) == -EMSGSIZE);
    assert(pfx_core_send_cmd("test", &byte, SIZE_MAX, reply, &calls) == -EMSGSIZE);
    assert(pfx_core_subscribe(nullptr, nullptr) == -EINVAL);
    assert(pfx_core_subscribe(event, nullptr) == -ENOSYS);
    assert(pfx_core_unsubscribe() == -ENOSYS);
    for (const char* flag : {"", "0", "true", "01", "1 "}) {
        setenv(native.key, flag, 1);
        assert(pfx_core_ready() == 0);
        assert(pfx_core_send_oidb(1, 2, nullptr, 0, reply, &calls) == -ENOSYS);
    }
    assert(calls == 0);
    assert(!g_ready && g_inst == 0 && g_slot == 0);
    unsetenv(uin.key);
    assert(pfx_core_uin() == 0);
    for (const char* invalid : {"", "0", "-1", "+1", " 1", "1 ", "1x",
                                "18446744073709551616", "99999999999999999999999999999999"}) {
        setenv(uin.key, invalid, 1);
        assert(pfx_core_uin() == 0);
    }
    setenv(uin.key, "123456789", 1);
    assert(pfx_core_uin() == 123456789);
    setenv(uin.key, "00042", 1);
    assert(pfx_core_uin() == 42);
    setenv(uin.key, "18446744073709551615", 1);
    assert(pfx_core_uin() == UINT64_MAX);
    assert(std::string(pfx_core_version()) == "penguinfx-core/0.2.0");
    test_copied_callback_lifetime();
    std::cout << "core_offline: all checks passed (no locate/real native calls)\n";
}
