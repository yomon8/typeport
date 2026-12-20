//go:build mock

package platform

import (
	"context"

	"github.com/yomon8/typeport/internal/input"
)

const Mode = "mock"

type Adapter struct{}

func (Adapter) Foreground() input.Window { return input.Window{Handle: 1, PID: 1, App: "Notepad.exe"} }
func (Adapter) Write(_ context.Context, _ string, to *input.Window) input.Result {
	if to == nil {
		return input.Result{Action: "mock_clipboard"}
	}
	return input.Result{Action: "mock_paste"}
}
