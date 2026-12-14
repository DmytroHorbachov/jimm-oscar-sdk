package jimmoscar

import "errors"

// ErrorKind is the category of an error. Compare with the Kind* constants or
// use errors.Is with the Err* sentinels.
type ErrorKind string

// Error kinds reported by the native library. See docs/en/GO.md.
const (
	KindNetwork         ErrorKind = "network"
	KindLoginRefused    ErrorKind = "login_refused"
	KindRejected        ErrorKind = "rejected"
	KindNotFound        ErrorKind = "not_found"
	KindAlreadyExists   ErrorKind = "already_exists"
	KindInvalidArgument ErrorKind = "invalid_argument"
	KindTimeout         ErrorKind = "timeout"
	KindNotConnected    ErrorKind = "not_connected"
	KindClosed          ErrorKind = "closed"
	KindInternal        ErrorKind = "internal"
)

// Error is every error this package returns.
type Error struct {
	Kind    ErrorKind `json:"kind"`
	Message string    `json:"message"`
}

func (e *Error) Error() string { return "jimmoscar: " + e.Message }

// Is makes errors.Is(err, ErrNotFound) match any *Error of that kind.
func (e *Error) Is(target error) bool {
	var t *Error
	if errors.As(target, &t) {
		return t.Message == "" && t.Kind == e.Kind
	}
	return false
}

// Sentinels for errors.Is.
var (
	ErrNetwork         = &Error{Kind: KindNetwork}
	ErrLoginRefused    = &Error{Kind: KindLoginRefused}
	ErrRejected        = &Error{Kind: KindRejected}
	ErrNotFound        = &Error{Kind: KindNotFound}
	ErrAlreadyExists   = &Error{Kind: KindAlreadyExists}
	ErrInvalidArgument = &Error{Kind: KindInvalidArgument}
	ErrTimeout         = &Error{Kind: KindTimeout}
	ErrNotConnected    = &Error{Kind: KindNotConnected}
	ErrClosed          = &Error{Kind: KindClosed}
	ErrInternal        = &Error{Kind: KindInternal}
)

// Retryable reports whether the same call may succeed later: network
// failures, timeouts and calls made while reconnecting.
func Retryable(err error) bool {
	return errors.Is(err, ErrNetwork) || errors.Is(err, ErrTimeout) || errors.Is(err, ErrNotConnected)
}
