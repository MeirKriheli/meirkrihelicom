-- Restore the original ascending positions used before descending ordering.
UPDATE talks
SET position = CASE slug
    WHEN 'html-over-the-wire' THEN 1
    WHEN 'trust-the-process' THEN 2
    WHEN 'no-orm' THEN 3
    WHEN 'vuejs' THEN 4
    WHEN 'asyncio' THEN 5
    WHEN 'django-18' THEN 6
    WHEN 'tmux-vim' THEN 7
    WHEN 'mongodb' THEN 8
    WHEN 'salt-stack' THEN 9
    WHEN 'sphinx' THEN 10
    WHEN 'html-mobile' THEN 11
    WHEN 'tornado' THEN 12
    WHEN 'html5' THEN 13
    WHEN 'buildout' THEN 14
    WHEN 'django-i18n' THEN 15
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
