-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

SELECT json_build_object('id', r.id::text, 'state', r.state, 'spec', r.spec,
    'requested_by', r.requested_by,
    'data_as_of', (extract(epoch FROM r.data_as_of) * 1000)::bigint,
    'sha256', encode(r.sha256, 'hex'), 'rows', r.line_count, 'size', r.size_bytes,
    'parts', r.parts, 'file_ref', r.file_ref,
    'expires_at', (extract(epoch FROM r.expires_at) * 1000)::bigint,
    'supersedes', r.supersedes::text, 'changed_lines', r.changed_lines,
    'reason_code', r.reason_code, 'attempts', r.attempts,
    'superseded', EXISTS (SELECT 1 FROM report.run n
        WHERE n.family = r.family AND n.sha256 IS NOT NULL AND n.sha256 <> r.sha256
            AND (n.requested_at, n.id) > (r.requested_at, r.id)))::text
FROM report.run r WHERE r.id = $1 LIMIT 1
