/*
 * jimm-oscar C API. JSON in, JSON out.
 *
 * Every function that returns `char *` returns a JSON string that must be
 * released with jimm_free():
 *
 *   {"ok": <value>}
 *   {"error": {"kind": "<kind>", "message": "<text>"}}
 *
 * Kinds: network, login_refused, rejected, not_found, already_exists,
 * invalid_argument, timeout, not_connected, closed, internal.
 *
 * Calls block the calling thread. Events queue in the background between
 * jimm_poll() calls. Methods and JSON shapes: docs/en/PHP.md.
 */
#ifndef JIMM_OSCAR_H
#define JIMM_OSCAR_H

#include <stdint.h>

#ifdef __cplusplus
extern "C" {
#endif

/* Signs on. options: {"host","port","uin","password", ...}.
 * ok: {"handle": <n>, "uin": <n>} */
char *jimm_connect(const char *options);

/* Runs a client method; args is a JSON object or NULL. */
char *jimm_call(uint64_t handle, const char *method, const char *args);

/* Up to max_events events; waits up to timeout_ms for the first (0: no wait).
 * ok: [ {"type": "message", ...}, ... ]. Error "closed": no more events. */
char *jimm_poll(uint64_t handle, uint32_t timeout_ms, uint32_t max_events);

/* Waits up to timeout_ms until some client queued events or stopped.
 * ok: [handle, ...], each once; [] when the time ran out. Read each with
 * jimm_poll(handle, 0, max): one thread can watch every client. */
char *jimm_wait(uint32_t timeout_ms);
/* Signs off and releases the handle. Safe to call twice. */
char *jimm_close(uint64_t handle);

/* Releases a string returned above. */
void jimm_free(char *reply);

/* Library version. Static: do not free. */
const char *jimm_version(void);

#ifdef __cplusplus
}
#endif

#endif
