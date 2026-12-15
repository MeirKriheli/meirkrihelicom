# meirkriheli.com

Meir Kriheli's bilingual (Hebrew/English) personal website, built with
[Lahak](https://lahak.dev).

Content lives in PostgreSQL: Markdown/HTML source is edited through the Lahak
admin, while rendered HTML is stored as a derived cache. The site preserves the
historical URLs, feeds, Disqus comments, and static talks assets from the
previous Hugo site.

## Requirements

- Rust 1.94.0 or newer
- PostgreSQL
- For deployment: nginx and systemd (see `deploy/`)

## Local development

Create the development database (default configuration uses the `meir` role
and the `meirkriheli` database; adjust `config/dev.toml` as needed):

```shell
createdb meirkriheli
```

Apply migrations, import the legacy content tree (`content/`), and run the
server:

```shell
LAHAK_SETTINGS=config/dev.toml cargo run -- migrate
LAHAK_SETTINGS=config/dev.toml cargo run -- import-hugo
LAHAK_SETTINGS=config/dev.toml cargo run -- run-server
```

Open <http://127.0.0.1:8000/>.

For development with automatic rebuild/restart on file and template changes,
install [`cargo-watch`](https://crates.io/crates/cargo-watch) and run:

```shell
cargo install cargo-watch
LAHAK_SETTINGS=config/dev.toml cargo watch -x 'run -- run-server'
```

Create an admin account (staff + superuser) non-interactively or via a TTY:

```shell
LAHAK_SETTINGS=config/dev.toml cargo run -- create-user \
  --username admin --email admin@example.com --admin --superuser
```

The admin site is at `/admin`. Posts, pages, and tags are managed there,
including both Hebrew and English translations. Markdown/HTML is sanitized with
`ammonia` before the rendered HTML is stored or served.

## Commands

- `migrate` / `show-migrations` — manage application database migrations.
- `import-hugo --content-dir content` — import/update the legacy Hugo content
  tree. It is idempotent by slug; content files are only a migration source and
  are not read by the running server.
- `render-content` — re-render all stored source columns into cached HTML.
- `create-user` — create a Lahak auth user; use `--admin --superuser` for admin
  access.
- `check` / `check --deploy` / `check --database` — run project checks.
- `dump-config` — inspect the merged configuration.
- `collect-static` — export embedded assets (`/static/site/...` etc.) if nginx
  should serve them.
- `show-routes` — list registered application routes.
- `run-server` — run the production/development server.

## Structure

- `src/apps/site/` — the site app: public routes, content queries, Markdown
  renderer/sanitizer, Hugo importer, admin CRUD modules, and CLI commands.
- `src/apps/site/admin/` — bilingual post/page/tag admin modules.
- `src/cli.rs` — CLI entry point and production server wrapper.
- `src/security.rs` — production Content Security Policy for Disqus and YouTube.
- `migrations/` — content schema.
- `templates/` — Askama templates using Pico CSS with the Solarized palette and
  Alef font.
- `assets/` — embedded site CSS/JS (served under `/static/site/`).
- `locales/` — Fluent UI translations.
- `static/` — legacy static media (`/img`, `/font`, `/talks`) served by nginx in
  production and by the app's development static routes.
- `content/` — legacy Hugo Markdown source, used only by `import-hugo`.
- `config/` — development config and production example.
- `deploy/` — nginx, systemd, and environment examples.

## Internationalization and URLs

- Hebrew is the default language at `/`; English is served under `/en`.
  (`/en/` redirects to `/en`, matching Lahak's localized root convention.)
- Posts are mirrored by shared slug and date: `/<year>/<month>/<slug>/` and
  `/en/<year>/<month>/<slug>/`.
- Tags: `/tags/` and `/tags/<slug>/` (plus English equivalents).
- Feeds: `/feed.rss`, `/posts/feed.rss`, `/tags/feed.rss`, and
  `/tags/<slug>/feed.rss` (plus `/en/...`). Legacy `/blog.rss` and `/tag.rss`
  redirect permanently.
- `/sitemap.xml` includes hreflang alternates.

## Deployment

See `config/production.example.toml`, `deploy/nginx/meirkriheli.conf.example`,
`deploy/systemd/meirkriheli.service.example`, and
`deploy/meirkriheli.env.example`. In short:

1. Provision PostgreSQL and create the `meirkriheli` database/role.
2. Install the release binary, config, and environment file (provide
   `LAHAK_APPLICATION__SECRET_KEY` and `LAHAK_DATABASE__PASSWORD`).
3. Run `meirkrihelicom migrate` and `meirkrihelicom import-hugo` once on the
   server (or seed the database from a backup).
4. Copy only the legacy static media tree (`static/`) to
   `/srv/meirkriheli.com/static/`.
5. Install the nginx vhost: static media is served directly at `/img`, `/font`,
   `/talks/<name>/...`; `/talks/` itself and all other routes proxy to Lahak.
6. Configure CSP: the custom server applies the Disqus/YouTube-compatible CSP in
   `src/security.rs` in production.
