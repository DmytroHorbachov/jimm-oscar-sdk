import JOscarLib.Core.OscarConnection;
import JOscarLib.Integration.Event.IncomingMessageEvent;
import JOscarLib.Integration.Event.IncomingUrlEvent;
import JOscarLib.Integration.Event.MessagingListener;
import JOscarLib.Integration.Event.OfflineMessageEvent;
import JOscarLib.Setting.Enum.StatusModeEnum;
import JOscarLib.Setting.Tweaker;
import java.io.BufferedReader;
import java.io.InputStreamReader;
import java.util.ArrayList;
import java.util.List;
import java.util.concurrent.CountDownLatch;
import java.util.concurrent.ExecutorService;
import java.util.concurrent.Executors;
import java.util.concurrent.TimeUnit;
import java.util.concurrent.atomic.AtomicInteger;
import java.util.concurrent.atomic.AtomicLong;

/**
 * The JOscarLib twin of bench/go/main.go: the same scenarios, the same JSON
 * lines. JOscarLib is used the way the Java bots used it (see
 * jimm-walls OscarTransport): one OscarConnection per account, sign-on is
 * detected by polling isLogged().
 */
public final class Bench {
  private static final String HOST = env("BENCH_HOST", "127.0.0.1");
  private static final int PORT = Integer.parseInt(env("BENCH_PORT", "15290"));

  public static void main(String[] args) throws Exception {
    if (args.length < 3) {
      fail("usage: Bench login|idle|recv ...");
    }
    try {
      switch (args[0]) {
        case "login" -> login(Integer.parseInt(args[1]), Integer.parseInt(args[2]));
        case "idle" -> idle(Integer.parseInt(args[1]), Integer.parseInt(args[2]));
        case "recv" -> recv(Integer.parseInt(args[1]), Integer.parseInt(args[2]));
        default -> fail("unknown scenario " + args[0]);
      }
    } catch (Exception e) {
      fail(e.toString());
    }
    System.exit(0); // JOscarLib leaves non-daemon threads behind
  }

  private static final long LOGIN_TIMEOUT_MS = 30_000;

  /**
   * Signs on and waits until JOscarLib reports it. Note: JOscarLib loads its
   * packet classes from "JOscarLib.jar" in the working directory, so run.sh
   * starts this program in the directory that holds the jar, as the bots did.
   */
  private static OscarConnection connect(int uin, MessagingListener listener) throws Exception {
    Tweaker tweaker = new Tweaker();
    tweaker.setInitialStatusMode(new StatusModeEnum(StatusModeEnum.ONLINE));
    OscarConnection c = new OscarConnection(HOST, PORT, String.valueOf(uin), "pw" + uin, tweaker);
    if (listener != null) {
      c.addMessagingListener(listener);
    }
    long deadline = System.currentTimeMillis() + LOGIN_TIMEOUT_MS;
    while (!c.isLogged()) {
      if (System.currentTimeMillis() > deadline) {
        throw new IllegalStateException("no sign-on for " + uin);
      }
      Thread.sleep(1);
    }
    return c;
  }

  private static void login(int uin, int count) throws Exception {
    List<Double> ms = new ArrayList<>();
    for (int i = 0; i < count; i++) {
      long start = System.nanoTime();
      OscarConnection c = connect(uin, null);
      ms.add((System.nanoTime() - start) / 1e6);
      c.close();
      Thread.sleep(50); // let the server see the sign-off before the next sign-on
    }
    emit("\"scenario\":\"login\",\"login_ms\":" + ms);
  }

  private static void idle(int first, int count) throws Exception {
    OscarConnection[] clients = new OscarConnection[count];
    AtomicInteger failed = new AtomicInteger();
    ExecutorService pool = Executors.newFixedThreadPool(20);
    long start = System.nanoTime();
    for (int i = 0; i < count; i++) {
      int n = i;
      pool.submit(() -> {
        try {
          clients[n] = connect(first + n, null);
        } catch (Exception e) {
          failed.incrementAndGet();
          System.err.println("Bench: " + (first + n) + ": " + e);
        }
      });
    }
    pool.shutdown();
    pool.awaitTermination(10, TimeUnit.MINUTES);
    long allOnline = (System.nanoTime() - start) / 1_000_000;
    emit("\"scenario\":\"idle\",\"clients\":" + count + ",\"failed\":" + failed.get()
        + ",\"all_online_ms\":" + allOnline);
    System.out.println("READY");
    System.out.flush();
    new BufferedReader(new InputStreamReader(System.in)).readLine();
    for (OscarConnection c : clients) {
      if (c != null) {
        c.close();
      }
    }
  }

  private static void recv(int uin, int expected) throws Exception {
    AtomicInteger got = new AtomicInteger();
    AtomicLong first = new AtomicLong();
    AtomicLong last = new AtomicLong();
    CountDownLatch done = new CountDownLatch(1);
    MessagingListener listener = new MessagingListener() {
      @Override
      public void onIncomingMessage(IncomingMessageEvent e) {
        long now = System.nanoTime();
        first.compareAndSet(0, now);
        last.set(now);
        if (got.incrementAndGet() == expected) {
          done.countDown();
        }
      }

      @Override
      public void onIncomingUrl(IncomingUrlEvent e) {}

      @Override
      public void onOfflineMessage(OfflineMessageEvent e) {}
    };
    OscarConnection c = connect(uin, listener);
    System.out.println("READY");
    System.out.flush();
    done.await(120, TimeUnit.SECONDS);
    emit("\"scenario\":\"recv\",\"expected\":" + expected + ",\"received\":" + got.get()
        + ",\"first_to_last_ms\":" + (last.get() - first.get()) / 1e6);
    c.close();
  }

  private static void emit(String fields) {
    System.out.println("{" + fields + ",\"library\":\"JOscarLib (Java)\"}");
    System.out.flush();
  }

  private static String env(String name, String fallback) {
    String v = System.getenv(name);
    return v == null || v.isEmpty() ? fallback : v;
  }

  private static void fail(String msg) {
    System.err.println("Bench: " + msg);
    System.exit(1);
  }

}
