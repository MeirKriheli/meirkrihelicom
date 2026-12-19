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

The admin Markdown editor (CodeMirror 6) is bundled from
`frontend/admin/markdown-editor.js` into `assets/js/admin-markdown-editor.js`.
If you change the frontend source, rebuild the embedded asset with:

```shell
npm install
npm run build
```

Node.js is only needed for that asset build; the server does not require it at
runtime.

Reveal.js talks are single self-contained HTML files. To turn a reveal.js talk
source directory into one file (system fonts, inline CSS/JS/media, large GIFs
converted to looping MP4s when `ffmpeg` is available):

```shell
npm run bundle-talk -- path/to/talk-source <slug>
```

The output is `static/talks/<slug>/index.html`. Add the talk metadata and
thumbnail path in the admin `Talks` section; the thumbnail and talk HTML remain
static files under `static/talks/`. New talks are placed first automatically
when the optional position field is left blank.

Create an admin account (staff + superuser) non-interactively or via a TTY:

```shell
LAHAK_SETTINGS=config/dev.toml cargo run -- create-user \
  --username admin --email admin@example.com --admin --superuser
```

The admin site is at `/admin`. Posts, pages, tags, and talks are managed there,
including both Hebrew and English translations for posts, pages, and talks.
Markdown/HTML is sanitized with `ammonia` before the rendered HTML is stored or
served.

## Commands

- `migrate` / `show-migrations` — manage application database migrations.
- `import-hugo --content-dir content` — import/update the legacy Hugo content
  tree, including talk metadata extracted from the `talks.html` slide cards. It
  is idempotent by slug; content files are only a migration source and are not
  read by the running server.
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
- `src/apps/site/admin/` — bilingual post/page/tag/talk admin modules.
- `src/cli.rs` — CLI entry point and production server wrapper.
- `src/security.rs` — production Content Security Policy for Disqus and YouTube.
- `migrations/` — content schema.
- `templates/` — Askama templates using Pico CSS with the Solarized palette and
  Alef font.
- `assets/` — embedded site CSS/JS (served under `/static/site/`).
- `locales/` — Fluent UI translations.
- `static/` — legacy static media (`/img`, `/font`, `/talks`) served by nginx in
  production and by the app's development static routes. Reveal.js talks are
  each a single self-contained `index.html` under `static/talks/<slug>/`.
- `scripts/bundle-talk.mjs` — bundles a reveal.js talk directory into that
  single HTML file (`npm run bundle-talk`).
- `scripts/build-release.sh` — builds the release binary in an older-glibc
  container for deployment.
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
  `/tags/<slug>/feed.rss` (plus `/en/...`). Legacy `/blog.rss`, `/tag.rss`,
  `/categories/feed.rss`, `/tags/tags/feed.rss`, and
  `/tags/<slug>/tag.rss` (with or without trailing slash) redirect permanently.
- `/sitemap.xml` includes hreflang alternates.

## Deployment

See `config/production.example.toml`, `deploy/nginx/meirkriheli.conf.example`,
`deploy/systemd/meirkriheli.service.example`, and
`deploy/meirkriheli.env.example`.

Content lives in PostgreSQL in production; the running binary never reads the
legacy Markdown files. If you have content/admin changes in your local
database, copy the database with `pg_dump`; if production should start from the
legacy source, run `import-hugo` once on the server instead.

1. **Build the release binary:**

   ```shell
   ./scripts/build-release.sh
   ```

   This builds inside `rust:1.94-slim-bullseye` (glibc 2.31) so the binary
   also runs on older servers such as Ubuntu 22.04, and writes
   `dist/meirkrihelicom`. Alternatively, on a compatible Linux host or the
   server:

   ```shell
   cargo build --release --locked
   ```

2. **Prepare the server directories** (back up the old static document root
   first):

   ```shell
   sudo mkdir -p /srv/meirkriheli.com/bin /srv/meirkriheli.com/static
   sudo install -m 0755 dist/meirkrihelicom /srv/meirkriheli.com/bin/
   # Keep the historical media URLs: /img, /font, /talks and /favicon.ico
   rsync -a static/ server:/srv/meirkriheli.com/static/
   ```

   Install the binary to `/srv/meirkriheli.com/bin/meirkrihelicom`, config to
   `/etc/meirkriheli/lahak.toml`, and environment file to
   `/etc/meirkriheli/meirkriheli.env` (provide
   `LAHAK_APPLICATION__SECRET_KEY` and `LAHAK_DATABASE__PASSWORD`).

3. **Create PostgreSQL and transfer content.** On the server create the
   database/role, then either restore a local dump (preserves admin edits):

   ```shell
   # Local machine
   pg_dump -h localhost -d meirkriheli --no-owner --no-privileges -f /tmp/meirkriheli.sql
   scp /tmp/meirkriheli.sql server:/tmp/

   # Server
   sudo -u postgres psql -c "CREATE ROLE meirkriheli LOGIN PASSWORD '...';"
   sudo -u postgres createdb -O meirkriheli meirkriheli
   sudo -u postgres psql -d meirkriheli -v ON_ERROR_STOP=1 -f /tmp/meirkriheli.sql
   ```

   Or start from the legacy content tree on the server:

   ```shell
   /srv/meirkriheli.com/bin/meirkrihelicom --config /etc/meirkriheli/lahak.toml migrate
   /srv/meirkriheli.com/bin/meirkrihelicom --config /etc/meirkriheli/lahak.toml import-hugo --content-dir /tmp/meirkriheli-content
   ```

   Then run `migrate` once to verify/apply any pending migrations. Migration
   `0003_create_talks` creates the talks tables, seeds the legacy talk entries,
   and removes the old card grid from the stored talks page body. If you
   restored an existing dump, run `render-content` once so cached body/TOC HTML
   is regenerated by the deployed renderer:

   ```shell
   /srv/meirkriheli.com/bin/meirkrihelicom --config /etc/meirkriheli/lahak.toml render-content
   ```

   Do not reuse a local development admin password in production — create a
   production admin account (or change/delete the restored dev one).

4. **Install and start the systemd service**:

   ```shell
   sudo cp deploy/systemd/meirkriheli.service.example /etc/systemd/system/meirkriheli.service
   # Adjust paths/user if needed, then:
   sudo systemctl daemon-reload
   sudo systemctl enable --now meirkriheli
   sudo systemctl status meirkriheli
   ```

   The service example runs the binary with `--config` before the subcommand,
   and `WorkingDirectory=/srv/meirkriheli.com`.

5. **Replace the nginx vhost** with `deploy/nginx/meirkriheli.conf.example`.
   Static media stays on disk at `/img`, `/font`, `/talks/<name>/...` and
   `/favicon.ico` under `/srv/meirkriheli.com/static/`; the `/talks/` page
   itself and every other route proxy to Lahak on `127.0.0.1:8000`. The app
   handles legacy `/blog.rss` and `/tag.rss` redirects, feeds, 404 pages, and
   trailing-slash redirects, so remove the old document-root `try_files`,
   `error_page`, and `rewrite` rules. If your media still lives directly under
   `/srv/meirkriheli.com/{img,font,talks}`, move it into the `static/`
   directory from step 2 or adjust the aliases accordingly. Keep the old
   vhost/document root as a rollback backup, then run:

   ```shell
   sudo nginx -t && sudo systemctl reload nginx
   ```

   The example matches the Certbot-managed TLS files in
   `/etc/letsencrypt/options-ssl-nginx.conf` and
   `/etc/letsencrypt/ssl-dhparams.pem`; adjust those paths if your Certbot
   layout differs. If production keeps the default `/admin` path,
   `check --deploy` reports `site.security.W001`: either configure a
   non-default `admin_url`, restrict/rate-limit `/admin` at nginx, or silence
   that check in `checks.silenced`.

6. **Verify** `/`, `/en`, posts, `/talks/`, feeds, `/sitemap.xml`, redirects,
   and `/admin`. The custom server applies the Disqus/YouTube-compatible CSP in
   `src/security.rs` in production. The old `sync.sh`/`public/` static deploy is
   no longer used.
