package input

import (
	"context"
	"crypto/rand"
	"crypto/sha256"
	"strings"
	"time"
)

type Window struct {
	Handle uintptr
	PID    uint32
	App    string
}

type Target struct {
	ID        string `json:"target_id"`
	App       string `json:"app"`
	Multiline bool   `json:"multiline"`
}

type Result struct {
	Action string `json:"action,omitzero"`
	Error  string `json:"error,omitzero"`
}

type Adapter interface {
	Foreground() Window
	Write(ctx context.Context, text string, pasteTo *Window) Result
}

type entry struct {
	digest [32]byte
	result Result
	until  time.Time
}

type Service struct {
	adapter Adapter
	gate    chan struct{}
	last    Window
	id      string
	seen    map[string]entry
}

func New(a Adapter) *Service {
	return &Service{adapter: a, gate: make(chan struct{}, 1), seen: make(map[string]entry)}
}

func (s *Service) acquire(ctx context.Context) bool {
	select {
	case <-ctx.Done():
		return false
	case s.gate <- struct{}{}:
		if ctx.Err() != nil {
			s.release()
			return false
		}
		return true
	}
}

func (s *Service) release() { <-s.gate }

func (s *Service) snapshot() Target {
	w := s.adapter.Foreground()
	if w != s.last {
		s.id = rand.Text()
		s.last = w
	}
	if w.Handle == 0 || w.PID == 0 {
		return Target{}
	}
	return Target{s.id, w.App, allowsLines(w.App)}
}

func (s *Service) Target(ctx context.Context) (Target, bool) {
	if !s.acquire(ctx) {
		return Target{}, false
	}
	defer s.release()
	return s.snapshot(), true
}

func (s *Service) Send(ctx context.Context, r Request, paste bool) Result {
	if !r.valid(paste) {
		return Result{Error: "invalid_input"}
	}
	if !s.acquire(ctx) {
		return Result{Error: "timeout"}
	}
	defer s.release()
	now := time.Now()
	for id, e := range s.seen {
		if !now.Before(e.until) {
			delete(s.seen, id)
		}
	}
	// A nonempty target is required exclusively for paste. NUL is forbidden in text.
	digest := sha256.Sum256([]byte(r.Text + "\x00" + r.Target))
	if old, ok := s.seen[r.ID]; ok {
		if old.digest != digest {
			return Result{Error: "id_conflict"}
		}
		return old.result
	}
	if len(s.seen) >= 2048 {
		return Result{Error: "busy"}
	}
	result := s.write(ctx, r, paste)
	s.seen[r.ID] = entry{digest, result, time.Now().Add(5 * time.Minute)}
	return result
}

func (s *Service) write(ctx context.Context, r Request, paste bool) Result {
	var to *Window
	if paste {
		target := s.snapshot()
		if target.ID != r.Target {
			return Result{Error: "target_changed"}
		}
		if !target.Multiline && strings.ContainsAny(r.Text, "\r\n\u2028\u2029") {
			return Result{Error: "multiline"}
		}
		w := s.last
		to = &w
	}
	if ctx.Err() != nil {
		return Result{Error: "timeout"}
	}
	result := s.adapter.Write(ctx, r.Text, to)
	if result.Error == "target_changed" {
		s.last = Window{}
	}
	return result
}
