package io.github.dmytrohorbachov.jimmoscar;

/** A server-side privacy list. */
public enum PrivacyList implements Json.WireValue {
    VISIBLE("visible"),
    INVISIBLE("invisible"),
    IGNORE("ignore");

    private final String wire;

    PrivacyList(String wire) {
        this.wire = wire;
    }

    @Override
    public String wire() {
        return wire;
    }

    /** The constant for a wire value, or null if unknown. */
    public static PrivacyList fromWire(String wire) {
        for (PrivacyList v : values()) {
            if (v.wire.equals(wire)) {
                return v;
            }
        }
        return null;
    }
}
