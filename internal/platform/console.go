//go:build mock || !windows || !amd64

package platform

import (
	"fmt"
	"io"
)

func ShowCode(out io.Writer, code string) error {
	_, err := fmt.Fprintf(out, "Pairing code: %s (5 minutes, 5 attempts)\n", code)
	return err
}

// WriteBlocks uses plain Unicode in the development build.
func WriteBlocks(out io.Writer, blocks string) {
	io.WriteString(out, blocks)
}
