// Command summarize turns bench/run.sh's raw.jsonl into results.json (for the
// website) and RESULTS.md (for people).
//
//	go run ./summarize <raw.jsonl> <out-dir>
package main

import (
	"bufio"
	"encoding/json"
	"fmt"
	"math"
	"os"
	"path/filepath"
	"sort"
	"strings"
)

type side struct {
	Go   map[string]any `json:"go"`
	Java map[string]any `json:"java"`
}

type idleRow struct {
	Clients int `json:"clients"`
	side
}

type results struct {
	Meta      map[string]any `json:"meta"`
	Login     side           `json:"login"`
	ColdStart side           `json:"cold_start"`
	Idle      []idleRow      `json:"idle"`
	Receive   side           `json:"receive"`
	Size      map[string]any `json:"size"`
}

func main() {
	if len(os.Args) != 3 {
		fmt.Fprintln(os.Stderr, "usage: summarize <raw.jsonl> <out-dir>")
		os.Exit(2)
	}
	f, err := os.Open(os.Args[1])
	check(err)
	defer f.Close()

	r := results{Login: newSide(), ColdStart: newSide(), Receive: newSide()}
	idle := map[int]*idleRow{}
	row := func(n int) *idleRow {
		if idle[n] == nil {
			idle[n] = &idleRow{Clients: n, side: newSide()}
		}
		return idle[n]
	}

	sc := bufio.NewScanner(f)
	sc.Buffer(make([]byte, 1<<20), 1<<20)
	first := true
	for sc.Scan() {
		var m map[string]any
		check(json.Unmarshal(sc.Bytes(), &m))
		if first {
			r.Meta, first = m, false
			continue
		}
		lib := libOf(m)
		switch m["scenario"] {
		case "login":
			ms := floats(m["login_ms"])
			if len(ms) > 1 {
				ms = ms[1:] // the first sign-on of a process warms it up; the cold start is measured apart
			}
			pick(r.Login, lib)["median_ms"] = round(pct(ms, 50))
			pick(r.Login, lib)["p95_ms"] = round(pct(ms, 95))
			pick(r.Login, lib)["runs"] = len(ms)
		case "cold_start":
			pick(r.ColdStart, lib)["median_ms"] = round(pct(floats(m["ms"]), 50))
		case "idle":
			s := pick(row(num(m["clients"])).side, lib)
			s["failed"] = num(m["failed"])
			s["all_online_ms"] = num(m["all_online_ms"])
		case "idle_measured":
			n := num(m["clients"])
			s := pick(row(n).side, lib)
			rss := float64(num(m["rss_kb"]))
			s["rss_mb"] = round(rss / 1024)
			s["rss_peak_mb"] = round(float64(num(m["rss_peak_kb"])) / 1024)
			s["kb_per_client"] = round(rss / float64(n))
			s["threads"] = num(m["threads"])
			s["idle_cpu_ms_per_minute"] = round(float64(num(m["idle_cpu_ms"])) * 60 / float64(num(m["idle_seconds"])))
		case "recv":
			s := pick(r.Receive, lib)
			s["received"] = num(m["received"])
			s["expected"] = num(m["expected"])
			s["first_to_last_ms"] = round(m["first_to_last_ms"].(float64))
		case "recv_measured":
			s := pick(r.Receive, lib)
			s["cpu_ms"] = float64(num(m["cpu_ms"]))
			s["rss_peak_mb"] = round(float64(num(m["rss_peak_kb"])) / 1024)
		case "size":
			r.Size = map[string]any{
				"go_mb":   round(float64(num(m["go_binary_bytes"])+num(m["core_library_bytes"])) / (1 << 20)),
				"java_mb": round(float64(num(m["joscarlib_jar_bytes"]))/(1<<20) + float64(num(m["java_runtime_kb"]))/1024),
				"detail":  m,
			}
		}
	}
	check(sc.Err())
	for _, v := range idle {
		r.Idle = append(r.Idle, *v)
	}
	sort.Slice(r.Idle, func(i, j int) bool { return r.Idle[i].Clients < r.Idle[j].Clients })

	out := os.Args[2]
	b, err := json.MarshalIndent(r, "", "  ")
	check(err)
	check(os.WriteFile(filepath.Join(out, "results.json"), append(b, '\n'), 0o644))
	check(os.WriteFile(filepath.Join(out, "RESULTS.md"), []byte(markdown(r)), 0o644))
}

func markdown(r results) string {
	var b strings.Builder
	m := r.Meta
	fmt.Fprintf(&b, "# Benchmark results\n\n%s, %s %s, %s. %s, %s, `JAVA_OPTS=%s`. SDK %s, JOscarLib from %s.\n\n",
		m["date"], m["os"], m["arch"], m["cpu"], m["go"], m["java"], m["java_opts"], m["sdk_commit"], m["joscarlib"])
	b.WriteString("Lower is better everywhere. \"×\" is how many times JOscarLib needs more than the SDK.\n\n")

	b.WriteString("## Memory with N clients online in one process\n\n")
	b.WriteString("| Clients | SDK, MB | JOscarLib, MB | × | SDK threads | JOscarLib threads | SDK CPU idle, ms/min | JOscarLib CPU idle, ms/min |\n|---:|---:|---:|---:|---:|---:|---:|---:|\n")
	for _, row := range r.Idle {
		g, j := row.Go, row.Java
		fmt.Fprintf(&b, "| %d | %v | %v | %s | %v | %v | %v | %v |\n", row.Clients, g["rss_mb"], j["rss_mb"],
			ratio(j["rss_mb"], g["rss_mb"]), g["threads"], j["threads"], g["idle_cpu_ms_per_minute"], j["idle_cpu_ms_per_minute"])
	}

	b.WriteString("\n## Sign-on\n\n| | SDK | JOscarLib | × |\n|---|---:|---:|---:|\n")
	fmt.Fprintf(&b, "| sign-on, median ms | %v | %v | %s |\n", r.Login.Go["median_ms"], r.Login.Java["median_ms"], ratio(r.Login.Java["median_ms"], r.Login.Go["median_ms"]))
	fmt.Fprintf(&b, "| sign-on, p95 ms | %v | %v | %s |\n", r.Login.Go["p95_ms"], r.Login.Java["p95_ms"], ratio(r.Login.Java["p95_ms"], r.Login.Go["p95_ms"]))
	fmt.Fprintf(&b, "| process start → online → exit, median ms | %v | %v | %s |\n", r.ColdStart.Go["median_ms"], r.ColdStart.Java["median_ms"], ratio(r.ColdStart.Java["median_ms"], r.ColdStart.Go["median_ms"]))

	g, j := r.Receive.Go, r.Receive.Java
	fmt.Fprintf(&b, "\n## Receiving messages (%v sent; the server's rate limits let %v through)\n\n| | SDK | JOscarLib | × |\n|---|---:|---:|---:|\n", g["expected"], g["received"])
	fmt.Fprintf(&b, "| received | %v | %v | |\n", g["received"], j["received"])
	fmt.Fprintf(&b, "| CPU time, ms | %v | %v | %s |\n", g["cpu_ms"], j["cpu_ms"], ratio(j["cpu_ms"], g["cpu_ms"]))
	fmt.Fprintf(&b, "| peak memory, MB | %v | %v | %s |\n", g["rss_peak_mb"], j["rss_peak_mb"], ratio(j["rss_peak_mb"], g["rss_peak_mb"]))

	fmt.Fprintf(&b, "\n## What a server needs\n\n| | SDK | JOscarLib |\n|---|---:|---:|\n| MB on disk | %v (program + core library) | %v (Java runtime + jar) |\n", r.Size["go_mb"], r.Size["java_mb"])
	b.WriteString("\nHow it was measured: [README.md](../README.md).\n")
	return b.String()
}

func newSide() side { return side{Go: map[string]any{}, Java: map[string]any{}} }

func pick(s side, lib string) map[string]any {
	if lib == "java" {
		return s.Java
	}
	return s.Go
}

func libOf(m map[string]any) string {
	if l, ok := m["lib"].(string); ok {
		return l
	}
	if l, _ := m["library"].(string); strings.HasPrefix(l, "JOscarLib") {
		return "java"
	}
	return "go"
}

func ratio(a, b any) string {
	x, ok1 := a.(float64)
	y, ok2 := b.(float64)
	if !ok1 || !ok2 || y == 0 {
		return ""
	}
	return fmt.Sprintf("%.1f×", x/y)
}

func floats(v any) []float64 {
	var out []float64
	for _, x := range v.([]any) {
		out = append(out, x.(float64))
	}
	return out
}

func pct(xs []float64, p float64) float64 {
	if len(xs) == 0 {
		return 0
	}
	s := append([]float64(nil), xs...)
	sort.Float64s(s)
	i := int(math.Ceil(p/100*float64(len(s)))) - 1
	return s[max(i, 0)]
}

func num(v any) int {
	f, _ := v.(float64)
	return int(f)
}

func round(f float64) float64 { return math.Round(f*10) / 10 }

func check(err error) {
	if err != nil {
		fmt.Fprintln(os.Stderr, "summarize:", err)
		os.Exit(1)
	}
}
