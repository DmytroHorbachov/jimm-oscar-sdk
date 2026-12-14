package io.github.dmytrohorbachov.jimmoscar;

/** The category of an OscarException. */
public enum ErrorKind implements Json.WireValue {
    NETWORK("network"),
    LOGIN_REFUSED("login_refused"),
    REJECTED("rejected"),
    NOT_FOUND("not_found"),
    ALREADY_EXISTS("already_exists"),
    INVALID_ARGUMENT("invalid_argument"),
    TIMEOUT("timeout"),
    NOT_CONNECTED("not_connected"),
    CLOSED("closed"),
    INTERNAL("internal");

    private final String wire;

    ErrorKind(String wire) {
        this.wire = wire;
    }

    @Override
    public String wire() {
        return wire;
    }

    /** The constant for a wire value, or null if unknown. */
    public static ErrorKind fromWire(String wire) {
        for (ErrorKind v : values()) {
            if (v.wire.equals(wire)) {
                return v;
            }
        }
        return null;
    }
}
