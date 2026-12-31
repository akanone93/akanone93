// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package gateway

import (
	"context"
	"encoding/json"
	"errors"
	"testing"

	"github.com/nightCode42/plux3/backend/internal/device"
	"github.com/nightCode42/plux3/backend/internal/plxerr"
)

// Verifies: SEC-037.
// Only an upstream that asks for the keys of the device gets them, from the
// server's record; a server that cannot tell does not call it at all.
func TestAssertionNamesTheKeysOfTheDevice(t *testing.T) {
	t.Parallel()
	f := newFixture(t)
	call := Request{Upstream: "bank", Operation: "balance", Method: "GET", Target: "/accounts/42"}
	proven := func(context.Context, device.Identity) ([]device.ProvenKey, error) {
		return []device.ProvenKey{{Use: device.KeyUseRequest, JKT: "r", Proven: true}, {Use: device.KeyUseConfirmation, JKT: "c"}}, nil
	}

	f.gw.o.Keys = proven
	if _, err := f.call(call, nil); err != nil {
		t.Fatal(err)
	}
	if c := f.claims(f.next().Header.Get(AssertionHeader), AssertionType); c["keys"] != nil {
		t.Errorf("an upstream that does not ask gets %v", c["keys"])
	}

	bank := f.ups["bank"]
	bank.AssertKeys = true
	f.ups["bank"] = bank
	if _, err := f.call(call, nil); err != nil {
		t.Fatal(err)
	}
	got, err := json.Marshal(f.claims(f.next().Header.Get(AssertionHeader), AssertionType)["keys"])
	if err != nil {
		t.Fatal(err)
	}
	if want := `[{"jkt":"r","proven":true,"use":"request"},{"jkt":"c","proven":false,"use":"confirmation"}]`; string(got) != want {
		t.Errorf("keys = %s, want %s", got, want)
	}

	f.gw.o.Keys = func(context.Context, device.Identity) ([]device.ProvenKey, error) {
		return nil, errors.New("no database")
	}
	if _, err := f.call(call, nil); err == nil {
		t.Error("a call went out without the keys that the upstream asks for")
	}
	f.gw.o.Keys = nil
	_, err = f.call(call, nil)
	if code, _ := plxerr.CodeOf(err); code != plxerr.PreconditionFailed {
		t.Errorf("a server without the record: %v", err)
	}
	f.none()
}
