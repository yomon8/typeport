package cli

import (
	"crypto/ecdsa"
	"crypto/elliptic"
	"crypto/rand"
	"crypto/sha256"
	"crypto/tls"
	"crypto/x509"
	"encoding/pem"
	"errors"
	"fmt"
	"io"
	"net"
	"net/http"
	"net/netip"
	"net/url"
	"os"
	"path/filepath"
	"time"
)

// Freeze the allowed destinations at startup. The wildcard socket also
// receives connections to public and newly assigned addresses, which we drop.
func lanInterfaces(host netip.Addr) ([]netip.Prefix, error) {
	interfaces, err := net.Interfaces()
	if err != nil {
		return nil, errors.New("Cannot list network interfaces.")
	}
	var prefixes []netip.Prefix
	for _, iface := range interfaces {
		if iface.Flags&net.FlagUp == 0 || iface.Flags&net.FlagLoopback != 0 {
			continue
		}
		addrs, err := iface.Addrs()
		if err != nil {
			return nil, errors.New("Cannot list local IPv4 addresses.")
		}
		for _, addr := range addrs {
			p, err := netip.ParsePrefix(addr.String())
			if err != nil || !p.Addr().Is4() || !p.Addr().IsPrivate() {
				continue
			}
			if host.IsUnspecified() || p.Addr() == host {
				prefixes = append(prefixes, p)
			}
		}
	}
	if host.IsUnspecified() {
		prefixes = append(prefixes, netip.MustParsePrefix("127.0.0.1/8"))
	}
	if len(prefixes) == 0 {
		return nil, errors.New("The requested private IPv4 address is not assigned to this PC.")
	}
	return prefixes, nil
}

type lanEndpoint struct {
	prefix  netip.Prefix
	config  *tls.Config
	handler http.Handler
}

type lanListener struct {
	net.Listener
	endpoints map[netip.Addr]lanEndpoint
}

func (l *lanListener) add(out io.Writer, prefix netip.Prefix, cert tls.Certificate, origin *url.URL, handler http.Handler) {
	ip := prefix.Addr()
	l.endpoints[ip] = lanEndpoint{prefix, &tls.Config{Certificates: []tls.Certificate{cert}, MinVersion: tls.VersionTLS13}, handler}
	fingerprint := sha256.Sum256(cert.Certificate[0])
	label := "LAN"
	if ip.IsLoopback() {
		label = "This PC only"
	}
	fmt.Fprintf(out, "%s: %s/\n  Certificate SHA-256: %X\n", label, origin, fingerprint)
}

func (l *lanListener) allows(local, peer netip.Addr) bool {
	ep, ok := l.endpoints[local]
	if !ok || !ep.prefix.Contains(peer) {
		return false
	}
	if local.IsLoopback() {
		return peer.IsLoopback()
	}
	return local.IsPrivate() && peer.IsPrivate()
}

// Use the socket destination for both TLS and HTTP, regardless of SNI, Host
// and forwarded headers. A peer on one subnet cannot select another endpoint.
func (l *lanListener) Accept() (net.Conn, error) {
	for {
		c, err := l.Listener.Accept()
		if err != nil {
			return nil, err
		}
		local := c.LocalAddr().(*net.TCPAddr).AddrPort().Addr().Unmap()
		peer := c.RemoteAddr().(*net.TCPAddr).AddrPort().Addr().Unmap()
		if l.allows(local, peer) {
			return tls.Server(c, l.endpoints[local].config), nil
		}
		c.Close()
	}
}

func (l *lanListener) ServeHTTP(w http.ResponseWriter, r *http.Request) {
	local, ok := r.Context().Value(http.LocalAddrContextKey).(*net.TCPAddr)
	if ok {
		if ep, found := l.endpoints[local.AddrPort().Addr().Unmap()]; found {
			ep.handler.ServeHTTP(w, r)
			return
		}
	}
	http.Error(w, "Unknown local address", http.StatusForbidden)
}

func lanOrigin(bind string, port int) *url.URL {
	host := bind
	if port == 443 {
		host, _, _ = net.SplitHostPort(bind)
	}
	return &url.URL{Scheme: "https", Host: host}
}

// A self-signed leaf is scoped to one IP. No system trust settings are changed.
func lanCertificate(dir, mode string, ip netip.Addr) (tls.Certificate, error) {
	path := filepath.Join(dir, mode+"-"+ip.String()+".pem")
	b, err := os.ReadFile(path)
	if err == nil {
		cert, err := tls.X509KeyPair(b, b)
		if err != nil {
			return tls.Certificate{}, err
		}
		leaf, err := x509.ParseCertificate(cert.Certificate[0])
		if err != nil {
			return tls.Certificate{}, err
		}
		if err := leaf.VerifyHostname(ip.String()); err != nil {
			return tls.Certificate{}, err
		}
		if time.Now().Before(leaf.NotBefore) {
			return tls.Certificate{}, errors.New("LAN certificate is not yet valid, check the PC clock")
		}
		if time.Now().Before(leaf.NotAfter) {
			return cert, nil
		}
	} else if !errors.Is(err, os.ErrNotExist) {
		return tls.Certificate{}, err
	}

	key, err := ecdsa.GenerateKey(elliptic.P256(), rand.Reader)
	if err != nil {
		return tls.Certificate{}, err
	}
	now := time.Now()
	leaf := &x509.Certificate{
		NotBefore:             now.Add(-5 * time.Minute),
		NotAfter:              now.Add(365 * 24 * time.Hour),
		IPAddresses:           []net.IP{ip.AsSlice()},
		KeyUsage:              x509.KeyUsageDigitalSignature,
		ExtKeyUsage:           []x509.ExtKeyUsage{x509.ExtKeyUsageServerAuth},
		BasicConstraintsValid: true,
	}
	der, err := x509.CreateCertificate(rand.Reader, leaf, leaf, &key.PublicKey, key)
	if err != nil {
		return tls.Certificate{}, err
	}
	secret, err := x509.MarshalPKCS8PrivateKey(key)
	if err != nil {
		return tls.Certificate{}, err
	}
	b = pem.EncodeToMemory(&pem.Block{Type: "CERTIFICATE", Bytes: der})
	b = append(b, pem.EncodeToMemory(&pem.Block{Type: "PRIVATE KEY", Bytes: secret})...)
	if err := os.MkdirAll(dir, 0700); err != nil {
		return tls.Certificate{}, err
	}
	f, err := os.CreateTemp(dir, "lan-*")
	if err != nil {
		return tls.Certificate{}, err
	}
	defer os.Remove(f.Name())
	_, err = f.Write(b)
	if err := errors.Join(err, f.Close()); err != nil {
		return tls.Certificate{}, err
	}
	if err = os.Rename(f.Name(), path); err != nil {
		return tls.Certificate{}, err
	}
	return tls.X509KeyPair(b, b)
}
