// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package push_test

import (
	"context"
	"fmt"
	"net/http"
	"testing"
	"time"

	"github.com/jackc/pgx/v5"

	"github.com/nightCode42/plux3/backend/internal/push"
	"github.com/nightCode42/plux3/backend/internal/schema/limits"
	"github.com/nightCode42/plux3/backend/internal/storage"
)

type approvalJobs struct{ list []push.ApprovalJob }

func (j *approvalJobs) EnqueueApproval(_ context.Context, _ pgx.Tx, job push.ApprovalJob) error {
	j.list = append(j.list, job)
	return nil
}

func (w *world) approvals(t *testing.T, enabled bool, q push.ApprovalEnqueuer) *push.Service {
	t.Helper()
	svc, err := push.New(push.Options{
		DB: w.db, Crypter: w.crypter, Secrets: w.credentials(t), Approvals: q, Enabled: enabled, HTTP: w.srv.Client(), Limits: limits.Defaults(),
		Endpoints: push.Endpoints{FCMSend: w.srv.URL, FCMToken: w.srv.URL + "/token"},
	})
	if err != nil {
		t.Fatal(err)
	}
	return svc
}

// The named devices, and no others, show a notification in their language that
// says that something waits and nothing of what it is.
//
// Verifies: USSD-028.
func TestNotifyApproval_USSD_028(t *testing.T) {
	t.Parallel()
	w := newWorld(t)
	q := &approvalJobs{}
	svc := w.approvals(t, true, q)
	job := push.ApprovalJob{OrganizationID: w.org, AppID: w.app, EnvironmentID: w.env, Until: time.Now().Add(5 * time.Minute)}
	titles := map[string]string{
		"en-GB": "Confirm an action you started by phone", "de_DE": "Bestätigen Sie eine Aktion, die Sie per Telefon begonnen haben",
		"ar": "أكِّد إجراءً بدأته عبر الهاتف", "am-ET": "በስልክ የጀመሩትን ተግባር ያረጋግጡ", "fr": "Confirm an action you started by phone",
	}
	want := map[string]string{}
	add := func(locale string, named bool) push.Device {
		t.Helper()
		d := w.device(t)
		if err := svc.RegisterToken(t.Context(), d, push.FCM, "token-"+d.DeviceID); err != nil {
			t.Fatal(err)
		}
		w.inTx(t, func(ctx context.Context, tx pgx.Tx) error {
			_, err := tx.Exec(ctx, `UPDATE devices SET locale = $2 WHERE id = $1`, storage.MustUUID(d.DeviceID), locale)
			return err //nolint:wrapcheck // a test
		})
		if named {
			job.DeviceIDs = append(job.DeviceIDs, d.DeviceID)
		}
		return d
	}
	for locale, title := range titles {
		want["token-"+add(locale, true).DeviceID] = title
	}
	add("en", false)
	revoked := add("en", true)
	w.inTx(t, func(ctx context.Context, tx pgx.Tx) error {
		_, err := tx.Exec(ctx, `UPDATE devices SET revoked_at = now() WHERE id = $1`, storage.MustUUID(revoked.DeviceID))
		return err //nolint:wrapcheck // a test
	})
	dead := add("en", true)
	w.codes["token-"+dead.DeviceID] = http.StatusNotFound
	want["token-"+dead.DeviceID] = titles["fr"]

	if err := svc.NotifyApproval(t.Context(), nil, job); err != nil || len(q.list) != 1 {
		t.Fatalf("%d jobs were queued: %v", len(q.list), err)
	}
	before := w.count(t)
	if err := svc.SendApproval(t.Context(), q.list[0]); err != nil {
		t.Fatal(err)
	}
	if len(w.sent) != len(want) {
		t.Fatalf("%d messages were sent, want %d", len(w.sent), len(want))
	}
	for _, m := range w.sent {
		data, _ := m["data"].(map[string]any)
		shown, _ := m["notification"].(map[string]any)
		android, _ := m["android"].(map[string]any)
		if data["plux"] != "approval" || data["app"] != w.app || len(data) != 2 {
			t.Errorf("the data of the message is %v", data)
		}
		if shown["title"] != want[fmt.Sprint(m["token"])] || shown["body"] == "" || len(shown) != 2 {
			t.Errorf("the message shows %v", shown)
		}
		if ttl := android["ttl"]; ttl != "299s" && ttl != "300s" && ttl != "298s" {
			t.Errorf("the message lives for %v", ttl)
		}
	}
	if n := w.count(t); n != before-1 {
		t.Errorf("%d tokens are left of %d, want the dead one gone", n, before)
	}

	// Nothing is sent once nothing waits, and nothing while push is off.
	sent := len(w.sent)
	late := job
	late.Until = time.Now().Add(-time.Second)
	if err := svc.SendApproval(t.Context(), late); err != nil || len(w.sent) != sent {
		t.Errorf("a late notification was sent: %v", err)
	}
	off := w.approvals(t, false, q)
	if err := off.NotifyApproval(t.Context(), nil, job); err != nil || len(q.list) != 1 {
		t.Errorf("a job was queued while push is off: %v", err)
	}
	if err := off.SendApproval(t.Context(), job); err != nil || len(w.sent) != sent {
		t.Errorf("a notification was sent while push is off: %v", err)
	}
	if err := svc.SendApproval(t.Context(), push.ApprovalJob{DeviceIDs: []string{"x"}, Until: job.Until}); err == nil {
		t.Error("a job with a broken device was accepted")
	}
}
