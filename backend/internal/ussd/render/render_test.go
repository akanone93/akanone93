// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package render

import (
	"errors"
	"slices"
	"strings"
	"testing"
	"unicode/utf8"

	"github.com/nightCode42/plux3/backend/internal/textrt/screen"
)

func choices(labels ...string) *screen.Prompt {
	p := &screen.Prompt{Kind: screen.PromptChoice}
	for _, l := range labels {
		p.Choices = append(p.Choices, screen.Choice{Label: l})
	}
	return p
}

// Verifies: USSD-015.
func TestRenderLayout_USSD_015(t *testing.T) {
	t.Parallel()
	body := []screen.Block{
		{Kind: screen.BlockNotice, Text: "Mind the fee."},
		{Text: "First\n\n  second \r\n"},
		{Kind: screen.BlockItem, Text: "one"},
		{Text: " \n "},
	}
	tests := []struct {
		name string
		s    screen.Screen
		want string
	}{
		{"all lines in order", screen.Screen{
			Title: "Title", Error: "Wrong.", Body: body, CanBack: true, CanHome: true,
			Prompt: &screen.Prompt{Kind: screen.PromptInput, Label: "Amount", Hint: "ETB", Optional: true},
		}, "Title\nWrong.\nFirst\nsecond\n- one\nMind the fee.\nAmount (ETB)\n# Skip\n0 Back\n00 Main menu"},
		{"a label of the app", screen.Screen{Title: "T", CanBack: true, Labels: map[string]string{"back": "Previous"}}, "T\n0 Previous"},
		{"an unknown language", screen.Screen{Title: "T", CanBack: true, Locale: "fr-FR"}, "T\n0 Back"},
		{"a language prefix", screen.Screen{Title: "T", CanBack: true, Locale: "am-Ethi-ET"}, "T\n0 ተመለስ"},
		{"a label over two lines", screen.Screen{Prompt: choices("a\nb")}, "1. a b"},
		{"nothing at all", screen.Screen{}, ""},
	}
	for _, tt := range tests {
		t.Run(tt.name, func(t *testing.T) {
			t.Parallel()
			got, err := ussd(t).Render(tt.s, 0, budget(182, 80, 8))
			if err != nil || got.Body != tt.want || got.More {
				t.Errorf("Render = %q, %v, %v; want %q", got.Body, got.More, err, tt.want)
			}
		})
	}
}

// Verifies: USSD-016.
func TestRenderSplitting_USSD_016(t *testing.T) {
	t.Parallel()
	family := "👨\u200d👩\u200d👧"
	tests := []struct {
		name string
		s    screen.Screen
		b    [3]int
		want []string
	}{
		{
			"after a line before a word",
			screen.Screen{Body: []screen.Block{{Text: "aaaa bbbb\ncccc dddd eeee"}}},
			[3]int{22, 22, 8},
			[]string{"aaaa bbbb\n98 More", "cccc dddd eeee\n0 Back"},
		},
		{
			"inside a long word",
			screen.Screen{Body: []screen.Block{{Text: strings.Repeat("x", 20)}}},
			[3]int{18, 18, 8},
			[]string{"xxxxxxxxxx\n98 More", "xxxxxxxxxx\n0 Back"},
		},
		{
			"between clusters",
			screen.Screen{Body: []screen.Block{{Text: strings.Repeat(family, 4)}}},
			[3]int{25, 25, 8},
			[]string{family + family + "\n98 More", family + family + "\n0 Back"},
		},
		{
			"never inside a surrogate pair",
			screen.Screen{Body: []screen.Block{{Text: strings.Repeat("😀", 10)}}},
			[3]int{17, 17, 8},
			[]string{"😀😀😀😀\n98 More", "😀\n98 More\n0 Back"},
		},
		{
			"a title short enough is repeated",
			screen.Screen{Title: "Ab", Body: []screen.Block{{Text: "cccccccccc dddddddddd eeeeeeeeee ffffffffff"}}},
			[3]int{29, 29, 8},
			[]string{"Ab\ncccccccccc\n98 More", "Ab\ndddddddddd\n98 More\n0 Back"},
		},
		{
			"items per part",
			screen.Screen{Prompt: choices("a", "b", "c")},
			[3]int{100, 100, 2},
			[]string{"1. a\n2. b\n98 More", "3. c\n0 Back"},
		},
		{
			"a long option is shortened",
			screen.Screen{Prompt: choices(strings.Repeat("a", 30))},
			[3]int{16, 16, 8},
			[]string{"1. aaaaaaaaaa..."},
		},
		{
			"a long option before others",
			screen.Screen{Prompt: choices(strings.Repeat("ሀ", 30), "b")},
			[3]int{20, 20, 8},
			[]string{"1. ሀሀሀሀሀሀሀሀ…\n98 More", "2. b\n0 Back"},
		},
	}
	for _, tt := range tests {
		t.Run(tt.name, func(t *testing.T) {
			t.Parallel()
			var got []string
			for _, text := range renderAll(t, ussd(t), tt.s, budget(tt.b[0], tt.b[1], tt.b[2])) {
				if _, n := measure(text.Body); n > tt.b[0] || !utf8.ValidString(text.Body) {
					t.Errorf("part %q has %d units", text.Body, n)
				}
				got = append(got, text.Body)
			}
			if len(got) > len(tt.want) {
				got = got[:len(tt.want)]
			}
			if !slices.Equal(got, tt.want) {
				t.Errorf("parts = %q, want %q", got, tt.want)
			}
		})
	}
}

// Verifies: USSD-016.
func TestRenderBudgetTooSmall_USSD_016(t *testing.T) {
	t.Parallel()
	tests := []struct {
		name string
		s    screen.Screen
		n    int
	}{
		{"no budget", screen.Screen{Title: "T"}, 0},
		{"controls alone", screen.Screen{Title: "Title", CanBack: true, CanHome: true}, 10},
		{"no room for text", screen.Screen{Body: []screen.Block{{Text: "hello world"}}}, 7},
		{"no room for an option", screen.Screen{Prompt: choices("hello")}, 3},
		{"no room for one of two options", screen.Screen{Prompt: choices("hello", "there")}, 8},
	}
	for _, tt := range tests {
		t.Run(tt.name, func(t *testing.T) {
			t.Parallel()
			c, b := ussd(t), budget(tt.n, tt.n, 8)
			if _, err := c.Render(tt.s, 0, b); !errors.Is(err, ErrBudget) {
				t.Errorf("Render error = %v", err)
			}
			if in := c.Parse(tt.s, 0, b, "1"); !in.Invalid || in.Reply != nil {
				t.Errorf("Parse = %+v", in)
			}
		})
	}
}

// Verifies: USSD-015.
func TestRenderPartOutOfRange_USSD_015(t *testing.T) {
	t.Parallel()
	c := ussd(t)
	s := screen.Screen{Prompt: choices("a", "b")}
	b := budget(100, 80, 1)
	for part, want := range map[int]int{-1: 0, 9: 1} {
		got, err := c.Render(s, part, b)
		if err != nil || got.Part != want {
			t.Errorf("Render(%d) is part %d, %v; want %d", part, got.Part, err, want)
		}
	}
	if c.Key() != "ussd" {
		t.Errorf("Key = %q", c.Key())
	}
}
