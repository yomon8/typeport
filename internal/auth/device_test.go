package auth

import (
	"os"
	"path/filepath"
	"strings"
	"testing"
	"time"
)

func TestPairRotateAndRevoke(t *testing.T) {
	path := filepath.Join(t.TempDir(), "devices", "windows.device")
	const origin = "https://pc.example"
	open := func(pair bool) (*Device, string) {
		t.Helper()
		d, code, err := Open(path, pair)
		if err != nil {
			t.Fatal(err)
		}
		return d, code
	}
	d, code := open(false)
	if len(code) != 6 || strings.Trim(code, "0123456789") != "" || d.Check(origin, "") {
		t.Fatal("first use")
	}
	token, err := d.Pair(origin, code)
	if err != nil || len(token) != 64 || !d.Check(origin, token) {
		t.Fatal("pairing")
	}
	if got, _ := d.Pair(origin, code); got != "" {
		t.Fatal("code replay")
	}
	content, err := os.ReadFile(path)
	if err != nil || len(content) != 32 || strings.Contains(string(content), token) {
		t.Fatal("digest storage")
	}
	restored, c := open(false)
	if c != "" || !restored.Check(origin, token) {
		t.Fatal("restart")
	}
	if restored.Check("https://other.example", token) {
		t.Fatal("wrong origin")
	}
	next, code := open(true)
	fresh, err := next.Pair(origin, code)
	if err != nil || !d.Check(origin, fresh) || d.Check(origin, token) {
		t.Fatal("rotation")
	}
	if Revoke(path) != nil || d.Check(origin, fresh) || Revoke(path) != nil {
		t.Fatal("revocation")
	}
}

func TestPairLimitAndExpiry(t *testing.T) {
	for _, expire := range []bool{true, false} {
		d, c, err := Open(filepath.Join(t.TempDir(), "device"), false)
		if err != nil {
			t.Fatal(err)
		}
		if expire {
			d.expires = time.Now()
		} else {
			for range 5 {
				if token, _ := d.Pair("https://a.example", "wrong"); token != "" {
					t.Fatal("wrong code")
				}
			}
		}
		if token, _ := d.Pair("https://b.example", c); token != "" {
			t.Fatal("accepted expired or locked code")
		}
	}
}

func TestPairRequiresAllSixDigits(t *testing.T) {
	d, _, err := Open(filepath.Join(t.TempDir(), "device"), false)
	if err != nil {
		t.Fatal(err)
	}
	d.code = "001234"
	const origin = "https://pc.example"
	for _, invalid := range []string{"1234", "00123", "00001234", "00123a"} {
		if token, err := d.Pair(origin, invalid); err != nil || token != "" {
			t.Fatal("incorrect pairing code accepted")
		}
	}
	if token, err := d.Pair(origin, "001234"); err != nil || !d.Check(origin, token) {
		t.Fatal("leading zeros were lost")
	}
}
