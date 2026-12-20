//go:build !mock

package platform

import (
	"context"
	"fmt"
	"io"
	"os"
	"path/filepath"
	"runtime"
	"strings"
	"time"
	"unsafe"

	"github.com/yomon8/typeport/internal/input"
	"golang.org/x/sys/windows"
)

const Mode = "windows"

type Adapter struct{}

func ShowCode(_ io.Writer, code string) error {
	// Keep the pairing secret out of redirected stdout/stderr.
	console, err := os.OpenFile("CONOUT$", os.O_WRONLY, 0)
	if err != nil {
		return err
	}
	defer console.Close()
	_, err = fmt.Fprintf(console, "Pairing code: %s (5 minutes, 5 attempts)\r\n", code)
	return err
}

func (Adapter) Foreground() input.Window {
	hwnd := windows.GetForegroundWindow()
	if hwnd == 0 {
		return input.Window{}
	}
	var pid uint32
	tid, _ := windows.GetWindowThreadProcessId(hwnd, &pid)
	if tid == 0 || pid == 0 {
		return input.Window{}
	}
	w := input.Window{Handle: uintptr(hwnd), PID: pid}
	proc, err := windows.OpenProcess(windows.PROCESS_QUERY_LIMITED_INFORMATION, false, pid)
	if err != nil {
		return w
	}
	defer windows.CloseHandle(proc)
	var path [32768]uint16
	size := uint32(len(path))
	if windows.QueryFullProcessImageName(proc, 0, &path[0], &size) == nil && size > 0 {
		w.App = filepath.Base(windows.UTF16ToString(path[:size]))
	}
	return w
}

var (
	user32         = windows.NewLazySystemDLL("user32.dll")
	createWindow   = user32.NewProc("CreateWindowExW")
	destroyWindow  = user32.NewProc("DestroyWindow")
	openClipboard  = user32.NewProc("OpenClipboard")
	closeClipboard = user32.NewProc("CloseClipboard")
	emptyClipboard = user32.NewProc("EmptyClipboard")
	setData        = user32.NewProc("SetClipboardData")
	registerFormat = user32.NewProc("RegisterClipboardFormatW")
	clipboardOwner = user32.NewProc("GetClipboardOwner")
	sequence       = user32.NewProc("GetClipboardSequenceNumber")
	keyState       = user32.NewProc("GetAsyncKeyState")
	sendInput      = user32.NewProc("SendInput")
	kernel32       = windows.NewLazySystemDLL("kernel32.dll")
	alloc          = kernel32.NewProc("GlobalAlloc")
	free           = kernel32.NewProc("GlobalFree")
	lock           = kernel32.NewProc("GlobalLock")
	unlock         = kernel32.NewProc("GlobalUnlock")
	move           = kernel32.NewProc("RtlMoveMemory")
)

func publish(format uintptr, data []uint16) bool {
	const moveable = 2
	size := uintptr(len(data) * 2)
	mem, _, _ := alloc.Call(moveable, size)
	if mem == 0 {
		return false
	}
	dst, _, _ := lock.Call(mem)
	if dst != 0 {
		move.Call(dst, uintptr(unsafe.Pointer(&data[0])), size)
		unlock.Call(mem)
		if ok, _, _ := setData.Call(format, mem); ok != 0 {
			return true // Windows owns mem.
		}
	}
	free.Call(mem)
	return false
}

func modifiersDown() bool {
	for _, vk := range []uintptr{0x10, 0x11, 0x12, 0x5b, 0x5c} { // Shift, Ctrl, Alt, Win
		if state, _, _ := keyState.Call(vk); state&0x8000 != 0 {
			return true
		}
	}
	return false
}

func (a Adapter) Write(ctx context.Context, text string, to *input.Window) input.Result {
	// Window ownership and clipboard calls must stay on the same thread.
	runtime.LockOSThread()
	defer runtime.UnlockOSThread()
	fail := input.Result{Error: "clipboard_failed"}
	const messageOnly = ^uintptr(2) // HWND_MESSAGE (-3)
	class, _ := windows.UTF16PtrFromString("STATIC")
	owner, _, _ := createWindow.Call(0, uintptr(unsafe.Pointer(class)), 0, 0, 0, 0, 0, 0, messageOnly, 0, 0, 0)
	if owner == 0 {
		return fail
	}
	defer destroyWindow.Call(owner)
	name, _ := windows.UTF16PtrFromString("ExcludeClipboardContentFromMonitorProcessing")
	private, _, _ := registerFormat.Call(uintptr(unsafe.Pointer(name)))
	if private == 0 {
		return fail
	}
	// CF_UNICODETEXT requires CRLF and a terminating NUL.
	text = strings.NewReplacer("\r\n", "\r\n", "\n", "\r\n", "\r", "\r\n").Replace(text)
	wide, err := windows.UTF16FromString(text)
	if err != nil {
		return fail
	}
	for n := 0; ; n++ {
		if ok, _, _ := openClipboard.Call(owner); ok != 0 {
			break
		}
		if n == 9 {
			return input.Result{Error: "clipboard_busy"}
		}
		select {
		case <-ctx.Done():
			return input.Result{Error: "timeout"}
		case <-time.After(20 * time.Millisecond):
		}
	}
	opened := true
	defer func() {
		if opened {
			closeClipboard.Call()
		}
	}()
	if to != nil {
		if a.Foreground() != *to {
			return input.Result{Error: "target_changed"}
		}
		if modifiersDown() {
			return input.Result{Error: "modifiers"}
		}
	}
	if ctx.Err() != nil {
		return input.Result{Error: "timeout"}
	}
	const unicodeText = 13
	if ok, _, _ := emptyClipboard.Call(); ok == 0 || !publish(private, []uint16{1, 0}) || !publish(unicodeText, wide) {
		return fail
	}
	if ok, _, _ := closeClipboard.Call(); ok == 0 {
		return fail
	}
	opened = false
	if to == nil {
		return input.Result{Action: "clipboard_written"}
	}
	// Take the sequence baseline after CloseClipboard publishes updates.
	before, _, _ := sequence.Call()
	currentOwner, _, _ := clipboardOwner.Call()
	if currentOwner != owner {
		return input.Result{Error: "clipboard_changed"}
	}
	if a.Foreground() != *to {
		return input.Result{Error: "target_changed"}
	}
	if modifiersDown() {
		return input.Result{Error: "modifiers"}
	}
	after, _, _ := sequence.Call()
	if before == 0 || after != before {
		return input.Result{Error: "clipboard_changed"}
	}
	if ctx.Err() != nil {
		return input.Result{Error: "timeout"}
	}
	if uintptr(windows.GetForegroundWindow()) != to.Handle {
		return input.Result{Error: "target_changed"}
	}
	if !paste() {
		return input.Result{Error: "dispatch_failed"}
	}
	return input.Result{Action: "paste_dispatched"}
}

// Win64 INPUT has an 8-byte header and a 32-byte union. KEYBDINPUT
// occupies the first 24 bytes of that union.
type keyboardInput struct {
	Kind        uint32
	_           uint32
	VK, Scan    uint16
	Flags, Time uint32
	Extra       uintptr
	_           [8]byte
}

func paste() bool {
	const keyboard, ctrl, v, up = 1, 0x11, 0x56, 2
	keys := [...]keyboardInput{
		{Kind: keyboard, VK: ctrl}, {Kind: keyboard, VK: v},
		{Kind: keyboard, VK: v, Flags: up}, {Kind: keyboard, VK: ctrl, Flags: up},
	}
	size := unsafe.Sizeof(keys[0])
	n, _, _ := sendInput.Call(uintptr(len(keys)), uintptr(unsafe.Pointer(&keys[0])), size)
	if n > 0 && n < 4 {
		// Release only keys left down after a partial dispatch.
		start := 3
		if n == 2 {
			start = 2
		}
		sendInput.Call(uintptr(4-start), uintptr(unsafe.Pointer(&keys[start])), size)
	}
	return n == 4
}
