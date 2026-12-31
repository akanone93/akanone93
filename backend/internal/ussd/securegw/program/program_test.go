// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package program

import (
	"bytes"
	"context"
	"crypto/ecdh"
	"crypto/ecdsa"
	"crypto/ed25519"
	"crypto/elliptic"
	"crypto/rand"
	"crypto/sha256"
	"crypto/tls"
	"crypto/x509"
	"crypto/x509/pkix"
	"encoding/base64"
	"encoding/hex"
	"encoding/json"
	"encoding/pem"
	"io"
	"log/slog"
	"math/big"
	"net"
	"net/http"
	"net/http/httptest"
	"net/netip"
	"os"
	"path/filepath"
	"strings"
	"sync"
	"testing"
	"time"

	"github.com/nightCode42/plux3/backend/internal/confirm"
	"github.com/nightCode42/plux3/backend/internal/ussd/adapter"
	"github.com/nightCode42/plux3/backend/internal/ussd/adapter/securelink"
	"github.com/nightCode42/plux3/backend/internal/ussd/sealed"
)

const digit = "48151623"

// authority signs the certificates of a test.
type authority struct {
	t    *testing.T
	cert *x509.Certificate
	key  *ecdsa.PrivateKey
}

func newAuthority(t *testing.T) authority {
	t.Helper()
	key := must(ecdsa.GenerateKey(elliptic.P256(), rand.Reader))
	tmpl := &x509.Certificate{
		SerialNumber: big.NewInt(1), Subject: pkix.Name{CommonName: "test"}, IsCA: true, BasicConstraintsValid: true,
		NotBefore: time.Now().Add(-time.Hour), NotAfter: time.Now().Add(time.Hour), KeyUsage: x509.KeyUsageCertSign,
	}
	der := must(x509.CreateCertificate(rand.Reader, tmpl, tmpl, &key.PublicKey, key))
	return authority{t: t, cert: must(x509.ParseCertificate(der)), key: key}
}

func (a authority) issue(name string) tls.Certificate {
	key := must(ecdsa.GenerateKey(elliptic.P256(), rand.Reader))
	tmpl := &x509.Certificate{
		SerialNumber: big.NewInt(time.Now().UnixNano()), Subject: pkix.Name{CommonName: name}, IPAddresses: []net.IP{net.IPv4(127, 0, 0, 1)},
		NotBefore: time.Now().Add(-time.Hour), NotAfter: time.Now().Add(time.Hour), KeyUsage: x509.KeyUsageDigitalSignature,
		ExtKeyUsage: []x509.ExtKeyUsage{x509.ExtKeyUsageServerAuth, x509.ExtKeyUsageClientAuth},
	}
	return tls.Certificate{Certificate: [][]byte{must(x509.CreateCertificate(rand.Reader, tmpl, a.cert, &key.PublicKey, a.key))}, PrivateKey: key}
}

func must[T any](v T, err error) T {
	if err != nil {
		panic(err)
	}
	return v
}

func post(t *testing.T, c *http.Client, url string, body []byte) *http.Response {
	t.Helper()
	req, err := http.NewRequestWithContext(t.Context(), http.MethodPost, url, bytes.NewReader(body))
	if err != nil {
		t.Fatal(err)
	}
	req.Header.Set("Content-Type", "application/json")
	res, err := c.Do(req)
	if err != nil {
		t.Fatal(err)
	}
	return res
}

func pemOf(kind string, der []byte) []byte {
	return pem.EncodeToMemory(&pem.Block{Type: kind, Bytes: der})
}

// role is the ussd role behind the real adapter.
type role struct {
	mu   sync.Mutex
	got  []adapter.Event
	next adapter.Reply
}

func (r *role) HandleUSSD(_ context.Context, e adapter.Event) (adapter.Reply, error) {
	r.mu.Lock()
	defer r.mu.Unlock()
	r.got = append(r.got, e)
	return r.next, nil
}

func (*role) HandleDelivery(context.Context, adapter.DeliveryReport) error { return nil }

func (r *role) set(next adapter.Reply) { r.mu.Lock(); r.next = next; r.mu.Unlock() }

func (r *role) last() adapter.Event { r.mu.Lock(); defer r.mu.Unlock(); return r.got[len(r.got)-1] }

type setup struct {
	path string
	role *role
	app  *ecdh.PrivateKey
	gw   *ecdsa.PrivateKey
	ca   authority
	pack confirm.Pack
}

// pathSecret is made anew for each run.
var pathSecret = rand.Text()

func install(t *testing.T) *setup {
	t.Helper()
	s := &setup{role: &role{next: adapter.Reply{Text: "Archives"}}, ca: newAuthority(t)}
	s.app = must(ecdh.P256().GenerateKey(rand.Reader))
	s.gw = must(ecdsa.GenerateKey(elliptic.P256(), rand.Reader))
	dir := t.TempDir()
	write := func(name string, data []byte) {
		t.Helper()
		if err := os.MkdirAll(filepath.Dir(filepath.Join(dir, name)), 0o700); err != nil {
			t.Fatal(err)
		}
		if err := os.WriteFile(filepath.Join(dir, name), data, 0o600); err != nil {
			t.Fatal(err)
		}
	}
	client := s.ca.issue("gateway")
	for name, c := range map[string]tls.Certificate{"client": client, "server": s.ca.issue("listener")} {
		write(name+".pem", pemOf("CERTIFICATE", c.Certificate[0]))
		write(name+".key", pemOf("PRIVATE KEY", must(x509.MarshalPKCS8PrivateKey(c.PrivateKey))))
	}
	write("ca.pem", pemOf("CERTIFICATE", s.ca.cert.Raw))
	write("app.pem", pemOf("PUBLIC KEY", must(x509.MarshalPKIXPublicKey(s.app.PublicKey()))))
	write("gw.key", pemOf("PRIVATE KEY", must(x509.MarshalPKCS8PrivateKey(s.gw))))
	write("path", []byte(pathSecret+"\n"))

	public, private, err := ed25519.GenerateKey(rand.Reader)
	if err != nil {
		t.Fatal(err)
	}
	s.pack = confirm.Pack{
		Release: "sha256:" + strings.Repeat("ab", 32), Languages: []string{"en"},
		Texts: map[string]map[string]confirm.PackText{
			confirm.PageAskKey("view"): {"en": {Text: "Enter PIN to see this page"}}, confirm.PageMoreKey(): {"en": {Text: "1 Next"}},
		},
		Words: map[string]confirm.PackWords{"en": {Secrets: []string{"pin"}, Asks: []string{}, Negations: []string{}}},
	}
	raw := must(s.pack.Canonical())
	write("packs/a.json", raw)
	write("packs/a.json.sig", must(json.Marshal(map[string]string{
		"keyid": "platform", "alg": "ed25519", "sig": base64.StdEncoding.EncodeToString(ed25519.Sign(private, confirm.SignedPack(raw))),
	})))

	sum := sha256.Sum256(client.Certificate[0])
	l, err := securelink.New(adapter.Config{ID: "gw", Networks: []netip.Prefix{netip.MustParsePrefix("127.0.0.0/8")}, Values: map[string]string{securelink.CertificateValue: hex.EncodeToString(sum[:])}})
	if err != nil {
		t.Fatal(err)
	}
	pool := x509.NewCertPool()
	pool.AddCert(s.ca.cert)
	srv := httptest.NewUnstartedServer(l.HTTPHandler(s.role))
	srv.TLS = &tls.Config{Certificates: []tls.Certificate{s.ca.issue("role")}, ClientCAs: pool, ClientAuth: tls.VerifyClientCertIfGiven, MinVersion: tls.VersionTLS13}
	srv.StartTLS()
	t.Cleanup(srv.Close)

	write("gateway.yaml", []byte(`
listen: 127.0.0.1:0
tls: {certFile: server.pem, keyFile: server.key}
role: {url: "`+srv.URL+`/", certFile: client.pem, keyFile: client.key, caFile: ca.pem, timeout: 5s}
application: {name: com.example.bank, keyId: app-1, keyFile: app.pem}
statement: {keyId: gw-1, keyFile: gw.key, issuer: gateway, audience: [identity]}
packs: {directory: packs, keys: {platform: "`+base64.StdEncoding.EncodeToString(public)+`"}}
operators:
  - {id: op, profile: http-generic, networks: [127.0.0.0/8], pathSecretFile: path}
`))
	s.path = filepath.Join(dir, "gateway.yaml")
	return s
}

// Verifies: USSD-020, USSD-021, SEC-092.
// Operator, gateway, role and application, each over its real connection.
func TestGatewayEndToEnd_USSD_021(t *testing.T) {
	t.Parallel()
	s := install(t)
	var log bytes.Buffer
	c, err := Load(s.path)
	if err != nil {
		t.Fatal(err)
	}
	p, err := New(c, slog.New(slog.NewJSONHandler(&log, &slog.HandlerOptions{Level: slog.LevelDebug})))
	if err != nil {
		t.Fatal(err)
	}
	ctx, stop := context.WithCancel(context.Background())
	done := make(chan error, 1)
	go func() { done <- p.Run(ctx) }()
	for range 200 {
		if p.Addr() != nil && p.role.Ready(ctx) == nil {
			break
		}
		time.Sleep(10 * time.Millisecond)
	}
	pool := x509.NewCertPool()
	pool.AddCert(s.ca.cert)
	client := &http.Client{Transport: &http.Transport{TLSClientConfig: &tls.Config{RootCAs: pool}}, Timeout: 10 * time.Second}
	dial := func(kind, text, secret string) (int, string) {
		t.Helper()
		body := must(json.Marshal(map[string]string{"sessionId": "s1", "msisdn": "+251911223344", "serviceCode": "*847#", "type": kind, "text": text}))
		res := post(t, client, "https://"+p.Addr().String()+"/ussd/v1/gateways/op/"+secret, body)
		defer func() { _ = res.Body.Close() }()
		return res.StatusCode, string(must(io.ReadAll(res.Body)))
	}
	if status, _ := dial("begin", "", "wrong"); status == http.StatusOK {
		t.Error("the listener takes a caller without the secret of the address")
	}
	if status, page := dial("begin", "", pathSecret); status != http.StatusOK || !strings.Contains(page, "Archives") {
		t.Fatalf("%d %s", status, page)
	}
	begin := s.role.last()
	naming := sealed.Naming{Type: sealed.DefaultType, Issuer: "gateway", Audience: []string{"identity"}}
	if claim, err := sealed.Verify(begin.Start, &s.gw.PublicKey, "gw-1", naming, time.Now(), time.Second); err != nil || claim.Hash != sha256.Sum256([]byte("+251911223344")) {
		t.Fatalf("the statement of the start: %v", err)
	}

	content := confirm.Content{Act: "view", Rows: []confirm.Row{}, Ref: "ses_1", Until: time.Now().Add(time.Minute).UTC().Format("2006-01-02T15:04:05.000Z")}
	raw := must(content.Canonical(confirm.Limits{Rows: 12, Bytes: 8192}))
	challenge := sha256.Sum256(raw)
	const page = "Enter PIN to see this page"
	s.role.set(adapter.Reply{Text: page, Secret: &adapter.SecretPage{
		Content: string(raw), Language: "en", Release: s.pack.Release, Challenge: confirm.Hash(challenge), Nonce: "n1",
	}})
	if _, got := dial("continue", "1", pathSecret); !strings.Contains(got, page) {
		t.Fatalf("the page of the secret: %s", got)
	}
	s.role.set(adapter.Reply{Text: "Balance 500", End: true})
	if _, got := dial("continue", digit, pathSecret); !strings.Contains(got, "Balance 500") {
		t.Fatalf("the answer: %s", got)
	}
	last := s.role.last()
	if last.Sealed == nil || last.Text != "" {
		t.Fatal("the role did not get the secret sealed")
	}
	shown := must(confirm.Shown{Release: s.pack.Release, Language: "en", Lines: confirm.Hash(confirm.PageLines([]string{page}))}.Canonical())
	signed := confirm.Signed(challenge, raw, shown)
	secret, err := sealed.Open(must(sealed.Parse([]byte(last.Sealed.Envelope))), s.app, sealed.Binding{
		Application: "com.example.bank", Session: begin.Session, Nonce: "n1", Bound: sha256.Sum256(signed[:]),
	})
	if err != nil || string(secret) != digit {
		t.Errorf("the application reads %q, %v", secret, err)
	}
	stop()
	if err := <-done; err != nil {
		t.Errorf("the program ended with %v", err)
	}
	if strings.Contains(log.String(), digit) || strings.Contains(log.String(), "251911223344") {
		t.Error("the log holds the digits or the number")
	}
}

// Verifies: USSD-011.
func TestLinkNeedsTheGatewaysCertificate_USSD_011(t *testing.T) {
	t.Parallel()
	s := install(t)
	c, err := Load(s.path)
	if err != nil {
		t.Fatal(err)
	}
	other := s.ca.issue("stranger")
	for name, certs := range map[string][]tls.Certificate{"another certificate": {other}, "none": nil} {
		pool := x509.NewCertPool()
		pool.AddCert(s.ca.cert)
		client := &http.Client{Transport: &http.Transport{TLSClientConfig: &tls.Config{RootCAs: pool, Certificates: certs}}}
		res := post(t, client, c.Role.URL, []byte("{}"))
		_ = res.Body.Close()
		if res.StatusCode != http.StatusUnauthorized {
			t.Errorf("%s: %d", name, res.StatusCode)
		}
	}
	if len(s.role.got) != 0 {
		t.Error("a stranger reached the role")
	}
}

func TestConfigurationIsRefused(t *testing.T) {
	t.Parallel()
	s := install(t)
	good := must(os.ReadFile(s.path))
	for name, change := range map[string][2]string{
		"an unknown member":       {"listen:", "listn: x\nlisten:"},
		"no operator":             {"operators:\n  - {id: op, profile: http-generic, networks: [127.0.0.0/8], pathSecretFile: path}", ""},
		"plain HTTP to the role":  {`url: "https:`, `url: "http:`},
		"a missing key":           {"keyFile: app.pem", "keyFile: none.pem"},
		"a private key as public": {"keyFile: app.pem", "keyFile: gw.key"},
		"an unknown profile":      {"http-generic", "nobody"},
		"nothing proves the call": {", pathSecretFile: path", ""},
		"a changed platform key":  {"platform: \"", "platform: \"AA"},
		"a network that is none":  {"127.0.0.0/8", "everything"},
		"short pages":             {"pathSecretFile: path", `pathSecretFile: path, values: {charsGsm: "100"}`},
		"a word for a secret":     {"operators:", "failureText: Wrong PIN\noperators:"},
	} {
		text := strings.Replace(string(good), change[0], change[1], 1)
		if text == string(good) {
			t.Fatalf("%s: nothing changed", name)
		}
		path := filepath.Join(filepath.Dir(s.path), strings.ReplaceAll(name, " ", "-")+".yaml")
		if err := os.WriteFile(path, []byte(text), 0o600); err != nil {
			t.Fatal(err)
		}
		c, err := Load(path)
		if err == nil {
			_, err = New(c, slog.New(slog.DiscardHandler))
		}
		if err == nil {
			t.Errorf("%s: taken", name)
		}
	}
}
