package cli

import (
	"fmt"
	"io"
	"net/netip"
	"net/url"
	"strings"

	"github.com/yomon8/typeport/internal/platform"
	"rsc.io/qr"
)

// Only the phone-facing origin goes into a QR code. Pairing stays separate.
func showQR(out io.Writer, origin *url.URL) {
	host := origin.Hostname()
	ip, err := netip.ParseAddr(host)
	if origin.Scheme != "https" || host == "" || strings.EqualFold(host, "localhost") ||
		(err == nil && (ip.IsLoopback() || ip.IsUnspecified())) {
		return
	}
	link := url.URL{Scheme: origin.Scheme, Host: origin.Host, Path: "/"}
	code, err := qr.Encode(link.String(), qr.M)
	if err != nil {
		fmt.Fprintln(out, "Unable to display a QR code. Open the printed URL instead.")
		return
	}
	platform.WriteBlocks(out, qrBlocks(code))
}

// Each terminal cell holds two vertically stacked modules. White blocks on
// black keep the four-module quiet zone visible even at the edge of a window.
func qrBlocks(code *qr.Code) string {
	const border = 4
	var text strings.Builder
	for y := -border; y < code.Size+border; y += 2 {
		for x := -border; x < code.Size+border; x++ {
			top, bottom := code.Black(x, y), code.Black(x, y+1)
			switch {
			case top && bottom:
				text.WriteByte(' ')
			case top:
				text.WriteRune('▄')
			case bottom:
				text.WriteRune('▀')
			default:
				text.WriteRune('█')
			}
		}
		text.WriteByte('\n')
	}
	return text.String()
}
