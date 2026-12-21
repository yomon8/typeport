package cli

import (
	"bytes"
	"io"
	"strings"
	"testing"
)

func TestOptions(t *testing.T) {
	for _, args := range [][]string{{"--help"}, {"--version"}} {
		var b bytes.Buffer
		if Main(args, &b, &b) != 0 || b.Len() == 0 {
			t.Fatal(args)
		}
	}
	for _, args := range [][]string{{"--host", "0.0.0.0", "--origin", "https://pc.example"}, {"--port", "65536"}, {"--mode", "arbitrary"}, {"--pair", "--revoke"}, {"stray"}} {
		if Main(args, io.Discard, io.Discard) == 0 {
			t.Fatal(args)
		}
	}
}

func TestAddress(t *testing.T) {
	for _, v := range []string{"http://pc", "https://pc:443/x", "https://pc?test", "https://user@pc", "https://pc#frag", "*"} {
		if _, _, err := address("127.0.0.1", 3847, v, false); err == nil {
			t.Fatal(v)
		}
	}
	for _, host := range []string{"localhost", "192.168.0.1", "::"} {
		if _, _, err := address(host, 3847, "", false); err == nil {
			t.Fatal(host)
		}
	}
	addr, u, err := address("127.0.0.1", 3847, "https://pc.example/", false)
	if err != nil || addr.String() != "127.0.0.1:3847" || u.String() != "https://pc.example" {
		t.Fatal("reverse proxy")
	}
}

func TestEnglishCLI(t *testing.T) {
	for _, tt := range []struct {
		args   []string
		want   string
		status int
	}{
		{[]string{"--help"}, "listen on all IPv4 interfaces (0.0.0.0)", 0},
		{[]string{"--unknown"}, "Invalid option or value.", 2},
		{[]string{"--update=false"}, "Invalid option or value.", 2},
		{[]string{"--help"}, "typeport --update", 0},
		{[]string{"--port", "\u2603"}, "Invalid option or value.", 2},
	} {
		var b bytes.Buffer
		if got := Main(tt.args, &b, &b); got != tt.status || !strings.Contains(b.String(), tt.want) || !ascii(b.String()) {
			t.Fatalf("unexpected output: %s", b.String())
		}
	}
}

func ascii(s string) bool {
	for _, r := range s {
		if r > 127 {
			return false
		}
	}
	return true
}

func TestStandaloneUpdate(t *testing.T) {
	for _, args := range [][]string{
		{"--update", "--revoke"}, {"--lan", "--update"}, {"--update", "--version"},
		{"--update", "some-file"}, {"--update", "--update"}, {"--update", "--pair"},
	} {
		var b bytes.Buffer
		if status := Main(args, &b, &b); status != 2 || !strings.Contains(b.String(), "--update alone") {
			t.Fatalf("%v: status %d, %q", args, status, b.String())
		}
	}
	var b bytes.Buffer
	status := Main([]string{"--update"}, &b, &b)
	if status == 0 || !ascii(b.String()) || !(strings.Contains(b.String(), "Windows amd64 build") || strings.Contains(b.String(), "stable Typeport release")) {
		t.Fatalf("development build: %d, %q", status, b.String())
	}
}
