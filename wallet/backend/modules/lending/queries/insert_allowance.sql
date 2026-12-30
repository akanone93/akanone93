-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

INSERT INTO lending.allowance (business_date, currency, total, change, lines, state)
SELECT r.business_date, r.currency, r.total, r.change, r.lines, r.state
FROM jsonb_to_record($1::text::jsonb) AS r (business_date date, currency text, total bigint,
    change bigint, lines jsonb, state text)
ON CONFLICT (business_date, currency) DO NOTHING
