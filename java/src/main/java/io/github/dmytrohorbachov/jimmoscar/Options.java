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

    Map<String, Object> toMap() {
        return new LinkedHashMap<>(values);
    }
}
