// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package gateway

import (
	"crypto/ecdsa"
	"crypto/rand"
	"crypto/sha256"
	"encoding/base64"
	"encoding/json"
	"net/http"
	"strings"
	"testing"
	"time"

	"github.com/nightCode42/plux3/backend/internal/confirm"
	"github.com/nightCode42/plux3/backend/internal/plxerr"
)

// archiveRelease is the digest of the bundle that said the words.
var archiveRelease = "sha256:" + strings.Repeat("0a1b2c3d", 8)

// archiveFixture is a fixture whose upstream deletes archives, which a person
// confirms by a content.
func archiveFixture(t *testing.T) *fixture {
	t.Helper()
	f := newFixture(t)
	up := f.ups["bank"]
	up.Operations = append(up.Operations, Operation{
		Name: "delete", Methods: []string{"POST"}, PathPrefix: "/deletions",
		Confirmation: &Confirmation{Content: "/order/content"},
	})
	f.ups["bank"] = up
	return f
}

// archive is the canonical content of "Delete archive", open for a while.
func (f *fixture) archive(open time.Duration) []byte {
	f.t.Helper()
	c := confirm.Content{
		Act: "archive_delete", Ref: "arc_1", Until: f.clock.Now().Add(open).UTC().Format("2006-01-02T15:04:05.000Z"),
		Rows: []confirm.Row{
			{Key: "name", Type: confirm.TypeText, Value: "Reports 2024"},
			{Key: "files", Type: confirm.TypeNumber, Value: "1284"},
			{Key: "state", Type: confirm.TypeCode, Value: "in_use"},
		},
	}
	raw, err := c.Canonical(contentLimits(f.limits))
	if err != nil {
		f.t.Fatal(err)
	}
	return raw
}

func (f *fixture) shown(language string) []byte {
	f.t.Helper()
	raw, err := confirm.Shown{Release: archiveRelease, Language: language, Lines: confirm.Hash(sha256.Sum256([]byte("Delete archive")))}.Canonical()
	if err != nil {
		f.t.Fatal(err)
	}
	return raw
}

// signContent signs as the device does.
func (f *fixture) signContent(challenge, content, shown []byte) []byte {
	f.t.Helper()
	message := confirm.Signed([32]byte(challenge), content, shown)
	digest := sha256.Sum256(message[:])
	r, s, err := ecdsa.Sign(rand.Reader, f.scaKey, digest[:])
	if err != nil {
		f.t.Fatal(err)
	}
	return append(r.FillBytes(make([]byte, 32)), s.FillBytes(make([]byte, 32))...)
}

// deletion is a call that carries a content, before a test changes it.
type deletion struct {
	content, shown, signature []byte
	challenge                 Challenge
}

func (f *fixture) deletion() deletion {
	f.t.Helper()
	d := deletion{content: f.archive(time.Hour), shown: f.shown("en")}
	var err error
	if d.challenge, err = f.gw.CreateChallenge(f.t.Context(), f.dev, "bank", "delete", d.content); err != nil {
		f.t.Fatal(err)
	}
	d.signature = f.signContent(d.challenge.Bytes, d.content, d.shown)
	return d
}

func (d deletion) request() Request {
	return Request{
		Upstream: "bank", Operation: "delete", Method: "POST", Target: "/deletions",
		Header: http.Header{"Content-Type": {"application/json"}}, ChallengeID: d.challenge.ID, Signature: d.signature, Shown: d.shown,
	}
}

func orderOf(content []byte) []byte {
	raw, err := json.Marshal(map[string]any{"order": map[string]any{"content": string(content)}})
	if err != nil {
		panic(err)
	}
	return raw
}

// Verifies: SEC-027, SEC-028, SEC-032.
// A content that the person confirmed is forwarded as they confirmed it, and
// the application learns the hash of the content and what they had before them.
func TestConfirmedContentIsForwarded(t *testing.T) {
	t.Parallel()
	f := archiveFixture(t)
	d := f.deletion()
	if _, err := f.call(d.request(), orderOf(d.content)); err != nil {
		t.Fatal(err)
	}
	got := f.next()
	if string(got.Body) != string(orderOf(d.content)) {
		t.Errorf("the upstream received %q", got.Body)
	}
	sca, _ := f.claims(got.Header.Get(AssertionHeader), AssertionType)["sca"].(map[string]any)
	sum := sha256.Sum256(d.content)
	if sca["cid"] != d.challenge.ID || sca["sh"] != base64.RawURLEncoding.EncodeToString(sum[:]) {
		t.Errorf("sca = %v", sca)
	}
	shown, _ := sca["shown"].(map[string]any)
	if shown["rel"] != archiveRelease || shown["lang"] != "en" || shown["lines"] == "" {
		t.Errorf("shown = %v", shown)
	}
	if _, err := f.call(d.request(), orderOf(d.content)); code(err) != plxerr.SCAChallengeInvalid {
		t.Errorf("the same challenge again: %v", err)
	}
}

// Verifies: SEC-027, SEC-028, SEC-032.
// One changed byte of the content, the language or the release, and anything
// else that was not signed, is refused before the upstream hears of it.
func TestConfirmedContentRefusals(t *testing.T) {
	t.Parallel()
	for _, tt := range []struct {
		name string
		do   func(f *fixture, d deletion) error
		want plxerr.Code
	}{
		{"another content in the body", func(f *fixture, d deletion) error {
			_, err := f.call(d.request(), orderOf([]byte(strings.Replace(string(d.content), "1284", "1285", 1))))
			return err
		}, plxerr.SCADynamicLinkingMismatch},
		{"no content in the body", func(f *fixture, d deletion) error {
			_, err := f.call(d.request(), []byte(`{"order":{}}`))
			return err
		}, plxerr.SCADynamicLinkingMismatch},
		{"a body that is not strict JSON", func(f *fixture, d deletion) error {
			_, err := f.call(d.request(), []byte(`{"order":{},"order":{}}`))
			return err
		}, plxerr.SCADynamicLinkingMismatch},
		{"another language", func(f *fixture, d deletion) error {
			d.shown = f.shown("de")
			_, err := f.call(d.request(), orderOf(d.content))
			return err
		}, plxerr.SCASignatureInvalid},
		{"another release", func(f *fixture, d deletion) error {
			d.shown = []byte(strings.Replace(string(d.shown), "0a1b", "0a1c", 1))
			_, err := f.call(d.request(), orderOf(d.content))
			return err
		}, plxerr.SCASignatureInvalid},
		{"what was shown in another form", func(f *fixture, d deletion) error {
			d.shown = append(d.shown, ' ')
			d.signature = f.signContent(d.challenge.Bytes, d.content, d.shown)
			_, err := f.call(d.request(), orderOf(d.content))
			return err
		}, plxerr.SCASignatureInvalid},
		{"nothing said about what was shown", func(f *fixture, d deletion) error {
			d.shown = nil
			_, err := f.call(d.request(), orderOf(d.content))
			return err
		}, plxerr.SCASignatureInvalid},
		{"a signature of the form of a transaction", func(f *fixture, d deletion) error {
			d.signature = f.signTransaction(d.challenge, d.content)
			_, err := f.call(d.request(), orderOf(d.content))
			return err
		}, plxerr.SCASignatureInvalid},
		{"a device without a key", func(f *fixture, d deletion) error {
			delete(f.keys, "dev-1")
			_, err := f.call(d.request(), orderOf(d.content))
			return err
		}, plxerr.SCASignatureInvalid},
		{"no challenge", func(f *fixture, d deletion) error {
			d.challenge.ID = ""
			_, err := f.call(d.request(), orderOf(d.content))
			return err
		}, plxerr.SCAChallengeInvalid},
		{"another device", func(f *fixture, d deletion) error {
			f.keys["dev-2"] = f.keys["dev-1"]
			f.dev.DeviceID = "dev-2"
			_, err := f.call(d.request(), orderOf(d.content))
			return err
		}, plxerr.SCAChallengeInvalid},
		{"a transaction that says what was shown", func(f *fixture, d deletion) error {
			c := f.challenge()
			r := transfer(c, f.signTransaction(c, []byte(summaryJSON)))
			r.Shown = d.shown
			_, err := f.call(r, []byte(payment))
			return err
		}, plxerr.SCASignatureInvalid},
		{"a content that has ended", func(f *fixture, _ deletion) error {
			_, err := f.gw.CreateChallenge(f.t.Context(), f.dev, "bank", "delete", f.archive(0))
			return err
		}, plxerr.SCAChallengeInvalid},
		{"a content in another form", func(f *fixture, d deletion) error {
			_, err := f.gw.CreateChallenge(f.t.Context(), f.dev, "bank", "delete", append(d.content, ' '))
			return err
		}, plxerr.InvalidFormat},
		{"a summary in the place of a content", func(f *fixture, _ deletion) error {
			_, err := f.gw.CreateChallenge(f.t.Context(), f.dev, "bank", "delete", []byte(summaryJSON))
			return err
		}, plxerr.InvalidFormat},
		{"a challenge for a device without a key", func(f *fixture, d deletion) error {
			delete(f.keys, "dev-1")
			_, err := f.gw.CreateChallenge(f.t.Context(), f.dev, "bank", "delete", d.content)
			return err
		}, plxerr.PreconditionFailed},
	} {
		t.Run(tt.name, func(t *testing.T) {
			t.Parallel()
			f := archiveFixture(t)
			if err := tt.do(f, f.deletion()); code(err) != tt.want {
				t.Fatalf("error = %v (code %d), want %d", err, code(err), tt.want)
			}
			f.none()
		})
	}
}

// Verifies: SEC-027.
// A challenge never outlives the content, and a call after the end is refused
// although its challenge is unused.
func TestContentEndsItsChallenge(t *testing.T) {
	t.Parallel()
	f := archiveFixture(t)
	content, shown := f.archive(time.Minute), f.shown("en")
	c, err := f.gw.CreateChallenge(t.Context(), f.dev, "bank", "delete", content)
	if err != nil {
		t.Fatal(err)
	}
	if end := f.clock.Now().Add(time.Minute); c.ExpiresAt.After(end) {
		t.Errorf("the challenge ends at %v, the content at %v", c.ExpiresAt, end)
	}
	f.clock.Advance(time.Minute)
	d := deletion{content: content, shown: shown, challenge: c, signature: f.signContent(c.Bytes, content, shown)}
	if _, err := f.call(d.request(), orderOf(content)); code(err) != plxerr.SCAChallengeInvalid {
		t.Errorf("after the end: %v", err)
	}
	f.none()
}

// Verifies: SEC-028, USSD-027.
// A session of a text channel confirms a content with the approval of its
// institution, which covers what a phone would have signed: the challenge, the
// content and the pages that were shown.
func TestTextSessionConfirmsAContent_USSD_027(t *testing.T) {
	t.Parallel()
	bound := func(c Challenge, content, shown []byte) []byte {
		m := confirm.Signed([confirm.ChallengeSize]byte(c.Bytes), content, shown)
		return m[:]
	}
	for _, tt := range []struct {
		name string
		// change alters the call that would be accepted.
		change func(f *textFixture, c Challenge, r *Request, body *[]byte)
		want   plxerr.Code
	}{
		{name: "what was approved", change: func(*textFixture, Challenge, *Request, *[]byte) {}},
		{"another content in the body", func(f *textFixture, _ Challenge, _ *Request, body *[]byte) {
			*body = orderOf(f.archive(30 * time.Minute))
		}, plxerr.SCADynamicLinkingMismatch},
		{"other pages than the approved ones", func(f *textFixture, _ Challenge, r *Request, _ *[]byte) {
			r.Shown = f.shown("am")
		}, plxerr.USSDApprovalInvalid},
		{"nothing about the pages", func(_ *textFixture, _ Challenge, r *Request, _ *[]byte) { r.Shown = nil }, plxerr.SCASignatureInvalid},
		{"no approval", func(_ *textFixture, _ Challenge, r *Request, _ *[]byte) { r.Approval = nil }, plxerr.USSDApprovalInvalid},
		{"a signature beside the approval", func(_ *textFixture, _ Challenge, r *Request, _ *[]byte) {
			r.Signature = make([]byte, SignatureSize)
		}, plxerr.USSDApprovalInvalid},
		{"an approval of the content alone", func(f *textFixture, c Challenge, r *Request, _ *[]byte) {
			r.Approval = f.approve(f.approver, "bank-1", c.ID, c.Summary, f.clock.Now())
		}, plxerr.USSDApprovalInvalid},
		{"an approval of another challenge", func(f *textFixture, c Challenge, r *Request, _ *[]byte) {
			other := c
			other.Bytes = make([]byte, confirm.ChallengeSize)
			r.Approval = f.approve(f.approver, "bank-1", c.ID, bound(other, c.Summary, r.Shown), f.clock.Now())
		}, plxerr.USSDApprovalInvalid},
		{"an old approval", func(f *textFixture, c Challenge, r *Request, _ *[]byte) {
			r.Approval = f.approve(f.approver, "bank-1", c.ID, bound(c, c.Summary, r.Shown), f.clock.Now().Add(-time.Hour))
		}, plxerr.USSDApprovalInvalid},
	} {
		t.Run(tt.name, func(t *testing.T) {
			t.Parallel()
			f := newTextFixture(t)
			up := f.ups["bank"]
			up.Assurance = ""
			up.Operations = append(up.Operations, Operation{Name: "delete", Methods: []string{"POST"}, Confirmation: &Confirmation{Content: "/order/content"}})
			f.ups["bank"] = up
			who := f.session(nil)
			content, shown := f.archive(time.Hour), f.shown("en")
			c, err := f.gw.CreateChallengeFor(t.Context(), who, "bank", "delete", content)
			if err != nil {
				t.Fatal(err)
			}
			d := deletion{content: content, shown: shown, challenge: c}
			r, body := d.request(), orderOf(content)
			r.Signature, r.Approval = nil, f.approve(f.approver, "bank-1", c.ID, bound(c, content, shown), f.clock.Now())
			tt.change(f, c, &r, &body)
			if err := f.callAs(who, r, body); code(err) != tt.want {
				t.Fatalf("error = %v (code %d), want %d", err, code(err), tt.want)
			}
			if tt.want != 0 {
				f.none()
				return
			}
			if err := f.callAs(who, r, body); code(err) != plxerr.SCAChallengeInvalid {
				t.Errorf("the same approval again: %v", err)
			}
		})
	}
}
