package input

import (
	"context"
	"fmt"
	"strings"
	"sync"
	"sync/atomic"
	"testing"
	"time"
)

const id = "0b47265d-f5a1-4ab4-bc11-7ef758fa7284"

type fake struct {
	window        Window
	calls, active atomic.Int32
}

func (f *fake) Foreground() Window { return f.window }
func (f *fake) Write(_ context.Context, _ string, to *Window) Result {
	if f.active.Add(1) != 1 {
		panic("overlapping writes")
	}
	defer f.active.Add(-1)
	f.calls.Add(1)
	time.Sleep(time.Millisecond)
	if to != nil {
		return Result{Action: "paste_dispatched"}
	}
	return Result{Action: "clipboard_written"}
}

func TestValidation(t *testing.T) {
	for _, text := range []string{"", " \t\r\n", "x\x00y", "a\x1b", "a\x7f", "a\u0085", "a\xff", strings.Repeat("🙂", 4097)} {
		if (Request{id, text, ""}).valid(false) {
			t.Fatal("invalid text accepted")
		}
	}
	for _, r := range []Request{{"bad", "ok", "w"}, {id, "ok", ""}, {id, "ok", strings.Repeat("w", 65)}} {
		if r.valid(true) {
			t.Fatal("invalid request accepted")
		}
	}
	if (Request{id, "ok", "w"}).valid(false) {
		t.Fatal("clipboard accepted target")
	}
	if !(Request{id, strings.Repeat("🙂", 4096), ""}).valid(false) {
		t.Fatal("byte limit")
	}
}

func TestTargetAndPolicy(t *testing.T) {
	ctx := t.Context()
	for _, app := range []string{"WindowsTerminal.exe", "cmd.exe", "Code.exe", "chrome.exe", "other.exe", ""} {
		for _, sep := range []string{"\n", "\r", "\u2028", "\u2029"} {
			f := &fake{window: Window{42, 2, app}}
			s := New(f)
			target, _ := s.Target(ctx)
			r := Request{id, "a" + sep + "b", target.ID}
			if s.Send(ctx, r, true).Error != "multiline" || f.calls.Load() != 0 {
				t.Fatal("unsafe paste", app)
			}
			r.Target = ""
			r.ID = "5fb113b1-16be-46db-a51e-d391f06a8343"
			if s.Send(ctx, r, false).Action != "clipboard_written" {
				t.Fatal("clipboard blocked")
			}
		}
	}
	f := &fake{window: Window{1, 2, "Notepad.EXE"}}
	s := New(f)
	target, _ := s.Target(ctx)
	if !target.Multiline {
		t.Fatal("editor")
	}
	f.window.Handle++
	r := Request{id, "\u65e5\u672c\u8a9e\n🙂", target.ID}
	if s.Send(ctx, r, true).Error != "target_changed" || f.calls.Load() != 0 {
		t.Fatal("changed window")
	}
	f.window.Handle--
	back, _ := s.Target(ctx)
	if back.ID == target.ID {
		t.Fatal("observed transition reused ID")
	}
	f.window = Window{}
	empty, _ := s.Target(ctx)
	if empty.ID != "" {
		t.Fatal("missing target")
	}
}

func TestConcurrentReplayAndExclusion(t *testing.T) {
	f := &fake{}
	s := New(f)
	var wg sync.WaitGroup
	for i := range 64 {
		wg.Go(func() {
			key := fmt.Sprintf("00000000-0000-4000-8000-%012d", i%8)
			if s.Send(t.Context(), Request{key, "hello", ""}, false).Action != "clipboard_written" {
				t.Error("write failed")
			}
		})
	}
	wg.Wait()
	if f.calls.Load() != 8 {
		t.Fatal(f.calls.Load())
	}
	key := "00000000-0000-4000-8000-000000000000"
	if s.Send(t.Context(), Request{key, "different", ""}, false).Error != "id_conflict" {
		t.Fatal("missing conflict")
	}
	s.seen[key] = entry{until: time.Now()}
	if s.Send(t.Context(), Request{key, "different", ""}, false).Error != "" {
		t.Fatal("expired key")
	}
	ctx, cancel := context.WithCancel(t.Context())
	cancel()
	if s.Send(ctx, Request{id, "a", ""}, false).Error != "timeout" || f.calls.Load() != 9 {
		t.Fatal("cancelled write")
	}
}
