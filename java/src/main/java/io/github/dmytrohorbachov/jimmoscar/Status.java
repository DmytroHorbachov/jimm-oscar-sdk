package io.github.dmytrohorbachov.jimmoscar;

/** An online status. */
public enum Status implements Json.WireValue {
    ONLINE("online"),
    AWAY("away"),
    NOT_AVAILABLE("not_available"),
    OCCUPIED("occupied"),
    DO_NOT_DISTURB("do_not_disturb"),
    FREE_FOR_CHAT("free_for_chat"),
    INVISIBLE("invisible"),
    // The five ICQ 6 / QIP statuses. Older clients see lunch as away and the
    // other four as online.
    LUNCH("lunch"),
    EVIL("evil"),
    DEPRESSION("depression"),
    AT_HOME("at_home"),
    AT_WORK("at_work");

    private final String wire;

    Status(String wire) {
        this.wire = wire;
    }

    @Override
    public String wire() {
        return wire;
    }

    /** The constant for a wire value, or null if unknown. */
    public static Status fromWire(String wire) {
        for (Status v : values()) {
            if (v.wire.equals(wire)) {
                return v;
            }
        }
        return null;
    }
}
