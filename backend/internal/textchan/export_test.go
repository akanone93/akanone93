// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package textchan

import (
	"context"
	"encoding/json"
)

// Opened returns everything a contact's stored session holds, decrypted.
func (e *Engine) Opened(ctx context.Context, c Contact) (string, error) {
	p, err := e.store.place(ctx, c, e.within(c))
	if err != nil {
		return "", err
	}
	r, _, err := e.store.load(ctx, p)
	if err != nil {
		return "", err
	}
	head, err := json.Marshal(r)
	return string(head) + string(r.snapshot), err
}
