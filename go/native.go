package jimmoscar

/*
#cgo linux LDFLAGS: -ldl
#include <dlfcn.h>
#include <stdint.h>
#include <stdlib.h>

// Declarations of crates/oscar-c/include/jimm_oscar.h, resolved at run time
// with dlopen so that building a Go program does not need the library.
typedef char *(*jimm_connect_fn)(const char *options);
typedef char *(*jimm_call_fn)(uint64_t handle, const char *method, const char *args);
typedef char *(*jimm_poll_fn)(uint64_t handle, uint32_t timeout_ms, uint32_t max_events);
typedef char *(*jimm_wait_fn)(uint32_t timeout_ms);
typedef char *(*jimm_close_fn)(uint64_t handle);
typedef void (*jimm_free_fn)(char *reply);
typedef const char *(*jimm_version_fn)(void);

static jimm_connect_fn p_connect;
static jimm_call_fn p_call;
static jimm_poll_fn p_poll;
static jimm_wait_fn p_wait;
static jimm_close_fn p_close;
static jimm_free_fn p_free;
static jimm_version_fn p_version;

// Returns NULL on success, otherwise a static error text.
static const char *jo_load(const char *path) {
	void *lib = dlopen(path, RTLD_NOW | RTLD_LOCAL);
	if (lib == NULL) {
		const char *err = dlerror();
		return err != NULL ? err : "dlopen failed";
	}
	p_connect = (jimm_connect_fn)dlsym(lib, "jimm_connect");
	p_call = (jimm_call_fn)dlsym(lib, "jimm_call");
	p_poll = (jimm_poll_fn)dlsym(lib, "jimm_poll");
	p_wait = (jimm_wait_fn)dlsym(lib, "jimm_wait");
	p_close = (jimm_close_fn)dlsym(lib, "jimm_close");
	p_free = (jimm_free_fn)dlsym(lib, "jimm_free");
	p_version = (jimm_version_fn)dlsym(lib, "jimm_version");
	if (!p_connect || !p_call || !p_poll || !p_wait || !p_close || !p_free || !p_version) {
		return "the library does not export the jimm_* functions";
	}
	return NULL;
}

static char *jo_connect(const char *options) { return p_connect(options); }
static char *jo_call(uint64_t h, const char *m, const char *a) { return p_call(h, m, a); }
static char *jo_poll(uint64_t h, uint32_t t, uint32_t n) { return p_poll(h, t, n); }
static char *jo_wait(uint32_t t) { return p_wait(t); }
static char *jo_close(uint64_t h) { return p_close(h); }
static void jo_free(char *reply) { p_free(reply); }
static const char *jo_version(void) { return p_version(); }
*/
import "C"

import (
	"encoding/json"
	"errors"
	"fmt"
	"os"
	"path/filepath"
	"runtime"
	"sync"
	"unsafe"
)

// LibraryEnv names the environment variable that points to the native
// library (libjimm_oscar_c.so or libjimm_oscar_c.dylib).
const LibraryEnv = "JIMM_OSCAR_LIB"

var (
	loadMu     sync.Mutex
	loaded     bool
	loadedPath string
)

// Load loads the native library from path. Call it before Connect to use a
// library at a known place; otherwise Connect loads it by itself, see
// libraryCandidates. The library is loaded once per process: a later call
// with the same path returns the first result, and a call with another path
// fails.
func Load(path string) error {
	return load([]string{path}, path)
}

func ensureLoaded() error {
	return load(libraryCandidates(), "")
}

// load loads the library once; want is the path an explicit Load asks for.
func load(paths []string, want string) error {
	loadMu.Lock()
	defer loadMu.Unlock()
	if !loaded {
		path, err := loadFrom(paths)
		if err != nil {
			return err // a failed load may be retried
		}
		loaded, loadedPath = true, path
		return nil
	}
	if want != "" && want != loadedPath {
		return &Error{Kind: KindInvalidArgument, Message: fmt.Sprintf(
			"the native library is already loaded from %q; Load(%q) must come before the first Connect", loadedPath, want)}
	}
	return nil
}

func libraryFile() string {
	if runtime.GOOS == "darwin" {
		return "libjimm_oscar_c.dylib"
	}
	return "libjimm_oscar_c.so"
}

// libraryCandidates lists where the library is looked for, in order:
// $JIMM_OSCAR_LIB, the folder of the executable, then the system loader
// path (LD_LIBRARY_PATH, DYLD_LIBRARY_PATH, /usr/local/lib, ...).
func libraryCandidates() []string {
	if p := os.Getenv(LibraryEnv); p != "" {
		return []string{p}
	}
	var out []string
	if exe, err := os.Executable(); err == nil {
		out = append(out, filepath.Join(filepath.Dir(exe), libraryFile()))
	}
	return append(out, libraryFile())
}

// loadFrom loads the first path that works and returns it.
func loadFrom(paths []string) (string, error) {
	var errs []error
	for _, p := range paths {
		cp := C.CString(p)
		msg := C.jo_load(cp)
		C.free(unsafe.Pointer(cp))
		if msg == nil {
			return p, nil
		}
		errs = append(errs, fmt.Errorf("%s: %s", p, C.GoString(msg)))
	}
	return "", &Error{Kind: KindInternal, Message: fmt.Sprintf(
		"cannot load the native library (set %s): %v", LibraryEnv, errors.Join(errs...))}
}

// Version returns the version of the native library.
func Version() (string, error) {
	if err := ensureLoaded(); err != nil {
		return "", err
	}
	return C.GoString(C.jo_version()), nil
}

// ClientProfiles lists the clients a client can present as.
func ClientProfiles() ([]ClientProfile, error) {
	if err := ensureLoaded(); err != nil {
		return nil, err
	}
	var out []ClientProfile
	if err := nativeCall(0, "client_profiles", nil, &out); err != nil {
		return nil, err
	}
	return out, nil
}

// XStatuses lists every mood, by id.
func XStatuses() ([]XStatus, error) {
	if err := ensureLoaded(); err != nil {
		return nil, err
	}
	var out []XStatus
	if err := nativeCall(0, "x_statuses", nil, &out); err != nil {
		return nil, err
	}
	return out, nil
}

// reply copies a JSON reply, frees it and unpacks {"ok"} or {"error"}.
func reply(ptr *C.char, out any) error {
	if ptr == nil {
		return &Error{Kind: KindInternal, Message: "native library returned NULL"}
	}
	raw := C.GoString(ptr)
	C.jo_free(ptr)

	var env struct {
		OK    json.RawMessage `json:"ok"`
		Error *Error          `json:"error"`
	}
	if err := json.Unmarshal([]byte(raw), &env); err != nil {
		return &Error{Kind: KindInternal, Message: "invalid reply from the native library: " + err.Error()}
	}
	if env.Error != nil {
		return env.Error
	}
	if out == nil || len(env.OK) == 0 {
		return nil
	}
	if err := json.Unmarshal(env.OK, out); err != nil {
		return &Error{Kind: KindInternal, Message: "unexpected reply shape: " + err.Error()}
	}
	return nil
}

func encode(args any) (*C.char, error) {
	if args == nil {
		args = struct{}{}
	}
	b, err := json.Marshal(args)
	if err != nil {
		return nil, &Error{Kind: KindInvalidArgument, Message: "cannot encode arguments: " + err.Error()}
	}
	return C.CString(string(b)), nil
}

func nativeConnect(options any, out any) error {
	if err := ensureLoaded(); err != nil {
		return err
	}
	co, err := encode(options)
	if err != nil {
		return err
	}
	defer C.free(unsafe.Pointer(co))
	return reply(C.jo_connect(co), out)
}

func nativeCall(handle uint64, method string, args any, out any) error {
	cm := C.CString(method)
	defer C.free(unsafe.Pointer(cm))
	ca, err := encode(args)
	if err != nil {
		return err
	}
	defer C.free(unsafe.Pointer(ca))
	return reply(C.jo_call(C.uint64_t(handle), cm, ca), out)
}

func nativePoll(handle uint64, timeoutMs, max uint32, out any) error {
	return reply(C.jo_poll(C.uint64_t(handle), C.uint32_t(timeoutMs), C.uint32_t(max)), out)
}

func nativeWait(timeoutMs uint32, out any) error {
	return reply(C.jo_wait(C.uint32_t(timeoutMs)), out)
}

func nativeClose(handle uint64) error {
	return reply(C.jo_close(C.uint64_t(handle)), nil)
}
