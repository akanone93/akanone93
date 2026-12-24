// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

// Package textkeys splits the text-channel key of an app into one key per
// purpose, so that none of them says anything about another (ADR-0125). The
// api role and the server runtimes derive the same keys with it.
package textkeys

import (
	"crypto/hkdf"
	"crypto/sha256"
	"fmt"
)

// Size is the size of a text-channel key and of every key derived from it.
const Size = 32

// Purpose is what a derived key is for.
type Purpose string

// The purposes. Each is the label its key is derived with, so a changed one
// would no longer open what was sealed before.
const (
	// Session seals the state of the sessions (CHN-012).
	Session Purpose = "plux/text-session/v1"
	// NumberHash makes the pseudonyms of phone numbers (USSD-038).
	NumberHash Purpose = "plux/number-hash/v1"
	// UserData is what the keys of hosted user data come from (CHN-016).
	UserData Purpose = "plux/user-data/v1"
	// Messages seals the text and the number of a waiting SMS (USSD-030).
	Messages Purpose = "plux/sms/v1"
	// Pushes seals the number and the parameters of a waiting push (USSD-029).
	Pushes Purpose = "plux/ussd-push/v1"
	// InAppPerson makes the pseudonym of a person who approves actions in the
	// registered app, and InAppAction the hash of such an action (USSD-028).
	InAppPerson Purpose = "plux/inapp-person/v1"
	InAppAction Purpose = "plux/inapp-action/v1"
)

// Derive returns the key of a text-channel key for a purpose.
func Derive(channelKey []byte, p Purpose) ([]byte, error) {
	if len(channelKey) != Size {
		return nil, fmt.Errorf("textkeys: a text-channel key has %d bytes, not %d", len(channelKey), Size)
	}
	out, err := hkdf.Key(sha256.New, channelKey, nil, string(p), Size)
	if err != nil {
		return nil, fmt.Errorf("textkeys: derive a key: %w", err)
	}
	return out, nil
}
