// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: Apache-2.0

package readiness

import (
	"bufio"
	"errors"
	"fmt"
	"io/fs"
	"path"
	"regexp"
	"strings"

	"github.com/nightCode42/plux3/tools/internal/spec"
)

const (
	platformSpec = "docs/requirements.md"
	walletDocs   = "wallet/docs"
	// walletFindings lists what is known to be wrong or missing in the wallet.
	walletFindings = "wallet/notes/open-findings.md"
	// walletExample holds the sample row of the wallet's conventions.
	walletExample = "conventions.md"
)

var walletRow = regexp.MustCompile("^\\| `([A-Z][A-Z0-9]*-\\d{3})` \\|.*\\| (SPEC|WIP|DONE|WITHDRAWN) \\|$")

// sectionLine is a heading; a date in brackets at its end does not count.
var sectionLine = regexp.MustCompile(`(?m)^##? (.*?)(?: \([^()]*\))?$`)

// Requirement is one row of either specification.
type Requirement struct {
	ID     string
	Status string
	Wallet bool
}

// open tells whether a task must still close the requirement. A row of the
// wallet that is built waits only for its review, which has tasks of its own.
func (r Requirement) open() bool {
	return r.Status == "SPEC" || (r.Status == "WIP" && !r.Wallet)
}

// unreviewed tells whether the row still needs the review of its area.
func (r Requirement) unreviewed() bool {
	return r.Status == "SPEC" || r.Status == "WIP"
}

func (r Requirement) area() string {
	area, _, _ := strings.Cut(r.ID, "-")
	return area
}

// Repository is what the plan is compared with.
type Repository struct {
	Requirements []Requirement
	// Sections are the headings of the wallet's open findings.
	Sections []string
}

// Load reads both specifications and the open findings below the root of the
// repository. A repository without the wallet system has only the first.
func Load(root fs.FS) (*Repository, error) {
	reqs, err := requirements(root)
	if err != nil {
		return nil, err
	}
	sections, err := findings(root)
	if err != nil {
		return nil, err
	}
	return &Repository{Requirements: reqs, Sections: sections}, nil
}

// findings returns the headings of the open findings without the date behind
// them.
func findings(root fs.FS) ([]string, error) {
	text, err := fs.ReadFile(root, walletFindings)
	if errors.Is(err, fs.ErrNotExist) {
		return nil, nil
	}
	if err != nil {
		return nil, fmt.Errorf("read the open findings: %w", err)
	}
	var sections []string
	for _, m := range sectionLine.FindAllStringSubmatch(string(text), -1) {
		sections = append(sections, m[1])
	}
	return sections, nil
}

func requirements(root fs.FS) ([]Requirement, error) {
	f, err := root.Open(platformSpec)
	if err != nil {
		return nil, fmt.Errorf("open the specification: %w", err)
	}
	defer func() { _ = f.Close() }()
	doc, err := spec.Parse(f)
	if err != nil {
		return nil, fmt.Errorf("parse %s: %w", platformSpec, err)
	}
	var all []Requirement
	for _, r := range doc.Requirements {
		// The rules for compatibility are written as block quotes with the
		// number 000 and no status; the parser reports them as SPEC.
		if !strings.HasSuffix(r.ID, "-000") || r.Status != "SPEC" {
			all = append(all, Requirement{ID: r.ID, Status: r.Status})
		}
	}
	err = fs.WalkDir(root, walletDocs, func(name string, d fs.DirEntry, err error) error {
		if errors.Is(err, fs.ErrNotExist) && name == walletDocs {
			return fs.SkipAll
		}
		if err != nil {
			return err
		}
		if d.IsDir() || path.Ext(name) != ".md" || path.Base(name) == walletExample {
			return nil
		}
		found, err := walletRows(root, name)
		all = append(all, found...)
		return err
	})
	if err != nil {
		return nil, fmt.Errorf("read %s: %w", walletDocs, err)
	}
	return all, nil
}

func walletRows(root fs.FS, name string) ([]Requirement, error) {
	f, err := root.Open(name)
	if err != nil {
		return nil, fmt.Errorf("open the document: %w", err)
	}
	defer func() { _ = f.Close() }()
	var found []Requirement
	scan := bufio.NewScanner(f)
	scan.Buffer(nil, 1<<20)
	for scan.Scan() {
		if m := walletRow.FindStringSubmatch(strings.TrimRight(scan.Text(), " ")); m != nil {
			found = append(found, Requirement{ID: m[1], Status: m[2], Wallet: true})
		}
	}
	if err := scan.Err(); err != nil {
		return nil, fmt.Errorf("read %s: %w", name, err)
	}
	return found, nil
}
