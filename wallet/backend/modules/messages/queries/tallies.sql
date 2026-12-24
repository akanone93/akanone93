SELECT t.id, t.trial, sum(t.sent)::bigint, sum(t.delivered)::bigint, sum(t.failed)::bigint,
    sum(t.skipped)::bigint
FROM (
    SELECT r.campaign_id AS id, r.trial,
        count(*) FILTER (WHERE d.handed_over_at IS NOT NULL) AS sent,
        count(*) FILTER (WHERE d.state = 'delivered') AS delivered,
        count(*) FILTER (WHERE d.state IN ('failed', 'expired')) AS failed,
        count(*) FILTER (WHERE d.state = 'skipped'
            OR (r.state = 'skipped' AND d.message_id IS NULL)) AS skipped
    FROM message.recipient AS r
    LEFT JOIN message.delivery AS d ON d.message_id = r.message_id
    WHERE r.campaign_id = ANY($1)
    GROUP BY r.campaign_id, r.trial) AS t
GROUP BY t.id, t.trial
ORDER BY t.id, t.trial LIMIT 200
