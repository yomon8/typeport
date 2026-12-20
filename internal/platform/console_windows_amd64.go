//go:build !mock

package platform

import (
	"io"
	"os"
	"strings"

	"golang.org/x/sys/windows"
)

// WriteBlocks keeps the QR code black on white on both light and dark consoles.
func WriteBlocks(out io.Writer, blocks string) {
	f, ok := out.(*os.File)
	if !ok {
		io.WriteString(out, blocks)
		return
	}
	h := windows.Handle(f.Fd())
	var mode uint32
	if windows.GetConsoleMode(h, &mode) != nil {
		// Redirected output should not contain terminal control sequences.
		io.WriteString(out, blocks)
		return
	}
	vt := mode | windows.ENABLE_PROCESSED_OUTPUT | windows.ENABLE_VIRTUAL_TERMINAL_PROCESSING
	if mode != vt {
		if windows.SetConsoleMode(h, vt) != nil {
			io.WriteString(out, blocks)
			return
		}
		defer windows.SetConsoleMode(h, mode)
	}
	const whiteOnBlack = "\x1b[38;2;255;255;255;48;2;0;0;0m"
	io.WriteString(out, whiteOnBlack+strings.ReplaceAll(blocks, "\n", "\r\n")+"\x1b[0m")
}
