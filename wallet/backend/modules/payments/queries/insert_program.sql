-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
INSERT INTO payment.program (mandate_id, party_id, name, public_key, source_kind, source_id, currency,
    most, period, period_most, ask_above, merchants, last_day, approval_id)
SELECT f.mandate_id, f.party_id, f.name, $2, f.source_kind, f.source_id, f.currency,
    f.most, f.period, f.period_most, f.ask_above, f.merchants, f.last_day, f.approval_id
FROM jsonb_to_record($1::text::jsonb) AS f (mandate_id text, party_id text, name text,
    source_kind text, source_id text, currency text, most bigint, period text, period_most bigint,
    ask_above bigint, merchants text[], last_day date, approval_id text)
ON CONFLICT (mandate_id) DO NOTHING
