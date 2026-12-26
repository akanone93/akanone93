// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package loop

import (
	"reflect"
	"testing"
)

const depth = 64

// scan reads an answer in pieces of a size.
func scan(text string, size int) (operations []any, a answer, kept string, err error) {
	s := newScanner(depth)
	for text != "" {
		piece := text[:min(size, len(text))]
		text = text[len(piece):]
		operations = append(operations, s.feed(piece)...)
	}
	a, err = s.finish()
	return operations, a, s.text(), err
}

// Verifies: AI-006.
func TestAnAnswerIsReadHoweverItArrives_AI_006(t *testing.T) {
	const object = `{"kind":"final","summary":"Quotes \" and {braces} é","operations":[{"op":"a","value":"}]\"{"},{"op":"b","value":{"operations":[{"op":"inner"}]}}]}`
	want := []any{
		map[string]any{"op": "a", "value": `}]"{`},
		map[string]any{"op": "b", "value": map[string]any{"operations": []any{map[string]any{"op": "inner"}}}},
	}
	for name, text := range map[string]string{
		"alone":              object,
		"in a fence":         "Here it is:\n```json\n" + object + "\n```\nDone {ok}.",
		"after thoughts":     "<think>Maybe {\"kind\":\"need\"}?</think>" + object,
		"after braces":       "A page {title} with < 3 { parts }: " + object,
		"after half a mark":  "<thin " + object,
		"with spaces inside": " \n" + `{ "kind" : "final" , "summary":"Quotes \" and {braces} é","operations" : [ {"op":"a","value":"}]\"{"} , {"op":"b","value":{"operations":[{"op":"inner"}]}} ] }`,
	} {
		for _, size := range []int{1, 2, 3, 11, len(text)} {
			operations, a, _, err := scan(text, size)
			if err != nil || !reflect.DeepEqual(operations, want) || a.kind != "final" || a.summary != `Quotes " and {braces} é` {
				t.Errorf("%s in pieces of %d: %v, %+v, %v", name, size, operations, a, err)
			}
		}
	}
	if _, _, kept, _ := scan("Sure!\n"+object+"\nBye", 5); kept != object {
		t.Errorf("only the object is kept: %q", kept)
	}
}

// FuzzScanner holds the scanner to two rules: it never panics, and how an
// answer is cut into pieces makes no difference.
//
// Verifies: AI-006.
func FuzzScanner_AI_006(f *testing.F) {
	f.Add(`{"kind":"final","summary":"a","operations":[{"op":"a"}]}`, 3)
	f.Add("<think>x</think>```\n{\"kind\":\"need\",\"items\":[\"Card\"]}```", 1)
	f.Add(`{{"a":[}`, 2)
	f.Fuzz(func(t *testing.T, text string, size int) {
		whole, a, keptA, errA := scan(text, max(1, len(text)))
		parts, b, keptB, errB := scan(text, max(1, size%64))
		if !reflect.DeepEqual(whole, parts) || !reflect.DeepEqual(a, b) || (errA == nil) != (errB == nil) || keptA != keptB {
			t.Errorf("%q: %v, %+v, %v but in pieces of %d %v, %+v, %v", text, whole, a, errA, size, parts, b, errB)
		}
		if keptA == "" {
			t.Errorf("%q: nothing is kept", text)
		}
	})
}
