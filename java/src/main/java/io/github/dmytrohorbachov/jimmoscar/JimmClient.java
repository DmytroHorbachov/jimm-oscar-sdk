package io.github.dmytrohorbachov.jimmoscar;

import java.lang.ref.Cleaner;
import java.lang.ref.Reference;
import java.time.Duration;
import java.util.ArrayList;
import java.util.Arrays;
import java.util.Base64;
import java.util.Collections;
import java.util.LinkedHashMap;
import java.util.List;
import java.util.Map;
import java.util.concurrent.atomic.AtomicBoolean;
import java.util.stream.Collectors;

/**
 * A signed-on ICQ account.
 *
 * <pre>{@code
 * try (JimmClient client = JimmClient.connect("127.0.0.1", 5190, 100001, "secret", null)) {
 *     while (true) {
 *         for (Event e : client.poll(Duration.ofSeconds(1))) {
 *             if (Event.TYPE_MESSAGE.equals(e.type())) {
 *                 client.sendMessage(e.sender(), "echo: " + e.text());
 *             }
 *         }
 *     }
 * }
 * }</pre>
 *
 * <p>The connection lives in a background thread of the native library, so
 * events queue while Java is busy. The client is thread-safe: one thread may
 * poll while others send. After a network failure it reconnects by itself
 * and reports {@code disconnected} and {@code reconnecting} events. Every
 * method throws {@link OscarException} on failure.
 *
 * <p>Close every client, best with try-with-resources. A client that is
 * dropped without {@link #close()} is signed off when the garbage collector
 * finds it, which may be much later or never.
 */
public final class JimmClient implements AutoCloseable {
    private static final Cleaner CLEANER = Cleaner.create();

    private final long handle;
    private final long uin;
    private final Native resource;
    private final Cleaner.Cleanable cleanable;

    private JimmClient(long handle, long uin) {
        this.handle = handle;
        this.uin = uin;
        this.resource = new Native(handle);
        this.cleanable = CLEANER.register(this, resource);
    }

    /**
     * The native session. Signs it off if the client becomes unreachable
     * while still open; must not refer to the client itself.
     */
    private static final class Native implements Runnable {
        private final long handle;
        private final AtomicBoolean closed = new AtomicBoolean();

        Native(long handle) {
            this.handle = handle;
        }

        @Override
        public void run() {
            if (closed.compareAndSet(false, true)) {
                // Signing off can block for seconds; do not hold up the
                // shared Cleaner thread and the clean-ups queued behind it.
                Thread t = new Thread(() -> {
                    try {
                        NativeLib.reply(NativeLib.api().jimm_close(handle));
                    } catch (RuntimeException ignored) {
                        // nobody to report to
                    }
                }, "jimm-oscar-close");
                t.setDaemon(true);
                t.start();
            }
        }
    }

    /** Version of the native library. */
    public static String nativeVersion() {
        return NativeLib.api().jimm_version();
    }

    /** Clients this one can present as: maps with {@code key} and {@code name}. */
    @SuppressWarnings("unchecked")
    public static List<Map<String, Object>> clientProfiles() {
        return (List<Map<String, Object>>) NativeLib.reply(
                NativeLib.api().jimm_call(0, "client_profiles", "{}"));
    }

    /** Every mood, by id: maps with {@code id} and {@code label}. */
    @SuppressWarnings("unchecked")
    public static List<Map<String, Object>> xStatuses() {
        return (List<Map<String, Object>>) NativeLib.reply(
                NativeLib.api().jimm_call(0, "x_statuses", "{}"));
    }

    /**
     * Signs on and blocks until the contact list is loaded.
     *
     * @param options optional settings, or null
     */
    @SuppressWarnings("unchecked")
    public static JimmClient connect(String host, int port, long uin, String password, Options options) {
        Map<String, Object> args = options != null ? options.toMap() : new LinkedHashMap<>();
        args.put("host", host);
        args.put("port", port);
        args.put("uin", uin);
        args.put("password", password);
        Map<String, Object> ok = (Map<String, Object>) NativeLib.reply(
                NativeLib.api().jimm_connect(encode(args)));
        return new JimmClient(((Number) ok.get("handle")).longValue(), ((Number) ok.get("uin")).longValue());
    }

    /** Own UIN. */
    public long uin() {
        return uin;
    }

    /**
     * Returns the events that arrived, waiting up to {@code timeout} for the
     * first. An empty list means nothing happened; a zero timeout never
     * waits. Throws {@link ErrorKind#CLOSED} once the client stopped for good.
     */
    @SuppressWarnings("unchecked")
    public List<Event> poll(Duration timeout, int maxEvents) {
        ensureOpen();
        long ms = Math.max(0, Math.min(Integer.MAX_VALUE, timeout.toMillis()));
        List<Object> raw;
        try {
            raw = (List<Object>) NativeLib.reply(
                    NativeLib.api().jimm_poll(handle, (int) ms, Math.max(1, maxEvents)));
        } finally {
            Reference.reachabilityFence(this); // no clean-up during the call
        }
        List<Event> out = new ArrayList<>(raw.size());
        for (Object o : raw) {
            out.add(new Event((Map<String, Object>) o));
        }
        return out;
    }

    /** {@link #poll(Duration, int)} with up to 100 events. */
    public List<Event> poll(Duration timeout) {
        return poll(timeout, 100);
    }

    /** Signs off. Safe to call more than once. */
    @Override
    public void close() {
        if (resource.closed.compareAndSet(false, true)) {
            try {
                NativeLib.reply(NativeLib.api().jimm_close(handle));
            } finally {
                cleanable.clean(); // unregisters; run() sees closed and does nothing
            }
        }
    }

    /**
     * Calls a native method by name, for methods this class does not wrap.
     * Method names and result shapes: docs/en/PHP.md.
     */
    public Object call(String method, Map<String, ?> args) {
        ensureOpen();
        try {
            return NativeLib.reply(NativeLib.api().jimm_call(handle, method,
                    encode(args != null ? args : Collections.emptyMap())));
        } finally {
            Reference.reachabilityFence(this);
        }
    }

    private void ensureOpen() {
        if (resource.closed.get()) {
            throw new OscarException(ErrorKind.CLOSED, "client is closed");
        }
    }

    private static String encode(Map<String, ?> args) {
        try {
            return Json.write(args);
        } catch (IllegalArgumentException e) {
            throw new OscarException(ErrorKind.INVALID_ARGUMENT, "cannot encode arguments: " + e.getMessage(), e);
        }
    }

    private static Map<String, Object> args(Object... kv) {
        Map<String, Object> m = new LinkedHashMap<>();
        for (int i = 0; i < kv.length; i += 2) {
            m.put((String) kv[i], kv[i + 1]);
        }
        return m;
    }

    // ---- presence and messages ----------------------------------------------

    /** Changes the online status. */
    public void setStatus(Status status) {
        call("set_status", args("status", status));
    }

    /** Sets the status text others see; empty clears it. At most 251 bytes of UTF-8. */
    public void setStatusText(String text) {
        call("set_status_text", args("text", text));
    }

    /** Sets the mood by id, 0 to 35; null clears it. */
    public void setXStatus(Integer id) {
        call("set_x_status", args("id", id));
    }

    /**
     * Sets the text others get when they ask while the user is away, not
     * available, occupied or in do-not-disturb mode; empty clears it. At most
     * 1024 bytes of UTF-8.
     */
    public void setAwayMessage(String text) {
        call("set_away_message", args("text", text));
    }

    /**
     * Sets the x-status title (at most 128 bytes) and description (at most
     * 1024 bytes) given to clients that ask while an x-status is set.
     */
    public void setXStatusText(String title, String description) {
        call("set_x_status_text", args("title", title, "description", description));
    }

    /**
     * Asks for a contact's away message: from the server, then from the
     * contact's client. Null if there is none or no answer came.
     */
    public String fetchAwayMessage(long uin) {
        return (String) call("fetch_away_message", args("uin", uin));
    }

    /**
     * Asks a contact's client for its x-status text: a map with
     * {@code title} and {@code description}, or null if there is none or no
     * answer came within a few seconds.
     */
    @SuppressWarnings("unchecked")
    public Map<String, Object> fetchXStatusText(long uin) {
        return (Map<String, Object>) call("fetch_x_status_text", args("uin", uin));
    }

    /**
     * The contact list as bytes to keep for the next run; pass them to
     * {@link Options#rosterCache(byte[])}.
     */
    public byte[] rosterCache() {
        return Base64.getDecoder().decode((String) call("roster_cache", null));
    }

    /**
     * Bytes sent and received since connect, over every connection and
     * reconnect, TLS included. Storing and showing them is up to the app; for
     * one session, subtract the value read at sign-on.
     */
    @SuppressWarnings("unchecked")
    public Traffic traffic() {
        Map<String, Object> t = (Map<String, Object>) call("traffic", null);
        return new Traffic(((Number) t.get("bytes_sent")).longValue(),
                ((Number) t.get("bytes_received")).longValue());
    }

    /** Reports idle time; 0 clears it. */
    public void setIdle(long seconds) {
        call("set_idle", args("seconds", seconds));
    }

    /**
     * Sends a text message: up to 8000 bytes as encoded on the wire. On a
     * {@code TIMEOUT} the message may still have been delivered.
     *
     * @return the message's id: its OSCAR cookie as 16 hex digits. The
     *     recipient sees it as {@link Event#id()}, and {@code message_acked}
     *     carries it too. Use it to tie your own data to the message (read
     *     receipts, edits, deletes).
     */
    public String sendMessage(long to, String text) {
        return (String) call("send_message", args("to", to, "text", text));
    }

    /** Sends a "typing…" notification. */
    public void setTyping(long to, TypingState state) {
        call("set_typing", args("to", to, "state", state));
    }

    /**
     * Reports the presence of users who are not contacts, as presence events,
     * until the connection ends: call it again after a reconnect. The contact
     * list does not change.
     */
    public void watchPresence(long... uins) {
        call("watch_presence", args("uins", Arrays.stream(uins).boxed().collect(Collectors.toList())));
    }

    // ---- contact list ------------------------------------------------------

    /** The contact list: groups, contacts, visible, invisible, ignored, privacy_mode, own_avatar. */
    @SuppressWarnings("unchecked")
    public Map<String, Object> roster() {
        return (Map<String, Object>) call("roster", null);
    }

    /**
     * Adds a contact. Returns {@code added}, or {@code authorization_requested}
     * when the user requires authorization and a request was sent.
     *
     * @param alias may be null
     */
    public String addContact(long uin, int groupId, String alias, String authMessage) {
        return (String) call("add_contact", args("uin", uin, "group_id", groupId, "alias", alias,
                "auth_message", authMessage != null ? authMessage : ""));
    }

    /** Removes a contact. */
    public void removeContact(long uin) {
        call("remove_contact", args("uin", uin));
    }

    /** Sets an alias; null clears it. */
    public void renameContact(long uin, String alias) {
        call("rename_contact", args("uin", uin, "alias", alias));
    }

    /** Moves a contact to another group. */
    public void moveContact(long uin, int groupId) {
        call("move_contact", args("uin", uin, "group_id", groupId));
    }

    /** Creates a group and returns its id. */
    public int addGroup(String name) {
        return ((Number) call("add_group", args("name", name))).intValue();
    }

    /** Renames a group. */
    public void renameGroup(int id, String name) {
        call("rename_group", args("id", id, "name", name));
    }

    /** Deletes a group. It must be empty. */
    public void removeGroup(int id) {
        call("remove_group", args("id", id));
    }

    // ---- authorization -----------------------------------------------------

    /** Asks a user for authorization. */
    public void requestAuthorization(long uin, String message) {
        call("request_authorization", args("uin", uin, "message", message != null ? message : ""));
    }

    /** Answers an {@code authorization_requested} event. */
    public void respondAuthorization(long uin, boolean grant, String message) {
        call("respond_authorization", args("uin", uin, "grant", grant, "message", message != null ? message : ""));
    }

    /** Lets {@code uin} add this account without asking first. */
    public void preAuthorize(long uin) {
        call("pre_authorize", args("uin", uin));
    }

    /** Removes this account from {@code uin}'s contact list. */
    public void removeSelfFrom(long uin) {
        call("remove_self_from", args("uin", uin));
    }

    // ---- privacy -----------------------------------------------------------

    /** Puts a user on a privacy list. */
    public void addToList(PrivacyList list, long uin) {
        call("add_to_list", args("list", list, "uin", uin));
    }

    /** Takes a user off a privacy list. */
    public void removeFromList(PrivacyList list, long uin) {
        call("remove_from_list", args("list", list, "uin", uin));
    }

    /** Decides who sees this account online. */
    public void setPrivacyMode(PrivacyMode mode) {
        call("set_privacy_mode", args("mode", mode));
    }

    /** Whether others must ask before adding this account. */
    public void setAuthRequired(boolean required, boolean webAware) {
        call("set_auth_required", args("auth_required", required, "web_aware", webAware));
    }

    // ---- directory and profile ---------------------------------------------

    /** Looks a user up by UIN. */
    @SuppressWarnings("unchecked")
    public List<Map<String, Object>> searchByUin(long uin) {
        return (List<Map<String, Object>>) call("search_by_uin", args("uin", uin));
    }

    /** Finds users who published their e-mail. */
    @SuppressWarnings("unchecked")
    public List<Map<String, Object>> searchByEmail(String email) {
        return (List<Map<String, Object>>) call("search_by_email", args("email", email));
    }

    /** Finds users by name; empty strings are ignored. */
    @SuppressWarnings("unchecked")
    public List<Map<String, Object>> searchByName(String firstName, String lastName, String nickname) {
        return (List<Map<String, Object>>) call("search_by_name", args("first_name", nz(firstName),
                "last_name", nz(lastName), "nickname", nz(nickname)));
    }

    /**
     * Finds users matching every set criterion of {@code query} at once, as
     * jimmapp searches.
     */
    @SuppressWarnings("unchecked")
    public List<Map<String, Object>> searchWhitePages(WhitePagesQuery query) {
        return (List<Map<String, Object>>) call("search_white_pages", query.toMap());
    }

    /** Every section of a user's profile: basic, more, work, notes. */
    @SuppressWarnings("unchecked")
    public Map<String, Object> profile(long uin) {
        return (Map<String, Object>) call("profile", args("uin", uin));
    }

    /**
     * Replaces the basic section of own profile. Missing fields become
     * empty: start from {@code profile(uin()).get("basic")}.
     */
    public void updateBasicInfo(Map<String, ?> basic) {
        call("update_basic_info", basic);
    }

    /** Replaces the personal section (age, gender, birthday, homepage). */
    public void updateMoreInfo(Map<String, ?> more) {
        call("update_more_info", more);
    }

    /** Replaces the work section. */
    public void updateWorkInfo(Map<String, ?> work) {
        call("update_work_info", work);
    }

    /** Sets "about me". */
    public void updateNotes(String notes) {
        call("update_notes", args("notes", notes));
    }

    /**
     * Changes the password: 6 to 8 ASCII characters. Needs TLS, or
     * {@link Options#allowPasswordChangeWithoutTls}: the new password is sent
     * in clear text.
     */
    public void changePassword(String password) {
        call("change_password", args("password", password));
    }

    /** Uploads and sets the avatar (JPEG, GIF or PNG up to 64 KiB); returns its reference. */
    @SuppressWarnings("unchecked")
    public Map<String, Object> setAvatar(byte[] image) {
        return (Map<String, Object>) call("set_avatar", args("image", Base64.getEncoder().encodeToString(image)));
    }

    /**
     * Sends the application's own data to another client: a call signal, a
     * read receipt, anything the application defines. It goes in a channel 2
     * message under {@code capability}, 16 bytes of the application's choosing
     * such as {@code "JimmVoiceCalls01".getBytes(US_ASCII)}, byte for byte as
     * jimmapp sends it. The recipient gets a {@link Event#TYPE_CUSTOM} event.
     * The SDK gives the data no meaning and does not split it: up to 8000
     * bytes.
     *
     * @return the message id, once the server accepted it. The server does
     *     not store such messages: an offline recipient gives an error.
     */
    public String sendCustom(long to, byte[] capability, byte[] payload) {
        if (capability.length != 16) {
            throw new IllegalArgumentException("capability must be 16 bytes");
        }
        StringBuilder hex = new StringBuilder(32);
        for (byte b : capability) {
            hex.append(Character.forDigit((b >> 4) & 0xF, 16)).append(Character.forDigit(b & 0xF, 16));
        }
        return (String) call("send_custom", args(
                "to", to,
                "capability", hex.toString(),
                "payload", Base64.getEncoder().encodeToString(payload)));
    }

    /** Removes the avatar: contacts stop seeing it. */
    public void clearAvatar() {
        call("clear_avatar", null);
    }

    /** Downloads a contact's avatar; take {@code avatar} from the contact's presence. */
    public byte[] fetchAvatar(long uin, Map<String, ?> avatar) {
        String b64 = (String) call("fetch_avatar", args("uin", uin, "avatar", avatar));
        try {
            return Base64.getDecoder().decode(b64);
        } catch (IllegalArgumentException e) {
            throw new OscarException(ErrorKind.INTERNAL, "invalid image encoding from the native library", e);
        }
    }

    private static String nz(String s) {
        return s != null ? s : "";
    }
}
