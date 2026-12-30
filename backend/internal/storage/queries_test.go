// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package storage_test

import (
	"os"
	"path/filepath"
	"regexp"
	"testing"
)

// lockingSubquery is a list of rows chosen with a limit and a lock inside the
// condition of a statement.
var lockingSubquery = regexp.MustCompile(`(?is)\bIN\s*\(\s*SELECT\b[^;]*?\bLIMIT\b[^;)]*(?:\([^;)]*\)[^;)]*)*\bFOR\s+UPDATE\b`)

// Verifies: SRV-020.
//
// A statement that takes a batch chooses its rows in a materialised WITH
// clause. PostgreSQL may run a subquery of a condition again for each row, and
// one that locks and skips then finds other rows each time: the statement takes
// more than its batch.
func TestABatchIsChosenOnce_SRV_020(t *testing.T) {
	t.Parallel()
	if !lockingSubquery.MatchString("DELETE FROM a WHERE id IN (\n SELECT id FROM a WHERE d < now()\n LIMIT sqlc.arg(batch)\n FOR UPDATE SKIP LOCKED);") {
		t.Fatal("the pattern does not find what it looks for")
	}
	files, err := filepath.Glob(filepath.Join("queries", "*.sql"))
	if err != nil || len(files) == 0 {
		t.Fatalf("%d query files, %v", len(files), err)
	}
	for _, name := range files {
		text, err := os.ReadFile(name)
		if err != nil {
			t.Fatal(err)
		}
		for _, at := range lockingSubquery.FindAllIndex(text, -1) {
			t.Errorf("%s: a locked batch in a condition: %.80q", name, text[at[0]:])
		}
	}
}
