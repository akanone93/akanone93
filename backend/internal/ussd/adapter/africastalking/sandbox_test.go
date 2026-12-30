// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package africastalking_test

import (
	"context"
	"os"
	"testing"
	"time"

	"github.com/nightCode42/plux3/backend/internal/httpx"
	"github.com/nightCode42/plux3/backend/internal/ussd/adapter"
	"github.com/nightCode42/plux3/backend/internal/ussd/adapter/africastalking"
)

// The provider's public sandbox, with the user name it gives to every account
// there.
const (
	sandboxURL  = "https://api.sandbox.africastalking.com"
	sandboxUser = "sandbox"
)

// The sandbox accepts one SMS. The test runs only with a key of the sandbox in
// PLUX_AT_SANDBOX_API_KEY and a number in PLUX_AT_SANDBOX_NUMBER, as in the
// nightly workflow. USSD cannot be automated there: a person dials in the
// provider's web simulator, with `plux ussd adapters test`.
//
// Verifies: USSD-006.
func TestSandboxSMS_USSD_006(t *testing.T) {
	t.Parallel()
	key := os.Getenv("PLUX_AT_SANDBOX_API_KEY")
	if key == "" {
		t.Skip("PLUX_AT_SANDBOX_API_KEY is not set: nothing is sent to the sandbox")
	}
	number := os.Getenv("PLUX_AT_SANDBOX_NUMBER")
	if number == "" {
		t.Fatal("PLUX_AT_SANDBOX_NUMBER is not set")
	}
	client, err := httpx.NewClient(httpx.Options{Destination: httpx.KindUSSDProvider})
	if err != nil {
		t.Fatal(err)
	}
	cfg := config()
	cfg.Values = map[string]string{"username": sandboxUser, "baseUrl": sandboxURL}
	cfg.Secrets["apiKey"], cfg.Client = key, client
	a, err := africastalking.New(cfg, africastalking.Options{})
	if err != nil {
		t.Fatal(err)
	}
	ctx, cancel := context.WithTimeout(context.Background(), 30*time.Second)
	defer cancel()
	id, err := a.SendSMS(ctx, adapter.SMS{MSISDN: number, Text: "Plux sandbox check"})
	if err != nil {
		t.Fatal(err) // no error of the adapter holds the number, the text or the key
	}
	if id == "" {
		t.Error("the sandbox took the message without an ID")
	}
}
