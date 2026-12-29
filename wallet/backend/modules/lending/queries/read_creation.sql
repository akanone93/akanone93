-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

SELECT json_build_object('sent', c.sent, 'state', c.state, 'approval', c.approval_id,
    'approved_at', floor(extract(epoch FROM c.approved_at) * 1000)::bigint,
    'contract_hash', o.contract_hash, 'reference', c.provider_ref, 'lines', c.lines,
    'copy', p.content, 'as_of', floor(extract(epoch FROM p.as_of) * 1000)::bigint,
    'read_at', floor(extract(epoch FROM p.read_at) * 1000)::bigint)::text
FROM lending.creation AS c
    JOIN lending.loan AS l ON l.id = c.loan_id
    JOIN lending.offer AS o ON o.application_id = l.application_id AND o.version = l.offer_version
    LEFT JOIN lending.copy AS p ON p.loan_id = c.loan_id
WHERE c.loan_id = $1
LIMIT 1
