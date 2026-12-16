-- Talks now sort by descending position so newer talks have higher values.
-- Assign explicit legacy positions instead of flipping arithmetic, so the
-- migration is deterministic even if an import already used the new ordering.
UPDATE talks
SET position = CASE slug
    WHEN 'html-over-the-wire' THEN 15
    WHEN 'trust-the-process' THEN 14
    WHEN 'no-orm' THEN 13
    WHEN 'vuejs' THEN 12
    WHEN 'asyncio' THEN 11
    WHEN 'django-18' THEN 10
    WHEN 'tmux-vim' THEN 9
    WHEN 'mongodb' THEN 8
    WHEN 'salt-stack' THEN 7
    WHEN 'sphinx' THEN 6
    WHEN 'html-mobile' THEN 5
    WHEN 'tornado' THEN 4
    WHEN 'html5' THEN 3
    WHEN 'buildout' THEN 2
    WHEN 'django-i18n' THEN 1
    ELSE position
END
WHERE slug IN (
    'html-over-the-wire',
    'trust-the-process',
    'no-orm',
    'vuejs',
    'asyncio',
    'django-18',
    'tmux-vim',
    'mongodb',
    'salt-stack',
    'sphinx',
    'html-mobile',
    'tornado',
    'html5',
    'buildout',
    'django-i18n'
);
