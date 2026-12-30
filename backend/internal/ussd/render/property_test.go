// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package render

import (
	"math/rand/v2"
	"reflect"
	"regexp"
	"strconv"
	"strings"
	"testing"
	"unicode"

	"github.com/nightCode42/plux3/backend/internal/textrt/screen"
)

var alphabets = [][]string{
	{"a", "b", "e", "é", "€", "{", "?"},
	{"ሀ", "ለ", "መ", "ሠ", "ረ", "፣"},
	{"ب", "تَ", "ثُ", "س", "لّ"},
	{"x", "😀", "👍🏽", "e\u0301", "👨\u200d👩\u200d👧", "🇪🇹", "✈\ufe0f"},
}

func randomText(r *rand.Rand, words int) string {
	alphabet := alphabets[r.IntN(len(alphabets))]
	var out strings.Builder
	for w := range 1 + r.IntN(words) {
		if w > 0 {
			out.WriteString([]string{" ", " ", " ", "\n"}[r.IntN(4)])
		}
		for range 1 + r.IntN(9) {
			out.WriteString(alphabet[r.IntN(len(alphabet))])
		}
	}
	return out.String()
}

func randomScreen(r *rand.Rand) screen.Screen {
	yes := func() bool { return r.IntN(2) == 0 }
	s := screen.Screen{CanBack: yes(), CanHome: yes(), Locale: []string{"en", "am", "ar"}[r.IntN(3)]}
	if yes() {
		s.Title = randomText(r, 3)
	}
	if r.IntN(4) == 0 {
		s.Error = randomText(r, 4)
	}
	for range r.IntN(5) {
		s.Body = append(s.Body, screen.Block{Kind: screen.BlockKind(r.IntN(4)), Text: randomText(r, 30)}) //nolint:gosec // G115: under 4
	}
	switch r.IntN(4) {
	case 0:
		s.Prompt = &screen.Prompt{Kind: screen.PromptChoice, Optional: yes()}
		for range 1 + r.IntN(30) {
			s.Prompt.Choices = append(s.Prompt.Choices, screen.Choice{Label: randomText(r, 8), Selected: r.IntN(9) == 0})
		}
	case 1:
		s.Prompt = &screen.Prompt{Kind: screen.PromptInput, Label: randomText(r, 6), Optional: yes()}
	case 2:
		s.Prompt = &screen.Prompt{Kind: screen.PromptSecret, Label: randomText(r, 6)}
	default:
		s.End = yes()
	}
	return s
}

func squeeze(s string) string {
	return strings.Map(func(c rune) rune {
		if unicode.IsSpace(c) {
			return -1
		}
		return c
	}, s)
}

var option = regexp.MustCompile(`^([0-9]+)\. `)

// Verifies: USSD-015, USSD-016.
func TestRenderProperties_USSD_016(t *testing.T) {
	t.Parallel()
	for seed := range uint64(4) {
		t.Run(strconv.FormatUint(seed, 10), func(t *testing.T) {
			t.Parallel()
			checkScreens(t, rand.New(rand.NewPCG(seed, 2)), 500) //nolint:gosec // G404: a repeatable test
		})
	}
}

func checkScreens(t *testing.T, r *rand.Rand, screens int) {
	t.Helper()
	c := ussd(t)
	for n := range screens {
		s := randomScreen(r)
		b := budget(60+r.IntN(123), 50+r.IntN(31), 1+r.IntN(9))
		parts, err := c.paginate(s, b)
		if err != nil {
			t.Fatalf("screen %d: %v", n, err)
		}
		if again, _ := c.paginate(s, b); !reflect.DeepEqual(parts, again) {
			t.Fatalf("screen %d is not cut the same way twice", n)
		}
		var body strings.Builder
		var numbers []int
		for part, p := range parts {
			encoding, units := measure(p.text())
			if units > b.Chars[encoding] {
				t.Fatalf("screen %d part %d: %d units of %s", n, part, units, encoding)
			}
			here := 0
			for _, content := range p.content {
				for line := range strings.SplitSeq(content, "\n") {
					m := option.FindStringSubmatch(line)
					if m == nil {
						body.WriteString(squeeze(line))
						continue
					}
					number, _ := strconv.Atoi(m[1])
					numbers = append(numbers, number)
					here++
				}
			}
			if here > b.Items {
				t.Fatalf("screen %d part %d: %d options", n, part, here)
			}
		}
		// The public methods cut the screen anew, so they are sampled.
		sample := r.IntN(len(parts))
		got, err := c.Render(s, sample, b)
		if again, _ := c.Render(s, sample, b); err != nil || got != again || got.Body != parts[sample].text() {
			t.Fatalf("screen %d part %d is not deterministic: %v", n, sample, err)
		}
		if encoding, _ := measure(got.Body); encoding != got.Encoding {
			t.Fatalf("screen %d part %d: encoding %s", n, sample, got.Encoding)
		}
		if len(numbers) > 0 {
			number := numbers[r.IntN(len(numbers))]
			in := c.Parse(s, sample, b, strconv.Itoa(number))
			if in.Reply == nil || in.Reply.Kind != screen.ReplyChoice || in.Reply.Index != number-1 {
				t.Fatalf("screen %d part %d: %d parses as %+v", n, sample, number, in)
			}
		}
		want := s.Title + s.Error
		var notices string
		for _, block := range s.Body {
			switch block.Kind {
			case screen.BlockNotice:
				notices += block.Text
			case screen.BlockItem:
				want += "-" + block.Text
			default:
				want += block.Text
			}
		}
		want += notices
		wantOptions := 0
		if s.Prompt != nil {
			want += s.Prompt.Label
			wantOptions = len(s.Prompt.Choices)
		}
		if body.String() != squeeze(want) {
			t.Fatalf("screen %d: text = %q, want %q", n, body.String(), squeeze(want))
		}
		if len(numbers) != wantOptions {
			t.Fatalf("screen %d: %d options, want %d", n, len(numbers), wantOptions)
		}
		for i, number := range numbers {
			if number != i+1 {
				t.Fatalf("screen %d: option %d is numbered %d", n, i+1, number)
			}
		}
	}
}

// Verifies: USSD-016.
func FuzzParse_USSD_016(f *testing.F) {
	for i, sent := range []string{"", "0", "00", "98", "#", "1", "١", "１", "-1", "99999999999999999999", "1234", "ሰላም"} {
		f.Add(sent, sent, i, i*13)
	}
	f.Fuzz(func(t *testing.T, sent, text string, part, size int) {
		c := ussd(t)
		b := budget(size%200, size%90, size%10)
		for _, s := range []screen.Screen{
			{Title: text, Prompt: choices(text, "b"), CanBack: true},
			{Body: []screen.Block{{Text: text}}, Prompt: &screen.Prompt{Kind: screen.PromptSecret, Label: "PIN"}, CanHome: true},
			{Error: text, End: true},
		} {
			in := c.Parse(s, part, b, sent)
			if in.Invalid && in.Reply != nil {
				t.Fatal("invalid with a reply")
			}
			if got, err := c.Render(s, in.Part, b); err == nil {
				if encoding, n := measure(got.Body); n > b.Chars[encoding] {
					t.Fatalf("%d units of %s", n, encoding)
				}
			}
		}
	})
}
