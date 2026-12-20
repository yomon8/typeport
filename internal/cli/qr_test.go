package cli

import (
	"bytes"
	"net/url"
	"strings"
	"testing"

	"rsc.io/qr"
)

func TestQRPhoneURLs(t *testing.T) {
	for _, host := range []string{"192.168.1.20:3847", "desktop.example.ts.net", "pc.example:8443"} {
		var out bytes.Buffer
		origin := &url.URL{Scheme: "https", Host: host, Path: "/ignored", RawQuery: "code=123456", Fragment: "ignored", User: url.User("ignored")}
		showQR(&out, origin)
		expected, err := qr.Encode("https://"+host+"/", qr.M)
		if err != nil {
			t.Fatal(err)
		}
		// Recover the two modules from each cell and verify the quiet zone too.
		rows := strings.Split(strings.TrimSuffix(out.String(), "\n"), "\n")
		if len(rows) != (expected.Size+9)/2 {
			t.Fatal("wrong row count")
		}
		for y, row := range rows {
			cells := []rune(row)
			if len(cells) != expected.Size+8 {
				t.Fatal("wrong column count")
			}
			for x, cell := range cells {
				top := cell == ' ' || cell == '▄'
				bottom := cell == ' ' || cell == '▀'
				if !strings.ContainsRune(" ▄▀█", cell) || top != expected.Black(x-4, 2*y-4) || bottom != expected.Black(x-4, 2*y-3) {
					t.Fatalf("unexpected module at %d,%d", x, y)
				}
			}
		}
	}
}

func TestQRSkipsLocalAndWildcard(t *testing.T) {
	for _, raw := range []string{"http://127.0.0.1:3847", "https://127.0.0.1:3847", "https://localhost", "https://0.0.0.0:3847", "https://[::1]"} {
		u, err := url.Parse(raw)
		if err != nil {
			t.Fatal(err)
		}
		var out bytes.Buffer
		showQR(&out, u)
		if out.Len() != 0 {
			t.Fatal("unexpected QR for", raw)
		}
	}
}
