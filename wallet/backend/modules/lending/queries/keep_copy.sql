-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

-- An answer that is older than the kept one changes nothing.
INSERT INTO lending.copy AS p (loan_id, content, as_of, read_at)
VALUES ($1, $2::text::jsonb, timestamptz 'epoch' + $3::bigint * interval '1 millisecond',
    timestamptz 'epoch' + $4::bigint * interval '1 millisecond')
ON CONFLICT (loan_id) DO UPDATE SET content = EXCLUDED.content, as_of = EXCLUDED.as_of,
    read_at = EXCLUDED.read_at
WHERE p.as_of <= EXCLUDED.as_of
