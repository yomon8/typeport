//go:build linux || darwin

package update

import (
	"errors"

	"golang.org/x/sys/unix"
)

func lockTarget(target string) (func(), error) {
	f, err := openLockFile(target)
	if err != nil {
		return nil, err
	}
	if err := unix.Flock(int(f.Fd()), unix.LOCK_EX|unix.LOCK_NB); err != nil {
		f.Close()
		return nil, errors.New("Cannot lock the installation. Another update may be running.")
	}
	return func() { _ = unix.Flock(int(f.Fd()), unix.LOCK_UN); _ = f.Close() }, nil
}
