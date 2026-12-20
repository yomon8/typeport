package server

import (
	"context"
	"encoding/json/v2"
	"fmt"
	"net/http"
	"net/http/httptest"
	"net/url"
	"path/filepath"
	"strings"
	"testing"

	"github.com/yomon8/typeport/internal/auth"
	"github.com/yomon8/typeport/internal/input"
)

const origin = "https://phone.example"
const requestID = "00000000-2222-4444-8888-000000000000"

type sink struct {
	calls int
	text  string
}

func (*sink) Foreground() input.Window { return input.Window{Handle: 1, PID: 2, App: "Notepad.exe"} }
func (s *sink) Write(_ context.Context, text string, to *input.Window) input.Result {
	s.calls++
	s.text = text
	if to == nil {
		return input.Result{Action: "clipboard_written"}
	}
	return input.Result{Action: "paste_dispatched"}
}

type browser struct {
	*testing.T
	server *Server
	sink   *sink
	cookie *http.Cookie
	code   string
}

func setup(t *testing.T) *browser {
	u, _ := url.Parse(origin)
	device, code, err := auth.Open(filepath.Join(t.TempDir(), "device"), false)
	if err != nil {
		t.Fatal(err)
	}
	a := &sink{}
	return &browser{t, New(u, device, input.New(a), "windows", "PC"), a, nil, code}
}

func (b *browser) call(status int, path, body string, change ...func(*http.Request)) *http.Response {
	b.Helper()
	method := "GET"
	if body != "" {
		method = "POST"
	}
	req := httptest.NewRequest(method, origin+path, strings.NewReader(body))
	if b.cookie != nil {
		req.AddCookie(b.cookie)
	}
	req.Header.Set("Origin", origin)
	req.Header.Set("Content-Type", "application/json")
	req.Header.Set("X-Typeport", "1")
	for _, fn := range change {
		fn(req)
	}
	w := httptest.NewRecorder()
	b.server.ServeHTTP(w, req)
	if w.Code != status || w.Header().Get("Access-Control-Allow-Origin") != "" || w.Header().Get("Cache-Control") != "no-store" {
		b.Fatalf("%s: got status %d want %d", path, w.Code, status)
	}
	if status >= 400 && !strings.Contains(w.Body.String(), `"error":`) {
		b.Fatal("non-JSON error")
	}
	return w.Result()
}

func (b *browser) pair() {
	b.Helper()
	body := fmt.Sprintf(`{"code":%q}`, b.code)
	res := b.call(200, "/api/pair", body)
	b.cookie = res.Cookies()[0]
	c := b.cookie
	if !c.Secure || !c.HttpOnly || c.SameSite != http.SameSiteStrictMode || !strings.HasPrefix(c.Name, "__Host-") || c.Path != "/" || c.Domain != "" {
		b.Fatal("unsafe cookie")
	}
	b.call(403, "/api/pair", body)
}

func TestAccess(t *testing.T) {
	b := setup(t)
	b.call(200, "/", "")
	b.call(404, "/api/unknown", "")
	b.call(401, "/api/status", "")
	b.call(401, "/api/target", "")
	b.call(401, "/api/input", "{}")
	b.call(401, "/api/clipboard", "{}")
	b.call(403, "/api/pair", "{}", func(r *http.Request) { r.Header.Del("Origin") })
	b.call(403, "/", "", func(r *http.Request) { r.Host = "attacker.test"; r.Header.Set("X-Forwarded-Host", "phone.example") })
	b.pair()
	b.call(200, "/api/status", "", func(r *http.Request) { r.Header.Del("Origin") })
	b.call(405, "/api/input", "")
	b.call(415, "/api/input", "{}", func(r *http.Request) { r.Header.Set("Content-Type", "text/plain") })
	for _, fn := range []func(*http.Request){
		func(r *http.Request) { r.Host = "phone.example:444" },
		func(r *http.Request) { r.Header.Del("Origin") },
		func(r *http.Request) { r.Header.Set("Origin", "null") },
		func(r *http.Request) { r.Header.Set("Origin", "http://phone.example") },
		func(r *http.Request) { r.Header.Add("Origin", "https://evil.test") },
		func(r *http.Request) { r.Header.Del("X-Typeport") },
	} {
		b.call(403, "/api/clipboard", "{}", fn)
	}
	b.cookie.Value += "x"
	b.call(401, "/api/input", "{}")
	if b.sink.calls != 0 {
		t.Fatal("unauthorized side effect")
	}
}

func TestInput(t *testing.T) {
	b := setup(t)
	b.pair()
	var target input.Target
	if err := json.UnmarshalRead(b.call(200, "/api/target", "").Body, &target); err != nil || target.ID == "" {
		t.Fatal("target")
	}
	req := input.Request{ID: requestID, Text: "\u65e5\u672c\u8a9e🙂\n# Test\n\tprint('ok')", Target: target.ID}
	body, _ := json.Marshal(req)
	for range 2 {
		b.call(200, "/api/input", string(body))
	}
	if b.sink.calls != 1 || b.sink.text != req.Text {
		t.Fatal("Unicode or replay")
	}
	b.call(409, "/api/input", strings.Replace(string(body), "Test", "changed", 1))
	req.ID = "00000000-2222-4444-8888-000000000001"
	req.Target = "stale"
	body, _ = json.Marshal(req)
	b.call(409, "/api/input", string(body))
	req.Target = ""
	req.ID = "00000000-2222-4444-8888-000000000002"
	body, _ = json.Marshal(req)
	b.call(200, "/api/clipboard", string(body))
	if b.sink.calls != 2 {
		t.Fatal("clipboard")
	}
}

func TestMalformed(t *testing.T) {
	b := setup(t)
	b.pair()
	b.call(413, "/api/input", strings.Repeat("x", maxBody+1))
	for _, fields := range []string{`"text":"a","key":"enter"`, `"text":"a","text":"b"`, `"text":"\ud800"`, `"text":"a\u0000"`, `"text":"a"}{}`, `"text":"` + "\xff" + `"`} {
		b.call(400, "/api/clipboard", fmt.Sprintf(`{"request_id":%q,%s}`, requestID, fields))
	}
	if b.sink.calls != 0 {
		t.Fatal("invalid input")
	}
}
