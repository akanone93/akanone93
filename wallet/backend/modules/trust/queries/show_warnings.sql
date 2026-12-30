-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
INSERT INTO trust.warning_answer (quote_id, warning, party_id, quote_until, pause_seconds)
SELECT $1, w.warning, $2, $3, w.pause FROM unnest($4::text[], $5::bigint[]) AS w (warning, pause)
ON CONFLICT (quote_id, warning) DO NOTHING
