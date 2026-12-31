// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package securegw

import (
	"bytes"
	"context"
	"crypto/ecdh"
	"crypto/ecdsa"
	"crypto/ed25519"
	"crypto/elliptic"
	"crypto/rand"
	"crypto/sha256"
	"encoding/base64"
	"encoding/json"
	"errors"
	"fmt"
	"log/slog"
	"strings"
	"sync"
	"testing"
	"testing/fstest"
	"time"

	"github.com/prometheus/client_golang/prometheus"

	"github.com/nightCode42/plux3/backend/internal/confirm"
	"github.com/nightCode42/plux3/backend/internal/ussd/adapter"
	"github.com/nightCode42/plux3/backend/internal/ussd/link"
	"github.com/nightCode42/plux3/backend/internal/ussd/sealed"
)

const (
	number  = "+251911223344"
	digit   = "48151623"
	appName = "com.example.archive"
)

var (
	release   = "sha256:" + strings.Repeat("ab", 32)
	challenge = sha256.Sum256([]byte("challenge"))
	noon      = time.Date(2026, 12, 31, 12, 0, 0, 0, time.UTC)
	most      = confirm.Limits{Rows: 12, Bytes: 8192}
)

func pack() confirm.Pack {
	texts := map[string]map[string]confirm.PackText{}
	for key, t := range map[string]string{
		confirm.PageAskKey("archive_delete"): "Enter code. 0 Back", confirm.PageTitleKey("archive_delete"): "Delete archive",
		confirm.PageRowKey("name"): "{v}.", confirm.PageRowKey("note"): "Note {v}.", confirm.PageMoreKey(): "1 Next",
	} {
		texts[key] = map[string]confirm.PackText{"en": {Text: t}}
	}
	return confirm.Pack{Release: release, Languages: []string{"en"}, Texts: texts, Words: map[string]confirm.PackWords{
		"en": {Secrets: []string{"code", "pin"}, Asks: []string{}, Negations: []string{}},
	}}
}

// world plays the operator, the role and the application around a gate.
type world struct {
	t     testing.TB
	gate  *Gate
	app   *ecdh.PrivateKey
	gw    *ecdsa.PrivateKey
	names sealed.Naming
	log   *bytes.Buffer
	reg   *prometheus.Registry

	mu   sync.Mutex
	now  time.Time
	got  []link.Event
	next func(link.Event) (link.Reply, error)
}

func (w *world) Ask(_ context.Context, e link.Event) (link.Reply, error) {
	w.mu.Lock()
	defer w.mu.Unlock()
	if err := e.Check(); err != nil {
		w.t.Errorf("the gate sent %s in another form", e.Kind)
	}
	w.got = append(w.got, e)
	return w.next(e)
}

func files(t testing.TB, key ed25519.PrivateKey, p confirm.Pack) fstest.MapFS {
	t.Helper()
	raw, err := p.Canonical()
	if err != nil {
		t.Fatal(err)
	}
	sig, err := json.Marshal(packSignature{KeyID: "platform", Algorithm: "ed25519", Signature: base64.StdEncoding.EncodeToString(ed25519.Sign(key, confirm.SignedPack(raw)))})
	if err != nil {
		t.Fatal(err)
	}
	return fstest.MapFS{"release.json": {Data: raw}, "release.json.sig": {Data: sig}}
}

func newWorld(t testing.TB) *world {
	t.Helper()
	w := &world{t: t, now: noon, log: &bytes.Buffer{}, reg: prometheus.NewRegistry()}
	w.names = sealed.Naming{Type: sealed.DefaultType, Issuer: "gateway", Audience: []string{"app"}}
	var err error
	if w.app, err = ecdh.P256().GenerateKey(rand.Reader); err != nil {
		t.Fatal(err)
	}
	if w.gw, err = ecdsa.GenerateKey(elliptic.P256(), rand.Reader); err != nil {
		t.Fatal(err)
	}
	signer, err := sealed.NewSigner(w.gw, "gw", w.names)
	if err != nil {
		t.Fatal(err)
	}
	public, private, err := ed25519.GenerateKey(rand.Reader)
	if err != nil {
		t.Fatal(err)
	}
	shelf, err := NewShelf(files(t, private, pack()), map[string]ed25519.PublicKey{"platform": public}, 1<<20)
	if err != nil {
		t.Fatal(err)
	}
	w.next = func(link.Event) (link.Reply, error) { return link.Reply{V: 1, Text: "Archives\n1 Delete"}, nil }
	w.gate, err = New(Options{
		Role: w, Shelf: shelf, Application: appName, Key: w.app.PublicKey(), KeyID: "app", Signer: signer, Content: most,
		Lifetime: 3 * time.Minute, Sessions: 3, Failure: "Service unavailable.", Registry: w.reg,
		Log: slog.New(slog.NewJSONHandler(w.log, nil)),
		Now: func() time.Time { w.mu.Lock(); defer w.mu.Unlock(); return w.now },
	})
	if err != nil {
		t.Fatal(err)
	}
	return w
}

func (w *world) pass(d time.Duration) { w.mu.Lock(); w.now = w.now.Add(d); w.mu.Unlock() }

func (w *world) event(kind adapter.EventKind, session, text string) adapter.Reply {
	w.t.Helper()
	e := adapter.Event{Kind: kind, Adapter: "op", Session: session, MSISDN: number, Text: text}
	if kind == adapter.EventBegin {
		e.ShortCode = "847"
	}
	r, err := w.gate.HandleUSSD(context.Background(), e)
	if err != nil {
		w.t.Fatal(err)
	}
	return r
}

func content(rows ...confirm.Row) confirm.Content {
	return confirm.Content{Act: "archive_delete", Rows: rows, Ref: "arc_1", Until: "2026-12-31T12:05:00.000Z"}
}

func name(v string) confirm.Row { return confirm.Row{Key: "name", Type: confirm.TypeText, Value: v} }

// step is what an honest role sends for a content.
func step(t testing.TB, c confirm.Content) link.Reply {
	t.Helper()
	raw, err := c.Canonical(most)
	if err != nil {
		t.Fatal(err)
	}
	words, err := pack().Page(c, "en")
	if err != nil {
		t.Fatal(err)
	}
	pages, err := confirm.Pages(c, words)
	if err != nil {
		t.Fatal(err)
	}
	return link.Reply{V: 1, Text: strings.Join(pages, "\n"), Step: &link.Step{
		Content: string(raw), Language: "en", Release: release, Challenge: confirm.Hash(challenge), Nonce: "non_1", ID: "pty_1",
	}}
}

// open is the application: it opens the last envelope for a content and the text
// that was sent.
func (w *world) open(c confirm.Content, pages []string) (string, error) {
	last := w.got[len(w.got)-1]
	if last.Sealed == nil {
		return "", errors.New("nothing was sealed")
	}
	claim, err := sealed.Verify(last.Sealed.Statement, &w.gw.PublicKey, "gw", w.names, w.now, time.Second)
	if err != nil || claim.Kind != sealed.KindSecret || claim.Session != last.Session || claim.Hash != sha256.Sum256([]byte(last.Sealed.Envelope)) {
		return "", fmt.Errorf("the statement: %w", err)
	}
	raw, err := c.Canonical(most)
	if err != nil {
		return "", err
	}
	shown, err := confirm.Shown{Release: release, Language: "en", Lines: confirm.Hash(confirm.PageLines(pages))}.Canonical()
	if err != nil {
		return "", err
	}
	signed := confirm.Signed(challenge, raw, shown)
	e, err := sealed.Parse([]byte(last.Sealed.Envelope))
	if err != nil {
		return "", err
	}
	secret, err := sealed.Open(e, w.app, sealed.Binding{Application: appName, Session: last.Session, ID: "pty_1", Nonce: "non_1", Bound: sha256.Sum256(signed[:])})
	return string(secret), err
}

// nothingLeaked searches everything that leaves the gate for the digits.
func (w *world) nothingLeaked() {
	w.t.Helper()
	sent, err := json.Marshal(w.got)
	if err != nil {
		w.t.Fatal(err)
	}
	families, err := w.reg.Gather()
	if err != nil {
		w.t.Fatal(err)
	}
	for what, s := range map[string]string{"the link": string(sent), "the log": w.log.String(), "the metrics": fmt.Sprint(families)} {
		if strings.Contains(s, digit) {
			w.t.Errorf("%s holds the digits", what)
		}
	}
	for _, s := range w.gate.sessions {
		if strings.Contains(fmt.Sprintf("%+v %+v", s.last, s.secret), digit) {
			w.t.Error("the state of a session holds the digits")
		}
	}
}

// Verifies: USSD-020, USSD-021, SEC-092.
func TestSecretIsSealed_USSD_021(t *testing.T) {
	t.Parallel()
	w := newWorld(t)
	if r := w.event(adapter.EventBegin, "s1", ""); r.Text != "Archives\n1 Delete" || r.End {
		t.Fatalf("an ordinary page came as %+v", r)
	}
	claim, err := sealed.Verify(w.got[0].Start, &w.gw.PublicKey, "gw", w.names, w.now, time.Second)
	if err != nil || claim.Kind != sealed.KindStart || claim.Hash != sha256.Sum256([]byte(number)) || claim.Session != w.got[0].Session {
		t.Fatalf("the statement of the start: %+v, %v", claim, err)
	}
	c := content(name("Reports 2024"))
	want := step(t, c)
	w.next = func(link.Event) (link.Reply, error) { return want, nil }
	if r := w.event(adapter.EventContinue, "s1", "1"); r.Text != "Delete archive Reports 2024. Enter code. 0 Back" {
		t.Fatalf("the page of the secret: %q", r.Text)
	}
	w.next = func(link.Event) (link.Reply, error) { return link.Reply{V: 1, Text: "Deleted.", End: true}, nil }
	before := len(w.got)
	for _, wrong := range []string{digit + "99999", "12", "delete " + digit} {
		if r := w.event(adapter.EventContinue, "s1", wrong); r.Text != want.Text {
			t.Errorf("a reply that is no secret got %q", r.Text)
		}
	}
	if len(w.got) != before {
		t.Error("a reply that is no secret reached the role")
	}
	if r := w.event(adapter.EventContinue, "s1", digit); r.Text != "Deleted." || !r.End {
		t.Fatalf("the answer: %+v", r)
	}
	if got, err := w.open(c, []string{want.Text}); got != digit {
		t.Errorf("the application reads %q, %v", got, err)
	}
	if _, err := w.open(content(name("Reports 2025")), []string{want.Text}); !errors.Is(err, sealed.ErrOpen) {
		t.Errorf("the envelope opens for another content: %v", err)
	}
	if _, err := w.open(c, []string{want.Text + " "}); !errors.Is(err, sealed.ErrOpen) {
		t.Errorf("the envelope opens for another text: %v", err)
	}
	sent := len(w.got)
	if r := w.event(adapter.EventContinue, "s1", digit); r.Text != "Deleted." || len(w.got) != sent {
		t.Error("a second delivery was not answered from the first")
	}
	w.nothingLeaked()
}

// Verifies: USSD-021.
func TestPageOfTheRoleIsChecked_USSD_021(t *testing.T) {
	t.Parallel()
	c := content(name("Reports 2024"))
	for reason, change := range map[string]func(*link.Reply){
		"page_differs":         func(r *link.Reply) { r.Text = strings.Replace(r.Text, "2024", "2023", 1) },
		"release_not_approved": func(r *link.Reply) { r.Step.Release = "sha256:" + strings.Repeat("cd", 32) },
		"words_missing":        func(r *link.Reply) { r.Step.Language = "de" },
		"content_form":         func(r *link.Reply) { r.Step.Content += " " },
		"asks_for_a_secret":    func(r *link.Reply) { r.Step = nil },
		"content_expired": func(r *link.Reply) {
			r.Step.Content = strings.Replace(r.Step.Content, "12:05", "11:55", 1)
		},
	} {
		w := newWorld(t)
		w.event(adapter.EventBegin, "s1", "")
		bad := step(t, c)
		change(&bad)
		w.next = func(link.Event) (link.Reply, error) { return bad, nil }
		if r := w.event(adapter.EventContinue, "s1", "1"); r.Text != "Service unavailable." || !r.End {
			t.Errorf("%s: the phone got %+v", reason, r)
		}
		if !strings.Contains(w.log.String(), `"reason":"`+reason+`"`) {
			t.Errorf("%s: the log says %s", reason, w.log)
		}
		if last := w.got[len(w.got)-1]; last.Kind != link.Abort {
			t.Errorf("%s: the role was told %s", reason, last.Kind)
		}
		// The session is over: digits typed now go nowhere.
		sent := len(w.got)
		w.pass(time.Second)
		w.event(adapter.EventContinue, "s1", digit)
		if len(w.got) != sent {
			t.Errorf("%s: a reply after the end reached the role", reason)
		}
		w.nothingLeaked()
	}
}

// Verifies: USSD-021.
func TestTwoPagesAndBack_USSD_021(t *testing.T) {
	t.Parallel()
	w := newWorld(t)
	w.event(adapter.EventBegin, "s1", "")
	c := content(name(strings.Repeat("a", 100)), confirm.Row{Key: "note", Type: confirm.TypeText, Value: strings.Repeat("b", 80)})
	want := step(t, c)
	pages := strings.Split(want.Text, "\n")
	if len(pages) != 2 {
		t.Fatal("the content does not need two pages")
	}
	w.next = func(link.Event) (link.Reply, error) { return want, nil }
	if r := w.event(adapter.EventContinue, "s1", "1"); r.Text != pages[0] {
		t.Fatalf("the first page: %q", r.Text)
	}
	sent := len(w.got)
	if r := w.event(adapter.EventContinue, "s1", digit); r.Text != pages[0] || len(w.got) != sent {
		t.Error("digits on the first page were taken")
	}
	w.pass(repeatWindow)
	if r := w.event(adapter.EventContinue, "s1", "1"); r.Text != pages[1] {
		t.Fatalf("the second page: %q", r.Text)
	}
	w.event(adapter.EventContinue, "s1", digit)
	if got, err := w.open(c, pages); got != digit {
		t.Errorf("the application reads %q, %v", got, err)
	}
	// The next page asks again, and the person goes back.
	w.next = func(link.Event) (link.Reply, error) { return link.Reply{V: 1, Text: "Archives"}, nil }
	w.pass(repeatWindow)
	w.event(adapter.EventContinue, "s1", "0")
	if last := w.got[len(w.got)-1]; last.Kind != link.Continue || last.Text != "0" {
		t.Errorf("going back told the role %s %q", last.Kind, last.Text)
	}
	w.nothingLeaked()
}

// Verifies: USSD-021.
func TestTooManyTriesEndTheSession_USSD_021(t *testing.T) {
	t.Parallel()
	w := newWorld(t)
	w.event(adapter.EventBegin, "s1", "")
	want := step(t, content(name("a")))
	w.next = func(link.Event) (link.Reply, error) { return want, nil }
	w.event(adapter.EventContinue, "s1", "1")
	var r adapter.Reply
	for i := range maxTries + 1 {
		r = w.event(adapter.EventContinue, "s1", "wrong"+strings.Repeat("x", i))
	}
	if !r.End {
		t.Error("the page is shown for ever")
	}
}

// Verifies: USSD-021.
// The history of a session that this process has lost may hold a secret.
func TestHistoryIsNeverPassedOn_USSD_021(t *testing.T) {
	t.Parallel()
	w := newWorld(t)
	r, err := w.gate.HandleUSSD(context.Background(), adapter.Event{
		Kind: adapter.EventContinue, Adapter: "op", Session: "lost", MSISDN: number, ShortCode: "847", Text: digit, History: "1*" + digit,
	})
	if err != nil || r.End || w.got[0].Kind != link.Begin || w.got[0].SubCode != "" {
		t.Errorf("%+v, %v, %s %q", r, err, w.got[0].Kind, w.got[0].SubCode)
	}
	w.nothingLeaked()
}

// Verifies: USSD-020.
func TestSessions_USSD_020(t *testing.T) {
	t.Parallel()
	w := newWorld(t)
	if r := w.event(adapter.EventContinue, "nobody", "1"); !r.End || len(w.got) != 0 {
		t.Error("a session that never began reached the role")
	}
	for _, s := range []string{"a", "b", "c", "d"} {
		if r := w.event(adapter.EventBegin, s, ""); r.End != (s == "d") {
			t.Errorf("session %s: %+v", s, r)
		}
	}
	first := w.got[0].Session
	if len(first) < 30 || first == w.got[1].Session {
		t.Error("the ID of a session can be guessed")
	}
	w.event(adapter.EventEnd, "a", "")
	if last := w.got[len(w.got)-1]; last.Kind != link.End || last.Session != first {
		t.Errorf("the end told the role %s", last.Kind)
	}
	w.pass(repeatWindow + time.Second)
	w.event(adapter.EventBegin, "a", "")
	if last := w.got[len(w.got)-1]; last.Kind != link.Begin || last.Session == first {
		t.Error("an operator's ID that is used again continues the old session")
	}
	w.pass(4 * time.Minute)
	if r := w.event(adapter.EventBegin, "d", ""); r.End {
		t.Error("sessions that are over keep their room")
	}
	w.next = func(link.Event) (link.Reply, error) { return link.Reply{}, errors.New("no answer") }
	if r := w.event(adapter.EventContinue, "d", "1"); !r.End || r.Text != "Service unavailable." {
		t.Errorf("without the role the phone got %+v", r)
	}
}

func TestSessionsInParallel(t *testing.T) {
	t.Parallel()
	w := newWorld(t)
	w.gate.o.Sessions = 1000
	var wg sync.WaitGroup
	for i := range 50 {
		wg.Go(func() {
			s := fmt.Sprint("s", i%10)
			_, _ = w.gate.HandleUSSD(context.Background(), adapter.Event{Kind: adapter.EventBegin, Adapter: "op", Session: s, MSISDN: number, ShortCode: "847"})
			_, _ = w.gate.HandleUSSD(context.Background(), adapter.Event{Kind: adapter.EventContinue, Adapter: "op", Session: s, MSISDN: number, Text: fmt.Sprint(i)})
		})
	}
	wg.Wait()
	begun := 0
	for _, e := range w.got {
		if e.Kind == link.Begin {
			begun++
		}
	}
	if begun != 10 {
		t.Errorf("%d sessions began, not 10", begun)
	}
}

// Verifies: USSD-021.
func TestShelfTakesOnlyWhatIsSigned_USSD_021(t *testing.T) {
	t.Parallel()
	public, private, err := ed25519.GenerateKey(rand.Reader)
	if err != nil {
		t.Fatal(err)
	}
	keys := map[string]ed25519.PublicKey{"platform": public}
	good := files(t, private, pack())
	s, err := NewShelf(good, keys, 1<<20)
	if err != nil {
		t.Fatal(err)
	}
	silent := pack()
	silent.Words = map[string]confirm.PackWords{"en": {Secrets: []string{}, Asks: []string{}, Negations: []string{}}}
	_, stranger, err := ed25519.GenerateKey(rand.Reader)
	if err != nil {
		t.Fatal(err)
	}
	bare := files(t, private, pack())
	delete(bare, "release.json.sig")
	changed := files(t, private, pack())
	changed["release.json"].Data = bytes.Replace(changed["release.json"].Data, []byte("Delete"), []byte("Accept"), 1)
	for name, f := range map[string]fstest.MapFS{
		"no pack": {}, "no signature": bare, "a changed word": changed, "another key": files(t, stranger, pack()), "no word for a secret": files(t, private, silent),
	} {
		if _, err := NewShelf(f, keys, 1<<20); err == nil {
			t.Errorf("%s: taken", name)
		}
		s.files = f
		if err := s.Reload(); err == nil {
			t.Errorf("%s: taken later", name)
		}
		if _, ok := s.pack(release); !ok {
			t.Errorf("%s: the shelf lost what it had", name)
		}
	}
	if _, err := NewShelf(good, keys, 10); err == nil {
		t.Error("a pack that is too large is taken")
	}
}

func TestNewRefusesAnIncompleteGateway(t *testing.T) {
	t.Parallel()
	w := newWorld(t)
	for name, change := range map[string]func(*Options){
		"no role":                 func(o *Options) { o.Role = nil },
		"no key":                  func(o *Options) { o.Key = nil },
		"no failure text":         func(o *Options) { o.Failure = "" },
		"a failure text with PIN": func(o *Options) { o.Failure = "Wrong PIN" },
		"a secret of one digit":   func(o *Options) { o.Shortest, o.Longest = 1, 4 },
	} {
		o := w.gate.o
		o.Registry = prometheus.NewRegistry()
		change(&o)
		if _, err := New(o); err == nil {
			t.Errorf("%s: taken", name)
		}
	}
}
