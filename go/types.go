package jimmoscar

import "encoding/json"

// Status is an online status.
type Status string

// Statuses.
const (
	StatusOnline       Status = "online"
	StatusAway         Status = "away"
	StatusNotAvailable Status = "not_available"
	StatusOccupied     Status = "occupied"
	StatusDoNotDisturb Status = "do_not_disturb"
	StatusFreeForChat  Status = "free_for_chat"
	StatusInvisible    Status = "invisible"
	// The five ICQ 6 / QIP statuses. Older clients see lunch as away and
	// the other four as online.
	StatusLunch      Status = "lunch"
	StatusEvil       Status = "evil"
	StatusDepression Status = "depression"
	StatusAtHome     Status = "at_home"
	StatusAtWork     Status = "at_work"
)

// TypingState is a "typing…" notification state.
type TypingState string

// Typing states.
const (
	TypingStopped TypingState = "stopped"
	TypingPaused  TypingState = "paused"
	TypingTyping  TypingState = "typing"
)

// PrivacyList is one of the server-side privacy lists.
type PrivacyList string

// Privacy lists.
const (
	ListVisible   PrivacyList = "visible"
	ListInvisible PrivacyList = "invisible"
	ListIgnore    PrivacyList = "ignore"
)

// PrivacyMode decides who sees this account online.
type PrivacyMode string

// Privacy modes.
const (
	PrivacyAllowAll           PrivacyMode = "allow_all"
	PrivacyBlockAll           PrivacyMode = "block_all"
	PrivacyAllowVisibleList   PrivacyMode = "allow_visible_list"
	PrivacyBlockInvisibleList PrivacyMode = "block_invisible_list"
	PrivacyAllowContactList   PrivacyMode = "allow_contact_list"
)

// Options are the optional sign-on settings. Zero values keep the library
// defaults.
type Options struct {
	TLS                  bool   `json:"tls,omitempty"`
	InitialStatus        Status `json:"initial_status,omitempty"`
	ClientName           string `json:"client_name,omitempty"`
	LegacyCharset        string `json:"legacy_charset,omitempty"` // "windows1251" or "latin1"
	AutoReconnect        *bool  `json:"auto_reconnect,omitempty"`
	RequestTimeoutMs     uint32 `json:"request_timeout_ms,omitempty"`
	FetchOfflineMessages *bool  `json:"fetch_offline_messages,omitempty"`
	// AllowPasswordChangeWithoutTLS lets ChangePassword run without TLS,
	// where the new password is sent in clear text.
	AllowPasswordChangeWithoutTLS bool `json:"allow_password_change_without_tls,omitempty"`
	// ClientProfile is the client to present as, a key from
	// ClientProfiles such as "qip_2005"; empty means Jimm.
	ClientProfile string `json:"client_profile,omitempty"`
	// Capabilities are the application's own 16-byte tags, announced on top
	// of the profile's, at most 16: they tell other clients what this one
	// understands, such as calls sent with SendCustom. Others see them in
	// Presence.Capabilities. Start a tag with the application's name so it
	// does not clash with another application's.
	Capabilities [][16]byte `json:"-"`
	// StatusText is shown from sign-on on.
	StatusText string `json:"status_text,omitempty"`
	// XStatus is the mood id (0 to 35) shown from sign-on on; nil for none.
	XStatus *int `json:"x_status,omitempty"`
	// AwayMessage is given to those who ask while the user is away.
	AwayMessage string `json:"away_message,omitempty"`
	// XStatusTitle and XStatusDescription are given to clients that ask
	// while an x-status is set.
	XStatusTitle       string `json:"x_status_title,omitempty"`
	XStatusDescription string `json:"x_status_description,omitempty"`
	// RosterCache is what Client.RosterCache returned in an earlier run.
	// If the contact list has not changed since, sign-on does not download
	// it again.
	RosterCache []byte `json:"roster_cache,omitempty"`
}

// XStatusText is a contact's x-status title and description.
type XStatusText struct {
	Title       string `json:"title"`
	Description string `json:"description"`
}

// Int returns a pointer to i, for Options.XStatus.
func Int(i int) *int { return &i }

// XStatus is an extended status (mood).
type XStatus struct {
	ID    int    `json:"id"`
	Label string `json:"label"`
}

// ClientInfo is the client a contact uses.
type ClientInfo struct {
	Name    string  `json:"name"`
	Version *string `json:"version"`
}

// ClientProfile is a client this one can present as.
type ClientProfile struct {
	Key  string `json:"key"`
	Name string `json:"name"`
}

// Bool returns a pointer to b, for the *bool fields of Options.
func Bool(b bool) *bool { return &b }

// AvatarRef identifies an avatar on the server.
type AvatarRef struct {
	Kind  int    `json:"kind"`
	Flags int    `json:"flags"`
	Hash  string `json:"hash"`
}

// Presence is a contact's online state.
type Presence struct {
	Online      bool       `json:"online"`
	Status      *Status    `json:"status"`
	IdleSeconds *int64     `json:"idle_seconds"`
	OnlineSince *int64     `json:"online_since"`
	Avatar      *AvatarRef `json:"avatar"`
	// StatusText is the contact's status text, nil if none.
	StatusText *string `json:"status_text"`
	// XStatus is the contact's mood, nil if none.
	XStatus *XStatus `json:"x_status"`
	// Client is the contact's client, nil if it cannot be told.
	Client *ClientInfo `json:"client"`
	// Capabilities the contact's client announced, 32 hex digits each:
	// compare with hex.EncodeToString(tag[:]).
	Capabilities []string `json:"capabilities"`
}

// Group is a contact-list group.
type Group struct {
	ID       int      `json:"id"`
	Name     string   `json:"name"`
	Contacts []uint32 `json:"contacts"`
}

// Contact is a contact-list entry.
type Contact struct {
	UIN                   uint32   `json:"uin"`
	Alias                 *string  `json:"alias"`
	DisplayName           string   `json:"display_name"`
	GroupID               int      `json:"group_id"`
	AwaitingAuthorization bool     `json:"awaiting_authorization"`
	Presence              Presence `json:"presence"`
}

// Roster is the contact list with presence.
type Roster struct {
	Groups      []Group    `json:"groups"`
	Contacts    []Contact  `json:"contacts"`
	Visible     []uint32   `json:"visible"`
	Invisible   []uint32   `json:"invisible"`
	Ignored     []uint32   `json:"ignored"`
	PrivacyMode string     `json:"privacy_mode"`
	OwnAvatar   *AvatarRef `json:"own_avatar"`
}

// Event types returned by Poll.
const (
	EventConnected              = "connected"
	EventRosterLoaded           = "roster_loaded"
	EventRosterChanged          = "roster_changed"
	EventPresenceChanged        = "presence_changed"
	EventMessage                = "message"
	EventMessageAcked           = "message_acked"
	EventCustom                 = "custom"
	EventStatusRequested        = "status_requested"
	EventTyping                 = "typing"
	EventAuthorizationRequested = "authorization_requested"
	EventAuthorizationReplied   = "authorization_replied"
	EventAddedBy                = "added_by"
	EventWarned                 = "warned"
	EventRateLimited            = "rate_limited"
	EventDisconnected           = "disconnected"
	EventReconnecting           = "reconnecting"
	EventEventsDropped          = "events_dropped"
)

// Event is one item from Poll. Fields that do not apply to Type are zero;
// Raw holds the whole JSON object for fields this struct does not cover.
type Event struct {
	Type string `json:"type"`

	// connected, presence_changed, typing, authorization_*, added_by
	UIN    uint32 `json:"uin"`
	Status Status `json:"status"`

	// message
	Sender  uint32 `json:"sender"`
	Text    string `json:"text"`
	Kind    string `json:"kind"`    // "text", "auto_reply" or "url"
	SentAt  *int64 `json:"sent_at"` // Unix time; nil for a message that just arrived
	Offline bool   `json:"offline"`

	// message, message_acked, custom: the message's OSCAR cookie as 16 hex digits,
	// the value SendMessageWithID returned to its sender. Empty for messages
	// from the ICQ offline store, which keeps no cookie.
	ID string `json:"id"`

	// message_acked
	To uint32 `json:"to"`

	// custom (Sender and ID as for message): the 16-byte capability as 32
	// hex digits, and the data as sent
	Capability string `json:"capability"`
	Payload    []byte `json:"payload"`

	// status_requested (UIN is who asked): "away_message" or "x_status"
	What string `json:"what"`

	// typing
	State TypingState `json:"state"`

	// authorization_requested, authorization_replied, disconnected
	Reason  string `json:"reason"`
	Granted bool   `json:"granted"`
	Message string `json:"message"`

	// roster_loaded, roster_changed
	Roster *Roster `json:"roster"`

	// presence_changed
	Presence *Presence `json:"presence"`

	// warned
	Level int `json:"level"`

	// reconnecting
	Attempt int   `json:"attempt"`
	DelayMs int64 `json:"delay_ms"`

	// events_dropped
	Count uint64 `json:"count"`

	Raw json.RawMessage `json:"-"`
}

// UnmarshalJSON keeps the raw object next to the decoded fields.
func (e *Event) UnmarshalJSON(b []byte) error {
	type plain Event
	if err := json.Unmarshal(b, (*plain)(e)); err != nil {
		return err
	}
	e.Raw = append(e.Raw[:0], b...)
	return nil
}
