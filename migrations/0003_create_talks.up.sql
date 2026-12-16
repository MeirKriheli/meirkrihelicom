CREATE TABLE talks (
    id BIGSERIAL PRIMARY KEY,
    slug TEXT NOT NULL UNIQUE CHECK (slug <> ''),
    talk_url TEXT NOT NULL CHECK (talk_url LIKE '/talks/%'),
    thumbnail_url TEXT NOT NULL CHECK (thumbnail_url LIKE '/talks/%'),
    position INTEGER NOT NULL DEFAULT 0,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT now()
);

CREATE INDEX talks_position_idx ON talks (position, id);

CREATE TABLE talk_translations (
    talk_id BIGINT NOT NULL REFERENCES talks(id) ON DELETE CASCADE,
    language TEXT NOT NULL CHECK (language IN ('he', 'en')),
    title TEXT NOT NULL CHECK (title <> ''),
    description TEXT NOT NULL DEFAULT '',
    PRIMARY KEY (talk_id, language)
);

INSERT INTO talks (slug, talk_url, thumbnail_url, position) VALUES
    ('html-over-the-wire', '/talks/html-over-the-wire/index.html', '/talks/html-over-the-wire.png', 1),
    ('trust-the-process', '/talks/trust/index.html', '/talks/rust-intro.png', 2),
    ('no-orm', '/talks/no-orm/index.html', '/talks/no-orm.png', 3),
    ('vuejs', '/talks/vuejs/index.html', '/talks/vuejs.png', 4),
    ('asyncio', '/talks/asyncio/index.html', '/talks/asyncio.png', 5),
    ('django-18', '/talks/django-18/index.html', '/talks/django-18.png', 6),
    ('tmux-vim', '/talks/tmux-vim/index.html', '/talks/my_life_with_tmux_and_vim.png', 7),
    ('mongodb', '/talks/mongodb/index.html', '/talks/mongodb.png', 8),
    ('salt-stack', '/talks/salt/index.html', '/talks/salt.png', 9),
    ('sphinx', '/talks/sphinx/sphinx.html', '/talks/sphinx.png', 10),
    ('html-mobile', '/talks/mobile/htmlmobile.html', '/talks/mobile.png', 11),
    ('tornado', '/talks/tornado/tornado.html', '/talks/tornado.png', 12),
    ('html5', '/talks/html5/html5.html', '/talks/html5.png', 13),
    ('buildout', '/talks/buildout/buildout.html', '/talks/buildout.png', 14),
    ('django-i18n', '/talks/django-i18n/django-i18n.html', '/talks/django-i18n.png', 15);

INSERT INTO talk_translations (talk_id, language, title, description)
SELECT t.id, v.language, v.title, v.description
FROM (VALUES
    ('html-over-the-wire', 'he', 'HTML over the wire', 'סקירת ההיסטוריה של ג''אווהסקריפט והתשתיות סביבה והיכרות עם כלים המספקים פתרון חלופי של HTML partials'),
    ('trust-the-process', 'he', 'מבוא ל־Rust', 'מבוא ל־Rust ו־Cargo'),
    ('no-orm', 'he', 'NoORM', 'המקרים בהם עלינו להסתכל מעבר לתשתית ה־ORM שלנו.'),
    ('vuejs', 'he', 'Vue.js', 'תשתית הג''אווהסקריפט הפרוגרסיבית'),
    ('asyncio', 'he', 'AsyncIO', 'Asynchronous I/O, event loop, coroutines and tasks'),
    ('django-18', 'he', 'מה חדש ב־Django 1.8', 'החידושים והשינויים ב-Django 1.8'),
    ('tmux-vim', 'he', 'החיים שלי עם tmux ו־vim', 'tmux, vim, העבודה שלי עימם ותוספים אהובים עלי.'),
    ('mongodb', 'he', 'MongoDB', 'MongoDB הוא בסיס נתונים בקוד פתוח, מוכוון מסמכים, סקאלאבילי ובעל ביצועים מהירים.'),
    ('salt-stack', 'he', 'Salt Stack', 'ניהול מהיר של תצורת שרתים והרצת פקודות מרחוק.'),
    ('sphinx', 'he', 'Sphinx - תיעוד בפעולה', 'Sphinx הוא מחולל תיעוד הכתוב בפייתון. כולל: reStructuredText וכתיבת תיעוד כללי, מתחם הפייתון וקצת לגבי פרל.'),
    ('html-mobile', 'he', 'תשתיות html עבור התקנים ניידים', 'תשתיות לפיתוח יישומי mobile מבוססי html5. כולל: jQuery mobile‏, Dojo-mobile ו־Sencha Touch.'),
    ('tornado', 'he', 'Tornado - שרת יישומי הווב', 'שרת ותשתית מבוססי פייתון לפיתוח יישומי ווב אסינכרוניים, מענה לבעיית ה־C10K.'),
    ('html5', 'he', 'HTML 5', 'סמנטי, מיקרו-מידע, טפסים, canvas, וידאו, geolocation, אחסון, offline ודו־כיווניות.'),
    ('buildout', 'he', 'zc.buildout', 'מערכת בניה מבוססת פייתון לתצורה, הרכבה והפצת יישומי מרובי רכיבים.'),
    ('django-i18n', 'he', 'דו־כיווניות, i18n, L10n ו־Django', 'דו־כיווניות, בינאום ותרגום בכלל, ו־Django בפרט.'),
    ('html-over-the-wire', 'en', 'HTML over the wire', 'Review of JS, the tooling and frameworks followed by an intro to alternative solutions serving HTML partials'),
    ('trust-the-process', 'en', 'Intro to Rust', 'Intro to Rust and Cargo'),
    ('no-orm', 'en', 'NoORM', 'Looking beyond the realms of our ORM'),
    ('vuejs', 'en', 'Vue.js', 'The Progressive JavaScript Framework'),
    ('asyncio', 'en', 'AsyncIO', 'Asynchronous I/O, event loop, coroutines and tasks'),
    ('django-18', 'en', 'What''s new in Django 1.8', 'New features, deprecations and removals in Django 1.8'),
    ('tmux-vim', 'en', 'My life with tmux and vim', 'tmux, vim, my workflow and favorite plugins.'),
    ('mongodb', 'en', 'MongoDB', 'MongoDB is a scalable, high-performance, open source document oriented database.'),
    ('salt-stack', 'en', 'Salt Stack', 'Fast configuration management and remote execution'),
    ('sphinx', 'en', 'Sphinx - Documentation in Action', 'Sphinx is Python based documentation generator. Covering reStructuredText and writing documentation, the Python domain and a bit of Perl.'),
    ('html-mobile', 'en', 'Mobile html toolkits', 'Toolkits for html5 based mobile web applications. Including: jQuery mobile, Dojo-mobile and Sencha Touch.'),
    ('tornado', 'en', 'Tornado - web application server', 'Python based server and framework for asynchronous web application, helping with the C10K problem.'),
    ('html5', 'en', 'HTML 5', 'Semantic, micro-formats, forms canvas, video, geolocation, storage, offline and Bi-directional text.'),
    ('buildout', 'en', 'zc.buildout', 'Python-based build system for creating, assembling and deploying applications from multiple parts.'),
    ('django-i18n', 'en', 'Bi-directional text, i18n, L10n and Django', 'Bi-directional text, internationalization and translation in general and Django specfifc.')
) AS v(slug, language, title, description)
JOIN talks t ON t.slug = v.slug;

-- Talks are now rendered from the talks table; keep only the page intro copy.
UPDATE page_translations pt
SET body_source = rtrim(split_part(pt.body_source, '<div class="talk-grid">', 1)),
    body_html = rtrim(split_part(pt.body_html, '<div class="talk-grid">', 1))
FROM pages p
WHERE pt.page_id = p.id
  AND p.kind = 'talks'
  AND (strpos(pt.body_source, '<div class="talk-grid">') > 0
       OR strpos(pt.body_html, '<div class="talk-grid">') > 0);
