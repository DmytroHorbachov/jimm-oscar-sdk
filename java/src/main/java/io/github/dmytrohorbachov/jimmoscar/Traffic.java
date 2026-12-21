package io.github.dmytrohorbachov.jimmoscar;

/**
 * Bytes a client sent and received over the network, see
 * {@link JimmClient#traffic()}.
 */
public final class Traffic {
    private final long bytesSent;
    private final long bytesReceived;

    Traffic(long bytesSent, long bytesReceived) {
        this.bytesSent = bytesSent;
        this.bytesReceived = bytesReceived;
    }

    /** Bytes sent. */
    public long bytesSent() {
        return bytesSent;
    }

    /** Bytes received. */
    public long bytesReceived() {
        return bytesReceived;
    }

    @Override
    public String toString() {
        return "Traffic{sent=" + bytesSent + ", received=" + bytesReceived + "}";
    }
}
