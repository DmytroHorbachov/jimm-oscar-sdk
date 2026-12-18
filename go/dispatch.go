package jimmoscar

import (
	"context"
	"sync"
	"time"
)

// How events reach Go. One goroutine per process (the dispatcher) blocks in
// jimm_wait until some client has events, then reads only those clients
// with a non-blocking jimm_poll and hands the events to their queues. So an
// idle process sleeps in one native call no matter how many clients it has:
// no thread per client, no periodic wake-ups.

const (
	// waitSlice is how long one jimm_wait may block. Only the dispatcher
	// wakes this often, and only while clients exist.
	waitSlice = 60 * time.Second
	// queueLimit caps events buffered on the Go side per client. Above it
	// the dispatcher leaves events in the native queue, which keeps at most
	// 10 000 and reports drops with an events_dropped event.
	queueLimit = 1000
	// pollBatch is the most events taken from the native queue at once.
	pollBatch = 200
)

// queue holds one client's events between the dispatcher and Poll/Events.
type queue struct {
	handle uint64

	// pull serialises reads of the native queue so batches keep their order.
	pull sync.Mutex

	mu     sync.Mutex
	events []Event
	err    error // set once: the client stopped (ErrClosed kind) or failed
	signal chan struct{}
}

func newQueue(handle uint64) *queue {
	return &queue{handle: handle, signal: make(chan struct{}, 1)}
}

func (q *queue) notify() {
	select {
	case q.signal <- struct{}{}:
	default:
	}
}

func (q *queue) push(events []Event) {
	q.mu.Lock()
	q.events = append(q.events, events...)
	q.mu.Unlock()
	q.notify()
}

func (q *queue) finish(err error) {
	q.mu.Lock()
	if q.err == nil {
		q.err = err
	}
	q.mu.Unlock()
	q.notify()
}

func (q *queue) full() bool {
	q.mu.Lock()
	defer q.mu.Unlock()
	return len(q.events) >= queueLimit
}

// take returns up to max buffered events, or the final error once the
// buffer is empty. ok is false when there is nothing to return yet.
func (q *queue) take(max int) (events []Event, err error, ok bool) {
	q.mu.Lock()
	defer q.mu.Unlock()
	if len(q.events) > 0 {
		n := min(max, len(q.events))
		events = append([]Event(nil), q.events[:n]...)
		q.events = q.events[n:]
		if len(q.events) == 0 {
			q.events = nil // let the backing array go
		}
		return events, nil, true
	}
	if q.err != nil {
		return nil, q.err, true
	}
	return nil, nil, false
}

// drain moves what the native queue holds into q without waiting. It
// returns after one batch when the Go buffer is full, so a client nobody
// reads cannot grow without bound.
func (q *queue) drain() {
	q.pull.Lock()
	defer q.pull.Unlock()
	for !q.full() {
		var events []Event
		if err := nativePoll(q.handle, 0, pollBatch, &events); err != nil {
			q.finish(err)
			dispatcher.remove(q.handle)
			return
		}
		if len(events) == 0 {
			return
		}
		q.push(events)
		if len(events) < pollBatch {
			return
		}
	}
}

// next waits for events of q until ctx is done. A nil slice with a nil
// error means ctx ended first.
func (q *queue) next(ctx context.Context, max int) ([]Event, error) {
	for {
		if events, err, ok := q.take(max); ok {
			return events, err
		}
		// Events may wait in the native queue while the Go buffer was full;
		// fetch them now that it is empty.
		q.drain()
		if events, err, ok := q.take(max); ok {
			return events, err
		}
		select {
		case <-q.signal:
		case <-ctx.Done():
			return nil, nil
		}
	}
}

var dispatcher = &dispatch{queues: map[uint64]*queue{}}

type dispatch struct {
	mu      sync.Mutex
	queues  map[uint64]*queue
	running bool
}

func (d *dispatch) add(q *queue) {
	d.mu.Lock()
	defer d.mu.Unlock()
	d.queues[q.handle] = q
	if !d.running {
		d.running = true
		go d.run()
	}
}

func (d *dispatch) remove(handle uint64) {
	d.mu.Lock()
	delete(d.queues, handle)
	d.mu.Unlock()
}

func (d *dispatch) get(handle uint64) *queue {
	d.mu.Lock()
	defer d.mu.Unlock()
	return d.queues[handle]
}

// run is the dispatcher goroutine. It stops when no client is left; add
// starts a new one.
func (d *dispatch) run() {
	for {
		d.mu.Lock()
		if len(d.queues) == 0 {
			d.running = false
			d.mu.Unlock()
			return
		}
		d.mu.Unlock()

		var handles []uint64
		if err := nativeWait(uint32(waitSlice/time.Millisecond), &handles); err != nil {
			time.Sleep(100 * time.Millisecond) // e.g. used after fork(); do not spin
			continue
		}
		for _, h := range handles {
			if q := d.get(h); q != nil {
				q.drain()
			}
		}
	}
}
