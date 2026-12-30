-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
UPDATE cards.authorisation AS a SET (state, reason, movement_id, reversed_minor, decided_ms,
    void_unsent, told, hold_expires_ms, stand_in, cleared_minor, prebooked_minor) =
    (SELECT n.state, n.reason, n.movement_id, n.reversed_minor, n.decided_ms, n.void_unsent,
    n.told, n.hold_expires_ms, n.stand_in, n.cleared_minor, n.prebooked_minor
    FROM jsonb_populate_record(a, $2::text::jsonb) AS n)
WHERE a.id = $1::text::uuid
