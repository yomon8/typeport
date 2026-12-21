package update

import (
	"bytes"
	"context"
	"crypto/sha256"
	"errors"
	"fmt"
	"io"
	"net/http"
	"os"
	"os/exec"
	"path/filepath"
	"strings"
	"testing"
	"time"
)

const (
	tag  = "v1.10.0"
	exe  = "typeport_v1.10.0_windows_amd64.exe"
	sum  = "checksums_v1.10.0.txt"
	base = downloadBase + tag + "/"
)

type fixture map[string][]byte

func (f fixture) RoundTrip(req *http.Request) (*http.Response, error) {
	body, ok := f[req.URL.String()]
	if !ok || req.Method != "GET" {
		return nil, errors.New("unexpected request")
	}
	return &http.Response{StatusCode: 200, Body: io.NopCloser(bytes.NewReader(body))}, nil
}

func files(binary []byte) fixture {
	manifest := fmt.Appendf(nil, "%x  %s\n", sha256.Sum256(binary), exe)
	return fixture{
		latestURL: fmt.Appendf(nil, `{"tag_name":"%s","assets":[{"name":"%s","digest":"sha256:%x"},{"name":"%s","digest":"sha256:%x"}]}`,
			tag, exe, sha256.Sum256(binary), sum, sha256.Sum256(manifest)),
		base + sum: manifest,
		base + exe: binary,
	}
}

func targetFile(t *testing.T) string {
	t.Helper()
	path := filepath.Join(t.TempDir(), "my typeport.exe")
	if err := os.WriteFile(path, []byte("old"), 0700); err != nil {
		t.Fatal(err)
	}
	target, err := filepath.EvalSymlinks(path)
	if err != nil {
		t.Fatal(err)
	}
	return target
}

func checkFile(t *testing.T, path, want string) {
	t.Helper()
	got, err := os.ReadFile(path)
	if err != nil || string(got) != want {
		t.Fatalf("read %s: %q, %v", path, got, err)
	}
}

func TestStableUpdate(t *testing.T) {
	for _, current := range []string{"v1.9.0", tag, "v2.0.0", "v999999999999999999999.0.0"} {
		t.Run(current, func(t *testing.T) {
			path := targetFile(t)
			f := files([]byte("new"))
			want := current == "v1.9.0"
			if !want {
				// Up-to-date installations must not download any assets.
				delete(f, base+sum)
				delete(f, base+exe)
			}
			got, err := install(t.Context(), path, &http.Client{Transport: f}, func(_ context.Context, name string) (string, error) {
				if name == path {
					return current, nil
				}
				checkFile(t, name, "new")
				return tag, nil
			})
			if err != nil || got.Updated != want || got.Current != current || got.Latest != tag {
				t.Fatalf("%+v, %v", got, err)
			}
			if want {
				checkFile(t, path, "new")
			} else {
				checkFile(t, path, "old")
			}
		})
	}
}

func TestRefuseUnofficialVersions(t *testing.T) {
	for _, v := range []string{"dev", "ci", "v1.0.0-rc.1", "v1.02.3", "1.0.0", "v1.0.0+meta"} {
		if _, err := Run(t.Context(), v); err == nil {
			t.Fatal(v)
		}
	}
}

func TestFailedUpdate(t *testing.T) {
	for _, name := range []string{"draft", "prerelease", "unsafe tag", "missing manifest", "duplicate asset", "bad digest", "bad checksum", "wrong file", "missing binary", "corrupt binary", "version", "cancel", "locked", "installed version"} {
		t.Run(name, func(t *testing.T) {
			path := targetFile(t)
			f := files([]byte("new"))
			ctx, cancel := context.WithCancel(t.Context())
			defer cancel()
			switch name {
			case "draft", "prerelease":
				f[latestURL] = bytes.Replace(f[latestURL], []byte("{"), []byte(`{"`+name+`":true,`), 1)
			case "unsafe tag":
				f[latestURL] = bytes.ReplaceAll(f[latestURL], []byte(tag), []byte("../bad"))
			case "missing manifest":
				delete(f, base+sum)
			case "duplicate asset":
				f[latestURL] = bytes.Replace(f[latestURL], []byte("]}"), []byte(`,{"name":"`+exe+`"}]}`), 1)
			case "bad digest":
				f[latestURL] = bytes.Replace(f[latestURL], []byte("sha256:"), []byte("bad:"), 1)
			case "bad checksum":
				f[base+sum] = append(f[base+sum], f[base+sum]...)
			case "wrong file":
				f[base+sum] = bytes.ReplaceAll(f[base+sum], []byte(exe), []byte("other.exe"))
			case "missing binary":
				delete(f, base+exe)
			case "corrupt binary":
				f[base+exe] = []byte("other")
			case "locked":
				unlock, err := lockTarget(path)
				if err != nil {
					t.Fatal(err)
				}
				defer unlock()
			}
			got, err := install(ctx, path, &http.Client{Transport: f}, func(_ context.Context, p string) (string, error) {
				switch {
				case name == "locked":
					t.Fatal("ignored installation lock")
				case name == "installed version":
					return "dev", nil
				case p == path:
					return "v1.0.0", nil
				case name == "version":
					return "v1.0.1", nil
				case name == "cancel":
					cancel()
				default:
					t.Fatal("ran unverified binary")
				}
				return tag, nil
			})
			if err == nil || got.Updated {
				t.Fatalf("accepted failure %+v", got)
			}
			checkFile(t, path, "old")
			entries, err := os.ReadDir(filepath.Dir(path))
			if err != nil {
				t.Fatal(err)
			}
			for _, item := range entries {
				if strings.HasPrefix(item.Name(), ".typeport-update-") {
					t.Fatal("staging directory leaked")
				}
			}
		})
	}
}

func TestInstallationChangedDuringUpdate(t *testing.T) {
	path := targetFile(t)
	client := &http.Client{Transport: files([]byte("new"))}
	result, err := install(t.Context(), path, client, func(_ context.Context, p string) (string, error) {
		if p == path {
			return "v1.9.0", nil
		}
		if err := os.Rename(path, path+".old"); err != nil {
			t.Fatal(err)
		}
		if err := os.WriteFile(path, []byte("replacement"), 0700); err != nil {
			t.Fatal(err)
		}
		return tag, nil
	})
	if err == nil || result.Updated {
		t.Fatalf("replaced another installation: %+v", result)
	}
	checkFile(t, path, "replacement")
}

func TestDownloadPolicy(t *testing.T) {
	for _, url := range []string{"http://release-assets.githubusercontent.com/a", "https://example.com/a", "https://release-assets.githubusercontent.com.example.com/", "https://user@objects.githubusercontent.com/"} {
		req, err := http.NewRequest(http.MethodGet, url, nil)
		if err != nil || secureRedirect(req, nil) == nil {
			t.Fatal(url, err)
		}
	}
	req, _ := http.NewRequest(http.MethodGet, "https://release-assets.githubusercontent.com/a", nil)
	if secureRedirect(req, nil) != nil || secureRedirect(req, make([]*http.Request, 5)) == nil {
		t.Fatal("redirect limit")
	}
	client := &http.Client{Transport: files([]byte("new"))}
	if err := get(t.Context(), client, latestURL, io.Discard, 5); err == nil {
		t.Fatal("accepted oversized response")
	}
}

// The helper is compiled twice to exercise replacing a running executable,
// including the Windows case where the old image can remain locked until exit.
var helperVersion = "dev"

func init() {
	if helperVersion == "dev" || os.Getenv("TYPEPORT_UPDATE_TEST_HELPER") != "1" {
		return
	}
	if len(os.Args) == 2 && os.Args[1] == "--version" {
		fmt.Println(helperVersion)
		os.Exit(0)
	}
	if len(os.Args) != 2 || os.Args[1] != "--update" {
		panic("unexpected helper arguments")
	}
	path, err := os.Executable()
	if err != nil {
		panic(err)
	}
	binary, err := os.ReadFile(os.Getenv("TYPEPORT_UPDATE_TEST_BINARY"))
	if err != nil {
		panic(err)
	}
	result, err := install(context.Background(), path, &http.Client{Transport: files(binary)}, executableVersion)
	if err != nil || !result.Updated {
		panic(fmt.Sprint(result, err))
	}
	os.Exit(0)
}

func TestRunningExecutableSelfUpdate(t *testing.T) {
	dir := t.TempDir()
	path := filepath.Join(dir, "old typeport.exe")
	next := filepath.Join(dir, "new.exe")
	ctx, cancel := context.WithTimeout(t.Context(), 3*time.Minute)
	defer cancel()
	for _, build := range []struct{ path, version string }{{path, "v1.9.0"}, {next, tag}} {
		cmd := exec.CommandContext(ctx, "go", "test", "-c", "-o", build.path, "-ldflags", "-X github.com/yomon8/typeport/internal/update.helperVersion="+build.version, ".")
		if out, err := cmd.CombinedOutput(); err != nil {
			t.Fatalf("build: %v, %s", err, out)
		}
	}
	for _, arg := range []string{"--update", "--version"} {
		cmd := exec.CommandContext(ctx, path, arg)
		cmd.Env = append(os.Environ(), "TYPEPORT_UPDATE_TEST_HELPER=1", "TYPEPORT_UPDATE_TEST_BINARY="+next)
		out, err := cmd.CombinedOutput()
		if err != nil || arg == "--version" && strings.TrimSpace(string(out)) != tag {
			t.Fatalf("%s: %v %s", arg, err, out)
		}
	}
}

func TestWindowsRollback(t *testing.T) {
	for _, failRollback := range []bool{false, true} {
		t.Run(fmt.Sprint(failRollback), func(t *testing.T) {
			dir := t.TempDir()
			target, staged := filepath.Join(dir, "typeport.exe"), filepath.Join(dir, "new.exe")
			if err := os.WriteFile(target, []byte("old executable"), 0755); err != nil {
				t.Fatal(err)
			}
			if err := os.WriteFile(staged, []byte("new executable"), 0755); err != nil {
				t.Fatal(err)
			}
			calls := 0
			rename := func(a, b string) error {
				calls++
				if calls == 2 || (calls == 3 && failRollback) {
					return errors.New("injected failure")
				}
				return os.Rename(a, b)
			}
			backup, err := replaceWindows(staged, target, rename, os.Remove)
			if err == nil {
				t.Fatal("expected installation failure")
			}
			if failRollback {
				if backup == "" || !strings.Contains(err.Error(), "Recover manually") {
					t.Fatalf("%s, %v", backup, err)
				}
				data, err := os.ReadFile(backup)
				if err != nil || string(data) != "old executable" {
					t.Fatalf("backup lost: %q, %v", data, err)
				}
			} else {
				if backup != "" {
					t.Fatal("unexpected backup")
				}
				data, err := os.ReadFile(target)
				if err != nil || string(data) != "old executable" {
					t.Fatalf("rollback: %q, %v", data, err)
				}
			}
		})
	}
}
