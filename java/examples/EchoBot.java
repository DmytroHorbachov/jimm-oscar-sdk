import io.github.dmytrohorbachov.jimmoscar.ErrorKind;
import io.github.dmytrohorbachov.jimmoscar.Event;
import io.github.dmytrohorbachov.jimmoscar.JimmClient;
import io.github.dmytrohorbachov.jimmoscar.OscarException;
import io.github.dmytrohorbachov.jimmoscar.Options;
import java.time.Duration;

/**
 * Answers every message with its own text.
 *
 * <pre>
 * JIMM_UIN=... JIMM_PASSWORD=... java -cp jimm-oscar.jar:jna.jar java/examples/EchoBot.java
 * </pre>
 *
 * Optional: JIMM_HOST (default 127.0.0.1), JIMM_PORT (5190), JIMM_TLS=1.
 */
public final class EchoBot {
    public static void main(String[] args) {
        String host = env("JIMM_HOST", "127.0.0.1");
        int port = Integer.parseInt(env("JIMM_PORT", "5190"));
        long uin = Long.parseLong(env("JIMM_UIN", "0"));
        String password = env("JIMM_PASSWORD", "");

        try (JimmClient client = JimmClient.connect(host, port, uin, password,
                new Options().tls("1".equals(System.getenv("JIMM_TLS"))))) {
            Runtime.getRuntime().addShutdownHook(new Thread(client::close));
            System.out.println("signed on as " + client.uin());

            while (true) {
                for (Event e : client.poll(Duration.ofSeconds(1))) {
                    switch (e.type()) {
                        case Event.TYPE_MESSAGE:
                            if ("auto_reply".equals(e.kind())) {
                                break; // never answer automatic replies
                            }
                            try {
                                client.sendMessage(e.sender(), "echo: " + e.text());
                            } catch (OscarException ex) {
                                System.err.println("reply to " + e.sender() + ": " + ex.getMessage()
                                        + (ex.kind() == ErrorKind.TIMEOUT ? " (may still arrive)" : ""));
                            }
                            break;
                        case Event.TYPE_DISCONNECTED:
                            System.err.println("disconnected: " + e.reason());
                            break;
                        case Event.TYPE_RECONNECTING:
                            System.err.println("reconnecting in " + e.getLong("delay_ms") + " ms");
                            break;
                        default:
                            break;
                    }
                }
            }
        } catch (OscarException e) {
            if (e.kind() != ErrorKind.CLOSED) {
                System.err.println(e.kind() + ": " + e.getMessage());
                System.exit(1);
            }
        }
    }

    private static String env(String key, String fallback) {
        String v = System.getenv(key);
        return v != null && !v.isEmpty() ? v : fallback;
    }
}
