package cli

import (
	"context"
	"errors"
	"flag"
	"fmt"
	"io"
	"log"
	"net"
	"net/http"
	"net/netip"
	"net/url"
	"os"
	"os/signal"
	"path/filepath"
	"strconv"
	"strings"
	"syscall"
	"time"

	"github.com/yomon8/typeport/internal/auth"
	"github.com/yomon8/typeport/internal/input"
	"github.com/yomon8/typeport/internal/platform"
	"github.com/yomon8/typeport/internal/server"
	"github.com/yomon8/typeport/internal/update"
)

var Version = "dev"

// Direct LAN listeners have a separate HTTPS origin per local IP.
func address(host string, port int, public string, lan bool) (netip.AddrPort, *url.URL, error) {
	var zero netip.AddrPort
	if port < 1 || port > 65535 {
		return zero, nil, errors.New("Use a port between 1 and 65535.")
	}
	if host == "" {
		host = "127.0.0.1"
		if lan {
			host = "0.0.0.0"
		}
	}
	ip, err := netip.ParseAddr(host)
	if err != nil || !ip.Is4() {
		return zero, nil, errors.New("Use a literal IPv4 address for --host.")
	}
	bind := netip.AddrPortFrom(ip, uint16(port))
	if lan || ip.IsUnspecified() {
		if public != "" {
			return zero, nil, errors.New("LAN access and --origin cannot be used together.")
		}
		if !ip.IsUnspecified() && !ip.IsPrivate() {
			return zero, nil, errors.New("Use a private IPv4 address or 0.0.0.0 with --lan.")
		}
		return bind, nil, nil
	}
	if !ip.IsLoopback() {
		return zero, nil, errors.New("Use --lan to listen on a private IPv4 address.")
	}
	if public == "" {
		return bind, &url.URL{Scheme: "http", Host: bind.String()}, nil
	}
	raw := strings.TrimSuffix(public, "/")
	u, err := url.Parse(raw)
	if err != nil || u.Hostname() == "" || u.User != nil || raw != u.Scheme+"://"+u.Host ||
		(u.Scheme != "https" && !(platform.Mode == "mock" && raw == "http://127.0.0.1:5173")) {
		return zero, nil, errors.New("Use an exact HTTPS origin without a path.")
	}
	return bind, u, nil
}

func Main(args []string, out, stderr io.Writer) int {
	fs := flag.NewFlagSet("typeport", flag.ContinueOnError)
	fs.SetOutput(io.Discard)
	fs.Usage = func() {
		fs.SetOutput(stderr)
		fmt.Fprintln(stderr, "Usage: typeport [options]\n       typeport --update")
		fs.PrintDefaults()
	}
	host := fs.String("host", "", "IPv4 address (default 127.0.0.1, use 0.0.0.0 for LAN HTTPS)")
	lan := fs.Bool("lan", false, "listen on all IPv4 interfaces (0.0.0.0) with HTTPS and same-subnet checks")
	port := fs.Int("port", 3847, "listening port")
	public := fs.String("origin", "", "exact HTTPS origin of the reverse proxy")
	qr := fs.Bool("qr", false, "show a QR code for each phone URL with --lan or --origin")
	var selfUpdate bool
	fs.BoolFunc("update", "install the latest stable Windows release and exit (use alone)", func(value string) error {
		if value != "true" {
			return errors.New("Use --update without a value.")
		}
		selfUpdate = true
		return nil
	})
	version := fs.Bool("version", false, "print version and exit")
	pair := fs.Bool("pair", false, "open a new five-minute pairing window")
	revoke := fs.Bool("revoke", false, "forget the paired device and exit")
	mode := fs.String("mode", "windows", "windows (mock requires a separate development build)")
	if err := fs.Parse(args); err != nil {
		if errors.Is(err, flag.ErrHelp) {
			return 0
		}
		fmt.Fprintln(stderr, "Invalid option or value. See --help.")
		return 2
	}
	if selfUpdate {
		if len(args) != 1 || platform.Mode != "windows" {
			fmt.Fprintln(stderr, "Use --update alone with the native Windows amd64 build.")
			return 2
		}
		ctx, stop := signal.NotifyContext(context.Background(), os.Interrupt, syscall.SIGTERM)
		defer stop()
		fmt.Fprintln(out, "Checking GitHub for a newer stable Typeport release...")
		result, err := update.Run(ctx, Version)
		if err != nil {
			fmt.Fprintln(stderr, "Update failed.", err)
			return 1
		}
		if result.Updated {
			fmt.Fprintf(out, "Updated Typeport from %s to %s. Restart Typeport to use it.\n", result.Current, result.Latest)
			if result.Backup != "" {
				fmt.Fprintf(out, "After all previous instances exit, you can remove %s.\n", result.Backup)
			}
		} else {
			fmt.Fprintf(out, "No newer stable version available. Installed %s, latest %s.\n", result.Current, result.Latest)
		}
		return 0
	}
	if *version {
		fmt.Fprintln(out, Version)
		return 0
	}
	if fs.NArg() != 0 || (*pair && *revoke) || *mode != platform.Mode || platform.Mode == "unsupported" {
		fmt.Fprintf(stderr, "Invalid arguments or mode (build: %s). See --help.\n", platform.Mode)
		return 2
	}
	bind, origin, err := address(*host, *port, *public, *lan)
	if err != nil {
		fmt.Fprintln(stderr, err)
		return 2
	}
	dir, err := os.UserConfigDir()
	if err != nil {
		fmt.Fprintln(stderr, "Cannot locate user config")
		return 1
	}
	path := filepath.Join(dir, "typeport", *mode+".device")
	if *revoke {
		if auth.Revoke(path) != nil {
			fmt.Fprintln(stderr, "Cannot remove device")
			return 1
		}
		fmt.Fprintln(out, "Device revoked.")
		return 0
	}
	listener, err := net.Listen("tcp4", bind.String())
	if err != nil {
		fmt.Fprintf(stderr, "Cannot listen on %s. Check that the address is available and the port is free.\n", bind)
		return 1
	}
	defer listener.Close()
	device, code, err := auth.Open(path, *pair)
	if err != nil {
		fmt.Fprintln(stderr, "Cannot access the device configuration.")
		return 1
	}
	pc, _ := os.Hostname()
	service := input.New(platform.Adapter{})
	var handler http.Handler
	fmt.Fprintf(out, "typeport %s | mode: %s | listening: %s\n", Version, *mode, bind)
	if origin != nil {
		handler = server.New(origin, device, service, *mode, pc)
		fmt.Fprintf(out, "Open %s/\n", origin)
		if *qr {
			if origin.Scheme == "http" {
				fmt.Fprintln(out, "This URL is local to the PC. Use --lan or --origin for a phone QR code.")
			} else {
				showQR(out, origin)
			}
		}
	} else {
		prefixes, err := lanInterfaces(bind.Addr())
		if err != nil {
			fmt.Fprintln(stderr, err)
			return 1
		}
		endpoints := &lanListener{Listener: listener, endpoints: make(map[netip.Addr]lanEndpoint)}
		if len(prefixes) == 1 && prefixes[0].Addr().IsLoopback() {
			fmt.Fprintln(out, "No private IPv4 address found. Connect to your home network and restart.")
		} else {
			fmt.Fprintln(out, "Open a LAN URL on your phone and verify its certificate fingerprint before pairing.")
		}
		for _, prefix := range prefixes {
			ip := prefix.Addr()
			cert, err := lanCertificate(filepath.Dir(path), *mode, ip)
			if err != nil {
				fmt.Fprintf(stderr, "Cannot prepare the HTTPS certificate for %s. Check the PC clock and configuration directory.\n", ip)
				return 1
			}
			u := lanOrigin(net.JoinHostPort(ip.String(), strconv.Itoa(*port)), *port)
			endpoints.add(out, prefix, cert, u, server.New(u, device, service, *mode, pc))
			if *qr {
				showQR(out, u)
			}
		}
		listener, handler = endpoints, endpoints
	}
	srv := &http.Server{Handler: handler, ReadHeaderTimeout: 3 * time.Second, ReadTimeout: 5 * time.Second,
		WriteTimeout: 10 * time.Second, IdleTimeout: 30 * time.Second, MaxHeaderBytes: 16 << 10, ErrorLog: log.New(io.Discard, "", 0)}
	ctx, stop := signal.NotifyContext(context.Background(), os.Interrupt, syscall.SIGTERM)
	defer stop()
	if platform.Mode == "mock" {
		fmt.Fprintln(out, "MOCK ONLY: no Windows input or clipboard writes.")
	}
	if code != "" {
		if err := platform.ShowCode(out, code); err != nil {
			fmt.Fprintln(stderr, "Run in an interactive console to pair.")
			return 1
		}
	} else {
		fmt.Fprintln(out, "Device registered. Restart with --pair to replace it.")
	}
	fmt.Fprintln(out, "Ctrl+C to stop.")
	done := make(chan error, 1)
	go func() { done <- srv.Serve(listener) }()
	select {
	case <-ctx.Done():
		shutdown, cancel := context.WithTimeout(context.Background(), 5*time.Second)
		defer cancel()
		if srv.Shutdown(shutdown) != nil {
			srv.Close()
			return 1
		}
		<-done
		return 0
	case <-done:
		fmt.Fprintln(stderr, "HTTP server stopped unexpectedly")
		return 1
	}
}
