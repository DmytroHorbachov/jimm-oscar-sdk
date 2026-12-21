package io.github.dmytrohorbachov.jimmoscar;

import java.time.Duration;
import java.util.List;
import java.util.Map;
import java.util.function.Predicate;

/**
 * Unit checks plus an end-to-end test against a local open-oscar-server.
 * Runs without a test framework; exits with 1 on the first failure.
 *
 * <pre>
 * scripts/test-server.sh start
 * OSCAR_TEST_HOST=127.0.0.1 OSCAR_TEST_PORT=15190 java/run-tests.sh
 * </pre>
 */
public final class LiveTest {
    private static int passed;

    private static void check(boolean ok, String what) {
        if (!ok) {
            System.err.println("FAIL: " + what);
            System.exit(1);
        }
        passed++;
        System.out.println("ok   " + what);
    }

    private static void throwsKind(ErrorKind kind, Runnable r, String what) {
        try {
            r.run();
        } catch (OscarException e) {
            check(e.kind() == kind, what + " -> " + e.kind() + " (" + e.getMessage() + ")");
            return;
        }
        check(false, what + ": no exception");
    }

    private static Event waitFor(JimmClient c, Predicate<Event> match) {
        long deadline = System.nanoTime() + Duration.ofSeconds(10).toNanos();
        while (System.nanoTime() < deadline) {
            for (Event e : c.poll(Duration.ofMillis(500))) {
                if (match.test(e)) {
                    return e;
                }
            }
        }
        return null;
    }

    @SuppressWarnings("unchecked")
    private static void unit() {
        Map<String, Object> m = (Map<String, Object>) Json.parse(
                "{\"a\":[1,-2.5e1,true,null],\"s\":\"\\u041f\\u0440\\u0438\\u0432\\u0435\\u0442 \\ud83d\\udc4b\\n\"}");
        List<Object> a = (List<Object>) m.get("a");
        check(a.get(0).equals(1L) && a.get(1).equals(-25.0) && a.get(2) == Boolean.TRUE && a.get(3) == null,
                "JSON numbers, booleans, null");
        check("Привет 👋\n".equals(m.get("s")), "JSON unicode escapes and surrogate pairs");
        String w = Json.write(Map.of("t", "Привет \"q\"\n", "st", Status.AWAY));
        check(((Map<String, Object>) Json.parse(w)).get("t").equals("Привет \"q\"\n"), "JSON round trip");
        check(w.contains("\"away\""), "enums go on the wire as strings");
        boolean bad = false;
        try {
            Json.parse("{\"a\":1,}");
        } catch (IllegalArgumentException e) {
            bad = true;
        }
        check(bad, "invalid JSON is rejected");
    }

    public static void main(String[] argv) {
        unit();

        String host = System.getenv("OSCAR_TEST_HOST");
        String portEnv = System.getenv("OSCAR_TEST_PORT");
        if (host == null || host.isEmpty() || portEnv == null || portEnv.isEmpty()) {
            System.out.println("live part skipped: set OSCAR_TEST_HOST and OSCAR_TEST_PORT");
            return;
        }
        int port = Integer.parseInt(portEnv);

        check(JimmClient.nativeVersion().matches("^\\d+\\.\\d+\\.\\d+.*"), "native version " + JimmClient.nativeVersion());

        List<Map<String, Object>> profiles = JimmClient.clientProfiles();
        check(profiles.size() >= 10 && "jimm".equals(profiles.get(0).get("key")), "client profiles");
        List<Map<String, Object>> moods = JimmClient.xStatuses();
        check(moods.size() == 36 && "Listening to music".equals(moods.get(10).get("label")), "x-statuses");
        throwsKind(ErrorKind.INVALID_ARGUMENT,
                () -> JimmClient.connect(host, port, 100002, "pw100002", new Options().clientProfile("nope")),
                "unknown client profile");

        try (JimmClient alice = JimmClient.connect(host, port, 100001, "pw100001", null);
             JimmClient bob = JimmClient.connect(host, port, 100002, "pw100002",
                     new Options().initialStatus(Status.AWAY).clientProfile("miranda")
                             .capabilities("JimmVoiceCalls01".getBytes(java.nio.charset.StandardCharsets.US_ASCII))
                             .statusText("из Java").xStatus(5)
                             .awayMessage("отошёл из Java").xStatusText("Думаю", "о Java"))) {
            check(alice.uin() == 100001 && bob.uin() == 100002, "both accounts signed on");

            Event connected = waitFor(bob, e -> Event.TYPE_CONNECTED.equals(e.type()));
            check(connected != null && "away".equals(connected.getString("status")), "connected event with initial status");

            Map<String, Object> roster = alice.roster();
            check(roster.containsKey("groups") && roster.containsKey("privacy_mode"), "roster shape");
            byte[] cache = alice.rosterCache();
            check(cache.length >= 12 && cache[0] == 'J' && cache[3] == '1', "roster cache");
            check("отошёл из Java".equals(alice.fetchAwayMessage(100002)), "away message");
            Map<String, Object> xText = alice.fetchXStatusText(100002);
            check(xText != null && "Думаю".equals(xText.get("title")) && "о Java".equals(xText.get("description")),
                    "x-status text");
            Event read = waitFor(bob, e -> Event.TYPE_STATUS_REQUESTED.equals(e.type()) && e.uin() == 100001);
            check(read != null && "x_status".equals(read.getString("what")), "status requested event");
            bob.setXStatusText("", "");
            bob.setAwayMessage("");
            check(alice.fetchAwayMessage(100002) == null, "away message cleared");
            // new accounts require authorization, which hides them; the search waits until the server got that
            bob.preAuthorize(100001);
            bob.searchByUin(100001);
            alice.watchPresence(100002);
            Event watched = waitFor(alice, e -> "presence_changed".equals(e.type()) && e.uin() == 100002);
            check(watched != null, "presence of a user who is not a contact");
            check(String.valueOf(watched.getObject("presence").get("capabilities"))
                    .contains("4a696d6d566f69636543616c6c733031"), "own capability seen by others");
            bob.setStatusText("снова из Java");
            bob.setXStatus(null);
            throwsKind(ErrorKind.INVALID_ARGUMENT, () -> bob.setXStatus(36), "x-status 36");

            String text = "Привет из Java 👋 " + Long.toString(System.nanoTime(), 36);
            String id = alice.sendMessage(100002, text);
            Event msg = waitFor(bob, e -> Event.TYPE_MESSAGE.equals(e.type()) && text.equals(e.text()));
            check(msg != null, "Cyrillic and emoji message delivered");
            check(msg.sender() == 100001 && "text".equals(msg.kind()) && !msg.offline(), "message fields");
            check(id != null && id.length() == 16 && id.equals(msg.id()), "message id seen by both sides");

            byte[] signal = "{\"type\":\"offer\"}".getBytes(java.nio.charset.StandardCharsets.UTF_8);
            String customId = alice.sendCustom(100002,
                    "JimmVoiceCalls01".getBytes(java.nio.charset.StandardCharsets.US_ASCII), signal);
            Event custom = waitFor(bob, e -> Event.TYPE_CUSTOM.equals(e.type()));
            check(custom != null && custom.sender() == 100001 && customId.equals(custom.id())
                    && "4a696d6d566f69636543616c6c733031".equals(custom.capability())
                    && java.util.Arrays.equals(signal, custom.payload()), "custom data delivered");

            bob.setTyping(100001, TypingState.TYPING);
            Event typing = waitFor(alice, e -> Event.TYPE_TYPING.equals(e.type()) && e.uin() == 100002);
            check(typing != null && "typing".equals(typing.getString("state")), "typing notification");

            List<Map<String, Object>> hits = alice.searchByUin(100002);
            check(hits.size() == 1 && Long.valueOf(100002).equals(hits.get(0).get("uin")), "search by UIN");
            List<Map<String, Object>> wp = alice.searchWhitePages(new WhitePagesQuery().uin(100002).onlineOnly(true));
            check(wp.size() == 1 && Boolean.TRUE.equals(wp.get(0).get("online")), "White Pages search");
            Traffic traffic = alice.traffic();
            check(traffic.bytesSent() > 0 && traffic.bytesReceived() > 0, "traffic counted: " + traffic);

            alice.updateNotes("Java test notes");
            check("Java test notes".equals(alice.profile(100001).get("notes")), "profile round trip");

            throwsKind(ErrorKind.NOT_FOUND, () -> alice.removeContact(999999), "remove unknown contact");
            throwsKind(ErrorKind.INVALID_ARGUMENT, () -> alice.sendMessage(0, "x"), "UIN 0");
            throwsKind(ErrorKind.INVALID_ARGUMENT, () -> alice.call("no_such_method", null), "unknown method");
            throwsKind(ErrorKind.LOGIN_REFUSED,
                    () -> JimmClient.connect(host, port, 100003, "wrong-pw", new Options().autoReconnect(false)),
                    "wrong password");

            bob.close();
            bob.close();
            check(true, "close twice is fine");
            throwsKind(ErrorKind.CLOSED, () -> bob.sendMessage(100001, "x"), "call after close");
        }
        System.out.println("\nall " + passed + " checks passed");
    }
}
