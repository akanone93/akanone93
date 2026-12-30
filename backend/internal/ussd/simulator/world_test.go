// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package simulator

import (
	"testing"
	"time"

	"github.com/nightCode42/plux3/backend/internal/plxerr"
	"github.com/nightCode42/plux3/backend/internal/textrt"
)

func codeOf(err error) plxerr.Code {
	c, _ := plxerr.CodeOf(err)
	return c
}

// Verifies: STU-135.
//
// The simulated world reaches nothing: an API and a function are refused, and
// a PIN or an approval is taken without anybody being asked.
func TestTheWorldReachesNothing_STU_135(t *testing.T) {
	t.Parallel()
	w := newWorld(walkTime)
	if _, err := w.Call(t.Context(), textrt.Call{DataSource: "bank"}); codeOf(err) != plxerr.DataSourceUnavailable {
		t.Errorf("a call: %v", err)
	}
	if _, err := w.Invoke(t.Context(), textrt.Invocation{Function: "quote"}); codeOf(err) != plxerr.FunctionNotFound {
		t.Errorf("a function: %v", err)
	}
	if got, err := w.VerifyPIN(t.Context(), "0000"); err != nil || !got.Authenticated {
		t.Errorf("a PIN: %v", err)
	}
	if got, err := w.Approve(t.Context(), textrt.Transaction{}, "0000"); err != nil || got.ChallengeID == "" {
		t.Errorf("an approval: %v", err)
	}
	if err := w.SendSMS(t.Context(), textrt.TemplateSMS{}); err != nil {
		t.Errorf("an SMS: %v", err)
	}
	if first := w.NewID(); !w.Now().Equal(walkTime()) || first == w.NewID() {
		t.Error("the clock is not the given one or an identifier repeats")
	}
}

// The person's data behaves as the real store does: a write holds only for the
// version that was read, and a list is paged in the order of the keys.
func TestTheWorldKeepsRecordsByVersion(t *testing.T) {
	t.Parallel()
	w := newWorld(time.Now)
	s, ctx := w.Store(), t.Context()
	put := func(key string, version int64) (int64, error) {
		return s.Put(ctx, "notes", textrt.Record{Key: key, Version: version})
	}
	for _, key := range []string{"b", "a", "c"} {
		if v, err := put(key, 0); err != nil || v != 1 {
			t.Fatalf("%s: %d, %v", key, v, err)
		}
	}
	if _, err := put("a", 0); codeOf(err) != plxerr.UserDataConflict {
		t.Errorf("a stale write: %v", err)
	}
	if v, err := put("a", 1); err != nil || v != 2 {
		t.Errorf("the next write: %d, %v", v, err)
	}
	if got, err := s.Get(ctx, "notes", "a"); err != nil || got.Version != 2 {
		t.Errorf("read %d, %v", got.Version, err)
	}
	if got, err := s.Get(ctx, "other", "a"); err != nil || got.Version != 0 {
		t.Errorf("another collection has the record: %v", err)
	}
	if got, err := s.List(ctx, "notes", "a", 1); err != nil || len(got) != 1 || got[0].Key != "b" {
		t.Errorf("the page after a: %+v, %v", got, err)
	}
	if err := s.Delete(ctx, "notes", "a", 1); codeOf(err) != plxerr.UserDataConflict {
		t.Errorf("a stale delete: %v", err)
	}
	if err := s.Delete(ctx, "notes", "a", 2); err != nil {
		t.Error(err)
	}
	if err := s.Delete(ctx, "notes", "a", 2); err != nil {
		t.Errorf("deleting what is gone: %v", err)
	}
	if got, err := s.List(ctx, "notes", "", 9); err != nil || len(got) != 2 || got[0].Key != "b" || got[1].Key != "c" {
		t.Errorf("what is left: %+v, %v", got, err)
	}
}

// A cloned world goes its own way: a walk that tries one reply does not change
// what another one sees.
func TestAClonedWorldGoesItsOwnWay(t *testing.T) {
	t.Parallel()
	w := newWorld(walkTime)
	ctx := t.Context()
	if _, err := w.Put(ctx, "notes", textrt.Record{Key: "a"}); err != nil {
		t.Fatal(err)
	}
	if err := w.Save(ctx, textrt.Profile{Locale: "en"}); err != nil {
		t.Fatal(err)
	}
	other := w.clone()
	if err := other.Delete(ctx, "notes", "a", 1); err != nil {
		t.Fatal(err)
	}
	if _, err := other.Put(ctx, "notes", textrt.Record{Key: "b"}); err != nil {
		t.Fatal(err)
	}
	if err := other.Save(ctx, textrt.Profile{Locale: "am"}); err != nil {
		t.Fatal(err)
	}
	got, err := w.List(ctx, "notes", "", 9)
	if err != nil || len(got) != 1 || got[0].Key != "a" {
		t.Errorf("the first world changed: %+v, %v", got, err)
	}
	if p, err := w.Load(ctx); err != nil || p.Locale != "en" {
		t.Errorf("the choices changed: %v", err)
	}
}
