// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: Apache-2.0

package compiler

import (
	"bytes"
	"crypto/sha256"
	"encoding/hex"
	"encoding/json"
	"slices"
	"strconv"
	"strings"

	"github.com/nightCode42/plux3/backend/internal/plxerr"
	"github.com/nightCode42/plux3/backend/internal/schema"
)

// A page experiment (ABT-001, STU-103, build log row 329) varies a whole page:
// each non-control variant names a page of its own, a full copy of the page
// edited like any other, with no route. Every navigation keeps going to the
// experiment's page, and each device is shown its variant's page, with no
// variant named anywhere. The compiler folds the variant pages into the
// experiment's page before anything else reads the project: its root becomes
// a Variant node whose control is its own root and whose arms are the variant
// pages' roots, and the variant pages are left out. Navigation passes the
// page the same parameters whichever variant shows, so a variant page keeps
// the experiment's page's title, parameters, state, data sources, forms and
// everything else but its identity and root.

// pageFold is what folding one page experiment changes: the page whose root
// becomes a Variant, and the variant pages it absorbs.
type pageFold struct {
	plugin, page int
	root         schema.Node
	absorbed     []string
}

// foldPageExperiments replaces the project the unit compiles with one in
// which every page experiment is folded; the project it was given is left as
// it is. It reports a page experiment that cannot be folded and leaves it
// out.
func foldPageExperiments(u *unit) {
	p := u.project
	exps := pageExperiments(p)
	if len(exps) == 0 {
		return
	}
	where := pageIndex(p)
	var folds []pageFold
	varied := map[string]string{}
	used := map[string]string{}
	for _, l := range exps {
		if f, ok := u.foldOne(p, l, where, varied, used); ok {
			folds = append(folds, f)
		}
	}
	if len(folds) > 0 {
		u.project = foldedProject(p, folds)
	}
}

// pageExperiments returns the loaded experiments of scope page, sorted by key.
func pageExperiments(p *schema.Project) []schema.Loaded[schema.ExperimentDocument] {
	if p == nil {
		return nil
	}
	var out []schema.Loaded[schema.ExperimentDocument]
	for _, l := range p.Experiments {
		if l.Doc != nil && l.Doc.Scope == schema.ExperimentScopePage {
			out = append(out, l)
		}
	}
	slices.SortFunc(out, func(a, b schema.Loaded[schema.ExperimentDocument]) int { return strings.Compare(a.Doc.Key, b.Doc.Key) })
	return out
}

// pageAt locates a page: its plugin and its place among the plugin's pages.
type pageAt struct{ plugin, page int }

// pageIndex locates every page of the project by its identifier.
func pageIndex(p *schema.Project) map[string]pageAt {
	out := map[string]pageAt{}
	for i, pl := range p.Plugins {
		for j, pg := range pl.Pages {
			if pg.Doc != nil {
				out[pg.Doc.ID] = pageAt{plugin: i, page: j}
			}
		}
	}
	return out
}

// foldOne checks one page experiment and returns its fold. varied and used
// record the pages already varied and the variant pages already taken, by
// experiment key.
func (u *unit) foldOne(p *schema.Project, l schema.Loaded[schema.ExperimentDocument], where map[string]pageAt, varied, used map[string]string) (pageFold, bool) {
	doc, file := l.Doc, sourceFile(l.Source)
	if doc.Page == "" {
		u.reportDoc(plxerr.MissingProperty, file, "/page", "a page experiment names the page it varies")
		return pageFold{}, false
	}
	at, ok := where[doc.Page]
	if !ok {
		u.reportDoc(plxerr.UnresolvedReference, file, "/page", "no page %s", doc.Page)
		return pageFold{}, false
	}
	if other := varied[doc.Page]; other != "" {
		u.reportDoc(plxerr.ConstraintViolation, file, "/page", "page %s is already varied by experiment %q", doc.Page, other)
		return pageFold{}, false
	}
	pl := p.Plugins[at.plugin]
	orig := pl.Pages[at.page].Doc
	ctl := orig.Root
	f := pageFold{plugin: at.plugin, page: at.page, root: schema.Node{
		ID: variantRootID(orig.ID, doc.Key), Type: variantType, Experiment: doc.Key, Control: &ctl, Variants: map[string]schema.Node{},
	}}
	ok = true
	for i, v := range doc.Variants {
		ptr := plxerr.Pointer("variants", strconv.Itoa(i), "page")
		if v.Control != nil && *v.Control {
			if v.Page != "" {
				u.reportDoc(plxerr.ConstraintViolation, file, ptr, "the control shows page %s itself and names no page", doc.Page)
				ok = false
			}
			continue
		}
		root, good := u.variantPage(p, file, ptr, doc, v, at, where, used)
		if !good {
			ok = false
			continue
		}
		f.root.Variants[v.Name] = root
		f.absorbed = append(f.absorbed, v.Page)
	}
	if !ok {
		return pageFold{}, false
	}
	varied[doc.Page] = doc.Key
	for _, id := range f.absorbed {
		used[id] = doc.Key
	}
	return f, true
}

// variantPage checks the page one variant names and returns its root.
func (u *unit) variantPage(p *schema.Project, file, ptr string, doc *schema.ExperimentDocument, v schema.ExperimentVariant, at pageAt, where map[string]pageAt, used map[string]string) (schema.Node, bool) {
	if v.Page == "" {
		u.reportDoc(plxerr.MissingProperty, file, ptr, "variant %q names no page", v.Name)
		return schema.Node{}, false
	}
	vat, found := where[v.Page]
	switch {
	case !found:
		u.reportDoc(plxerr.UnresolvedReference, file, ptr, "no page %s", v.Page)
		return schema.Node{}, false
	case v.Page == doc.Page:
		u.reportDoc(plxerr.ConstraintViolation, file, ptr, "variant %q names the experiment's own page", v.Name)
		return schema.Node{}, false
	case vat.plugin != at.plugin:
		u.reportDoc(plxerr.ConstraintViolation, file, ptr, "page %s is in another plugin than page %s", v.Page, doc.Page)
		return schema.Node{}, false
	case used[v.Page] != "":
		u.reportDoc(plxerr.ConstraintViolation, file, ptr, "page %s is already a variant page of experiment %q", v.Page, used[v.Page])
		return schema.Node{}, false
	}
	pl := p.Plugins[vat.plugin]
	vp := pl.Pages[vat.page]
	vfile := sourceFile(vp.Source)
	switch {
	case vp.Doc.Route != "":
		u.reportDoc(plxerr.ConstraintViolation, vfile, "/route", "page %s is variant %q of experiment %q, so it has no route of its own: devices reach it at the route of page %s", v.Page, v.Name, doc.Key, doc.Page)
		return schema.Node{}, false
	case pl.Doc != nil && pl.Doc.EntryPage == v.Page:
		u.reportDoc(plxerr.ConstraintViolation, sourceFile(pl.Source), "/entryPage", "page %s is a variant page of experiment %q and cannot be the plugin's entry page", v.Page, doc.Key)
		return schema.Node{}, false
	}
	if field := differingField(p.Plugins[at.plugin].Pages[at.page].Doc, vp.Doc); field != "" {
		u.reportDoc(plxerr.ConstraintViolation, vfile, "/"+field, "page %s is variant %q of experiment %q and must keep the %s of page %s: navigation passes it the same parameters", v.Page, v.Name, doc.Key, field, doc.Page)
		return schema.Node{}, false
	}
	return vp.Doc.Root, true
}

// differingField names the first field, in document order, in which a
// variant page differs from the page it varies, other than its identity,
// description and root; empty when it differs in none.
func differingField(orig, variant *schema.PageDocument) string {
	strip := func(d schema.PageDocument) map[string]json.RawMessage {
		d.ID, d.Key, d.Route, d.Description, d.Root = "", "", "", "", schema.Node{}
		raw, err := json.Marshal(d)
		if err != nil {
			return nil
		}
		var out map[string]json.RawMessage
		if json.Unmarshal(raw, &out) != nil {
			return nil
		}
		return out
	}
	a, b := strip(*orig), strip(*variant)
	if a == nil || b == nil {
		return "content"
	}
	keys := make([]string, 0, len(a)+len(b))
	for k := range a {
		keys = append(keys, k)
	}
	for k := range b {
		if _, ok := a[k]; !ok {
			keys = append(keys, k)
		}
	}
	slices.Sort(keys)
	for _, k := range keys {
		if !sameJSON(a[k], b[k]) {
			return k
		}
	}
	return ""
}

// sameJSON reports whether two JSON values are equal, whatever their spacing
// and key order.
func sameJSON(a, b json.RawMessage) bool {
	norm := func(r json.RawMessage) []byte {
		if len(r) == 0 {
			return nil
		}
		var v any
		if json.Unmarshal(r, &v) != nil {
			return r
		}
		out, err := json.Marshal(v)
		if err != nil {
			return r
		}
		return out
	}
	return bytes.Equal(norm(a), norm(b))
}

// variantRootID derives the identifier of the Variant node a page experiment
// puts at its page's root from the page and the experiment, so that the
// compilation stays byte-identical (CMP-002): a UUIDv7-shaped digest.
func variantRootID(pageID, key string) string {
	sum := sha256.Sum256([]byte("plux/page-experiment\x00" + pageID + "\x00" + key))
	b := sum[:16]
	b[6] = b[6]&0x0f | 0x70
	b[8] = b[8]&0x3f | 0x80
	h := hex.EncodeToString(b)
	return h[0:8] + "-" + h[8:12] + "-" + h[12:16] + "-" + h[16:20] + "-" + h[20:32]
}

// foldedProject returns a copy of p with the folds applied: each varied page
// carries its Variant root, and the absorbed pages are gone from their
// plugins and from the plugins' page lists. p and its documents are not
// changed.
func foldedProject(p *schema.Project, folds []pageFold) *schema.Project {
	out := *p
	out.Plugins = slices.Clone(p.Plugins)
	absorbed := map[string]bool{}
	byPlugin := map[int]map[int]schema.Node{}
	for _, f := range folds {
		if byPlugin[f.plugin] == nil {
			byPlugin[f.plugin] = map[int]schema.Node{}
		}
		byPlugin[f.plugin][f.page] = f.root
		for _, id := range f.absorbed {
			absorbed[id] = true
		}
	}
	for i, roots := range byPlugin {
		out.Plugins[i] = foldedPlugin(out.Plugins[i], roots, absorbed)
	}
	return &out
}

// foldedPlugin returns a copy of one plugin in which the pages at the places
// of roots carry those roots and the absorbed pages are gone.
func foldedPlugin(pl schema.Plugin, roots map[int]schema.Node, absorbed map[string]bool) schema.Plugin {
	pages := make([]schema.Loaded[schema.PageDocument], 0, len(pl.Pages))
	for j, pg := range pl.Pages {
		if pg.Doc != nil && absorbed[pg.Doc.ID] {
			continue
		}
		if root, ok := roots[j]; ok {
			doc := *pg.Doc
			doc.Root = root
			pg.Doc = &doc
		}
		pages = append(pages, pg)
	}
	pl.Pages = pages
	if pl.Doc != nil {
		doc := *pl.Doc
		doc.Pages = slices.DeleteFunc(slices.Clone(doc.Pages), func(id string) bool { return absorbed[id] })
		pl.Doc = &doc
	}
	return pl
}

// hasPageExperiments reports whether a project has a page experiment, whose
// fold reaches across the documents an incremental compilation would keep.
func hasPageExperiments(p *schema.Project) bool { return len(pageExperiments(p)) > 0 }

// sourceFile is the file a loaded document came from, or empty.
func sourceFile(s *schema.Source) string {
	if s == nil {
		return ""
	}
	return s.File
}
