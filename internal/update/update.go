// Package update implements explicit updates from Typeport's GitHub releases.
// Adapted from Markport under the MIT license.
package update

import (
	"bytes"
	"context"
	"crypto/sha256"
	"encoding/hex"
	"encoding/json"
	"errors"
	"fmt"
	"io"
	"net/http"
	"os"
	"os/exec"
	"path/filepath"
	"regexp"
	"strings"
	"time"
)

const (
	latestURL    = "https://api.github.com/repos/yomon8/typeport/releases/latest"
	downloadBase = "https://github.com/yomon8/typeport/releases/download/"
	binaryLimit  = 64 << 20
)

var stable = regexp.MustCompile(`^v(0|[1-9][0-9]*)\.(0|[1-9][0-9]*)\.(0|[1-9][0-9]*)$`)

type Result struct {
	Current, Latest string
	Updated         bool
	Backup          string
}

type release struct {
	Tag        string `json:"tag_name"`
	Draft      bool   `json:"draft"`
	Prerelease bool   `json:"prerelease"`
	Assets     []struct {
		Name   string `json:"name"`
		Digest string `json:"digest"`
	} `json:"assets"`
}

// Run updates the executable at its current path. Only the native Windows CLI
// invokes this function. Neither the caller nor the release JSON selects a URL.
func Run(ctx context.Context, version string) (Result, error) {
	if !stable.MatchString(version) {
		return Result{}, errors.New("Install a stable Typeport release manually before using --update.")
	}
	path, err := os.Executable()
	if err != nil {
		return Result{}, errors.New("Cannot locate the running executable.")
	}
	ctx, cancel := context.WithTimeout(ctx, 5*time.Minute)
	defer cancel()
	return install(ctx, path, &http.Client{CheckRedirect: secureRedirect}, executableVersion)
}

func secureRedirect(req *http.Request, via []*http.Request) error {
	if len(via) >= 5 || req.URL.Scheme != "https" || req.URL.User != nil ||
		(req.URL.Host != "release-assets.githubusercontent.com" && req.URL.Host != "objects.githubusercontent.com") {
		return errors.New("Unexpected release redirect.")
	}
	return nil
}

func install(ctx context.Context, path string, client *http.Client, versionOf func(context.Context, string) (string, error)) (Result, error) {
	var r Result
	path, err := filepath.EvalSymlinks(path)
	if err != nil {
		return r, errors.New("Cannot resolve the executable path.")
	}
	// File.Stat captures the Windows file ID now. os.Stat can defer that lookup
	// until SameFile, when the original path might refer to a different file.
	target, err := os.Open(path)
	if err != nil {
		return r, errors.New("Cannot open the installed executable.")
	}
	info, err := target.Stat()
	target.Close()
	if err != nil || !info.Mode().IsRegular() {
		return r, errors.New("The update target must be a regular file.")
	}
	unlock, err := lockTarget(path)
	if err != nil {
		return r, err
	}
	defer unlock()
	// A different process could have finished an update before we took the lock.
	r.Current, err = versionOf(ctx, path)
	if err != nil || !stable.MatchString(r.Current) {
		return r, errors.New("Cannot verify the installed stable version.")
	}
	var metadata bytes.Buffer
	if err := get(ctx, client, latestURL, &metadata, 2<<20); err != nil {
		return r, fmt.Errorf("Cannot check the latest release: %w", err)
	}
	var rel release
	if json.Unmarshal(metadata.Bytes(), &rel) != nil || rel.Draft || rel.Prerelease || !stable.MatchString(rel.Tag) {
		return r, errors.New("GitHub did not return a valid stable release.")
	}
	r.Latest = rel.Tag
	if !newer(r.Latest, r.Current) {
		return r, nil
	}
	binary := "typeport_" + rel.Tag + "_windows_amd64.exe"
	manifest := "checksums_" + rel.Tag + ".txt"
	base := downloadBase + rel.Tag + "/"
	var checksums bytes.Buffer
	if err := get(ctx, client, base+manifest, &checksums, 64<<10); err != nil {
		return r, fmt.Errorf("Cannot download checksums: %w", err)
	}
	// Typeport publishes exactly one executable per release.
	fields := strings.Fields(checksums.String())
	if len(fields) != 2 || fields[1] != binary || len(fields[0]) != sha256.Size*2 ||
		!rel.matches(binary, fields[0]) || !rel.matches(manifest, fmt.Sprintf("%x", sha256.Sum256(checksums.Bytes()))) {
		return r, errors.New("Release assets and SHA-256 checksums do not match.")
	}
	stage, err := os.MkdirTemp(filepath.Dir(path), ".typeport-update-")
	if err != nil {
		return r, errors.New("Cannot stage the update. Check folder permissions.")
	}
	defer func() {
		if r.Backup == "" {
			_ = os.RemoveAll(stage)
		}
	}()
	staged := filepath.Join(stage, binary)
	if err := download(ctx, client, base+binary, staged, fields[0]); err != nil {
		return r, err
	}
	// Only execute a staged binary after both SHA-256 checks.
	reported, err := versionOf(ctx, staged)
	if err != nil || reported != r.Latest {
		return r, errors.New("The downloaded executable failed its version check.")
	}
	if ctx.Err() != nil {
		return r, ctx.Err()
	}
	current, err := os.Lstat(path)
	if err != nil || !os.SameFile(info, current) {
		return r, errors.New("The installed executable changed during the update.")
	}
	// Finish both renames or roll back even if the user interrupts the update.
	r.Backup, err = replaceWindows(staged, path, os.Rename, os.Remove)
	r.Updated = err == nil
	return r, err
}

func (r release) matches(name, digest string) bool {
	found := false
	for _, asset := range r.Assets {
		if asset.Name == name {
			if found || asset.Digest != "sha256:"+digest {
				return false
			}
			found = true
		}
	}
	return found
}

// Compare canonical numeric components without integer overflow.
func newer(a, b string) bool {
	aa, bb := strings.Split(a[1:], "."), strings.Split(b[1:], ".")
	for i := range aa {
		if len(aa[i]) != len(bb[i]) {
			return len(aa[i]) > len(bb[i])
		}
		if aa[i] != bb[i] {
			return aa[i] > bb[i]
		}
	}
	return false
}

func get(ctx context.Context, client *http.Client, url string, dst io.Writer, limit int64) error {
	req, err := http.NewRequestWithContext(ctx, http.MethodGet, url, nil)
	if err != nil {
		return err
	}
	req.Header.Set("User-Agent", "typeport")
	resp, err := client.Do(req)
	if err != nil {
		// Redirect URLs may contain short-lived download credentials.
		return errors.New("GitHub request failed or was interrupted.")
	}
	defer resp.Body.Close()
	if resp.StatusCode == http.StatusNotFound && url == latestURL {
		return errors.New("No public stable release was found.")
	}
	if resp.StatusCode != http.StatusOK {
		return fmt.Errorf("GitHub returned HTTP %d.", resp.StatusCode)
	}
	n, err := io.Copy(dst, io.LimitReader(resp.Body, limit+1))
	if err != nil || n == 0 || n > limit {
		return errors.New("Release download failed or exceeded its size limit.")
	}
	return nil
}

func download(ctx context.Context, client *http.Client, url, path, digest string) error {
	f, err := os.OpenFile(path, os.O_CREATE|os.O_EXCL|os.O_WRONLY, 0700)
	if err != nil {
		return errors.New("Cannot create the staged executable.")
	}
	h := sha256.New()
	err = get(ctx, client, url, io.MultiWriter(f, h), binaryLimit)
	if err == nil {
		err = f.Sync()
	}
	if closeErr := f.Close(); err != nil || closeErr != nil {
		return errors.New("Cannot download or save the executable.")
	}
	if hex.EncodeToString(h.Sum(nil)) != digest {
		return errors.New("The downloaded executable failed SHA-256 verification.")
	}
	return nil
}

func executableVersion(ctx context.Context, path string) (string, error) {
	ctx, cancel := context.WithTimeout(ctx, 10*time.Second)
	defer cancel()
	output, err := exec.CommandContext(ctx, path, "--version").Output()
	return strings.TrimSpace(string(output)), err
}
