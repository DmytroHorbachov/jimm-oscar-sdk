package jimmoscar

import (
	"context"
	"encoding/json"
	"errors"
	"os"
	"regexp"
	"slices"
	"strconv"
	"testing"
	"time"
)

func TestErrorIs(t *testing.T) {
	err := error(&Error{Kind: KindNotFound, Message: "no such contact"})
	if !errors.Is(err, ErrNotFound) || errors.Is(err, ErrClosed) {
		t.Fatal("errors.Is does not match by kind")
	}
	if !Retryable(&Error{Kind: KindTimeout}) || Retryable(err) {
		t.Fatal("Retryable")
	}
}

func TestEventDecode(t *testing.T) {
	raw := `{"type":"message","sender":100002,"text":"Привет","kind":"text","sent_at":null,"offline":false}`
	var ev Event
	if err := json.Unmarshal([]byte(raw), &ev); err != nil {
		t.Fatal(err)
	}
	if ev.Type != EventMessage || ev.Sender != 100002 || ev.Text != "Привет" || ev.SentAt != nil {
		t.Fatalf("decoded %+v", ev)
	}
	if string(ev.Raw) != raw {
		t.Fatal("Raw not kept")
	}
}

// Live test against a local open-oscar-server:
//
//	scripts/test-server.sh start
//	JIMM_OSCAR_LIB=$PWD/target/release/libjimm_oscar_c.dylib \
//	OSCAR_TEST_HOST=127.0.0.1 OSCAR_TEST_PORT=15190 go test ./...
func TestLive(t *testing.T) {
	host := os.Getenv("OSCAR_TEST_HOST")
	port, _ := strconv.Atoi(os.Getenv("OSCAR_TEST_PORT"))
	if host == "" || port == 0 {
		t.Skip("set OSCAR_TEST_HOST and OSCAR_TEST_PORT")
	}

	v, err := Version()
	if err != nil || !regexp.MustCompile(`^\d+\.\d+\.\d+`).MatchString(v) {
		t.Fatalf("version %q: %v", v, err)
	}

	if err := Load("/elsewhere/libjimm_oscar_c.so"); !errors.Is(err, ErrInvalidArgument) {
		t.Fatalf("Load with another path after loading: %v", err)
	}

	alice, err := Connect(host, uint16(port), 100001, "pw100001", nil)
	if err != nil {
		t.Fatal(err)
	}
	defer alice.Close()
	profiles, err := ClientProfiles()
	if err != nil || len(profiles) < 10 || profiles[0].Key != "jimm" {
		t.Fatalf("client profiles %v: %v", profiles, err)
	}
	moods, err := XStatuses()
	if err != nil || len(moods) != 36 || moods[10].Label != "Listening to music" {
		t.Fatalf("x-statuses %v: %v", moods, err)
	}
	if _, err := Connect(host, uint16(port), 100002, "pw100002", &Options{ClientProfile: "nope"}); !errors.Is(err, ErrInvalidArgument) {
		t.Fatalf("unknown profile: %v", err)
	}
	var calls [16]byte
	copy(calls[:], "JimmVoiceCalls01")
	const callsHex = "4a696d6d566f69636543616c6c733031"
	hasCalls := func(p *Presence) bool {
		return p != nil && slices.Contains(p.Capabilities, callsHex)
	}
	bob, err := Connect(host, uint16(port), 100002, "pw100002", &Options{
		InitialStatus: StatusAway,
		ClientProfile: "qip_2005",
		Capabilities:  [][16]byte{calls},
		StatusText:    "из Go",
		XStatus:       Int(5),
		AwayMessage:   "отошёл из Go",
		XStatusTitle:  "Думаю",
	})
	if err != nil {
		t.Fatal(err)
	}
	defer bob.Close()
	if alice.UIN() != 100001 || bob.UIN() != 100002 {
		t.Fatal("UINs")
	}

	waitFor := func(c *Client, match func(Event) bool) *Event {
		ctx, cancel := context.WithTimeout(context.Background(), 10*time.Second)
		defer cancel()
		for ev, err := range c.Events(ctx) {
			if err != nil {
				t.Fatal(err)
			}
			if match(ev) {
				return &ev
			}
		}
		return nil
	}

	if ev := waitFor(bob, func(e Event) bool { return e.Type == EventConnected }); ev == nil || ev.Status != StatusAway {
		t.Fatalf("connected event: %+v", ev)
	}

	roster, err := alice.Roster()
	if err != nil || roster.PrivacyMode == "" {
		t.Fatalf("roster %+v: %v", roster, err)
	}
	if cache, err := alice.RosterCache(); err != nil || len(cache) < 12 || string(cache[:4]) != "JRC1" {
		t.Fatalf("roster cache %q: %v", cache, err)
	}
	if away, err := alice.FetchAwayMessage(100002); err != nil || away == nil || *away != "отошёл из Go" {
		t.Fatalf("away message %v: %v", away, err)
	}
	if err := bob.SetXStatusText("Думаю", "о Go & Rust"); err != nil {
		t.Fatal(err)
	}
	if x, err := alice.FetchXStatusText(100002); err != nil || x == nil || x.Title != "Думаю" || x.Description != "о Go & Rust" {
		t.Fatalf("x-status text %+v: %v", x, err)
	}
	if ev := waitFor(bob, func(e Event) bool { return e.Type == EventStatusRequested && e.What == "x_status" }); ev == nil || ev.UIN != 100001 {
		t.Fatalf("status requested: %+v", ev)
	}
	// new accounts require authorization, which hides their presence
	if err := bob.PreAuthorize(100001); err != nil {
		t.Fatal(err)
	}
	if _, err := bob.SearchByUIN(100001); err != nil { // the answer means the server got both
		t.Fatal(err)
	}
	if err := alice.WatchPresence(100002); err != nil {
		t.Fatal(err)
	}
	if ev := waitFor(alice, func(e Event) bool { return e.Type == EventPresenceChanged && e.UIN == 100002 }); ev == nil || !ev.Presence.Online || !hasCalls(ev.Presence) {
		t.Fatalf("watched presence, with bob's own capability: %+v", ev)
	}
	if err := bob.SetStatusText("снова из Go"); err != nil {
		t.Fatal(err)
	}
	if err := bob.SetXStatus(nil); err != nil {
		t.Fatal(err)
	}
	if err := bob.SetXStatus(Int(36)); !errors.Is(err, ErrInvalidArgument) {
		t.Fatalf("x-status 36: %v", err)
	}
	// clearing the mood sends the capabilities again: bob's own one stays
	if ev := waitFor(alice, func(e Event) bool {
		return e.Type == EventPresenceChanged && e.UIN == 100002 && e.Presence.XStatus == nil
	}); ev == nil || !hasCalls(ev.Presence) {
		t.Fatalf("own capability after the mood changed: %+v", ev)
	}
	if _, err := Connect(host, uint16(port), 100003, "pw100003", &Options{Capabilities: make([][16]byte, 17)}); !errors.Is(err, ErrInvalidArgument) {
		t.Fatalf("17 capabilities: %v", err)
	}

	text := "Привет из Go 👋 " + strconv.FormatInt(time.Now().UnixNano(), 36)
	id, err := alice.SendMessageWithID(100002, text)
	if err != nil || len(id) != 16 {
		t.Fatalf("send: %q %v", id, err)
	}
	msg := waitFor(bob, func(e Event) bool { return e.Type == EventMessage && e.Text == text })
	if msg == nil || msg.Sender != 100001 || msg.Kind != "text" || msg.Offline || msg.ID != id {
		t.Fatalf("message: %+v, want id %s", msg, id)
	}

	call := [16]byte{}
	copy(call[:], "JimmVoiceCalls01")
	signal := []byte(`{"type":"offer"}`)
	customID, err := alice.SendCustom(100002, call, signal)
	if err != nil {
		t.Fatal(err)
	}
	custom := waitFor(bob, func(e Event) bool { return e.Type == EventCustom })
	if custom == nil || custom.Sender != 100001 || custom.ID != customID ||
		custom.Capability != "4a696d6d566f69636543616c6c733031" || string(custom.Payload) != string(signal) {
		t.Fatalf("custom: %+v", custom)
	}

	if err := bob.SetTyping(100001, TypingTyping); err != nil {
		t.Fatal(err)
	}
	if ev := waitFor(alice, func(e Event) bool { return e.Type == EventTyping && e.UIN == 100002 }); ev == nil || ev.State != TypingTyping {
		t.Fatalf("typing: %+v", ev)
	}

	hits, err := alice.SearchByUIN(100002)
	if err != nil || len(hits) != 1 || hits[0]["uin"] != float64(100002) {
		t.Fatalf("search: %v %v", hits, err)
	}
	wp, err := alice.SearchWhitePages(WhitePagesQuery{UIN: 100002, OnlineOnly: true})
	if err != nil || len(wp) != 1 || wp[0]["online"] != true {
		t.Fatalf("white pages: %v %v", wp, err)
	}
	if _, err := alice.SearchWhitePages(WhitePagesQuery{OnlineOnly: true}); !errors.Is(err, ErrInvalidArgument) {
		t.Fatalf("white pages without criteria: %v", err)
	}
	if tr, err := alice.Traffic(); err != nil || tr.BytesSent == 0 || tr.BytesReceived == 0 {
		t.Fatalf("traffic %+v: %v", tr, err)
	}

	if err := alice.UpdateNotes("Go test notes"); err != nil {
		t.Fatal(err)
	}
	if p, err := alice.Profile(100001); err != nil || p.Notes != "Go test notes" {
		t.Fatalf("profile %+v: %v", p, err)
	}

	if err := alice.RemoveContact(999999); !errors.Is(err, ErrNotFound) {
		t.Fatalf("remove unknown contact: %v", err)
	}
	if err := alice.SendMessage(0, "x"); !errors.Is(err, ErrInvalidArgument) {
		t.Fatalf("UIN 0: %v", err)
	}
	if err := alice.Call("no_such_method", nil, nil); !errors.Is(err, ErrInvalidArgument) {
		t.Fatalf("unknown method: %v", err)
	}
	if _, err := Connect(host, uint16(port), 100003, "wrong-pw", &Options{AutoReconnect: Bool(false)}); !errors.Is(err, ErrLoginRefused) {
		t.Fatalf("wrong password: %v", err)
	}

	if err := bob.Close(); err != nil {
		t.Fatal(err)
	}
	if err := bob.Close(); err != nil {
		t.Fatal("second close:", err)
	}
	if err := bob.SendMessage(100001, "x"); !errors.Is(err, ErrClosed) {
		t.Fatalf("call after close: %v", err)
	}
}
