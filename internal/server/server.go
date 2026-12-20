package server

import (
	"context"
	"encoding/json/v2"
	"errors"
	"io"
	"io/fs"
	"mime"
	"net/http"
	"net/url"
	"strings"
	"time"

	"github.com/yomon8/typeport/internal/auth"
	"github.com/yomon8/typeport/internal/input"
	"github.com/yomon8/typeport/internal/web"
)

const maxBody = 128 << 10

type Server struct {
	origin           *url.URL
	device           *auth.Device
	service          *input.Service
	mode, pc, cookie string
	assets           http.Handler
}

func New(origin *url.URL, d *auth.Device, service *input.Service, mode, pc string) *Server {
	assets, err := fs.Sub(web.Dist, "dist")
	if err != nil {
		panic(err)
	}
	cookie := "typeport_" + mode
	if origin.Scheme == "https" {
		cookie = "__Host-" + cookie
	}
	return &Server{origin, d, service, mode, pc, cookie, http.FileServerFS(assets)}
}

func reply(w http.ResponseWriter, status int, v any) {
	b, err := json.Marshal(v)
	if err != nil {
		status = 500
		b = []byte(`{"error":"internal"}`)
	}
	w.Header().Set("Content-Type", "application/json")
	w.WriteHeader(status)
	w.Write(b)
}

func fail(w http.ResponseWriter, status int, code string) {
	reply(w, status, input.Result{Error: code})
}

func (s *Server) ServeHTTP(w http.ResponseWriter, r *http.Request) {
	h := w.Header()
	h.Set("Cache-Control", "no-store")
	h.Set("X-Content-Type-Options", "nosniff")
	h.Set("Referrer-Policy", "no-referrer")
	h.Set("Cross-Origin-Resource-Policy", "same-origin")
	h.Set("Content-Security-Policy", "default-src 'self'; base-uri 'none'; frame-ancestors 'none'; object-src 'none'; form-action 'none'")
	origins := r.Header.Values("Origin")
	if r.Host != s.origin.Host || len(origins) > 1 || (len(origins) == 1 && origins[0] != s.origin.String()) {
		fail(w, 403, "origin")
		return
	}
	var write bool
	switch r.URL.Path {
	case "/api/pair", "/api/input", "/api/clipboard":
		write = true
	case "/api/status", "/api/target":
	default:
		if !strings.HasPrefix(r.URL.Path, "/api/") && (r.Method == "GET" || r.Method == "HEAD") {
			s.assets.ServeHTTP(w, r)
		} else {
			fail(w, 404, "not_found")
		}
		return
	}
	if (write && r.Method != "POST") || (!write && r.Method != "GET") {
		fail(w, 405, "method")
		return
	}
	if write {
		if len(origins) != 1 || r.Header.Get("X-Typeport") != "1" {
			fail(w, 403, "origin")
			return
		}
		kind, _, err := mime.ParseMediaType(r.Header.Get("Content-Type"))
		if err != nil || kind != "application/json" {
			fail(w, 415, "content_type")
			return
		}
	}
	if r.URL.Path == "/api/pair" {
		var req struct {
			Code string `json:"code"`
		}
		if !decode(w, r, &req) {
			return
		}
		token, err := s.device.Pair(s.origin.String(), req.Code)
		if err != nil {
			fail(w, 500, "storage")
			return
		}
		if token == "" {
			fail(w, 403, "pair_failed")
			return
		}
		http.SetCookie(w, &http.Cookie{Name: s.cookie, Value: token, Path: "/", MaxAge: 365 * 86400, Secure: s.origin.Scheme == "https", HttpOnly: true, SameSite: http.SameSiteStrictMode})
		reply(w, 200, input.Result{Action: "paired"})
		return
	}
	c, err := r.Cookie(s.cookie)
	if err != nil || !s.device.Check(s.origin.String(), c.Value) {
		fail(w, 401, "unauthorized")
		return
	}
	ctx, cancel := context.WithTimeout(r.Context(), 3*time.Second)
	defer cancel()
	switch r.URL.Path {
	case "/api/status":
		reply(w, 200, map[string]string{"pc": s.pc, "mode": s.mode})
	case "/api/target":
		t, ok := s.service.Target(ctx)
		if !ok {
			fail(w, 503, "timeout")
			return
		}
		reply(w, 200, t)
	default:
		var req input.Request
		if !decode(w, r, &req) {
			return
		}
		// Recheck after a potentially slow upload or device rotation.
		if !s.device.Check(s.origin.String(), c.Value) {
			fail(w, 401, "unauthorized")
			return
		}
		result := s.service.Send(ctx, req, r.URL.Path == "/api/input")
		status := 503
		switch result.Error {
		case "":
			status = 200
		case "invalid_input":
			status = 400
		case "target_changed", "id_conflict":
			status = 409
		case "multiline":
			status = 422
		case "busy":
			status = 429
		}
		reply(w, status, result)
	}
}

func decode(w http.ResponseWriter, r *http.Request, v any) bool {
	b, err := io.ReadAll(http.MaxBytesReader(w, r.Body, maxBody))
	var large *http.MaxBytesError
	if errors.As(err, &large) {
		fail(w, 413, "too_large")
		return false
	}
	if err != nil || json.Unmarshal(b, v, json.RejectUnknownMembers(true)) != nil {
		fail(w, 400, "invalid_json")
		return false
	}
	return true
}
