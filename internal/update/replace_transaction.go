package update

import (
	"errors"
	"fmt"
	"path/filepath"
)

// replaceWindows keeps the old executable recoverable until installation succeeds.
func replaceWindows(staged, target string, rename func(string, string) error, remove func(string) error) (string, error) {
	backup := filepath.Join(filepath.Dir(staged), "previous.exe")
	if err := rename(target, backup); err != nil {
		return "", errors.New("Cannot move the old executable. Check folder permissions and close other instances.")
	}
	if err := rename(staged, target); err != nil {
		if rollback := rename(backup, target); rollback != nil {
			return backup, fmt.Errorf("Installation and rollback failed. Recover manually by moving %s to %s.", backup, target)
		}
		return "", errors.New("Installation failed. The previous executable was restored.")
	}
	if err := remove(backup); err != nil {
		return backup, nil
	}
	return "", nil
}
