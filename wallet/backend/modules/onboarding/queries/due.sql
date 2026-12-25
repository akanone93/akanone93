-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT a.id FROM onboarding.application AS a
WHERE a.state = 'checking'
  OR (a.state = 'approved' AND (a.kind IN ('upgrade', 'agent', 'merchant', 'business')
      OR (a.kind = 'link_customer' AND a.level_before IS DISTINCT FROM 'level0')
      OR (a.pin_set AND ((a.channel <> 'app' AND a.assisted_by IS NULL) OR a.device_registered))))
  OR (a.state = 'review' AND (NOT a.queued OR a.review_due_at <= transaction_timestamp()))
  OR (a.state IN ('started', 'collecting', 'approved') AND a.expires_at <= transaction_timestamp())
  OR (a.state IN ('started', 'collecting', 'approved') AND NOT a.pin_set
      AND a.handover_until <= transaction_timestamp())
  OR (a.state IN ('expired', 'abandoned') AND NOT a.purged
      AND a.updated_at <= transaction_timestamp() - $1::bigint * interval '1 millisecond')
-- Another order in every round, so that rows that wait do not hold up the rest.
ORDER BY random() LIMIT $2
