SELECT i.id, i.party_id FROM operations.item AS i
WHERE i.state IN ('new', 'returned', 'escalated') AND i.kind = ANY($1)
ORDER BY i.priority, i.deadline_at, i.id
LIMIT 200
