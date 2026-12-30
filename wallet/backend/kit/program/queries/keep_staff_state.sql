-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
INSERT INTO {module}.kit_staff_state (one, version, ceremony_n, ceremony_hash, as_of_ms)
VALUES (true, $1, $2, $3, $4)
ON CONFLICT (one) DO UPDATE SET version = greatest(excluded.version, kit_staff_state.version),
    ceremony_n = excluded.ceremony_n, ceremony_hash = excluded.ceremony_hash,
    as_of_ms = excluded.as_of_ms
WHERE kit_staff_state.ceremony_n <= excluded.ceremony_n
