-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT e.id, e.list, e.subject_kind, e.subject, e.exempts, e.amount_max, e.currency, e.state, e.reason_code, e.note_ref, e.owner, e.confirmed_by, e.starts_at, e.expires_at, e.confirm_by > transaction_timestamp() FROM risk.list_entry AS e
WHERE e.subject = $1 AND ($2::uuid IS NULL OR e.id > $2) AND ($3::text IS NULL OR e.list = $3) ORDER BY e.id LIMIT $4
