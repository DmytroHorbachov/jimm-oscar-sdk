package io.github.dmytrohorbachov.jimmoscar;

/** Who sees this account online. */
public enum PrivacyMode implements Json.WireValue {
    ALLOW_ALL("allow_all"),
    BLOCK_ALL("block_all"),
    ALLOW_VISIBLE_LIST("allow_visible_list"),
    BLOCK_INVISIBLE_LIST("block_invisible_list"),
    ALLOW_CONTACT_LIST("allow_contact_list");

    private final String wire;

    PrivacyMode(String wire) {
        this.wire = wire;
    }

    @Override
    public String wire() {
        return wire;
    }

    /** The constant for a wire value, or null if unknown. */
    public static PrivacyMode fromWire(String wire) {
        for (PrivacyMode v : values()) {
            if (v.wire.equals(wire)) {
                return v;
            }
        }
        return null;
    }
}
