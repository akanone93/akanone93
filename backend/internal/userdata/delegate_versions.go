// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package userdata

import (
	"context"
	"crypto/sha256"
	"encoding/binary"
)

// versionNumber is the version of a textrt.Record for the version of a
// delegate, which is any text. It depends on nothing but the text, so another
// process that goes on with the session reads the same number.
func versionNumber(version string) int64 {
	h := sha256.Sum256([]byte(version))
	return max(1, int64(binary.BigEndian.Uint64(h[:])>>1)) //nolint:gosec // 63 bits
}

// remember keeps a version at hand and returns its number.
func (s *delegatedStore) remember(version string) int64 {
	number := versionNumber(version)
	s.mu.Lock()
	defer s.mu.Unlock()
	if len(s.versions) >= rememberedVersions {
		clear(s.versions)
	}
	s.versions[number] = version
	return number
}

// expected returns the version with a number in the words of the delegate.
// For one this store has not at hand it reads the record: the version is
// empty when the record has another one, or is not there at all.
func (s *delegatedStore) expected(ctx context.Context, x exchange, collection, key string, number int64) (version string, exists bool, err error) {
	s.mu.Lock()
	version, known := s.versions[number]
	s.mu.Unlock()
	if known {
		return version, true, nil
	}
	record, version, err := s.get(ctx, x, collection, key)
	if err != nil || record.Version == 0 {
		return "", false, err
	}
	if record.Version != number {
		return "", true, nil
	}
	return version, true, nil
}
