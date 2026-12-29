-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT m.charge_codes, m.charge_amounts, m.charge_payers, m.quote_id, m.approval_id,
    m.approval_hash, m.hold_id, m.note_ref, m.created_ms, m.final_ms, m.state, m.id,
    coalesce(r.reference, d.reference)
FROM movement.movement AS m
LEFT JOIN movement.quote_reference AS r ON r.quote_id = m.quote_id
LEFT JOIN movement.quote_debit AS d ON d.quote_id = m.quote_id
WHERE m.id = ANY ($1) ORDER BY m.id
LIMIT cardinality($1)
