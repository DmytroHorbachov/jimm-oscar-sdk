package io.github.dmytrohorbachov.jimmoscar;

import com.sun.jna.Library;
import com.sun.jna.Native;
import com.sun.jna.Pointer;
import java.nio.charset.StandardCharsets;
import java.util.Collections;
import java.util.Map;

/**
 * The C API of crates/oscar-c/include/jimm_oscar.h, bound with JNA.
 *
 * <p>The library is taken from, in order: the {@code jimm.oscar.lib} system
 * property, the {@code JIMM_OSCAR_LIB} environment variable, the jar itself
 * (linux-x86-64, linux-aarch64, darwin-aarch64), then {@code jna.library.path}
 * and the system loader path.
 */
final class NativeLib {
    interface Api extends Library {
        Pointer jimm_connect(String options);

        Pointer jimm_call(long handle, String method, String args);

        Pointer jimm_poll(long handle, int timeoutMs, int maxEvents);

        Pointer jimm_wait(int timeoutMs);

        Pointer jimm_close(long handle);

        void jimm_free(Pointer reply);

        String jimm_version();
    }

    private static volatile Api api;

    private NativeLib() {}

    static Api api() {
        Api a = api;
        if (a == null) {
            synchronized (NativeLib.class) {
                a = api;
                if (a == null) {
                    a = load();
                    api = a;
                }
            }
        }
        return a;
    }

    private static Api load() {
        Map<String, Object> opts = Collections.singletonMap(Library.OPTION_STRING_ENCODING, "UTF-8");
        String path = System.getProperty("jimm.oscar.lib");
        if (path == null || path.isEmpty()) {
            path = System.getenv("JIMM_OSCAR_LIB");
        }
        try {
            return Native.load(path != null && !path.isEmpty() ? path : "jimm_oscar_c", Api.class, opts);
        } catch (UnsatisfiedLinkError e) {
            throw new OscarException(ErrorKind.INTERNAL,
                    "cannot load the native library libjimm_oscar_c; set -Djimm.oscar.lib or JIMM_OSCAR_LIB: "
                            + e.getMessage(), e);
        }
    }

    /** Copies a reply, frees it, and returns {@code ok} or throws {@code error}. */
    @SuppressWarnings("unchecked")
    static Object reply(Pointer ptr) {
        if (ptr == null) {
            throw new OscarException(ErrorKind.INTERNAL, "native library returned NULL");
        }
        String json;
        try {
            json = ptr.getString(0, StandardCharsets.UTF_8.name());
        } finally {
            api().jimm_free(ptr);
        }
        Map<String, Object> env;
        try {
            env = (Map<String, Object>) Json.parse(json);
        } catch (IllegalArgumentException | ClassCastException e) {
            throw new OscarException(ErrorKind.INTERNAL, "invalid reply from the native library", e);
        }
        if (env.containsKey("error")) {
            Map<String, Object> err = (Map<String, Object>) env.get("error");
            ErrorKind kind = ErrorKind.fromWire(String.valueOf(err.get("kind")));
            throw new OscarException(kind != null ? kind : ErrorKind.INTERNAL, String.valueOf(err.get("message")));
        }
        return env.get("ok");
    }
}
