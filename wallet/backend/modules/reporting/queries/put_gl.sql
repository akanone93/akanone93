-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

INSERT INTO report.gl_delivery AS d (business_date, state, source_sum, mapping_version,
    control_sum, file, line_count)
VALUES ($1::text::date, $2, $3, $4, sha256($5), $5, $6)
ON CONFLICT (business_date) DO UPDATE SET state = excluded.state,
    source_sum = excluded.source_sum, mapping_version = excluded.mapping_version,
    control_sum = excluded.control_sum, file = excluded.file, line_count = excluded.line_count,
    alerted = d.alerted AND excluded.state = 'blocked'
WHERE d.state = 'blocked'
