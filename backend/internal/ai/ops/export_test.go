// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package ops

import "github.com/nightCode42/plux3/backend/internal/schema"

// Signatures returns the operations with their required and optional fields.
func Signatures() map[string][2][]string {
	out := map[string][2][]string{}
	for _, s := range signatures {
		out[s.op] = [2][]string{s.required, s.optional}
	}
	return out
}

// Adopt prepares a whole document as the model writes it.
func (e *Editor) Adopt(kind schema.DocumentKind, tree map[string]any) (any, error) {
	return e.adopt(e.project.schemas.kinds[kind], tree, nil)
}
