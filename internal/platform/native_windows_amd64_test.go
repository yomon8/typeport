//go:build !mock

package platform

import (
	"os"
	"runtime"
	"slices"
	"testing"
	"unsafe"

	"golang.org/x/sys/windows"
)

func TestWindowsBindings(t *testing.T) {
	if unsafe.Sizeof(keyboardInput{}) != 40 || unsafe.Offsetof(keyboardInput{}.Extra) != 24 {
		t.Fatal("incorrect Win64 INPUT layout")
	}
	for _, proc := range []*windows.LazyProc{createWindow, destroyWindow, openClipboard, closeClipboard, emptyClipboard, setData, registerFormat, clipboardOwner, sequence, keyState, sendInput, alloc, free, lock, unlock, move} {
		if err := proc.Find(); err != nil {
			t.Error(err)
		}
	}
}

// Only the disposable CI runner opts in. Never send keys from automated tests.
func TestDisposableClipboard(t *testing.T) {
	if os.Getenv("TYPEPORT_DISPOSABLE_CLIPBOARD") != "1" {
		t.Skip("requires a disposable Windows clipboard")
	}
	a := Adapter{}
	result := a.Write(t.Context(), "\u65e5\u672c\u8a9e🙂\nEnglish", nil)
	if result.Action != "clipboard_written" {
		t.Fatal(result.Error)
	}
	// Win32 clipboard ownership is thread-specific. Read on one OS thread.
	runtime.LockOSThread()
	defer runtime.UnlockOSThread()
	if ok, _, _ := openClipboard.Call(0); ok == 0 {
		t.Fatal("open clipboard")
	}
	defer closeClipboard.Call()
	h, _, _ := user32.NewProc("GetClipboardData").Call(13)
	if h == 0 {
		t.Fatal("CF_UNICODETEXT missing")
	}
	ptr, _, _ := lock.Call(h)
	if ptr == 0 {
		t.Fatal("lock")
	}
	defer unlock.Call(h)
	expected, _ := windows.UTF16FromString("\u65e5\u672c\u8a9e🙂\r\nEnglish")
	size, _, _ := kernel32.NewProc("GlobalSize").Call(h)
	if size < uintptr(len(expected)*2) {
		t.Fatal("short clipboard data")
	}
	got := make([]uint16, len(expected))
	move.Call(uintptr(unsafe.Pointer(&got[0])), ptr, uintptr(len(expected)*2))
	if !slices.Equal(got, expected) {
		t.Fatal("Unicode clipboard mismatch")
	}
}
