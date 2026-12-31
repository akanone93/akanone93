// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package sessions_test

import (
	"crypto/sha256"
	"encoding/base64"
	"encoding/json"
	"fmt"
	"maps"
	"slices"
	"strconv"
	"strings"
	"testing"
	"testing/fstest"
	"time"

	"github.com/nightCode42/plux3/backend/internal/confirm"
	"github.com/nightCode42/plux3/backend/internal/plxerr"
	"github.com/nightCode42/plux3/backend/internal/ussd/adapter"
	"github.com/nightCode42/plux3/backend/internal/ussd/identity/delegate/delegatetest"
	"github.com/nightCode42/plux3/backend/internal/ussd/sealed"
	"github.com/nightCode42/plux3/backend/internal/ussd/sessions"
)

// The words of the pages that the institution's own gateway writes.
var secretWords = map[string]string{
	"confirm-text.secrets":     "pin",
	"confirm-text.asks":        "enter",
	"confirm-text.ask.view":    "Enter PIN to see this page",
	"confirm-text.act.pay-out": "Pay out",
	"confirm-text.row.amount":  "{v}.",
	"confirm-text.row.payee":   "To {v}.",
	"confirm-text.ask.pay-out": "Enter PIN. 0 Back",
	"confirm-text.more":        "1 Next",
	"confirm.pay-out":          "Pay out",
	"confirm.amount":           "Amount",
	"confirm.payee":            "To",
}

const content = `{"act":"pay_out","ref":"p-1","rows":[{"key":"amount","type":"amount","value":"12.50 ETB"},{"key":"payee","type":"name","value":"Plux"}],"until":"2199-01-01T00:00:00.000Z","v":"1"}`

// withWords turns the pages of a secret on and lets the payment be confirmed by
// its content.
func withWords(t testing.TB, project fstest.MapFS) {
	t.Helper()
	const file = "plugins/vault/plugin.json"
	var doc map[string]any
	if err := json.Unmarshal(project[file].Data, &doc); err != nil {
		t.Fatal(err)
	}
	src := doc["dataSources"].([]any)[0].(map[string]any)
	delete(src, "transaction")
	src["confirmation"] = map[string]any{"content": "/content", "acts": []any{map[string]any{"act": "pay_out", "rows": []any{
		map[string]any{"key": "amount", "type": "amount"}, map[string]any{"key": "payee", "type": "name"},
	}}}}
	doc["types"].([]any)[0].(map[string]any)["fields"] = []any{map[string]any{"name": "content", "type": "string"}}
	put := func(file string, doc any) {
		data, err := json.Marshal(doc)
		if err != nil {
			t.Fatal(err)
		}
		project[file] = &fstest.MapFile{Data: data}
	}
	put(file, doc)
	const page = "plugins/vault/pages/vault.page.json"
	input, _ := json.Marshal(map[string]string{"content": content})
	was := string(project[page].Data)
	project[page].Data = []byte(strings.Replace(was, `{"amount": "5.00", "currency": "ETB", "payee": "Plux"}`, string(input), 1))
	if string(project[page].Data) == was {
		t.Fatal("the page has no payment")
	}
	var keys []any
	messages := map[string]string{}
	for i, name := range slices.Sorted(maps.Keys(secretWords)) {
		id := fmt.Sprintf("01a0c450-6c00-7002-8000-0000000c%04x", i+1)
		key := map[string]any{"id": id, "key": name}
		if strings.Contains(secretWords[name], "{v}") {
			key["args"] = []any{map[string]any{"name": "v", "type": "string"}}
		}
		keys, messages[id] = append(keys, key), secretWords[name]
	}
	put("translations/keys.json", map[string]any{"schemaVersion": "1.0.0", "kind": "translationKeys", "id": "01a0c450-6c00-7001-8000-0000000c0000", "keys": keys})
	put("translations/en.json", map[string]any{"schemaVersion": "1.0.0", "kind": "translations", "id": "01a0c450-6c00-7001-8000-0000000d0000", "locale": "en", "messages": messages})
}

// ownGateway is the institution's own gateway in front of the rig: it takes what
// is typed on the page of a secret, and passes on only the envelope.
type ownGateway struct {
	*rig

	bank *institution
	seq  uint64
	// alter changes what is sealed.
	alter func(*sealed.Binding)
}

const application = "bank-ussd"

func newOwnGateway(t *testing.T) *ownGateway {
	t.Helper()
	bank, option := withInstitution(t)
	server, err := delegatetest.New(delegatetest.Options{Application: application})
	if err != nil {
		t.Fatal(err)
	}
	t.Cleanup(server.Close)
	server.SetAccount(number, delegatetest.Account{PIN: goodPIN, UserID: "cust-8841", Locale: "en", User: map[string]any{"tier": 2}})
	bank.server = server
	g := &ownGateway{bank: bank, rig: newRig(t, option, func(o *sessions.Options) {
		o.Connection = func(id string) sessions.Connection {
			return sessions.Connection{Own: sessions.OwnGateway{Secrets: id == "own"}}
		}
	})}
	g.releases.all[1] = fixture{sequence: 1, words: true}.release(t)
	return g
}

func (g *ownGateway) send(e adapter.Event) {
	g.t.Helper()
	g.seq++
	e.Adapter, e.Session, e.Sequence, e.MSISDN, e.ReceivedAt = "own", "gw-1", g.seq, number, time.Now()
	var err error
	if g.now, err = g.HandleUSSD(g.t.Context(), e); err != nil {
		g.t.Fatal(err)
	}
}

func (g *ownGateway) choose(label string) *ownGateway {
	g.t.Helper()
	for line := range strings.Lines(g.now.Text) {
		if n, rest, _ := strings.Cut(line, " "); strings.TrimSpace(rest) == label {
			if _, err := strconv.Atoi(strings.TrimRight(n, ".)")); err == nil {
				g.send(adapter.Event{Kind: adapter.EventContinue, Text: strings.TrimRight(n, ".)")})
				return g
			}
		}
	}
	g.t.Fatalf("there is no option %q on\n%s", label, g.now.Text)
	return g
}

// secret types a secret on the page the gateway writes.
func (g *ownGateway) secret(pin string) *ownGateway {
	g.t.Helper()
	p := g.now.Secret
	if p == nil {
		g.t.Fatalf("no secret is asked for on\n%s", g.now.Text)
	}
	raw, err := base64.RawURLEncoding.DecodeString(p.Challenge)
	if err != nil || len(raw) != confirm.ChallengeSize {
		g.t.Fatalf("the challenge is %q", p.Challenge)
	}
	shown, err := confirm.Shown{Release: p.Release, Language: p.Language, Lines: confirm.Hash(sha256.Sum256([]byte(g.now.Text)))}.Canonical()
	if err != nil {
		g.t.Fatal(err)
	}
	message := confirm.Signed([confirm.ChallengeSize]byte(raw), []byte(p.Content), shown)
	b := sealed.Binding{Application: application, Session: "gw-1", ID: p.ID, Nonce: p.Nonce, Bound: sha256.Sum256(message[:])}
	if g.alter != nil {
		g.alter(&b)
	}
	envelope, err := sealed.Seal([]byte(pin), g.bank.server.PINKey(), delegatetest.PINKeyID, b)
	if err != nil {
		g.t.Fatal(err)
	}
	text, err := envelope.Canonical()
	if err != nil {
		g.t.Fatal(err)
	}
	g.send(adapter.Event{Kind: adapter.EventContinue, Sealed: &adapter.Sealed{Envelope: string(text), Statement: "typed"}})
	return g
}

func (g *ownGateway) open(t *testing.T) {
	t.Helper()
	g.send(adapter.Event{Kind: adapter.EventBegin, ShortCode: "847", Start: "dialled"})
	g.choose("Vault")
}

func (g *ownGateway) signIn(t *testing.T) {
	t.Helper()
	g.open(t)
	g.choose("Sign in").secret(goodPIN).sees("signed in")
}

// Verifies: USSD-020, USSD-021, USSD-027.
//
// Behind the institution's own gateway the person signs in and pays without this
// server ever having a digit of the secret: not in a log, a metric or the cache.
func TestSecretsOfTheOwnGateway_USSD_021(t *testing.T) {
	t.Parallel()
	g := newOwnGateway(t)
	g.open(t)
	g.sees("Tier 2")
	if g.choose("Pay").sees("not paid"); g.now.Secret != nil {
		t.Error("a secret is asked for although the payment needs a signed-in person")
	}
	g.choose("Sign in").sees("Enter PIN to see this page")
	if p := g.now.Secret; p == nil || p.ID != number[1:] || !strings.Contains(p.Content, `"act":"view"`) {
		t.Fatalf("the page is %+v", p)
	}
	g.secret(wrongPIN).sees("not accepted", "Attempts left", "!PIN", "Try again")
	if g.now.Secret != nil {
		t.Error("a page with a reason asks for a secret")
	}
	g.choose("Try again").sees("Enter PIN to see this page")
	g.secret(goodPIN).sees("signed in", "!not signed in")
	g.choose("Pay").sees("Pay out", "12.50 ETB", "Plux")
	g.secret(goodPIN).sees("paid r-1")
	last := g.bank.calls[len(g.bank.calls)-1]
	if a := last.Approval; a == nil || a.ChallengeID == "" || len(a.Shown) == 0 {
		t.Errorf("the approval is %+v", a)
	}
	if got, want := g.bank.events(), []string{"pin_failed", "pin_verified", "pin_verified", "sensitive_action_approved"}; !slices.Equal(got, want) {
		t.Errorf("the log has %v, want %v", got, want)
	}
	g.silent(number, goodPIN, wrongPIN, "cust-8841")
}

// Verifies: USSD-021.
//
// Nothing but the page's own envelope is a secret: not one for another page or
// nonce, not a second use, and not digits that arrive open.
func TestOnlyThePagesOwnSecretCounts_USSD_021(t *testing.T) {
	t.Parallel()
	for name, alter := range map[string]func(*sealed.Binding){
		"another page":  func(b *sealed.Binding) { b.Bound[0] ^= 1 },
		"another nonce": func(b *sealed.Binding) { b.Nonce = "old" },
		"another app":   func(b *sealed.Binding) { b.Application = "other" },
		"another party": func(b *sealed.Binding) { b.ID = "251900000000" },
	} {
		t.Run(name, func(t *testing.T) {
			t.Parallel()
			g := newOwnGateway(t)
			g.signIn(t)
			g.choose("Pay").alter = alter
			g.secret(goodPIN).sees("not accepted", "!paid r-1")
			if len(g.bank.calls) != 0 {
				t.Error("the payment was sent")
			}
		})
	}
	t.Run("open digits", func(t *testing.T) {
		t.Parallel()
		g := newOwnGateway(t)
		g.signIn(t)
		g.choose("Pay").send(adapter.Event{Kind: adapter.EventContinue, Text: goodPIN})
		if g.now.Secret == nil || len(g.bank.calls) != 0 {
			t.Errorf("open digits led to\n%s", g.now.Text)
		}
		g.send(adapter.Event{Kind: adapter.EventContinue, Text: "0"})
		g.sees("Pay", "!12.50")
	})
}

// Verifies: USSD-025, USSD-027.
//
// The app's limits hold for a content as they do for a transaction, and a refused
// one does not count for the day.
func TestLimitsOfAContent_USSD_025(t *testing.T) {
	t.Parallel()
	g := newOwnGateway(t)
	g.bank.refuse = plxerr.New(plxerr.USSDApprovalInvalid, "no")
	g.signIn(t)
	for range 3 {
		g.choose("Pay").secret(goodPIN).sees("not paid")
	}
	g.bank.refuse = nil
	for range 2 {
		g.choose("Pay").secret(goodPIN).sees("paid r-1")
	}
	g.choose("Pay").secret(goodPIN).sees("not paid")
}
