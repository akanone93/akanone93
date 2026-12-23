// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package session

import (
	"fmt"
	"io"
	"log/slog"
)

const redacted = "session:redacted"

// hidden hides the struct that embeds it from formatted output, logs and JSON.
// Such a struct holds a number or a token, and a debug line that prints one whole
// is the easiest way to leak it (SEC-092).
type hidden struct{}

// Format hides the value from every verb of fmt.
func (hidden) Format(f fmt.State, _ rune) { _, _ = io.WriteString(f, redacted) }

// String hides the value.
func (hidden) String() string { return redacted }

// LogValue hides the value from structured logs.
func (hidden) LogValue() slog.Value { return slog.StringValue(redacted) }

// MarshalJSON hides the value.
func (hidden) MarshalJSON() ([]byte, error) { return []byte(`"` + redacted + `"`), nil }
