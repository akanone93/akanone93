-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
UPDATE settlement.batch SET state = $2, decided_by = 'staff', first_signer = $3,
    second_signer = $4, hold_reason = NULL
WHERE id IN (SELECT jsonb_array_elements_text($1::text::jsonb))
    AND state = 'held' AND NOT differs
