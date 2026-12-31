-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT jsonb_strip_nulls(jsonb_build_object('textId', t.text_id,
    'textVersion', t.text_version, 'purpose', 'CONSENT_PURPOSE_' || upper(t.purpose),
    'mode', 'CONSENT_TERMS_MODE_' || upper(t.mode),
    'effectiveFrom', consent.instant(t.effective_from),
    'acceptBy', consent.instant(t.accept_by)))::text
FROM consent.terms AS t
WHERE NOT EXISTS (SELECT FROM consent.record AS a WHERE a.party_id = $1
    AND a.purpose = t.purpose AND a.text_id = t.text_id AND a.text_version = t.text_version)
    -- A replaced version can no longer be accepted.
    AND NOT EXISTS (SELECT FROM consent.terms AS l WHERE l.purpose = t.purpose
        AND l.effective_from > t.effective_from)
ORDER BY t.effective_from LIMIT 50
