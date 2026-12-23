// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

// Package assign decides which value of a flag and which variant of an
// experiment a person sees on a text channel (CHN-023). It is the twin of
// lib/src/experiments of the device runtime: pure functions of the control
// document, the subject and the facts, so that the same subject gets the same
// variant in the app and on a text channel. The vectors in
// schema/testdata/assign run on both sides; a difference is a defect of the
// side that departs from schema/control.fbs.
package assign

import (
	"crypto/sha256"
	"encoding/binary"
	"encoding/json"
	"slices"
	"time"

	"github.com/nightCode42/plux3/backend/internal/controldoc"
)

// Bucket places a subject in one of controldoc.BucketCount buckets (REL-050):
// the first eight bytes of the SHA-256 of salt and subject, modulo the count.
func Bucket(salt, subject string) int {
	sum := sha256.Sum256([]byte(salt + subject))
	return int(binary.BigEndian.Uint64(sum[:8]) % controldoc.BucketCount) //nolint:gosec // Less than BucketCount.
}

// Scheduled reports whether an experiment runs at a time.
func Scheduled(e controldoc.Allocation, now time.Time) bool {
	return (e.StartsAt.IsZero() || !now.Before(e.StartsAt)) && (e.EndsAt.IsZero() || now.Before(e.EndsAt))
}

// HeldOut reports whether a subject is kept out of every experiment
// (ABT-004).
func HeldOut(h *controldoc.Holdout, subject string) bool {
	return h != nil && Bucket(h.Salt, subject) < int(h.BasisPoints)
}

// Runnable reports whether a runtime can run an experiment: it has exactly
// one control, and its range lies inside its layer. Anything else shows the
// control.
func Runnable(e controldoc.Allocation) bool {
	controls := 0
	for _, v := range e.Variants {
		if v.Control {
			controls++
		}
	}
	return controls == 1 && (e.Layer == "" || (e.LayerStart <= e.LayerEnd && e.LayerEnd <= controldoc.BucketCount))
}

// Variant draws a subject into an experiment: the segment, the range in the
// layer, the experiment's own holdout, which shows the control, and then the
// weights. It is empty for a subject that is not in the experiment. The
// schedule and the global holdout are the caller's to check, for they also
// apply to a variant that was drawn before.
func Variant(e controldoc.Allocation, subject string, facts map[string]any) string {
	if !Runnable(e) || (e.Segment != nil && !Matches(*e.Segment, facts)) {
		return ""
	}
	if e.Layer != "" {
		if b := Bucket(e.Layer, subject); b < int(e.LayerStart) || b >= int(e.LayerEnd) {
			return ""
		}
	}
	if Bucket(e.Salt+":holdout", subject) < int(e.HoldoutBP) {
		i := slices.IndexFunc(e.Variants, func(v controldoc.AllocationVariant) bool { return v.Control })
		return e.Variants[i].Name
	}
	at, upTo := Bucket(e.Salt, subject), 0
	for _, v := range e.Variants {
		upTo += int(v.WeightBP)
		if at < upTo {
			return v.Name
		}
	}
	return ""
}

// Flag gives the value of a flag for the facts, as JSON: that of the first
// segment that matches, or the default (ABT-006). A segment whose rule or
// value cannot be used is passed over, and a flag without a usable default is
// as good as absent.
func Flag(f controldoc.FlagValue, facts map[string]any) (json.RawMessage, bool) {
	if !accepts(f.Type, f.Default) {
		return nil, false
	}
	for _, s := range f.Segments {
		if accepts(f.Type, s.Value) && Matches(s.Rule, facts) {
			return json.RawMessage(s.Value), true
		}
	}
	return json.RawMessage(f.Default), true
}

func accepts(t controldoc.FlagType, text string) bool {
	var v any
	if json.Unmarshal([]byte(text), &v) != nil {
		return false
	}
	ok := false
	switch t {
	case controldoc.FlagBool:
		_, ok = v.(bool)
	case controldoc.FlagNumber:
		_, ok = v.(float64)
	case controldoc.FlagString:
		_, ok = v.(string)
	case controldoc.FlagJSON:
		ok = true
	}
	return ok
}
