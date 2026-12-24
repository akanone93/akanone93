SELECT c.state IN ('trial', 'running')
FROM message.message AS m JOIN message.campaign AS c ON c.id = m.campaign_id
WHERE m.id = $1
LIMIT 1
