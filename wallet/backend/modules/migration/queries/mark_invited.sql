-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
UPDATE migration.member SET invited_wave = $2, invited_at = transaction_timestamp()
WHERE party_id IN (SELECT jsonb_array_elements_text($1::text::jsonb)) AND invited_wave IS NULL
    AND migration.may_switch(party_id)
