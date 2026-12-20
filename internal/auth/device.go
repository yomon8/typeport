package auth

import (
	"crypto/rand"
	"crypto/sha256"
	"crypto/subtle"
	"errors"
	"fmt"
	"math/big"
	"os"
	"path/filepath"
	"sync"
	"time"
)

type Device struct {
	mu         sync.Mutex
	path, code string
	expires    time.Time
	remaining  int
}

func Revoke(path string) error {
	err := os.Remove(path)
	if errors.Is(err, os.ErrNotExist) {
		return nil
	}
	return err
}

func Open(path string, pair bool) (*Device, string, error) {
	d := &Device{path: path}
	if _, err := os.Stat(path); errors.Is(err, os.ErrNotExist) {
		pair = true
	} else if err != nil {
		return nil, "", err
	}
	if pair {
		n, err := rand.Int(rand.Reader, big.NewInt(1_000_000))
		if err != nil {
			return nil, "", err
		}
		d.code = fmt.Sprintf("%06d", n)
		d.expires = time.Now().Add(5 * time.Minute)
		d.remaining = 5
	}
	return d, d.code, nil
}

func digest(origin, token string) []byte {
	sum := sha256.Sum256([]byte(origin + "\x00" + token))
	return sum[:]
}

func (d *Device) Check(origin, token string) bool {
	d.mu.Lock()
	defer d.mu.Unlock()
	stored, err := os.ReadFile(d.path)
	return err == nil && token != "" && subtle.ConstantTimeCompare(stored, digest(origin, token)) == 1
}

func (d *Device) Pair(origin, code string) (string, error) {
	d.mu.Lock()
	defer d.mu.Unlock()
	if d.remaining <= 0 || !time.Now().Before(d.expires) {
		return "", nil
	}
	d.remaining--
	if subtle.ConstantTimeCompare([]byte(d.code), []byte(code)) != 1 {
		return "", nil
	}
	d.remaining = 0
	d.code = ""
	var secret [32]byte
	rand.Read(secret[:])
	token := fmt.Sprintf("%x", secret)
	dir := filepath.Dir(d.path)
	if err := os.MkdirAll(dir, 0700); err != nil {
		return "", err
	}
	f, err := os.CreateTemp(dir, "device-*")
	if err != nil {
		return "", err
	}
	defer os.Remove(f.Name())
	_, err = f.Write(digest(origin, token))
	closeErr := f.Close()
	if err = errors.Join(err, closeErr); err != nil {
		return "", err
	}
	if err = os.Rename(f.Name(), d.path); err != nil {
		return "", err
	}
	return token, nil
}
