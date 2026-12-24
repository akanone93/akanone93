// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package loop

import (
	"fmt"
	"strings"

	"github.com/nightCode42/plux3/backend/internal/schema/jcs"
)

// scanner reads an answer while it arrives. It gives back each operation as
// soon as it is complete, so that a person sees the page grow (AI-006) and
// an answer that is cut off still counts for what it holds.
//
// Weak models put text around the JSON: thoughts, an introduction, a code
// fence. The scanner starts at the first object and ignores the rest.
type scanner struct {
	depth int // limits.DocumentJSONDepth, for parsing

	buf strings.Builder
	// text is buf's content; pos is how far it is read.
	pos int
	// start is where the object begins, or -1; end is where it ended.
	start, end int
	// stack holds the open brackets, as '{' or '['.
	stack []byte
	// inString and escaped are the state inside a string literal.
	inString, escaped bool
	// lastString is the last finished string literal at depth 1, which is
	// the key when a value follows; key is the key in effect.
	stringStart int
	lastString  string
	key         string
	// item is where the current operation begins.
	item int
	// thinking is true inside <think>…</think>.
	thinking bool
	found    []any
	failure  error
}

// newScanner returns a scanner for one answer.
func newScanner(depth int) *scanner { return &scanner{depth: depth, start: -1, end: -1} }

// The marks some models put around their thoughts.
const (
	thinkOpen  = "<think>"
	thinkClose = "</think>"
)

// feed takes the next piece of the answer and returns the operations it
// completed.
func (s *scanner) feed(piece string) []any {
	s.buf.WriteString(piece)
	text := s.buf.String()
	s.found = nil
	for s.end < 0 && s.failure == nil && s.pos < len(text) {
		if s.start < 0 {
			if !s.seek(text) {
				break
			}
			continue
		}
		s.step(text)
	}
	return s.found
}

// seek looks for the first object outside the model's thoughts. It returns
// false when more text is needed.
func (s *scanner) seek(text string) bool {
	rest := text[s.pos:]
	if s.thinking {
		i := strings.Index(rest, thinkClose)
		if i < 0 {
			return false
		}
		s.pos, s.thinking = s.pos+i+len(thinkClose), false
		return true
	}
	i := strings.IndexAny(rest, "{<")
	switch {
	case i < 0:
		s.pos = len(text)
	case rest[i] == '{':
		s.pos += i
		// Braces also stand in prose: an object goes on with a name.
		next := strings.TrimLeft(text[s.pos+1:], " \t\r\n")
		if next == "" {
			return false
		}
		if next[0] == '"' || next[0] == '}' {
			s.start = s.pos
		} else {
			s.pos++
		}
	case strings.HasPrefix(rest[i:], thinkOpen):
		s.pos, s.thinking = s.pos+i+len(thinkOpen), true
	case strings.HasPrefix(thinkOpen, rest[i:]):
		s.pos += i
		return false // the mark may still be arriving
	default:
		s.pos += i + 1
	}
	return true
}

// step reads one byte of the object. The structure is ASCII, so bytes of
// other characters only occur inside strings.
func (s *scanner) step(text string) {
	c := text[s.pos]
	s.pos++
	if s.inString {
		s.stringByte(text, c)
		return
	}
	switch c {
	case '"':
		s.inString, s.stringStart = true, s.pos
	case ':':
		if len(s.stack) == 1 {
			s.key = s.lastString
		}
	case '{', '[':
		s.stack = append(s.stack, c)
		if len(s.stack) == operationDepth {
			s.item = s.pos - 1
		}
	case '}', ']':
		s.closeBracket(text, c)
	}
}

// operationDepth is the nesting of an operation: the answer, its list, the
// operation.
const operationDepth = 3

// stringByte reads one byte inside a string literal.
func (s *scanner) stringByte(text string, c byte) {
	switch {
	case s.escaped:
		s.escaped = false
	case c == '\\':
		s.escaped = true
	case c == '"':
		s.inString = false
		if len(s.stack) == 1 {
			s.lastString = text[s.stringStart : s.pos-1]
		}
	}
}

// closeBracket ends an object or a list, and with it an operation or the
// answer.
func (s *scanner) closeBracket(text string, c byte) {
	if len(s.stack) == 0 || (s.stack[len(s.stack)-1] == '{') != (c == '}') {
		s.failure = fmt.Errorf("a %q closes nothing", c)
		return
	}
	if len(s.stack) == operationDepth && s.key == "operations" && c == '}' {
		v, err := jcs.Parse([]byte(text[s.item:s.pos]), s.depth)
		if err != nil {
			s.failure = fmt.Errorf("operation: %w", err)
			return
		}
		s.found = append(s.found, v)
	}
	s.stack = s.stack[:len(s.stack)-1]
	if len(s.stack) == 0 {
		s.end = s.pos
	}
}

// answer is what a model said.
type answer struct {
	// kind is `need` or `final`.
	kind string
	// items are the names a need asks for.
	items []string
	// summary is the final's text for the person.
	summary string
}

// mostProse bounds, in bytes, what is kept of an answer without an object.
const mostProse = 2_000

// text returns what the conversation keeps of an answer: its JSON, without
// what stood around it. A model does not need its own thoughts again. It is
// never empty, because providers refuse a message without text.
func (s *scanner) text() string {
	text := s.buf.String()
	switch {
	case s.start >= 0 && s.end >= 0:
		return text[s.start:s.end]
	case s.start >= 0:
		return text[s.start:]
	case s.thinking:
		text = ""
	}
	text = strings.ToValidUTF8(text[:min(len(text), mostProse)], "")
	if strings.TrimSpace(text) == "" {
		return "(no answer)"
	}
	return text
}

// finish parses the whole answer once it has arrived. The operations were
// given back by feed.
func (s *scanner) finish() (answer, error) {
	text := s.buf.String()
	switch {
	case s.failure != nil:
		return answer{}, fmt.Errorf("the answer is not valid JSON: %w", s.failure)
	case s.start < 0:
		return answer{}, fmt.Errorf("the answer holds no JSON object")
	case s.end < 0:
		return answer{}, fmt.Errorf("the JSON ends in the middle")
	}
	v, err := jcs.Parse([]byte(text[s.start:s.end]), s.depth)
	if err != nil {
		return answer{}, fmt.Errorf("the answer is not valid JSON: %w", err)
	}
	obj, _ := v.(map[string]any)
	out := answer{}
	out.kind, _ = obj["kind"].(string)
	out.summary, _ = obj["summary"].(string)
	switch out.kind {
	case "need":
		items, _ := obj["items"].([]any)
		for _, item := range items {
			if name, ok := item.(string); ok {
				out.items = append(out.items, name)
			}
		}
		if len(out.items) == 0 {
			return answer{}, fmt.Errorf(`a "need" lists the names it wants in "items"`)
		}
		if operations, _ := obj["operations"].([]any); len(operations) > 0 {
			return answer{}, fmt.Errorf(`an answer asks or gives the result: a "need" has no "operations"`)
		}
	case "final":
		if _, ok := obj["operations"].([]any); !ok {
			return answer{}, fmt.Errorf(`a "final" has a list "operations"`)
		}
	default:
		return answer{}, fmt.Errorf(`"kind" must be "need" or "final", not %q`, out.kind)
	}
	return out, nil
}
