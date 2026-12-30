-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
INSERT INTO support.dispute_evidence (dispute_id, kind, source, at, reference)
SELECT $1, e.kind, e.source, e.at, e.reference FROM jsonb_to_recordset($2::text::jsonb)
    AS e (kind text, source text, at timestamptz, reference text)
