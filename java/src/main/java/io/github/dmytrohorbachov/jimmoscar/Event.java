package io.github.dmytrohorbachov.jimmoscar;

import java.util.Base64;
import java.util.Collections;
import java.util.Map;

/**
 * One event from {@link JimmClient#poll}. {@link #type()} is one of the
 * {@code TYPE_*} constants; the fields per type are listed in
 * docs/en/JAVA.md and are read with the typed getters or {@link #data()}.
 */
public final class Event {
    public static final String TYPE_CONNECTED = "connected";
    public static final String TYPE_ROSTER_LOADED = "roster_loaded";
    public static final String TYPE_ROSTER_CHANGED = "roster_changed";
    public static final String TYPE_PRESENCE_CHANGED = "presence_changed";
    public static final String TYPE_MESSAGE = "message";
    public static final String TYPE_MESSAGE_ACKED = "message_acked";
    /** Another client's own data, sent with {@link JimmClient#sendCustom}. */
    public static final String TYPE_CUSTOM = "custom";
    /** Another client read the away message ({@code what} = {@code away_message}) or x-status text ({@code x_status}). */
    public static final String TYPE_STATUS_REQUESTED = "status_requested";
    public static final String TYPE_TYPING = "typing";
    public static final String TYPE_AUTHORIZATION_REQUESTED = "authorization_requested";
    public static final String TYPE_AUTHORIZATION_REPLIED = "authorization_replied";
    public static final String TYPE_ADDED_BY = "added_by";
    public static final String TYPE_WARNED = "warned";
    public static final String TYPE_RATE_LIMITED = "rate_limited";
    public static final String TYPE_DISCONNECTED = "disconnected";
    public static final String TYPE_RECONNECTING = "reconnecting";
    public static final String TYPE_EVENTS_DROPPED = "events_dropped";

    private final Map<String, Object> data;

    Event(Map<String, Object> data) {
        this.data = Collections.unmodifiableMap(data);
    }

    /** The event type, e.g. {@code "message"}. */
    public String type() {
        return getString("type");
    }

    /** All fields as decoded JSON. */
    public Map<String, Object> data() {
        return data;
    }

    /** A string field, or null. */
    public String getString(String key) {
        Object v = data.get(key);
        return v instanceof String ? (String) v : null;
    }

    /** A number field, or 0 when absent or null. */
    public long getLong(String key) {
        Object v = data.get(key);
        return v instanceof Number ? ((Number) v).longValue() : 0;
    }

    /** A boolean field, or false when absent. */
    public boolean getBoolean(String key) {
        return Boolean.TRUE.equals(data.get(key));
    }

    /** An object field (roster, presence), or null. */
    @SuppressWarnings("unchecked")
    public Map<String, Object> getObject(String key) {
        Object v = data.get(key);
        return v instanceof Map ? (Map<String, Object>) v : null;
    }

    // Shortcuts for the most used fields.

    /** {@code message}: the sender's UIN. */
    public long sender() {
        return getLong("sender");
    }

    /** {@code message}: the text. */
    public String text() {
        return getString("text");
    }

    /** {@code message}: {@code text}, {@code auto_reply} or {@code url}. */
    public String kind() {
        return getString("kind");
    }

    /** {@code message}: whether it arrived while we were offline. */
    public boolean offline() {
        return getBoolean("offline");
    }

    /**
     * {@code message}, {@code message_acked}, {@code custom}: the message's OSCAR cookie as 16
     * hex digits, what {@link JimmClient#sendMessage} returned to its sender.
     * Null for messages from the ICQ offline store, which keeps no cookie.
     */
    public String id() {
        return getString("id");
    }

    /** {@code custom}: the 16-byte capability on the data, as 32 hex digits. */
    public String capability() {
        return getString("capability");
    }

    /** {@code custom}: the data, as sent; null for other events. */
    public byte[] payload() {
        String p = getString("payload");
        return p == null ? null : Base64.getDecoder().decode(p);
    }

    /** The {@code uin} field of presence, typing and authorization events. */
    public long uin() {
        return getLong("uin");
    }

    /** {@code disconnected} and authorization events: the reason. */
    public String reason() {
        return getString("reason");
    }

    @Override
    public String toString() {
        return "Event" + data;
    }
}
