// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package render

import (
	"slices"
	"strconv"
	"strings"
	"unicode"
	"unicode/utf8"

	"github.com/nightCode42/plux3/backend/internal/textchan"
	"github.com/nightCode42/plux3/backend/internal/textrt/screen"
)

// How long, in percent of a part's budget, a title or an error line may be to
// be repeated on the later parts of a screen.
const (
	titleRepeatPercent = 15
	errorRepeatPercent = 40
)

// atom is one piece of the content of a screen, in reading order.
type atom struct {
	text string
	// choice marks a numbered option, which is never split: prefix is its
	// number and suffix marks the current value.
	choice         bool
	prefix, suffix string
	// tail marks the prompt of an input with its notices, which stands on the
	// last part and is split only when no part can hold it.
	tail bool
}

func (a atom) line() string { return a.prefix + a.text + a.suffix }

// page is one part of a screen. The content is kept apart from what is
// repeated around it.
type page struct {
	head, content, foot []string
}

func (p page) text() string {
	return strings.Join(slices.Concat(p.head, p.content, p.foot), "\n")
}

// paginator holds what is needed to cut one screen into parts.
type paginator struct {
	c      *Channel
	s      screen.Screen
	budget textchan.Budget
	atoms  []atom
	// title and problem are the lines that may be repeated; errorAt is the
	// atom of the error line, or -1.
	title, problem string
	errorAt        int
}

func takesInput(p *screen.Prompt) bool {
	return p != nil && (p.Kind == screen.PromptInput || p.Kind == screen.PromptSecret)
}

func newPaginator(c *Channel, s screen.Screen, b textchan.Budget) *paginator {
	g := &paginator{c: c, s: s, budget: b, title: oneLine(s.Title), problem: lines(s.Error), errorAt: -1}
	add := func(text string) {
		if text != "" {
			g.atoms = append(g.atoms, atom{text: text})
		}
	}
	add(g.title)
	if g.problem != "" {
		g.errorAt = len(g.atoms)
		add(g.problem)
	}
	var notices []string
	for _, block := range s.Body {
		text := lines(block.Text)
		switch {
		case text == "":
		case block.Kind == screen.BlockNotice:
			notices = append(notices, text)
		case block.Kind == screen.BlockItem:
			add("- " + text)
		default:
			add(text)
		}
	}
	g.addPrompt(notices)
	return g
}

// addPrompt adds the notices and what the screen asks for.
func (g *paginator) addPrompt(notices []string) {
	p := g.s.Prompt
	if p == nil || g.s.End {
		p = &screen.Prompt{}
	}
	label := oneLine(p.Label)
	if hint := oneLine(p.Hint); hint != "" {
		label = strings.TrimSpace(label + " (" + hint + ")")
	}
	texts := notices
	if label != "" {
		texts = append(texts, label)
	}
	if takesInput(p) {
		if len(texts) > 0 {
			g.atoms = append(g.atoms, atom{text: strings.Join(texts, "\n"), tail: true})
		}
		return
	}
	for _, text := range texts {
		g.atoms = append(g.atoms, atom{text: text})
	}
	for i, choice := range p.Choices {
		a := atom{text: oneLine(choice.Label), choice: true, prefix: strconv.Itoa(i+1) + ". "}
		if choice.Selected {
			a.suffix = " *"
		}
		g.atoms = append(g.atoms, a)
	}
}

// footer returns the control lines of a part. An informing screen that ends
// the session has none but the one that shows its next part.
func (g *paginator) footer(part int, more bool) []string {
	var out []string
	if more {
		out = append(out, g.c.line(controlMore, g.s))
	}
	if g.s.End {
		return out
	}
	// An input is skipped where its prompt is shown; a list, from any part.
	if p := g.s.Prompt; p != nil && p.Optional && (!more || !takesInput(p)) {
		out = append(out, g.c.line(controlSkip, g.s))
	}
	if part > 0 || g.s.CanBack {
		out = append(out, g.c.line(controlBack, g.s))
	}
	if g.s.CanHome {
		out = append(out, g.c.line(controlHome, g.s))
	}
	return out
}

// headers returns the ways to head a part that starts at the atom next, the
// fullest first: repeated lines give way to content that would not fit.
func (g *paginator) headers(part, next int) [][]string {
	if part == 0 {
		return [][]string{nil}
	}
	var title, problem []string
	if next > 0 && g.short(g.title, titleRepeatPercent) {
		title = []string{g.title}
	}
	if g.errorAt >= 0 && next > g.errorAt && g.short(g.problem, errorRepeatPercent) {
		problem = []string{g.problem}
	}
	return [][]string{slices.Concat(title, problem), problem, nil}
}

func (g *paginator) short(text string, percent int) bool {
	if len(text) > utf8.UTFMax*g.room() {
		return false
	}
	encoding, n := measure(text)
	return text != "" && n*100 <= g.budget.Chars[encoding]*percent
}

func (g *paginator) fits(p page) bool {
	size := 0
	for _, line := range slices.Concat(p.head, p.content, p.foot) {
		if size += len(line); size > utf8.UTFMax*g.room() {
			return false // too long without counting it
		}
	}
	encoding, n := measure(p.text())
	return n <= g.budget.Chars[encoding]
}

func (*paginator) with(p page, line string) page {
	p.content = append(slices.Clip(p.content), line)
	return p
}

// paginate cuts a screen into parts that each stay within the budget of
// their own encoding (USSD-015, USSD-016).
func (c *Channel) paginate(s screen.Screen, b textchan.Budget) ([]page, error) {
	g := newPaginator(c, s, b)
	var parts []page
	for next := 0; ; {
		part := len(parts)
		if p, ok := g.last(part, next); ok {
			return append(parts, p), nil
		}
		// A single option that does not fit the last part has no later part
		// to go to: it is shortened.
		if next == len(g.atoms)-1 && g.atoms[next].choice {
			p, ok := g.shorten(page{foot: g.footer(part, false)}, g.atoms[next])
			if !ok {
				return nil, ErrBudget
			}
			return append(parts, p), nil
		}
		advanced := false
		for _, head := range g.headers(part, next) {
			p, after, ok := g.fill(page{head: head, foot: g.footer(part, true)}, part, next)
			if ok {
				parts, next, advanced = append(parts, p), after, true
				break
			}
		}
		if !advanced {
			return nil, ErrBudget
		}
	}
}

// room is the most characters any part can hold.
func (g *paginator) room() int {
	room := 0
	for _, n := range g.budget.Chars {
		room = max(room, n)
	}
	return room
}

// window returns as much of the start of a text as can matter to one part, so
// that cutting a long text does not read the rest of it for every part.
func (g *paginator) window(text string) string {
	runes := g.room() + 2
	for i := range text {
		if runes == 0 {
			return text[:i]
		}
		runes--
	}
	return text
}

// last returns the part if everything from the atom next fits on it.
func (g *paginator) last(part, next int) (page, bool) {
	// Every character takes at least one unit, so a long rest is refused
	// before it is put together.
	room := g.room()
	var rest []string
	choices := 0
	for _, a := range g.atoms[next:] {
		if a.choice {
			choices++
		}
		if len(a.text) > utf8.UTFMax*room {
			return page{}, false
		}
		room -= utf8.RuneCountInString(a.text)
		if room < 0 || (g.budget.Items > 0 && choices > g.budget.Items) {
			return page{}, false
		}
		rest = append(rest, a.line())
	}
	for _, head := range g.headers(part, next) {
		if p := (page{head: head, content: rest, foot: g.footer(part, false)}); g.fits(p) {
			return p, true
		}
	}
	return page{}, false
}

// fill puts content on a part that another follows, from the atom next, and
// returns the atom to go on with. It leaves something for the next part and
// fails when it cannot place anything.
func (g *paginator) fill(p page, part, next int) (page, int, bool) {
	p, next, full := g.fillWhole(p, next)
	if full {
		return p, next, len(p.content) > 0
	}
	return g.fillPart(p, part, next)
}

// fillWhole adds the atoms that fit as they are, up to the first that does not
// or the last one. The page is full when it may take no more choices.
func (g *paginator) fillWhole(p page, next int) (out page, at int, full bool) {
	for choices := 0; next < len(g.atoms); next++ {
		a := g.atoms[next]
		if a.choice && g.budget.Items > 0 && choices == g.budget.Items {
			return p, next, true
		}
		whole := g.with(p, a.line())
		if next == len(g.atoms)-1 || !g.fits(whole) {
			return p, next, false
		}
		p = whole
		if a.choice {
			choices++
		}
	}
	return p, next, true
}

// fillPart adds what fits of an atom that does not fit as it is, or is the
// last.
func (g *paginator) fillPart(p page, part, next int) (page, int, bool) {
	a, final, empty := g.atoms[next], next == len(g.atoms)-1, len(p.content) == 0
	if a.choice {
		if empty && !final {
			if short, ok := g.shorten(p, a); ok {
				return short, next + 1, true
			}
		}
		return p, next, !empty
	}
	if a.tail && g.fits(page{content: []string{a.text}, foot: g.footer(max(part, 1), false)}) {
		return p, next, !empty
	}
	if head, rest, ok := g.cut(p, a.text, empty); ok {
		g.atoms[next].text = rest
		return g.with(p, head), next, true
	}
	if whole := g.with(p, a.line()); empty && g.fits(whole) {
		return whole, next + 1, true
	}
	return p, next, !empty
}

// cut splits a text so that its head fits on p: after a line, else after a
// word, and only on an otherwise empty part inside a word, between clusters.
func (g *paginator) cut(p page, text string, inWord bool) (head, rest string, ok bool) {
	start := g.window(text)
	ways := [][]int{after(start, '\n'), after(start, ' ')}
	if inWord {
		ways = append(ways, boundaries(start), runeBoundaries(start))
	}
	for _, offsets := range ways {
		for _, i := range offsets {
			h := strings.TrimRight(text[:i], " \n")
			r := strings.TrimLeft(text[i:], " \n")
			if h == "" || r == "" {
				continue
			}
			if !g.fits(g.with(p, h)) {
				break
			}
			head, rest, ok = h, r, true
		}
		if ok {
			break
		}
	}
	return head, rest, ok
}

// after returns the offsets behind every separator that no mark combines
// with.
func after(text string, separator byte) []int {
	var out []int
	for _, i := range boundaries(text) {
		if text[i-1] == separator && !unicode.IsSpace(rune(text[i])) {
			out = append(out, i)
		}
	}
	return out
}

// shorten puts an option on p with as much of its label as fits, followed by
// an ellipsis in the encoding of the part.
func (g *paginator) shorten(p page, a atom) (page, bool) {
	ends := append([]int{0}, boundaries(g.window(a.text))...)
	for _, end := range slices.Backward(ends) {
		start := a.prefix + strings.TrimRight(a.text[:end], " ")
		short := g.with(p, start+"..."+a.suffix)
		if encoding, _ := measure(short.text()); encoding != encodingGSM {
			short = g.with(p, start+"…"+a.suffix)
		}
		if g.fits(short) {
			return short, true
		}
	}
	return page{}, false
}
