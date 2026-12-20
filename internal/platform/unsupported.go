//go:build !mock && (!windows || !amd64)

package platform

import (
	"context"

	"github.com/yomon8/typeport/internal/input"
)

const Mode = "unsupported"

type Adapter struct{}

func (Adapter) Foreground() input.Window { return input.Window{} }
func (Adapter) Write(context.Context, string, *input.Window) input.Result {
	return input.Result{Error: "unsupported"}
}
