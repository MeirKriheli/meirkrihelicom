CREATE TABLE posts (
    id BIGSERIAL PRIMARY KEY,
    slug TEXT NOT NULL UNIQUE CHECK (slug <> ''),
    published_at TIMESTAMPTZ NOT NULL,
    published_date DATE NOT NULL,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT now()
);

CREATE INDEX posts_published_date_idx ON posts (published_date DESC, id DESC);

CREATE TABLE post_translations (
    post_id BIGINT NOT NULL REFERENCES posts(id) ON DELETE CASCADE,
    language TEXT NOT NULL CHECK (language IN ('he', 'en')),
    title TEXT NOT NULL,
    summary_source TEXT NOT NULL DEFAULT '',
    summary_html TEXT NOT NULL DEFAULT '',
    body_source TEXT NOT NULL DEFAULT '',
    body_html TEXT NOT NULL DEFAULT '',
    toc_requested BOOLEAN NOT NULL DEFAULT FALSE,
    toc_html TEXT,
    PRIMARY KEY (post_id, language)
);

CREATE TABLE tags (
    id BIGSERIAL PRIMARY KEY,
    slug TEXT NOT NULL UNIQUE CHECK (slug <> ''),
    name TEXT NOT NULL,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT now()
);

CREATE TABLE post_tags (
    post_id BIGINT NOT NULL REFERENCES posts(id) ON DELETE CASCADE,
    tag_id BIGINT NOT NULL REFERENCES tags(id) ON DELETE CASCADE,
    PRIMARY KEY (post_id, tag_id)
);

CREATE INDEX post_tags_tag_id_idx ON post_tags (tag_id);

CREATE TABLE pages (
    id BIGSERIAL PRIMARY KEY,
    slug TEXT NOT NULL UNIQUE CHECK (slug <> ''),
    kind TEXT NOT NULL CHECK (kind IN ('home', 'posts_index', 'tags_index', 'talks', 'page')),
    body_format TEXT NOT NULL DEFAULT 'markdown' CHECK (body_format IN ('markdown', 'html')),
    featured_image TEXT,
    menu_order INTEGER,
    show_in_menu BOOLEAN NOT NULL DEFAULT FALSE,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT now()
);

CREATE TABLE page_translations (
    page_id BIGINT NOT NULL REFERENCES pages(id) ON DELETE CASCADE,
    language TEXT NOT NULL CHECK (language IN ('he', 'en')),
    title TEXT NOT NULL,
    description TEXT NOT NULL DEFAULT '',
    body_source TEXT NOT NULL DEFAULT '',
    body_html TEXT NOT NULL DEFAULT '',
    PRIMARY KEY (page_id, language)
);
