-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

-- A file that a return names is kept (RPT-036).
UPDATE report.run r SET state = 'expired'
WHERE r.state = 'ready' AND r.expires_at <= timestamptz 'epoch' + $1::bigint * interval '1 millisecond'
    AND NOT EXISTS (SELECT 1 FROM report.submission s WHERE s.report_id = r.id)
RETURNING r.file_ref, r.parts
