// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package egress

import (
	"bufio"
	"context"
	"io"
	"net"
	"net/http"
	"net/netip"
	"testing"
	"time"
)

// startAI runs a proxy whose ai role is `plux-ai` and may use the local
// model at ollama:11434.
func startAI(t *testing.T, tweak func(*Options)) *harness {
	t.Helper()
	h := startProxy(t, func(o *Options) {
		o.AI = AI{ClientName: "plux-ai", PrivateHosts: []string{"ollama:11434", "loop:11434", "meta:11434", "aws:11434", "mixed:11434"}, MaxTunnelDuration: time.Minute}
		if tweak != nil {
			tweak(o)
		}
	})
	h.resolver.names = map[string][]netip.Addr{
		"ollama": addrs(t, "172.18.0.4"), "loop": addrs(t, "127.0.0.1"), "meta": addrs(t, "169.254.169.254"), "aws": addrs(t, "fd00:ec2::254"),
		"mixed": addrs(t, "10.0.0.4", "169.254.0.1"), "other": addrs(t, "172.18.0.9"), "api.example.com": addrs(t, "93.184.216.34"),
	}
	return h
}

// as gives the harness a client certificate with these DNS names.
func (h *harness) as(t *testing.T, dns ...string) {
	t.Helper()
	h.client, _, _ = h.pki.issue(t, t.TempDir(), "client", dns...)
}

// Verifies: AI-040, SEC-105, FN-017.
func TestOnlyTheAIRoleReachesALocalModel_AI_040(t *testing.T) {
	t.Parallel()
	h := startAI(t, nil)
	for _, c := range []struct {
		name             string
		dns              []string
		target, function string
		status           int
	}{
		{"the ai role and its local model", []string{"plux-ai"}, "ollama:11434", "", http.StatusOK},
		{"in capital letters", []string{"plux-ai"}, "OLLAMA:11434", "", http.StatusOK},
		{"the ai role and a public provider", []string{"plux-ai"}, "api.example.com:443", "", http.StatusOK},
		{"another port of the same host", []string{"plux-ai"}, "ollama:22", "", http.StatusForbidden},
		{"another private host", []string{"plux-ai"}, "other:443", "", http.StatusForbidden},
		{"a listed host at loopback", []string{"plux-ai"}, "loop:11434", "", http.StatusForbidden},
		{"a listed host at the metadata service", []string{"plux-ai"}, "meta:11434", "", http.StatusForbidden},
		{"a listed host at the metadata service of AWS over IPv6", []string{"plux-ai"}, "aws:11434", "", http.StatusForbidden},
		{"a listed host with one address that is refused", []string{"plux-ai"}, "mixed:11434", "", http.StatusForbidden},
		{"the function runner", []string{"fnrunner"}, "ollama:11434", testFunction, http.StatusForbidden},
		{"the function runner without its header", []string{"fnrunner"}, "ollama:11434", "", http.StatusBadRequest},
		{"a function behind the certificate of the ai role", []string{"plux-ai"}, "ollama:11434", testFunction, http.StatusForbidden},
		{"a wildcard certificate", []string{"*", "*.svc", "plux-*"}, "ollama:11434", "", http.StatusBadRequest},
	} {
		h.as(t, c.dns...)
		reply, _, _ := h.rawConnect(t, connectRequest(c.target, "*.example.com,ollama,loop,meta,aws,mixed,other", c.function))
		if reply.StatusCode != c.status {
			t.Errorf("%s: %d %s, want %d", c.name, reply.StatusCode, reply.Body, c.status)
		}
	}
	h.as(t, "plux-ai")
	if reply, _, _ := h.rawConnect(t, connectRequest("api.example.com:443", "ollama", "")); reply.StatusCode != http.StatusForbidden {
		t.Errorf("a provider's host is its whole allowlist: %d", reply.StatusCode)
	}

	off := startAI(t, func(o *Options) { o.AI.ClientName = "" })
	off.as(t, "plux-ai", "")
	if reply, _, _ := off.rawConnect(t, connectRequest("ollama:11434", "ollama", "")); reply.StatusCode != http.StatusBadRequest {
		t.Errorf("without a name for it there is no ai role: %d", reply.StatusCode)
	}
}

// Verifies: AI-040.
func TestALocalModelMayThinkForMinutes_AI_040(t *testing.T) {
	t.Parallel()
	h := startAI(t, func(o *Options) { o.IdleTimeout, o.MaxTunnelDuration = 20*time.Millisecond, 40*time.Millisecond })
	h.as(t, "plux-ai")
	client := &http.Client{Transport: h.clientDialer().ModelTransport("ollama")}
	defer client.CloseIdleConnections()

	go func() {
		upstream := <-h.dialer.dialled
		br := bufio.NewReader(upstream)
		if _, err := http.ReadRequest(br); err != nil {
			t.Errorf("the model got no request: %v", err)
		}
		time.Sleep(150 * time.Millisecond)
		_, _ = io.WriteString(upstream, "HTTP/1.1 200 OK\r\nContent-Length: 2\r\n\r\nhi")
	}()
	req, err := http.NewRequestWithContext(context.Background(), http.MethodPost, "http://ollama:11434/v1/chat/completions", nil)
	if err != nil {
		t.Fatal(err)
	}
	resp, err := client.Do(req)
	if err != nil {
		t.Fatal(err)
	}
	defer func() { _ = resp.Body.Close() }()
	if body, err := io.ReadAll(resp.Body); err != nil || string(body) != "hi" {
		t.Errorf("got %q, %v", body, err)
	}
	if got := h.dialer.addresses(); len(got) != 1 || got[0] != net.JoinHostPort("172.18.0.4", "11434") {
		t.Errorf("dialled %v", got)
	}
}

// The address is checked once more when the socket connects.
//
// Verifies: AI-040, SEC-105.
func TestTheDialerOfLocalModelsIsGuarded_AI_040(t *testing.T) {
	t.Parallel()
	h := startAI(t, func(o *Options) { o.Dialer = nil })
	for address, blocked := range map[string]bool{"127.0.0.1:9": true, "169.254.169.254:80": true} {
		if _, err := h.srv.private.dialer.DialContext(context.Background(), "tcp", address); (err != nil) != blocked {
			t.Errorf("%s: %v", address, err)
		}
	}
	if h.srv.opts.Policy.AllowPrivate {
		t.Error("functions must not gain the reach of the ai role")
	}
}
