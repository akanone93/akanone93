-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
-- The hold as it was after the capture by this journal.
SELECT h.id, h.account_id, h.amount, h.currency, c.captured, c.released, c.state, h.movement_id,
    (extract(epoch FROM c.expires_at) * 1000)::bigint, h.ending, c.booked, c.held, c.available,
    c.last_seq, (extract(epoch FROM c.changed_at) * 1000)::bigint
FROM ledger.hold_change AS c JOIN ledger.hold AS h ON h.id = c.hold_id
WHERE c.journal_id = $1 AND c.hold_id = $2 LIMIT 1
