package io.github.dmytrohorbachov.jimmoscar;

/**
 * Every error of this package. {@link #kind()} tells what went wrong; see
 * docs/en/JAVA.md for what to do about each kind.
 */
public class OscarException extends RuntimeException {
    private static final long serialVersionUID = 1L;

    private final ErrorKind kind;

    public OscarException(ErrorKind kind, String message) {
        super(message);
        this.kind = kind;
    }

    public OscarException(ErrorKind kind, String message, Throwable cause) {
        super(message, cause);
        this.kind = kind;
    }

    /** The error category. */
    public ErrorKind kind() {
        return kind;
    }

    /**
     * Whether the same call may succeed later: network failures, timeouts
     * and calls made while reconnecting.
     */
    public boolean isRetryable() {
        return kind == ErrorKind.NETWORK || kind == ErrorKind.TIMEOUT || kind == ErrorKind.NOT_CONNECTED;
    }
}
