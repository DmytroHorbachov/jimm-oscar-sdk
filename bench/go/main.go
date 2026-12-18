// Command bench drives jimm-oscar-sdk through the scenarios of bench/run.sh.
// The Java twin, bench/java/Bench.java, does the same with JOscarLib. Both
// print one JSON line per result on stdout; run.sh measures memory and CPU
// from outside the process, so both are measured the same way.
//
//	bench login <first-uin> <count>        sign on and off count times, one after another
//	bench idle <first-uin> <count>         keep count clients online until stdin closes
//	bench recv <uin> <expected>            wait for expected messages, report the time
//	bench send <first-uin> <count> <to> <n> count clients send n messages each to <to>
//
// Accounts are numbers starting at first-uin; the password of each is "pw"+uin.
// Server: BENCH_HOST (127.0.0.1) and BENCH_PORT (15290).
package main

import (
	"bufio"
	"context"
	"encoding/json"
	"fmt"
	"os"
	"strconv"
	"sync"
	"sync/atomic"
	"time"

	jimmoscar "github.com/DmytroHorbachov/jimm-oscar-sdk/go"
)

var (
	host = env("BENCH_HOST", "127.0.0.1")
	port = uint16(atoi(env("BENCH_PORT", "15290")))
)

func main() {
	if len(os.Args) < 4 {
		fail("usage: bench login|idle|recv|send ...")
	}
	switch os.Args[1] {
	case "login":
		login(uint32(atoi(os.Args[2])), atoi(os.Args[3]))
	case "idle":
		idle(uint32(atoi(os.Args[2])), atoi(os.Args[3]))
	case "recv":
		recv(uint32(atoi(os.Args[2])), atoi(os.Args[3]))
	case "send":
		if len(os.Args) < 6 {
			fail("usage: bench send <first-uin> <count> <to> <n>")
		}
		send(uint32(atoi(os.Args[2])), atoi(os.Args[3]), uint32(atoi(os.Args[4])), atoi(os.Args[5]))
	default:
		fail("unknown scenario " + os.Args[1])
	}
}

func connect(uin uint32) (*jimmoscar.Client, error) {
	no := false
	return jimmoscar.Connect(host, port, uin, fmt.Sprintf("pw%d", uin), &jimmoscar.Options{
		AutoReconnect:        &no,
		FetchOfflineMessages: &no,
	})
}

// drain reads a client's events so that its queue never fills up.
func drain(ctx context.Context, c *jimmoscar.Client, on func(jimmoscar.Event)) {
	for ev, err := range c.Events(ctx) {
		if err != nil {
			return
		}
		if on != nil {
			on(ev)
		}
	}
}

// login measures the time from the start of Connect until the client is
// online with its contact list loaded.
func login(first uint32, count int) {
	ms := make([]float64, 0, count)
	for i := 0; i < count; i++ {
		start := time.Now()
		c, err := connect(first)
		if err != nil {
			fail(err.Error())
		}
		ms = append(ms, float64(time.Since(start).Microseconds())/1000)
		c.Close()
	}
	emit(map[string]any{"scenario": "login", "login_ms": ms})
}

// idle signs count clients on, 20 at a time, reports READY and stays online
// until stdin is closed.
func idle(first uint32, count int) {
	ctx, cancel := context.WithCancel(context.Background())
	defer cancel()
	clients := make([]*jimmoscar.Client, count)
	start := time.Now()
	var wg sync.WaitGroup
	sem := make(chan struct{}, 20)
	var failed atomic.Int32
	for i := range clients {
		wg.Add(1)
		sem <- struct{}{}
		go func(i int) {
			defer wg.Done()
			defer func() { <-sem }()
			c, err := connect(first + uint32(i))
			if err != nil {
				failed.Add(1)
				fmt.Fprintf(os.Stderr, "bench: %d: %v\n", first+uint32(i), err)
				return
			}
			clients[i] = c
			go drain(ctx, c, nil)
		}(i)
	}
	wg.Wait()
	emit(map[string]any{"scenario": "idle", "clients": count, "failed": failed.Load(),
		"all_online_ms": time.Since(start).Milliseconds()})
	fmt.Println("READY")
	_, _ = bufio.NewReader(os.Stdin).ReadString('\n')
	for _, c := range clients {
		if c != nil {
			c.Close()
		}
	}
}

// recv signs on, reports READY and waits for expected messages.
func recv(uin uint32, expected int) {
	c, err := connect(uin)
	if err != nil {
		fail(err.Error())
	}
	defer c.Close()
	ctx, cancel := context.WithCancel(context.Background())
	defer cancel()
	var got atomic.Int64
	var first, last atomic.Int64
	done := make(chan struct{})
	go drain(ctx, c, func(ev jimmoscar.Event) {
		if ev.Type != jimmoscar.EventMessage {
			return
		}
		now := time.Now().UnixNano()
		first.CompareAndSwap(0, now)
		last.Store(now)
		if got.Add(1) == int64(expected) {
			close(done)
		}
	})
	fmt.Println("READY")
	select {
	case <-done:
	case <-time.After(120 * time.Second):
	}
	emit(map[string]any{"scenario": "recv", "expected": expected, "received": got.Load(),
		"first_to_last_ms": float64(last.Load()-first.Load()) / 1e6})
}

// send signs count clients on and has each send n messages to `to`.
func send(first uint32, count int, to uint32, n int) {
	clients := make([]*jimmoscar.Client, count)
	ctx, cancel := context.WithCancel(context.Background())
	defer cancel()
	for i := range clients {
		c, err := connect(first + uint32(i))
		if err != nil {
			fail(err.Error())
		}
		clients[i] = c
		go drain(ctx, c, nil)
	}
	var wg sync.WaitGroup
	var errs atomic.Int32
	for i, c := range clients {
		wg.Add(1)
		go func(i int, c *jimmoscar.Client) {
			defer wg.Done()
			for k := 0; k < n; k++ {
				if err := c.SendMessage(to, fmt.Sprintf("bench %d/%d", i, k)); err != nil {
					errs.Add(1)
				}
			}
		}(i, c)
	}
	wg.Wait()
	emit(map[string]any{"scenario": "send", "sent": count * n, "errors": errs.Load()})
	time.Sleep(2 * time.Second) // let the server relay the last messages
	for _, c := range clients {
		c.Close()
	}
}

func emit(v map[string]any) {
	v["library"] = "jimm-oscar-sdk (Go)"
	b, _ := json.Marshal(v)
	fmt.Println(string(b))
}

func env(name, fallback string) string {
	if v := os.Getenv(name); v != "" {
		return v
	}
	return fallback
}

func atoi(s string) int {
	n, err := strconv.Atoi(s)
	if err != nil {
		fail("not a number: " + s)
	}
	return n
}

func fail(msg string) {
	fmt.Fprintln(os.Stderr, "bench:", msg)
	os.Exit(1)
}
