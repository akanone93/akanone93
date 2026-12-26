// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package testchan

import (
	"errors"
	"strings"
	"testing"
	"unicode/utf8"

	"github.com/nightCode42/plux3/backend/internal/textchan"
	"github.com/nightCode42/plux3/backend/internal/textrt/screen"
)

var full = screen.Screen{
	Title: "Bank", Error: "Again", CanBack: true, CanHome: true,
	Body: []screen.Block{{Text: "Hello"}, {Text: ""}},
	Prompt: &screen.Prompt{
		Kind: screen.PromptChoice, Label: "Pick", Hint: "one", Optional: true,
		Choices: []screen.Choice{{Label: "A"}, {Label: "B"}},
	},
}

// TestRender_CHN_028 shows that nothing on a screen is lost on the way to the
// person, whatever the budget.
//
// Verifies: CHN-028.
func TestRender_CHN_028(t *testing.T) {
	t.Parallel()
	const want = "T:Bank|E:Again|B:Hello|P:Pick|H:one|1=A|2=B|skip|back|home"
	for _, room := range []int{240, 30, 12, smallest} {
		b := textchan.Budget{Chars: map[string]int{Encoding: room}}
		var all string
		for part := 0; ; part++ {
			got, err := Channel{}.Render(full, part, b)
			if err != nil {
				t.Fatal(err)
			}
			if n := utf8.RuneCountInString(got.Body); n > room || strings.Count(got.Body, "\n") >= lines {
				t.Fatalf("part %d has %d characters, want at most %d: %q", part, n, room, got.Body)
			}
			body := got.Body
			if got.More {
				body = strings.TrimSuffix(body, Next)
			}
			all += strings.ReplaceAll(body, "\n", "")
			if !got.More {
				break
			}
		}
		if all != strings.ReplaceAll(want, "|", "") {
			t.Errorf("%d characters a part: got %q", room, all)
		}
	}
	if _, err := (Channel{}).Render(full, 0, textchan.Budget{Chars: map[string]int{Encoding: 1}}); !errors.Is(err, ErrBudget) {
		t.Errorf("a budget without room: %v", err)
	}
	last, err := Channel{}.Render(screen.Screen{Title: "Bye", End: true}, 9, textchan.Budget{})
	if err != nil || last != (textchan.Text{Body: "T:Bye", Encoding: Encoding, End: true}) {
		t.Errorf("got %+v, %v", last, err)
	}
}

// TestParse_CHN_028 reads every kind of reply.
//
// Verifies: CHN-028.
func TestParse_CHN_028(t *testing.T) {
	t.Parallel()
	input := screen.Screen{Prompt: &screen.Prompt{Kind: screen.PromptInput}}
	secret := screen.Screen{Prompt: &screen.Prompt{Kind: screen.PromptSecret}}
	tests := []struct {
		name string
		s    screen.Screen
		part int
		sent string
		want screen.Reply
		// moved is the part a move leads to, -1 for no move.
		moved int
	}{
		{"choice", full, 0, "2", screen.Reply{Kind: screen.ReplyChoice, Index: 1}, -1},
		{"no such choice", full, 0, "3", screen.Reply{}, -1},
		{"not a number", full, 0, "x", screen.Reply{}, -1},
		{"back", full, 0, Back, screen.Reply{Kind: screen.ReplyBack}, -1},
		{"home", full, 0, Home, screen.Reply{Kind: screen.ReplyHome}, -1},
		{"skip", full, 0, Skip, screen.Reply{Kind: screen.ReplySkip}, -1},
		{"next", full, 0, Next, screen.Reply{}, 1},
		{"next of the last part", full, 1, Next, screen.Reply{}, -1},
		{"text", input, 0, Back, screen.Reply{Kind: screen.ReplyText, Text: Back}, -1},
		{"empty text", input, 0, "", screen.Reply{}, -1},
		{"secret", secret, 0, "1234", screen.Reply{Kind: screen.ReplySecret, Text: "1234"}, -1},
		{"continue", screen.Screen{}, 0, "", screen.Reply{Kind: screen.ReplyContinue}, -1},
	}
	for _, tt := range tests {
		in := Channel{}.Parse(tt.s, tt.part, textchan.Budget{}, tt.sent)
		switch {
		case tt.moved >= 0:
			if in.Reply != nil || in.Invalid || in.Part != tt.moved {
				t.Errorf("%s: got %+v", tt.name, in)
			}
		case tt.want == screen.Reply{}:
			if in.Reply != nil || !in.Invalid || in.Part != tt.part {
				t.Errorf("%s: got %+v", tt.name, in)
			}
		case in.Reply == nil || *in.Reply != tt.want:
			t.Errorf("%s: got %+v, want %v", tt.name, in, tt.want)
		}
	}
}
