// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package push

import (
	"context"
	"errors"
	"fmt"
	"log/slog"
	"strings"
	"time"

	"github.com/jackc/pgx/v5"
	"github.com/jackc/pgx/v5/pgtype"

	"github.com/nightCode42/plux3/backend/internal/plxerr"
	"github.com/nightCode42/plux3/backend/internal/storage"
	"github.com/nightCode42/plux3/backend/internal/storage/dbgen"
)

// ApprovalMarker is the value of the "plux" key of the message that says that an
// action waits for the person in the app (USSD-028).
const ApprovalMarker = "approval"

// ApprovalJob asks the worker to tell the devices of a person that an action
// waits for them. It is a job of its own, so that a process of the previous
// version cannot take it for a push to a whole environment.
type ApprovalJob struct {
	OrganizationID string   `json:"organizationId"`
	AppID          string   `json:"appId"`
	EnvironmentID  string   `json:"environmentId"`
	DeviceIDs      []string `json:"deviceIds"`
	// Until is when nothing waits any more; a provider delivers nothing after it.
	Until time.Time `json:"until"`
}

// Kind names the job.
func (ApprovalJob) Kind() string { return "push.approval" }

// ApprovalEnqueuer adds an ApprovalJob in the caller's transaction.
type ApprovalEnqueuer interface {
	EnqueueApproval(ctx context.Context, tx pgx.Tx, job ApprovalJob) error
}

// Text is what a notification shows.
type Text struct{ Title, Body string }

// approvalTexts are the notification by language. A lock screen shows it to
// anybody, so it names no amount, no payee and no number.
var approvalTexts = map[string]Text{
	"en": {"Confirm an action you started by phone", "Open the app to check it."},
	"de": {"Bestätigen Sie eine Aktion, die Sie per Telefon begonnen haben", "Öffnen Sie die App, um sie zu prüfen."},
	"ar": {"أكِّد إجراءً بدأته عبر الهاتف", "افتح التطبيق للتحقق منه."},
	"am": {"በስልክ የጀመሩትን ተግባር ያረጋግጡ", "ለማየት መተግበሪያውን ይክፈቱ።"},
}

// approvalText is the notification in the language of a device, or in English.
func approvalText(locale string) Text {
	language, _, _ := strings.Cut(strings.ReplaceAll(locale, "_", "-"), "-")
	if t, ok := approvalTexts[strings.ToLower(language)]; ok {
		return t
	}
	return approvalTexts["en"]
}

// NotifyApproval queues the notification of a person's devices in the
// transaction that keeps the action. It does nothing while push is off: the app
// finds the action when it is opened.
func (s *Service) NotifyApproval(ctx context.Context, tx pgx.Tx, job ApprovalJob) error {
	if !s.o.Enabled || s.o.Approvals == nil || len(job.DeviceIDs) == 0 {
		return nil
	}
	if err := s.o.Approvals.EnqueueApproval(ctx, tx, job); err != nil {
		return fmt.Errorf("push.NotifyApproval: %w", err)
	}
	return nil
}

// SendApproval notifies the devices of a job. As with Send, a device that is not
// reached is logged and not tried again.
func (s *Service) SendApproval(ctx context.Context, job ApprovalJob) error {
	if !s.o.Enabled || !s.o.Now().Before(job.Until) {
		return nil
	}
	ids := make([]pgtype.UUID, len(job.DeviceIDs))
	for i, id := range job.DeviceIDs {
		var err error
		if ids[i], err = storage.UUID(id); err != nil {
			return plxerr.New(plxerr.InvalidFormat, "a device identifier is not valid")
		}
	}
	env, err := storage.UUID(job.EnvironmentID)
	if err != nil {
		return plxerr.New(plxerr.InvalidFormat, "the environment identifier is not valid")
	}
	var rows []dbgen.ListApprovalPushTokensRow
	if err := s.o.DB.InTx(ctx, storage.Tenant{OrganizationID: job.OrganizationID}, func(ctx context.Context, tx pgx.Tx) error {
		var err error
		rows, err = dbgen.New(tx).ListApprovalPushTokens(ctx, dbgen.ListApprovalPushTokensParams{EnvironmentID: env, Devices: ids})
		return err //nolint:wrapcheck // one statement
	}); err != nil {
		return fmt.Errorf("push.SendApproval: %w", err)
	}
	at := SendJob{OrganizationID: job.OrganizationID, AppID: job.AppID, EnvironmentID: job.EnvironmentID}
	var dead []pgtype.UUID
	for _, row := range rows {
		text := approvalText(row.Locale)
		err := s.sendOne(ctx, at, row.DevicePushToken, Message{AppID: job.AppID, Marker: ApprovalMarker, Text: &text, Until: job.Until})
		switch {
		case err == nil:
		case errors.Is(err, ErrTokenInvalid):
			dead = append(dead, row.DevicePushToken.DeviceID)
		default:
			s.o.Log.WarnContext(ctx, "a notification of an approval was not delivered", slog.String("environment", job.EnvironmentID), slog.Any("error", err))
		}
	}
	return s.deleteTokens(ctx, job.OrganizationID, dead)
}
