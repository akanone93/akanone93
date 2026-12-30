-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT json_build_object('party', d.party_id, 'ref', d.external_ref,
    'mandateRef', d.mandate_ref, 'amount', d.amount, 'currency', d.currency, 'day', d.day,
    'state', d.state, 'class', d.class, 'mandate', coalesce(d.mandate_id, p.mandate_id),
    'cap', d.cap, 'sent', d.sent, 'reason', d.reason, 'movement', d.movement_id,
    'until', d.reclaim_until, 'claimed', d.claimed_on IS NOT NULL, 'returnedBy', d.returned_by,
    'comingTold', d.told_coming, 'missingTold', d.told_missing, 'endTold', d.told_end,
    'payee', p.state, 'nameRef', p.name_ref, 'nameHash', encode(p.name_hash, 'hex'))::text
FROM payment.debit d
JOIN payment.debit_payee p ON p.party_id = d.party_id AND p.payee_hash = d.payee_hash
WHERE d.id = $1 LIMIT 1
