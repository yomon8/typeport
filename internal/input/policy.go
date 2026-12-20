package input

import (
	"regexp"
	"strings"
	"unicode"
	"unicode/utf8"
)

const MaxText = 16 << 10

var uuid = regexp.MustCompile("^[0-9a-f]{8}-[0-9a-f]{4}-4[0-9a-f]{3}-[89ab][0-9a-f]{3}-[0-9a-f]{12}$")

type Request struct {
	ID     string `json:"request_id"`
	Text   string `json:"text"`
	Target string `json:"target_id,omitzero"`
}

func (r Request) valid(paste bool) bool {
	if !uuid.MatchString(r.ID) || paste != (r.Target != "") || len(r.Target) > 64 ||
		len(r.Text) > MaxText || strings.TrimSpace(r.Text) == "" || !utf8.ValidString(r.Text) {
		return false
	}
	for _, c := range r.Text {
		if unicode.IsControl(c) && c != '\n' && c != '\r' && c != '\t' {
			return false
		}
	}
	return true
}

func allowsLines(name string) bool {
	switch strings.ToLower(name) {
	case "notepad.exe", "notepad++.exe":
		return true
	}
	return false
}
