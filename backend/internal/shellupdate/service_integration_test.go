// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package shellupdate_test

import (
	"context"
	"testing"
	"testing/fstest"

	"github.com/jackc/pgx/v5"

	"github.com/nightCode42/plux3/backend/internal/governancetest"
	"github.com/nightCode42/plux3/backend/internal/plxerr"
	"github.com/nightCode42/plux3/backend/internal/shellupdate"
)

// appJSON is a draft that holds only an app document.
type appJSON string

func (a appJSON) DraftFiles(context.Context, pgx.Tx, string) (fstest.MapFS, error) {
	return fstest.MapFS{"app.json": {Data: []byte(a)}}, nil
}

type queue struct{}

func (queue) Enqueue(context.Context, pgx.Tx, shellupdate.Job) error { return nil }

// Verifies: USSD-035.
// An app without the Flutter channel gets no project; once the setting is
// removed it does, and nothing else about the draft has to change.
func TestGenerate_USSD_035(t *testing.T) {
	t.Parallel()
	cases := []struct {
		name, doc string
		refused   bool
	}{
		{"ussd only", `{"channels":{"ussd":{"flutter":false}}}`, true},
		{"setting removed", `{"channels":{"ussd":{}}}`, false},
		{"both channels", `{"channels":{"ussd":{"flutter":true}}}`, false},
		{"no channels", `{}`, false},
	}
	for _, c := range cases {
		t.Run(c.name, func(t *testing.T) {
			t.Parallel()
			w := governancetest.New(t)
			s, err := shellupdate.New(shellupdate.Options{
				DB: w.DB, Audit: w.Log, IDs: w.Gen, Queue: queue{}, Drafts: appJSON(c.doc), Now: w.Clock,
			})
			if err != nil {
				t.Fatal(err)
			}
			_, err = s.Generate(context.Background(), w.Owner, w.App, "production", "production", shellupdate.FormatZip)
			if c.refused {
				if code, ok := plxerr.CodeOf(err); !ok || code != plxerr.ChannelNotPublishable {
					t.Fatalf("Generate = %v, want %s", err, plxerr.ChannelNotPublishable)
				}
			} else if err != nil {
				t.Fatalf("Generate = %v", err)
			}
		})
	}
}
