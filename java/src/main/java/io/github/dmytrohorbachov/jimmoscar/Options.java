package io.github.dmytrohorbachov.jimmoscar;

import java.util.LinkedHashMap;
import java.util.Map;

/**
 * Optional sign-on settings. Unset values keep the library defaults.
 *
 * <pre>{@code
 * new Options().tls(true).initialStatus(Status.AWAY).autoReconnect(true)
 * }</pre>
 */
public final class Options {
    private final Map<String, Object> values = new LinkedHashMap<>();

    /** Connects over TLS. */
    public Options tls(boolean tls) {
        values.put("tls", tls);
        return this;
    }

    /** Status right after sign-on. */
    public Options initialStatus(Status status) {
        values.put("initial_status", status);
        return this;
    }

    /** Client name sent to the server. */
    public Options clientName(String name) {
        values.put("client_name", name);
        return this;
    }

    /** Charset of old clients: {@code windows1251} (default) or {@code latin1}. */
    public Options legacyCharset(String charset) {
        values.put("legacy_charset", charset);
        return this;
    }

    /** Reconnect after network failures (default true). */
    public Options autoReconnect(boolean on) {
        values.put("auto_reconnect", on);
        return this;
    }

    /** How long to wait for a server answer. */
    public Options requestTimeoutMs(long ms) {
        values.put("request_timeout_ms", ms);
        return this;
    }

    /** Download offline messages after sign-on (default true). */
    public Options fetchOfflineMessages(boolean on) {
        values.put("fetch_offline_messages", on);
        return this;
    }

    /**
     * Allow {@link JimmClient#changePassword} without TLS, where the new
     * password is sent in clear text (default false).
     */
    public Options allowPasswordChangeWithoutTls(boolean on) {
        values.put("allow_password_change_without_tls", on);
        return this;
    }

    /**
     * Client to present as: a key from {@link JimmClient#clientProfiles()},
     * such as {@code qip_2005}. Default: Jimm.
     */
    public Options clientProfile(String key) {
        values.put("client_profile", key);
        return this;
    }

    /**
     * The application's own 16-byte tags, announced on top of the profile's,
     * at most 16, such as {@code "JimmVoiceCalls01".getBytes(US_ASCII)}. They
     * tell other clients what this one understands (calls sent with
     * {@link JimmClient#sendCustom}, for one); others see them in the presence
     * {@code capabilities} as hex. Start a tag with the application's name so
     * it does not clash with another application's.
     */
    public Options capabilities(byte[]... tags) {
        java.util.List<String> hex = new java.util.ArrayList<>();
        for (byte[] tag : tags) {
            if (tag.length != 16) {
                throw new IllegalArgumentException("a capability must be 16 bytes");
            }
            StringBuilder s = new StringBuilder(32);
            for (byte b : tag) {
                s.append(Character.forDigit((b >> 4) & 0xF, 16)).append(Character.forDigit(b & 0xF, 16));
            }
            hex.add(s.toString());
        }
        values.put("capabilities", hex);
        return this;
    }

    /** Status text from sign-on on. */
    public Options statusText(String text) {
        values.put("status_text", text);
        return this;
    }

    /** Mood id (0 to 35) from sign-on on. */
    public Options xStatus(int id) {
        values.put("x_status", id);
        return this;
    }

    /** Away message from sign-on on, given to those who ask while away. */
    public Options awayMessage(String text) {
        values.put("away_message", text);
        return this;
    }

    /** X-status title and description from sign-on on. */
    public Options xStatusText(String title, String description) {
        values.put("x_status_title", title);
        values.put("x_status_description", description);
        return this;
    }

    /**
     * What {@link JimmClient#rosterCache()} returned in an earlier run. If
     * the contact list has not changed since, sign-on does not download it
     * again.
     */
    public Options rosterCache(byte[] cache) {
        values.put("roster_cache", java.util.Base64.getEncoder().encodeToString(cache));
        return this;
    }

    Map<String, Object> toMap() {
        return new LinkedHashMap<>(values);
    }
}
