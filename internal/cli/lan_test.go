package cli

import (
	"bytes"
	"context"
	"crypto/tls"
	"crypto/x509"
	"io"
	"net"
	"net/http"
	"net/http/httptest"
	"net/netip"
	"os"
	"path/filepath"
	"runtime"
	"strings"
	"testing"
	"time"
)

func TestLANSelection(t *testing.T) {
	for _, test := range []struct {
		host string
		lan  bool
		want string
	}{
		{"", true, "0.0.0.0:3847"},
		{"0.0.0.0", false, "0.0.0.0:3847"},
		{"192.168.1.20", true, "192.168.1.20:3847"},
	} {
		bind, origin, err := address(test.host, 3847, "", test.lan)
		if err != nil || bind.String() != test.want || origin != nil {
			t.Fatal("incorrect LAN listener", bind, origin, err)
		}
	}
	for _, host := range []string{"127.0.0.1", "203.0.113.2", "100.64.0.2", "::"} {
		if _, _, err := address(host, 3847, "", true); err == nil {
			t.Fatal("invalid LAN host", host)
		}
	}
	if b, u, err := address("", 3847, "", false); err != nil || b.String() != "127.0.0.1:3847" || u.String() != "http://127.0.0.1:3847" {
		t.Fatal("default changed")
	}
	if _, _, err := address("", 3847, "https://desktop.example", true); err == nil {
		t.Fatal("mixed proxy and LAN")
	}
	if lanOrigin("192.168.1.23:3847", 3847).String() != "https://192.168.1.23:3847" || lanOrigin("192.168.1.23:443", 443).String() != "https://192.168.1.23" {
		t.Fatal("origin")
	}
}

func TestLANBoundary(t *testing.T) {
	l := &lanListener{endpoints: make(map[netip.Addr]lanEndpoint)}
	var out bytes.Buffer
	for _, network := range []string{"172.16.2.3/23", "192.168.1.20/24", "127.0.0.1/8"} {
		p := netip.MustParsePrefix(network)
		host := p.Addr().String()
		cert, err := lanCertificate(t.TempDir(), "mock", p.Addr())
		if err != nil {
			t.Fatal(err)
		}
		u := lanOrigin(host+":3847", 3847)
		l.add(&out, p, cert, u, http.HandlerFunc(func(w http.ResponseWriter, _ *http.Request) { io.WriteString(w, host) }))
		// The connection's local address selects the handler, even with a forged Host.
		req := httptest.NewRequest("GET", "https://attacker.example/", nil)
		req = req.WithContext(context.WithValue(req.Context(), http.LocalAddrContextKey, &net.TCPAddr{IP: net.ParseIP(host), Port: 3847}))
		w := httptest.NewRecorder()
		l.ServeHTTP(w, req)
		if w.Body.String() != host {
			t.Fatal("destination mismatch")
		}
	}
	if !ascii(out.String()) || !strings.Contains(out.String(), "LAN: https://172.16.2.3:3847/") || !strings.Contains(out.String(), "LAN: https://192.168.1.20:3847/") || strings.Contains(out.String(), "https://0.0.0.0") {
		t.Fatal("unusable URL output")
	}
	for _, test := range []struct {
		local, peer string
		want        bool
	}{
		{"172.16.2.3", "172.16.3.17", true},
		{"192.168.1.20", "192.168.1.9", true},
		{"127.0.0.1", "127.0.0.1", true},
		{"172.16.2.3", "192.168.1.9", false},
		{"172.16.2.3", "172.16.4.1", false},
		{"172.16.2.3", "8.8.8.8", false},
		{"192.168.1.21", "192.168.1.9", false},
		{"127.0.0.1", "192.168.1.9", false},
		{"203.0.113.2", "203.0.113.3", false},
	} {
		if l.allows(netip.MustParseAddr(test.local), netip.MustParseAddr(test.peer)) != test.want {
			t.Fatal(test)
		}
	}
}

func TestLANTLS(t *testing.T) {
	socket, err := net.Listen("tcp4", "127.0.0.1:0")
	if err != nil {
		t.Fatal(err)
	}
	defer socket.Close()
	prefix := netip.MustParsePrefix("127.0.0.1/8")
	cert, err := lanCertificate(t.TempDir(), "mock", prefix.Addr())
	if err != nil {
		t.Fatal(err)
	}
	l := &lanListener{Listener: socket, endpoints: make(map[netip.Addr]lanEndpoint)}
	u := lanOrigin(socket.Addr().String(), socket.Addr().(*net.TCPAddr).Port)
	l.add(io.Discard, prefix, cert, u, http.HandlerFunc(func(w http.ResponseWriter, r *http.Request) {
		if r.TLS == nil || r.TLS.Version != tls.VersionTLS13 || r.Host != u.Host {
			t.Error("wrong TLS connection")
		}
		w.WriteHeader(204)
	}))
	srv := &http.Server{Handler: l}
	defer srv.Close()
	go srv.Serve(l)
	roots := x509.NewCertPool()
	leaf, err := x509.ParseCertificate(cert.Certificate[0])
	if err != nil {
		t.Fatal(err)
	}
	roots.AddCert(leaf)
	client := http.Client{Timeout: 3 * time.Second, Transport: &http.Transport{TLSClientConfig: &tls.Config{RootCAs: roots}}}
	res, err := client.Get(u.String())
	if err != nil {
		t.Fatal(err)
	}
	defer res.Body.Close()
	if res.StatusCode != 204 {
		t.Fatal(res.StatusCode)
	}
}

func TestLANIdentity(t *testing.T) {
	ip := netip.MustParseAddr("192.168.1.23")
	dir := t.TempDir()
	first, err := lanCertificate(dir, "mock", ip)
	if err != nil {
		t.Fatal(err)
	}
	leaf, err := x509.ParseCertificate(first.Certificate[0])
	if err != nil {
		t.Fatal(err)
	}
	roots := x509.NewCertPool()
	roots.AddCert(leaf)
	if _, err := leaf.Verify(x509.VerifyOptions{Roots: roots, DNSName: ip.String()}); err != nil {
		t.Fatal(err)
	}
	if leaf.IsCA || leaf.VerifyHostname("192.168.1.24") == nil {
		t.Fatal("identity scope")
	}
	again, err := lanCertificate(dir, "mock", ip)
	if err != nil || !bytes.Equal(first.Certificate[0], again.Certificate[0]) {
		t.Fatal("certificate changed on restart")
	}
	native, err := lanCertificate(dir, "windows", ip)
	if err != nil || bytes.Equal(first.Certificate[0], native.Certificate[0]) {
		t.Fatal("mock and native share a key")
	}
	path := filepath.Join(dir, "mock-192.168.1.23.pem")
	info, err := os.Stat(path)
	if err != nil || (runtime.GOOS != "windows" && info.Mode().Perm()&0077 != 0) {
		t.Fatal("private key permissions")
	}
	if err := os.WriteFile(path, []byte("invalid"), 0600); err != nil {
		t.Fatal(err)
	}
	if _, err := lanCertificate(dir, "mock", ip); err == nil {
		t.Fatal("silently replaced damaged key")
	}
}
