-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

-- A file that a return names stays until the return is sent and `report.retention` has
-- passed since; where that time is not known, it stays (RPT-036).
UPDATE report.run r SET state = 'expired'
WHERE r.state = 'ready' AND r.expires_at <= timestamptz 'epoch' + $1::bigint * interval '1 millisecond'
    AND NOT EXISTS (SELECT 1 FROM report.submission s WHERE s.report_id = r.id
        AND (s.state <> 'submitted' OR $2::bigint IS NULL OR s.submitted_at
            > timestamptz 'epoch' + ($1::bigint - $2::bigint) * interval '1 millisecond'))
