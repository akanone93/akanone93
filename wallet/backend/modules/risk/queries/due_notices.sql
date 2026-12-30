SELECT e.id, e.owner FROM risk.list_entry AS e
WHERE e.state <> 'ended' AND e.expires_at > transaction_timestamp()
    AND e.expires_at <= transaction_timestamp() + interval '7 days'
    AND NOT EXISTS (SELECT 1 FROM risk.notice AS n WHERE n.entry_id = e.id)
ORDER BY e.expires_at LIMIT $1
