package io.github.dmytrohorbachov.jimmoscar;

import java.util.LinkedHashMap;
import java.util.Map;

/**
 * A search by several criteria at once, as jimmapp searches. Unset values
 * are left out; at least one criterion must be set, or {@link #everyone}.
 *
 * <pre>{@code
 * client.searchWhitePages(new WhitePagesQuery().city("Kyiv").onlineOnly(true))
 * }</pre>
 */
public final class WhitePagesQuery {
    private final Map<String, Object> values = new LinkedHashMap<>();

    /** Exact UIN. */
    public WhitePagesQuery uin(long uin) {
        values.put("uin", uin);
        return this;
    }

    /** Nickname. */
    public WhitePagesQuery nickname(String nickname) {
        values.put("nickname", nickname);
        return this;
    }

    /** First name. */
    public WhitePagesQuery firstName(String firstName) {
        values.put("first_name", firstName);
        return this;
    }

    /** Last name. */
    public WhitePagesQuery lastName(String lastName) {
        values.put("last_name", lastName);
        return this;
    }

    /** E-mail. */
    public WhitePagesQuery email(String email) {
        values.put("email", email);
        return this;
    }

    /** Home city. */
    public WhitePagesQuery city(String city) {
        values.put("city", city);
        return this;
    }

    /** A keyword; the server matches it against users' interests. */
    public WhitePagesQuery keyword(String keyword) {
        values.put("keyword", keyword);
        return this;
    }

    /** Only users online now; not a criterion alone. */
    public WhitePagesQuery onlineOnly(boolean on) {
        values.put("online_only", on);
        return this;
    }

    /** With no nickname, everyone. */
    public WhitePagesQuery everyone(boolean on) {
        values.put("everyone", on);
        return this;
    }

    Map<String, Object> toMap() {
        return new LinkedHashMap<>(values);
    }
}
