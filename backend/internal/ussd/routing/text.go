// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package routing

import (
	"encoding/json"
	"fmt"
	"strings"
	"unicode"
	"unicode/utf8"

	"golang.org/x/text/language"

	"github.com/nightCode42/plux3/backend/internal/plxerr"
)

// maxLabel bounds a menu entry and a menu's title: a longer one would leave
// no room for the others on the screen. It is a form and not a capacity limit.
const maxLabel = 60

// texts checks a text by language and encodes it for storage, with each
// language tag in its canonical form. A text is one line without control
// characters, because it is put into a screen as it is.
func texts(what string, in map[string]string, most int64) ([]byte, error) {
	out := make(map[string]string, len(in))
	for tag, text := range in {
		t, err := language.Parse(tag)
		if err != nil {
			return nil, plxerr.New(plxerr.InvalidFormat, "%s has %q, which is not a BCP 47 language tag", what, tag)
		}
		canonical := t.String()
		if _, twice := out[canonical]; twice {
			return nil, plxerr.New(plxerr.InvalidFormat, "%s has two texts for %s", what, canonical)
		}
		if strings.TrimSpace(text) == "" || !utf8.ValidString(text) || strings.ContainsFunc(text, unicode.IsControl) {
			return nil, plxerr.New(plxerr.InvalidFormat, "%s in %s is one line of text", what, canonical)
		}
		if int64(utf8.RuneCountInString(text)) > most {
			return nil, plxerr.New(plxerr.LimitExceeded, "%s in %s is at most %d characters", what, canonical, most)
		}
		out[canonical] = text
	}
	data, err := json.Marshal(out)
	if err != nil {
		return nil, fmt.Errorf("routing: encode %s: %w", what, err)
	}
	return data, nil
}

// textMap decodes a stored text; nil when it has no language.
func textMap(data []byte) (map[string]string, error) {
	var out map[string]string
	if err := json.Unmarshal(data, &out); err != nil {
		return nil, fmt.Errorf("routing: decode a stored text: %w", err)
	}
	if len(out) == 0 {
		return nil, nil
	}
	return out, nil
}
