-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT movement_id, side, expected, expected_currency,
    array_to_json(array_remove(ARRAY[request_key, reference, external_ref, part_of], NULL))::text,
    state, sent_at >= $4::text::timestamptz AND ends_at <= $5::text::timestamptz
FROM settlement.crossing
WHERE source = $1 AND (movement_id, side) > ($2, $3)
ORDER BY movement_id, side
LIMIT 1000
