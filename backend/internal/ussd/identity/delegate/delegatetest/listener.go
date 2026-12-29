// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package delegatetest

import (
	"bytes"
	"crypto/ecdsa"
	"crypto/elliptic"
	"crypto/rand"
	"crypto/tls"
	"crypto/x509"
	"crypto/x509/pkix"
	"encoding/json"
	"encoding/pem"
	"errors"
	"fmt"
	"io"
	"log"
	"math/big"
	"net/http"
	"net/http/httptest"
	"strconv"
	"sync"
	"time"

	"github.com/nightCode42/plux3/backend/internal/httpx"
	"github.com/nightCode42/plux3/backend/internal/ussd/identity/delegate"
)

// Fault answers one request in place of the delegate. It returns when the response
// is complete.
type Fault func(w http.ResponseWriter, r *http.Request)

// Body answers 200 with body.
func Body(body string) Fault {
	return func(w http.ResponseWriter, _ *http.Request) {
		w.Header().Set("Content-Type", "application/json")
		_, _ = io.WriteString(w, body)
	}
}

// Status answers with an HTTP status and body.
func Status(code int, body string) Fault {
	return func(w http.ResponseWriter, _ *http.Request) {
		w.WriteHeader(code)
		_, _ = io.WriteString(w, body)
	}
}

// Redirect sends the caller to another address.
func Redirect(to string) Fault {
	return func(w http.ResponseWriter, r *http.Request) { http.Redirect(w, r, to, http.StatusTemporaryRedirect) }
}

// Drop closes the connection before a response begins.
func Drop() Fault {
	return func(http.ResponseWriter, *http.Request) { panic(http.ErrAbortHandler) }
}

// Raw writes bytes to the connection in place of an HTTP response and closes it.
func Raw(response string) Fault {
	return func(w http.ResponseWriter, _ *http.Request) {
		conn, _, err := http.NewResponseController(w).Hijack()
		if err != nil {
			return
		}
		_, _ = io.WriteString(conn, response)
		_ = conn.Close()
	}
}

// Hang never answers. It ends when the caller gives up or the server closes.
func Hang() Fault {
	return func(_ http.ResponseWriter, r *http.Request) { <-r.Context().Done() }
}

// ErrRequest is the error of an Answer to a request that does not follow the
// contract. The listener makes the status 400 of it, and 500 of any other.
var ErrRequest = errors.New("delegatetest: the request does not follow the contract")

// Answer makes the reply to a request of a contract.
type Answer func(request []byte) (reply any, err error)

// Listener is what the delegates of every contract have in common: an HTTPS server
// that accepts one client certificate, keeps the requests it got and can be told to
// fail. It is safe for concurrent use.
type Listener struct {
	kind        httpx.Kind
	answer      Answer
	http        *httptest.Server
	certificate tls.Certificate

	mu       sync.Mutex
	faults   map[string][]Fault
	requests map[string][][]byte
}

// NewListener starts a listener; kind is the outbound destination it stands for. The
// caller closes it.
func NewListener(kind httpx.Kind, answer Answer) (*Listener, error) {
	l := &Listener{kind: kind, answer: answer, faults: map[string][]Fault{}, requests: map[string][][]byte{}}
	key, err := ecdsa.GenerateKey(elliptic.P256(), rand.Reader)
	if err != nil {
		return nil, fmt.Errorf("delegatetest: client key: %w", err)
	}
	trusted, err := l.issueClientCertificate(key)
	if err != nil {
		return nil, err
	}
	l.http = httptest.NewUnstartedServer(http.HandlerFunc(l.serve))
	l.http.Config.ErrorLog = log.New(io.Discard, "", 0)
	l.http.TLS = &tls.Config{MinVersion: tls.VersionTLS12, ClientAuth: tls.RequireAndVerifyClientCert, ClientCAs: trusted}
	l.http.StartTLS()
	return l, nil
}

// issueClientCertificate makes the certificate Plux presents, and the pool that
// trusts it and nothing else. TLS checks it against the real clock.
func (l *Listener) issueClientCertificate(key *ecdsa.PrivateKey) (*x509.CertPool, error) {
	now := time.Now()
	template := &x509.Certificate{
		SerialNumber: big.NewInt(1), Subject: pkix.Name{CommonName: "plux"},
		NotBefore: now.Add(-time.Hour), NotAfter: now.Add(24 * time.Hour),
		KeyUsage: x509.KeyUsageDigitalSignature, ExtKeyUsage: []x509.ExtKeyUsage{x509.ExtKeyUsageClientAuth},
	}
	der, err := x509.CreateCertificate(rand.Reader, template, template, &key.PublicKey, key)
	if err != nil {
		return nil, fmt.Errorf("delegatetest: client certificate: %w", err)
	}
	leaf, err := x509.ParseCertificate(der)
	if err != nil {
		return nil, fmt.Errorf("delegatetest: client certificate: %w", err)
	}
	l.certificate = tls.Certificate{Certificate: [][]byte{der}, PrivateKey: key, Leaf: leaf}
	pool := x509.NewCertPool()
	pool.AddCert(leaf)
	return pool, nil
}

// Close stops the server, also when a request hangs.
func (l *Listener) Close() {
	l.http.CloseClientConnections()
	l.http.Close()
}

// Endpoint is the address an app registers.
func (l *Listener) Endpoint() string { return l.http.URL + "/plux" }

// RootPEM is the certificate that verifies the server.
func (l *Listener) RootPEM() []byte {
	return pem.EncodeToMemory(&pem.Block{Type: "CERTIFICATE", Bytes: l.http.Certificate().Raw})
}

// ClientCertificate is the one certificate the server accepts.
func (l *Listener) ClientCertificate() tls.Certificate { return l.certificate }

// Client returns the outbound client an installation would build for the endpoint,
// allowed to reach the loopback interface.
func (l *Listener) Client(timeout time.Duration) (*http.Client, error) {
	config, err := httpx.ClientTLS(httpx.ClientTLSOptions{
		ServerName: "example.com", RootsPEM: l.RootPEM(), Certificate: &l.certificate,
	})
	if err != nil {
		return nil, fmt.Errorf("delegatetest: client TLS: %w", err)
	}
	client, err := httpx.NewClient(httpx.Options{
		Destination: l.kind, Policy: httpx.Policy{AllowLoopback: true}, Timeout: timeout, TLS: config,
	})
	if err != nil {
		return nil, fmt.Errorf("delegatetest: client: %w", err)
	}
	return client, nil
}

// Script makes the next requests of an operation fail, one fault each.
func (l *Listener) Script(op string, faults ...Fault) {
	l.mu.Lock()
	defer l.mu.Unlock()
	l.faults[op] = append(l.faults[op], faults...)
}

// Requests returns the bodies received for an operation, faults included.
func (l *Listener) Requests(op string) [][]byte {
	l.mu.Lock()
	defer l.mu.Unlock()
	out := make([][]byte, 0, len(l.requests[op]))
	for _, body := range l.requests[op] {
		out = append(out, bytes.Clone(body))
	}
	return out
}

// maxRequest is more than any request of a contract takes.
const maxRequest = 1 << 20

func (l *Listener) serve(w http.ResponseWriter, r *http.Request) {
	body, err := io.ReadAll(http.MaxBytesReader(w, r.Body, maxRequest))
	if err != nil {
		http.Error(w, "the request is too large", http.StatusRequestEntityTooLarge)
		return
	}
	var request struct {
		V  int    `json:"v"`
		Op string `json:"op"`
	}
	if json.Unmarshal(body, &request) != nil || request.V != delegate.Version ||
		r.Method != http.MethodPost || r.Header.Get(delegate.VersionHeader) != strconv.Itoa(delegate.Version) {
		http.Error(w, "the request does not follow the contract", http.StatusBadRequest)
		return
	}
	if fault := l.record(request.Op, body); fault != nil {
		r.Body = io.NopCloser(bytes.NewReader(body))
		fault(w, r)
		return
	}
	reply, err := l.answer(body)
	if err != nil {
		status := http.StatusInternalServerError
		if errors.Is(err, ErrRequest) {
			status = http.StatusBadRequest
		}
		http.Error(w, "the delegate failed", status)
		return
	}
	w.Header().Set("Content-Type", "application/json")
	_ = json.NewEncoder(w).Encode(reply)
}

// record keeps a request and takes the next fault of its operation.
func (l *Listener) record(op string, body []byte) Fault {
	l.mu.Lock()
	defer l.mu.Unlock()
	l.requests[op] = append(l.requests[op], body)
	if len(l.faults[op]) == 0 {
		return nil
	}
	next := l.faults[op][0]
	l.faults[op] = l.faults[op][1:]
	return next
}
