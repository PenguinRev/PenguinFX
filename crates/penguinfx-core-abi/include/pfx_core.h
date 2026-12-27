#pragma once
#include <stdint.h>
#include <stddef.h>

#ifdef __cplusplus
extern "C" {
#endif

/* Callback strings/body are borrowed for the call only. Callbacks must not throw. */
typedef void (*pfx_reply_cb)(int status, const char* msg, const uint8_t* body, size_t len, void* user);
typedef void (*pfx_event_cb)(const char* cmd, const uint8_t* body, size_t len, void* user);

/* Default core is offline/fail-closed: ready=0 and OIDB returns -ENOSYS.
 * PENGUINFX_EXPERIMENTAL_NATIVE_OIDB=1 opts into UNVERIFIED native ABI and
 * pointer ownership assumptions; this is not a production-safety guarantee. */
int pfx_core_ready(void);
/* Decimal uint64 environment UIN; missing, malformed, overflow or zero => 0. */
uint64_t pfx_core_uin(void);
const char* pfx_core_version(void);

#define PFX_CORE_MAX_BODY_SIZE (16u * 1024u * 1024u)

/* Send contract: nonzero means rejected and NO callback; errors are negative
 * errno values. Zero means accepted and exactly one callback, possibly before
 * send returns. Completion status is independent of acceptance; local errors
 * such as timeout use negative errno, native statuses are passed through.
 * cb is required; user may be NULL; body may be NULL only when len is zero.
 * Payloads above PFX_CORE_MAX_BODY_SIZE are rejected with -EMSGSIZE.
 * Inputs are borrowed during send; caller owns user through completion.
 * send_cmd additionally requires a non-NULL, nonempty NUL-terminated cmd.
 * Unimplemented operations return -ENOSYS without callbacks. */
int pfx_core_send_oidb(uint32_t cmd, uint32_t sub, const uint8_t* body, size_t len,
                       pfx_reply_cb cb, void* user);
int pfx_core_send_cmd(const char* cmd, const uint8_t* body, size_t len,
                      pfx_reply_cb cb, void* user);

/* Events are unimplemented: subscribe/unsubscribe return -ENOSYS; a NULL
 * subscribe callback returns -EINVAL. No registration is made on failure. */
int pfx_core_subscribe(pfx_event_cb cb, void* user);
int pfx_core_unsubscribe(void);

#ifdef __cplusplus
}
#endif
