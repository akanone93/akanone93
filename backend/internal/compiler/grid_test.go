// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: Apache-2.0

package compiler

import (
	"strings"
	"testing"

	"github.com/nightCode42/plux3/backend/internal/plxerr"
)

// Verifies: WGT-012, CMP-011.
// A grid with neither a column count nor a maximum column width cannot be
// drawn on the device, so it is a compile error at the widget.
func TestGridNeedsAColumnCountOrExtent(t *testing.T) {
	t.Parallel()
	for name, c := range map[string]struct {
		props string
		ok    bool
	}{
		"neither":      {``, false},
		"a null count": {`, "crossAxisCount": null`, false},
		"a count":      {`, "crossAxisCount": 2`, true},
		"a max extent": {`, "maxCrossAxisExtent": 160`, true},
	} {
		props := `{"items": {"$expr": "[1, 2]"}` + c.props + `}`
		grid := `[{"id": "%ID%", "type": "GridView", "props": ` + props + `,
			"slots": {"item": {"id": "%ID%", "type": "Text", "props": {"data": "cell"}}}}]`
		res := compileFS(a11yProject(t, "standard", "#000000", "#FFFFFF", grid))
		found := false
		for _, d := range res.Diagnostics {
			found = found || d.Code == plxerr.MissingRequiredProp && strings.Contains(d.Message, "crossAxisCount or maxCrossAxisExtent")
		}
		if found == c.ok || c.ok && res.Diagnostics.HasErrors() {
			t.Errorf("%s: reported %v\n%s", name, found, list(res.Diagnostics))
		}
	}
}
