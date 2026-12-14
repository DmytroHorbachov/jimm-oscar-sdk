package io.github.dmytrohorbachov.jimmoscar;

/** A "typing…" notification state. */
public enum TypingState implements Json.WireValue {
    STOPPED("stopped"),
    PAUSED("paused"),
    TYPING("typing");

    private final String wire;

    TypingState(String wire) {
        this.wire = wire;
    }

    @Override
    public String wire() {
        return wire;
    }

    /** The constant for a wire value, or null if unknown. */
    public static TypingState fromWire(String wire) {
        for (TypingState v : values()) {
            if (v.wire.equals(wire)) {
                return v;
            }
        }
        return null;
    }
}
