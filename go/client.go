// Package jimmoscar is an ICQ (OSCAR) client for Go.
//
// The protocol runs in the native library libjimm_oscar_c (Rust), loaded at
// run time; see Load for where it is looked for. A Client is safe for use
// from several goroutines: one goroutine may Poll while others send.
//
//	c, err := jimmoscar.Connect("127.0.0.1", 5190, 100001, "secret", nil)
//	if err != nil { ... }
//	defer c.Close()
//	for ev, err := range c.Events(ctx) { ... } // or a loop over c.Poll
//
// Every method returns *Error on failure; test it with errors.Is against
// ErrNotFound, ErrClosed and the other sentinels. Event and data shapes are
// in docs/en/GO.md.
package jimmoscar

import (
	"context"
	"encoding/base64"
	"encoding/hex"
	"runtime"
	"sync/atomic"
	"time"
)

// Client is a signed-on ICQ account.
type Client struct {
	handle uint64
	uin    uint32
	closed atomic.Bool
	events *queue
}

// Connect signs on and blocks until the contact list is loaded. opts may be
// nil. After a network failure the client reconnects by itself and reports
// disconnected and reconnecting events.
func Connect(host string, port uint16, uin uint32, password string, opts *Options) (*Client, error) {
	if opts == nil {
		opts = &Options{}
	}
	capabilities := make([]string, len(opts.Capabilities))
	for i, c := range opts.Capabilities {
		capabilities[i] = hex.EncodeToString(c[:])
	}
	args := struct {
		Host         string   `json:"host"`
		Port         uint16   `json:"port"`
		UIN          uint32   `json:"uin"`
		Password     string   `json:"password"`
		Capabilities []string `json:"capabilities,omitempty"`
		*Options
	}{host, port, uin, password, capabilities, opts}

	var out struct {
		Handle uint64 `json:"handle"`
		UIN    uint32 `json:"uin"`
	}
	if err := nativeConnect(args, &out); err != nil {
		return nil, err
	}
	c := &Client{handle: out.Handle, uin: out.UIN, events: newQueue(out.Handle)}
	dispatcher.add(c.events)
	// A client dropped without Close would stay connected and reconnect
	// forever; sign it off when the garbage collector finds it.
	runtime.SetFinalizer(c, (*Client).finalize)
	return c, nil
}

func (c *Client) finalize() {
	if !c.closed.Swap(true) {
		handle := c.handle
		dispatcher.remove(handle)
		// do not hold up the finalizer goroutine with the sign-off
		go func() { _ = nativeClose(handle) }()
	}
}

// UIN is the account's own UIN.
func (c *Client) UIN() uint32 { return c.uin }

// Poll returns the events that arrived, waiting up to timeout for the
// first. An empty slice means nothing happened; timeout 0 never waits.
// It returns ErrClosed once the client has stopped for good.
//
// Waiting costs nothing: one goroutine of the package watches every client
// in a single native call, so a process with many idle clients sleeps.
func (c *Client) Poll(timeout time.Duration, maxEvents int) ([]Event, error) {
	if c.closed.Load() {
		return nil, closedErr()
	}
	if maxEvents <= 0 {
		maxEvents = 100
	}
	ctx, cancel := context.WithTimeout(context.Background(), max(timeout, 0))
	defer cancel()
	events, err := c.events.next(ctx, maxEvents)
	runtime.KeepAlive(c)
	if err != nil {
		return nil, err
	}
	return events, nil
}

// Events yields events until ctx is done or the client is closed. A
// non-nil error is the last item, except for ErrClosed, which simply ends
// the sequence. Use it with range-over-func (Go 1.23+):
//
//	for ev, err := range c.Events(ctx) { ... }
func (c *Client) Events(ctx context.Context) func(yield func(Event, error) bool) {
	return func(yield func(Event, error) bool) {
		for ctx.Err() == nil && !c.closed.Load() {
			events, err := c.events.next(ctx, 100)
			if err != nil {
				if !isClosed(err) {
					yield(Event{}, err)
				}
				return
			}
			for _, ev := range events {
				if !yield(ev, nil) {
					return
				}
			}
		}
	}
}

func closedErr() error { return &Error{Kind: KindClosed, Message: "client is closed"} }

func isClosed(err error) bool {
	e, ok := err.(*Error)
	return ok && e.Kind == KindClosed
}

// Close signs off. It is safe to call more than once. A client that is
// dropped without Close is signed off when the garbage collector finds it,
// which may be much later: close clients explicitly.
func (c *Client) Close() error {
	if c.closed.Swap(true) {
		return nil
	}
	runtime.SetFinalizer(c, nil)
	dispatcher.remove(c.handle)
	err := nativeClose(c.handle)
	c.events.finish(closedErr()) // wakes a goroutine blocked in Poll or Events
	return err
}

// Call runs a native method by name, for methods this type does not wrap.
// args is any value that encodes to a JSON object; the result is decoded
// into out unless out is nil. Method names: docs/en/PHP.md.
func (c *Client) Call(method string, args any, out any) error {
	if c.closed.Load() {
		return closedErr()
	}
	err := nativeCall(c.handle, method, args, out)
	runtime.KeepAlive(c)
	return err
}

type m = map[string]any

// SetStatus changes the online status.
func (c *Client) SetStatus(s Status) error { return c.Call("set_status", m{"status": s}, nil) }

// SetStatusText sets the status text others see; "" clears it. At most
// 251 bytes of UTF-8.
func (c *Client) SetStatusText(text string) error {
	return c.Call("set_status_text", m{"text": text}, nil)
}

// SetXStatus sets the mood by id, 0 to 35; nil clears it.
func (c *Client) SetXStatus(id *int) error {
	return c.Call("set_x_status", m{"id": id}, nil)
}

// SetAwayMessage sets the text others get when they ask while the user is
// away, not available, occupied or in do-not-disturb mode; "" clears it.
// At most 1024 bytes of UTF-8.
func (c *Client) SetAwayMessage(text string) error {
	return c.Call("set_away_message", m{"text": text}, nil)
}

// SetXStatusText sets the x-status title (at most 128 bytes) and
// description (at most 1024 bytes) given to clients that ask while an
// x-status is set.
func (c *Client) SetXStatusText(title, description string) error {
	return c.Call("set_x_status_text", m{"title": title, "description": description}, nil)
}

// FetchAwayMessage asks for a contact's away message: from the server,
// then from the contact's client. nil if there is none or no answer came.
func (c *Client) FetchAwayMessage(uin uint32) (*string, error) {
	var text *string
	if err := c.Call("fetch_away_message", m{"uin": uin}, &text); err != nil {
		return nil, err
	}
	return text, nil
}

// FetchXStatusText asks a contact's client for its x-status title and
// description. nil if it has none or did not answer within a few seconds.
func (c *Client) FetchXStatusText(uin uint32) (*XStatusText, error) {
	var text *XStatusText
	if err := c.Call("fetch_x_status_text", m{"uin": uin}, &text); err != nil {
		return nil, err
	}
	return text, nil
}

// RosterCache returns the contact list as bytes to keep for the next run;
// pass them as Options.RosterCache.
func (c *Client) RosterCache() ([]byte, error) {
	var cache []byte
	if err := c.Call("roster_cache", nil, &cache); err != nil {
		return nil, err
	}
	return cache, nil
}

// Traffic is what a client sent and received over the network.
type Traffic struct {
	BytesSent     uint64 `json:"bytes_sent"`
	BytesReceived uint64 `json:"bytes_received"`
}

// Traffic returns the bytes sent and received since Connect, over every
// connection and reconnect, TLS included. Storing and showing them is up to
// the app; for one session, subtract the value read at sign-on.
func (c *Client) Traffic() (Traffic, error) {
	var t Traffic
	err := c.Call("traffic", nil, &t)
	return t, err
}

// SetIdle reports idle time; 0 clears it.
func (c *Client) SetIdle(seconds uint32) error {
	return c.Call("set_idle", m{"seconds": seconds}, nil)
}

// SendMessage sends a text message: up to 8000 bytes as encoded on the wire.
// A TimeoutError means the message may still have been delivered.
func (c *Client) SendMessage(to uint32, text string) error {
	_, err := c.SendMessageWithID(to, text)
	return err
}

// SendMessageWithID is SendMessage that also returns the message's id: its
// OSCAR cookie as 16 hex digits. The recipient sees the same value in the
// message event's ID, and the message_acked event carries it too. The SDK
// gives it no meaning; use it to tie your own data to the message (read
// receipts, edits, deletes).
func (c *Client) SendMessageWithID(to uint32, text string) (string, error) {
	var id string
	if err := c.Call("send_message", m{"to": to, "text": text}, &id); err != nil {
		return "", err
	}
	return id, nil
}

// SetTyping sends a "typing…" notification.
func (c *Client) SetTyping(to uint32, state TypingState) error {
	return c.Call("set_typing", m{"to": to, "state": state}, nil)
}

// WatchPresence reports the presence of users who are not contacts, as
// EventPresenceChanged: at once for those online, then on every change. The
// contact list does not change. It lasts until the connection ends: call it
// again on EventConnected after a reconnect. The server ignores users who
// require authorization and have not granted it.
func (c *Client) WatchPresence(uins ...uint32) error {
	if uins == nil {
		uins = []uint32{}
	}
	return c.Call("watch_presence", m{"uins": uins}, nil)
}

// Roster returns the contact list with presence.
func (c *Client) Roster() (*Roster, error) {
	var r Roster
	if err := c.Call("roster", nil, &r); err != nil {
		return nil, err
	}
	return &r, nil
}

// AddContact adds a contact. It returns "added", or
// "authorization_requested" when the user requires authorization and a
// request with authMessage was sent. alias may be empty.
func (c *Client) AddContact(uin uint32, groupID int, alias, authMessage string) (string, error) {
	args := m{"uin": uin, "group_id": groupID, "alias": nil, "auth_message": authMessage}
	if alias != "" {
		args["alias"] = alias
	}
	var out string
	err := c.Call("add_contact", args, &out)
	return out, err
}

// RemoveContact removes a contact.
func (c *Client) RemoveContact(uin uint32) error {
	return c.Call("remove_contact", m{"uin": uin}, nil)
}

// RenameContact sets an alias; an empty alias clears it.
func (c *Client) RenameContact(uin uint32, alias string) error {
	var a any
	if alias != "" {
		a = alias
	}
	return c.Call("rename_contact", m{"uin": uin, "alias": a}, nil)
}

// MoveContact moves a contact to another group.
func (c *Client) MoveContact(uin uint32, groupID int) error {
	return c.Call("move_contact", m{"uin": uin, "group_id": groupID}, nil)
}

// AddGroup creates a group and returns its id.
func (c *Client) AddGroup(name string) (int, error) {
	var id int
	err := c.Call("add_group", m{"name": name}, &id)
	return id, err
}

// RenameGroup renames a group.
func (c *Client) RenameGroup(id int, name string) error {
	return c.Call("rename_group", m{"id": id, "name": name}, nil)
}

// RemoveGroup deletes a group. It must be empty.
func (c *Client) RemoveGroup(id int) error { return c.Call("remove_group", m{"id": id}, nil) }

// RequestAuthorization asks a user for authorization.
func (c *Client) RequestAuthorization(uin uint32, message string) error {
	return c.Call("request_authorization", m{"uin": uin, "message": message}, nil)
}

// RespondAuthorization answers an authorization_requested event.
func (c *Client) RespondAuthorization(uin uint32, grant bool, message string) error {
	return c.Call("respond_authorization", m{"uin": uin, "grant": grant, "message": message}, nil)
}

// PreAuthorize lets uin add this account without asking first.
func (c *Client) PreAuthorize(uin uint32) error {
	return c.Call("pre_authorize", m{"uin": uin}, nil)
}

// RemoveSelfFrom removes this account from uin's contact list.
func (c *Client) RemoveSelfFrom(uin uint32) error {
	return c.Call("remove_self_from", m{"uin": uin}, nil)
}

// AddToList puts uin on a privacy list.
func (c *Client) AddToList(list PrivacyList, uin uint32) error {
	return c.Call("add_to_list", m{"list": list, "uin": uin}, nil)
}

// RemoveFromList takes uin off a privacy list.
func (c *Client) RemoveFromList(list PrivacyList, uin uint32) error {
	return c.Call("remove_from_list", m{"list": list, "uin": uin}, nil)
}

// SetPrivacyMode decides who sees this account online.
func (c *Client) SetPrivacyMode(mode PrivacyMode) error {
	return c.Call("set_privacy_mode", m{"mode": mode}, nil)
}

// SetAuthRequired sets whether others must ask before adding this account.
func (c *Client) SetAuthRequired(required, webAware bool) error {
	return c.Call("set_auth_required", m{"auth_required": required, "web_aware": webAware}, nil)
}

// SearchByUIN looks a user up by UIN. Each result is a JSON object as
// listed in docs/en/PHP.md.
func (c *Client) SearchByUIN(uin uint32) ([]map[string]any, error) {
	var out []map[string]any
	err := c.Call("search_by_uin", m{"uin": uin}, &out)
	return out, err
}

// SearchByEmail finds users who published their e-mail.
func (c *Client) SearchByEmail(email string) ([]map[string]any, error) {
	var out []map[string]any
	err := c.Call("search_by_email", m{"email": email}, &out)
	return out, err
}

// SearchByName finds users by name; empty strings are ignored.
func (c *Client) SearchByName(first, last, nickname string) ([]map[string]any, error) {
	var out []map[string]any
	err := c.Call("search_by_name", m{"first_name": first, "last_name": last, "nickname": nickname}, &out)
	return out, err
}

// WhitePagesQuery is a search by several criteria at once, as jimmapp
// searches. Zero values are left out; at least one criterion must be set,
// or Everyone.
type WhitePagesQuery struct {
	UIN       uint32 `json:"uin,omitempty"`
	Nickname  string `json:"nickname,omitempty"`
	FirstName string `json:"first_name,omitempty"`
	LastName  string `json:"last_name,omitempty"`
	Email     string `json:"email,omitempty"`
	City      string `json:"city,omitempty"`
	// Keyword is matched against users' interests.
	Keyword string `json:"keyword,omitempty"`
	// OnlineOnly keeps only users online now; it is not a criterion alone.
	OnlineOnly bool `json:"online_only,omitempty"`
	// Everyone, with no Nickname, asks for everyone.
	Everyone bool `json:"everyone,omitempty"`
}

// SearchWhitePages finds users matching every set criterion of q.
func (c *Client) SearchWhitePages(q WhitePagesQuery) ([]map[string]any, error) {
	var out []map[string]any
	err := c.Call("search_white_pages", q, &out)
	return out, err
}

// Profile is every section of a user's profile.
type Profile struct {
	Basic map[string]any `json:"basic"`
	More  map[string]any `json:"more"`
	Work  map[string]any `json:"work"`
	Notes string         `json:"notes"`
}

// Profile returns a user's profile.
func (c *Client) Profile(uin uint32) (*Profile, error) {
	var p Profile
	if err := c.Call("profile", m{"uin": uin}, &p); err != nil {
		return nil, err
	}
	return &p, nil
}

// UpdateBasicInfo replaces the basic section of own profile. Missing fields
// become empty: start from Profile(own UIN).Basic and change what you need.
func (c *Client) UpdateBasicInfo(basic map[string]any) error {
	return c.Call("update_basic_info", basic, nil)
}

// UpdateMoreInfo replaces the personal section (age, gender, birthday, homepage).
func (c *Client) UpdateMoreInfo(more map[string]any) error {
	return c.Call("update_more_info", more, nil)
}

// UpdateWorkInfo replaces the work section.
func (c *Client) UpdateWorkInfo(work map[string]any) error {
	return c.Call("update_work_info", work, nil)
}

// UpdateNotes sets "about me".
func (c *Client) UpdateNotes(notes string) error {
	return c.Call("update_notes", m{"notes": notes}, nil)
}

// ChangePassword changes the password: 6 to 8 ASCII characters. It needs
// TLS, or Options.AllowPasswordChangeWithoutTLS: the new password is sent in
// clear text.
func (c *Client) ChangePassword(password string) error {
	return c.Call("change_password", m{"password": password}, nil)
}

// SetAvatar uploads and sets the avatar: JPEG, GIF or PNG, up to 64 KiB.
func (c *Client) SetAvatar(image []byte) (*AvatarRef, error) {
	var ref AvatarRef
	if err := c.Call("set_avatar", m{"image": base64.StdEncoding.EncodeToString(image)}, &ref); err != nil {
		return nil, err
	}
	return &ref, nil
}

// SendCustom sends the application's own data to another client: a call
// signal, a read receipt, anything the application defines. It goes in a
// channel 2 message under capability, a 16-byte tag of the application's
// choosing such as "JimmVoiceCalls01", byte for byte as jimmapp sends it. The
// recipient gets an EventCustom with the same Capability, Payload and ID.
// The SDK gives the data no meaning and does not split it: up to 8000 bytes.
//
// Returns the message id once the server accepted it. The server does not
// store such messages: if to is offline it fails with a server error.
func (c *Client) SendCustom(to uint32, capability [16]byte, payload []byte) (string, error) {
	var id string
	args := m{"to": to, "capability": hex.EncodeToString(capability[:]), "payload": payload}
	if err := c.Call("send_custom", args, &id); err != nil {
		return "", err
	}
	return id, nil
}

// ClearAvatar removes the avatar: contacts stop seeing it.
func (c *Client) ClearAvatar() error {
	return c.Call("clear_avatar", nil, nil)
}

// FetchAvatar downloads a contact's avatar; take ref from its Presence.
func (c *Client) FetchAvatar(uin uint32, ref AvatarRef) ([]byte, error) {
	var b64 string
	if err := c.Call("fetch_avatar", m{"uin": uin, "avatar": ref}, &b64); err != nil {
		return nil, err
	}
	img, err := base64.StdEncoding.DecodeString(b64)
	if err != nil {
		return nil, &Error{Kind: KindInternal, Message: "invalid image encoding from the native library"}
	}
	return img, nil
}
