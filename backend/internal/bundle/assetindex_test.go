// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: Apache-2.0

package bundle

import (
	"bytes"
	"crypto/sha256"
	"slices"
	"strings"
	"testing"

	flatbuffers "github.com/google/flatbuffers/go"

	"github.com/nightCode42/plux3/backend/internal/bundle/fbs"
	"github.com/nightCode42/plux3/backend/internal/schema/limits"
)

// indexed is an asset of a test index: the names whose hashes its file,
// variants and locale files have.
type indexed struct {
	file              string
	variants, locales []string
	onDemand          bool
}

// assetIndex encodes an asset index; short cuts every hash to 31 bytes.
func assetIndex(assets []indexed, short bool) []byte {
	b := flatbuffers.NewBuilder(0)
	hash := func(name string) flatbuffers.UOffsetT {
		sum := sha256.Sum256([]byte(name))
		if short {
			return b.CreateByteVector(sum[:31])
		}
		return b.CreateByteVector(sum[:])
	}
	vector := func(offs []flatbuffers.UOffsetT) flatbuffers.UOffsetT {
		b.StartVector(4, len(offs), 4)
		for _, o := range slices.Backward(offs) {
			b.PrependUOffsetT(o)
		}
		return b.EndVector(len(offs))
	}
	var offs []flatbuffers.UOffsetT
	for _, a := range assets {
		var vs, ls []flatbuffers.UOffsetT
		for _, v := range a.variants {
			mt, h := b.CreateString("image/webp"), hash(v)
			fbs.AssetVariantStart(b)
			fbs.AssetVariantAddMediaType(b, mt)
			fbs.AssetVariantAddHash(b, h)
			vs = append(vs, fbs.AssetVariantEnd(b))
		}
		for _, l := range a.locales {
			tag, h := b.CreateString("ar"), hash(l)
			fbs.AssetLocaleFileStart(b)
			fbs.AssetLocaleFileAddTag(b, tag)
			fbs.AssetLocaleFileAddHash(b, h)
			ls = append(ls, fbs.AssetLocaleFileEnd(b))
		}
		variants, locales := vector(vs), vector(ls)
		key, mt, h := b.CreateString("k"), b.CreateString("image/png"), hash(a.file)
		fbs.AssetStart(b)
		fbs.AssetAddId(b, fbs.CreateUuid(b, 1, 2))
		fbs.AssetAddKey(b, key)
		fbs.AssetAddMediaType(b, mt)
		fbs.AssetAddHash(b, h)
		fbs.AssetAddVariants(b, variants)
		fbs.AssetAddLocaleFiles(b, locales)
		fbs.AssetAddOnDemand(b, a.onDemand)
		offs = append(offs, fbs.AssetEnd(b))
	}
	list := vector(offs)
	fbs.AssetIndexStart(b)
	fbs.AssetIndexAddAssets(b, list)
	Finish(b, fbs.AssetIndexEnd(b), SectionAssetsIndex)
	return b.FinishedBytes()
}

// Verifies: AST-001, AST-005, DEP-041.
// The hashes of a bundle's asset index are those of every file it names,
// whatever its form and however it is delivered, each once and in order.
func TestAssetHashes(t *testing.T) {
	data, err := Encode(KindApp, []Section{{Kind: SectionAssetsIndex, Data: assetIndex([]indexed{
		{file: "logo.png", variants: []string{"logo@1.webp", "logo@2.webp"}, locales: []string{"logo.ar.png"}},
		{file: "clip.mp4", onDemand: true},
		{file: "logo.png"},
	}, false)}})
	if err != nil {
		t.Fatal(err)
	}
	b, err := ReadStructure(data)
	if err != nil {
		t.Fatal(err)
	}
	got, err := b.AssetHashes(limits.Defaults())
	if err != nil {
		t.Fatal(err)
	}
	var want [][sha256.Size]byte
	for _, name := range []string{"logo.png", "logo@1.webp", "logo@2.webp", "logo.ar.png", "clip.mp4"} {
		want = append(want, sha256.Sum256([]byte(name)))
	}
	slices.SortFunc(want, func(x, y [sha256.Size]byte) int { return bytes.Compare(x[:], y[:]) })
	if !slices.Equal(got, want) {
		t.Errorf("%x, want %x", got, want)
	}
	if none, err := (&Bundle{}).AssetHashes(limits.Defaults()); err != nil || len(none) != 0 {
		t.Errorf("a bundle without an asset index: %x, %v", none, err)
	}
}

// Verifies: AST-001, BND-005.
// An index that is no asset index, or names something that is no SHA-256,
// is an error and not an empty list.
func TestAssetHashesRefusesAMalformedIndex(t *testing.T) {
	for name, c := range map[string]struct {
		data []byte
		want string
	}{
		"not an index": {[]byte("not a FlatBuffers buffer"), "asset index"},
		"a short hash": {assetIndex([]indexed{{file: "logo.png"}}, true), "31 bytes"},
	} {
		b := &Bundle{Sections: []Section{{Kind: SectionAssetsIndex, Data: c.data}}}
		if _, err := b.AssetHashes(limits.Defaults()); err == nil || !strings.Contains(err.Error(), c.want) {
			t.Errorf("%s: %v", name, err)
		}
	}
}
