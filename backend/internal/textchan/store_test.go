// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package textchan_test

import (
	"context"
	"errors"
	"fmt"
	"slices"
	"strings"
	"testing"
	"time"
	"unicode/utf16"

	"github.com/nightCode42/plux3/backend/internal/plxerr"
	"github.com/nightCode42/plux3/backend/internal/schema/limits"
	"github.com/nightCode42/plux3/backend/internal/textchan"
	"github.com/nightCode42/plux3/backend/internal/textchan/testchan"
	"github.com/nightCode42/plux3/backend/internal/textchan/textchantest"
)

// TestSealedRecord_CHN_012 changes and moves records in the cache. None of
// them opens.
//
// Verifies: CHN-012.
func TestSealedRecord_CHN_012(t *testing.T) {
	t.Parallel()
	b := newBench(t, &textchantest.App{}, nil)
	b.toPIN("s")
	key := b.cache.find(t, "text:")
	raw, _, err := b.cache.Cache.Get(t.Context(), key)
	if err != nil {
		t.Fatal(err)
	}
	put := func(key string, value []byte) {
		t.Helper()
		if err := b.cache.Set(t.Context(), key, value, time.Minute); err != nil {
			t.Fatal(err)
		}
	}
	refused := func(what string, e *textchan.Engine, c textchan.Contact) {
		t.Helper()
		text, err := e.Handle(t.Context(), c)
		if code, _ := plxerr.CodeOf(err); code != plxerr.TextSessionStateUnavailable || !text.End {
			t.Fatalf("%s: got %q, %v", what, text.Body, err)
		}
	}
	for i := range raw {
		changed := slices.Clone(raw)
		changed[i] ^= 1
		put(key, changed)
		refused(fmt.Sprintf("byte %d changed", i), b.Engine, step("s", 4, pin))
	}
	for _, n := range []int{0, 1, 3, 12, 20, len(raw) - 1} {
		put(key, raw[:n])
		refused(fmt.Sprintf("cut to %d bytes", n), b.Engine, step("s", 4, pin))
	}
	refusedEnd, err := b.Handle(t.Context(), over("s", textchan.End))
	if err == nil {
		t.Errorf("a record that does not open was ended: %+v", refusedEnd)
	}
	put(key, raw)
	b.sees(step("s", 4, pin), "Sent 50", 0)

	// The record of one session in the place of another: of the same app, of
	// another environment, and of another channel.
	for _, c := range []textchan.Contact{
		{Session: "other", Environment: "e"},
		{Session: "s", Environment: "staging"},
	} {
		c.Kind, c.Organization, c.App, c.Sequence = textchan.Begin, "o", "a", 1
		fresh := newBench(t, &textchantest.App{}, nil)
		fresh.sees(c, "1=Terms", 0)
		if err := fresh.cache.Set(t.Context(), fresh.cache.find(t, "text:"), raw, time.Minute); err != nil {
			t.Fatal(err)
		}
		c.Kind, c.Sequence, c.Sent = textchan.Step, 4, pin
		refused("a record of another session", fresh.Engine, c)
	}
	put(strings.Replace(key, "text:test:", "text:letters:", 1), raw)
	second := textchantest.NewEngine(t, textchan.Options{Channel: letters{}, Cache: b.cache, Now: b.clock.now})
	refused("a record of another channel", second, step("s", 4, pin))
}

// TestCacheFailure_CHN_012 has every call of the cache fail in turn, alone
// and with all that follow. A contact either gets its true text or a notice
// that ends the session, and a reply is applied at most once.
//
// Verifies: CHN-012, CHN-014.
func TestCacheFailure_CHN_012(t *testing.T) {
	t.Parallel()
	contacts := []textchan.Contact{begin("s"), step("s", 2, "2"), step("s", 3, "50"), step("s", 4, pin), over("s", textchan.End)}
	session := func(t *testing.T, fails func(n int) bool) (texts []textchan.Text, errs []error, b *bench, calls int) {
		b = newBench(t, &textchantest.App{}, map[limits.Key]int64{limits.UssdResponseBudget: 1000, limits.UssdAPIBudget: 1})
		b.sees(begin("before"), "1=Terms", 0)
		before := b.cache.calls
		b.cache.fails = func(n int) bool { return fails(n - before) }
		for _, c := range contacts {
			text, err := b.Handle(t.Context(), c)
			texts, errs = append(texts, text), append(errs, err)
		}
		return texts, errs, b, b.cache.calls - before
	}
	right, _, _, calls := session(t, func(int) bool { return false })
	if calls < 20 {
		t.Fatalf("%d calls of the cache; the test does not see them", calls)
	}
	check := func(t *testing.T, fails func(n int) bool) {
		t.Parallel()
		texts, errs, b, _ := session(t, fails)
		failed := false
		for i, c := range contacts {
			code, _ := plxerr.CodeOf(errs[i])
			closed := code == plxerr.TextSessionStateUnavailable ||
				// The claim of the contact before could not be given back.
				code == plxerr.ResponseBudgetExceeded ||
				failed && code == plxerr.TextSessionUnknown
			switch {
			case errs[i] == nil && (failed || texts[i] == right[i]):
				// After a contact that was refused before it changed anything
				// the state is whole, should the gateway go on.
			case closed && (texts[i].End || c.Kind == textchan.End):
				failed = true
			default:
				t.Fatalf("contact %d got %q, %v", i, texts[i].Body, errs[i])
			}
			if errs[i] != nil && strings.Contains(errs[i].Error(), "text:") {
				t.Fatalf("an error names a key: %v", errs[i])
			}
		}
		if b.app.Starts() > 2 || strings.Count(b.app.Replied(), textchantest.PagePIN) > 1 {
			t.Fatalf("%d starts, replies on %q", b.app.Starts(), b.app.Replied())
		}
	}
	for n := 1; n <= calls; n++ {
		t.Run(fmt.Sprintf("only call %d", n), func(t *testing.T) { check(t, func(i int) bool { return i == n }) })
		t.Run(fmt.Sprintf("from call %d", n), func(t *testing.T) { check(t, func(i int) bool { return i >= n }) })
	}
}

// TestUncertainWrite_CHN_012 loses the answer to the write of a step that has
// run. The repeated delivery must not run it again.
//
// Verifies: CHN-012, CHN-014, USSD-019.
func TestUncertainWrite_CHN_012(t *testing.T) {
	t.Parallel()
	b := newBench(t, &textchantest.App{}, nil)
	b.sees(begin("s"), "1=Terms", 0)
	b.sees(step("s", 2, "2"), "P:Amount", 0)
	// Read, claim, read again, extend the person's session, write.
	write := b.cache.calls + 5
	b.cache.fails = func(n int) bool { return n == write }
	b.sees(step("s", 3, "50"), notice(textchan.NoticeUnavailable), plxerr.TextSessionStateUnavailable)
	b.sees(step("s", 3, "50"), notice(textchan.NoticeExpired), plxerr.TextSessionUnknown)
	if b.app.Replied() != "menu amount" {
		t.Fatalf("replies on %q", b.app.Replied())
	}
	b.told(textchantest.Unfinished("50"))
}

// TestNothingSecretIsKept_CHN_012 looks for what was typed, the gateway's
// session and the person in the cache, the opened record and the log.
//
// Verifies: CHN-012, SEC-092.
func TestNothingSecretIsKept_CHN_012(t *testing.T) {
	t.Parallel()
	b := newBench(t, &textchantest.App{}, nil)
	const session = "gw-4471"
	b.toPIN(session)
	c := step(session, 0, pin+"x")
	c.Sent = pin
	before, err := b.Opened(t.Context(), c)
	if err != nil || !strings.Contains(before, `"Amount":"50"`) {
		t.Fatalf("the opened record is %q, %v", before, err)
	}
	b.sees(c, "Sent 50", 0)
	after, err := b.Opened(t.Context(), c)
	if err != nil || strings.Contains(after, `"Amount"`) {
		t.Fatalf("a session that is over keeps its state: %q, %v", after, err)
	}
	seen := before + after + b.logs.String() + fmt.Sprintf("%v %+v %#v", c, c, c)
	for _, key := range b.cache.keys {
		value, _, err := b.cache.Cache.Get(t.Context(), key)
		if err != nil {
			t.Fatal(err)
		}
		if strings.Contains(string(value), "person-1") || strings.Contains(string(value), "50") && strings.Contains(string(value), "Sent") {
			t.Errorf("the value of a key is in the clear")
		}
		seen += key + string(value)
	}
	for _, secret := range []string{pin, session} {
		if strings.Contains(seen, secret) {
			t.Errorf("%d characters that identify the person are kept", len(secret))
		}
	}
}

// TestExpiry_CHN_012 lets the lifetime run out: it counts from the last step.
//
// Verifies: CHN-012.
func TestExpiry_CHN_012(t *testing.T) {
	t.Parallel()
	lifetime := time.Duration(limits.Defaults().Get(limits.UssdSessionLifetime)) * time.Millisecond
	b := newBench(t, &textchantest.App{}, nil)
	b.sees(begin("s"), "1=Terms", 0)
	b.clock.advance(lifetime - time.Second)
	b.sees(step("s", 2, "2"), "P:Amount", 0)
	b.clock.advance(lifetime - time.Second)
	b.sees(step("s", 3, "50"), "P:PIN", 0)
	b.clock.advance(lifetime)
	b.sees(step("s", 4, pin), notice(textchan.NoticeExpired), plxerr.TextSessionUnknown)
	b.sees(begin("s"), "1=Terms", 0)

	// A cache that still has the record, as Valkey may for a second, does
	// not bring it back.
	key := b.cache.find(t, "text:")
	raw, _, err := b.cache.Cache.Get(t.Context(), key)
	if err != nil {
		t.Fatal(err)
	}
	b.clock.advance(lifetime)
	if err := b.cache.Set(t.Context(), key, raw, time.Hour); err != nil {
		t.Fatal(err)
	}
	b.sees(step("s", 2, "2"), notice(textchan.NoticeExpired), plxerr.TextSessionUnknown)
	b.sees(begin("s"), "1=Terms", 0)
}

// TestStateSize_CHN_012 has an app whose state outgrows the limit. The step
// is over, so its text says so, also to the repeated delivery.
//
// Verifies: CHN-012, LIM-001.
func TestStateSize_CHN_012(t *testing.T) {
	t.Parallel()
	b := newBench(t, &textchantest.App{Padding: 2000}, map[limits.Key]int64{limits.UssdSessionStateBytes: 2000})
	b.sees(begin("s"), notice(textchan.NoticeUnavailable), plxerr.TextSessionStateUnavailable)
	b.sees(begin("s"), notice(textchan.NoticeUnavailable), 0)
	if b.app.Starts() != 1 {
		t.Errorf("%d starts", b.app.Starts())
	}
}

// badKeys returns keys that cannot be used.
type badKeys struct {
	textchantest.Keys
	key []byte
	err error
}

func (k badKeys) SessionKey(context.Context, string, string) ([]byte, string, error) {
	return k.key, "k1", k.err
}

// TestKeys_CHN_012 goes without a key of the app: there is no other.
//
// Verifies: CHN-012.
func TestKeys_CHN_012(t *testing.T) {
	t.Parallel()
	for _, keys := range []badKeys{{err: errors.New("the key service is down")}, {key: []byte("short")}} {
		e := textchantest.NewEngine(t, textchan.Options{Channel: testchan.Channel{}, Keys: keys})
		for _, c := range []textchan.Contact{begin("s"), step("s", 2, "1"), over("s", textchan.End)} {
			if _, err := e.Handle(t.Context(), c); !errors.Is(err, plxerr.Sentinel(plxerr.TextSessionStateUnavailable)) {
				t.Errorf("%s: %v", c.Kind, err)
			}
		}
	}
}

// TestNotice_USSD_019 checks that each of the engine's own texts exists in
// both languages and fits one screen.
//
// Verifies: USSD-019.
func TestNotice_USSD_019(t *testing.T) {
	t.Parallel()
	set := limits.Defaults()
	seen := map[string]bool{}
	for kind := textchan.NoticeUnavailable; kind <= textchan.NoticeInvalid; kind++ {
		en, am := textchan.Notice(kind, "en"), textchan.Notice(kind, "am")
		if int64(len(en)) > set.Get(limits.UssdScreenCharsGsm) || int64(len(utf16.Encode([]rune(am)))) > set.Get(limits.UssdScreenCharsUnicode) {
			t.Errorf("notice %d does not fit a screen", kind)
		}
		if en == am || seen[en] || seen[am] {
			t.Errorf("notice %d repeats another", kind)
		}
		seen[en], seen[am] = true, true
		for locale, want := range map[string]string{"am-ET": am, "AM_et": am, "": en, "fr": en, "amh": en} {
			if textchan.Notice(kind, locale) != want {
				t.Errorf("notice %d in %q is in the wrong language", kind, locale)
			}
		}
	}
}
