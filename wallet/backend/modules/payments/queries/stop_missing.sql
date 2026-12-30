-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
UPDATE payment.biller b SET state = 'stopped', state_set_by = 'catalogue',
    state_reason = 'left_catalogue'
WHERE b.state <> 'stopped' AND NOT EXISTS (
    SELECT 1 FROM jsonb_to_recordset($1::text::jsonb) AS g(source text, external_code text)
    WHERE g.source = b.source AND g.external_code = b.external_code)
