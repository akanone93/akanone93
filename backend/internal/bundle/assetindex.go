// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: Apache-2.0

package bundle

import (
	"bytes"
	"crypto/sha256"
	"fmt"
	"slices"

	"github.com/nightCode42/plux3/backend/internal/bundle/fbs"
	"github.com/nightCode42/plux3/backend/internal/schema/limits"
)

// AssetHashes lists, sorted and once each, the hash of every file the
// asset indexes of a bundle name (AST-001): each asset's own file, all its
// variants and the files of its locales, those delivered on demand too. It
// is what a device that holds the bundle may ask for.
func (b *Bundle) AssetHashes(lim limits.Set) ([][sha256.Size]byte, error) {
	var out [][sha256.Size]byte
	add := func(sum []byte) error {
		if len(sum) != sha256.Size {
			return fmt.Errorf("bundle: the asset index names a hash of %d bytes", len(sum))
		}
		out = append(out, [sha256.Size]byte(sum))
		return nil
	}
	for _, s := range b.Sections {
		if s.Kind != SectionAssetsIndex {
			continue
		}
		if err := verify(s.Kind, s.Data, lim); err != nil {
			return nil, fmt.Errorf("bundle: asset index: %w", err)
		}
		idx := fbs.GetRootAsAssetIndex(s.Data, 0)
		var a fbs.Asset
		for i := range idx.AssetsLength() {
			if !idx.Assets(&a, i) {
				continue
			}
			if err := assetHashes(&a, add); err != nil {
				return nil, err
			}
		}
	}
	slices.SortFunc(out, func(x, y [sha256.Size]byte) int { return bytes.Compare(x[:], y[:]) })
	return slices.Compact(out), nil
}

// assetHashes gives add the hash of every file of one asset.
func assetHashes(a *fbs.Asset, add func([]byte) error) error {
	if err := add(a.HashBytes()); err != nil {
		return err
	}
	var v fbs.AssetVariant
	for i := range a.VariantsLength() {
		if a.Variants(&v, i) {
			if err := add(v.HashBytes()); err != nil {
				return err
			}
		}
	}
	var l fbs.AssetLocaleFile
	for i := range a.LocaleFilesLength() {
		if a.LocaleFiles(&l, i) {
			if err := add(l.HashBytes()); err != nil {
				return err
			}
		}
	}
	return nil
}
