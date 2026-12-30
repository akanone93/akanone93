SELECT c.id, c.criteria::text FROM message.campaign AS c WHERE c.state = 'draft'
ORDER BY c.id LIMIT 1
