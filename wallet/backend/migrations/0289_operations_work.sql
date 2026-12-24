-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

-- The last known value of each entry of a system page, so that a source that does not
-- answer is shown as not known with the time of this value (OPS-080, 082).
CREATE TABLE operations.system_value (
    area text NOT NULL,
    name text NOT NULL,
    state text NOT NULL,
    job_id text,
    seen_at timestamptz NOT NULL DEFAULT transaction_timestamp(),
    cause_id uuid NOT NULL,
    PRIMARY KEY (area, name)
);
SELECT kit.keep('operations.system_value', 'state');
