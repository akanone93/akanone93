// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package messaging

import (
	"strings"
	"testing"
	"time"

	"github.com/nightCode42/plux3/backend/internal/ussd/adapter"
)

// Verifies: CHN-027. A message is counted as the operator bills it.
func TestSegments_CHN_027(t *testing.T) {
	t.Parallel()
	for _, c := range []struct {
		name, text string
		want       int
		encoding   adapter.Encoding
	}{
		{"short", "Paid 100 birr", 1, adapter.EncodingGSM7},
		{"a full one", strings.Repeat("a", 160), 1, adapter.EncodingGSM7},
		{"one more", strings.Repeat("a", 161), 2, adapter.EncodingGSM7},
		{"two full parts", strings.Repeat("a", 306), 2, adapter.EncodingGSM7},
		{"three parts", strings.Repeat("a", 307), 3, adapter.EncodingGSM7},
		{"the extension table takes two", strings.Repeat("€", 81), 2, adapter.EncodingGSM7},
		{"a pair is not parted", strings.Repeat("a", 152) + strings.Repeat("€", 77), 3, adapter.EncodingGSM7},
		{"Amharic", strings.Repeat("ሰ", 70), 1, adapter.EncodingUCS2},
		{"longer Amharic", strings.Repeat("ሰ", 71), 2, adapter.EncodingUCS2},
		{"a surrogate pair is not parted", strings.Repeat("ሰ", 66) + strings.Repeat("😀", 34), 3, adapter.EncodingUCS2},
	} {
		if got, encoding := segments(c.text); got != c.want || encoding != c.encoding {
			t.Errorf("%s: %d segments in encoding %v, want %d in %v", c.name, got, encoding, c.want, c.encoding)
		}
	}
}

// Verifies: USSD-030. Retries spread over more than half an hour and never
// all come at once.
func TestBackoff_USSD_030(t *testing.T) {
	t.Parallel()
	var total time.Duration
	for failed := 1; failed < maxAttempts; failed++ {
		least, most := backoff(failed, 0), backoff(failed, 0.999)
		if least < backoffBase/2 || most <= least || most > 2*least {
			t.Errorf("attempt %d: from %v to %v", failed, least, most)
		}
		total += most
	}
	if total < 30*time.Minute || total > expiry {
		t.Errorf("the retries take %v", total)
	}
}
