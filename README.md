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

Apply migrations and run the server:

```shell
LAHAK_SETTINGS=config/dev.toml cargo run -- migrate
LAHAK_SETTINGS=config/dev.toml cargo run -- run-server
```

Open <http://127.0.0.1:8000/>. Content is managed through `/admin` or restored
from an existing database dump.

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

Site CSS/JS under `assets/` is processed at build time by `build.rs` using
`lahak-assets-build`: CSS is minified (to `*.min.css`) and both CSS and JS get
gzip sidecars for Lahak's static asset server. Rebuild the Rust app after
changing those files; no separate npm step is needed for site CSS.

Splash hero images have responsive WebP/JPEG variants generated with
ImageMagick 7 (`magick`):

```shell
./scripts/optimize-images.sh
```

Run it after adding or replacing images under `static/img/splash/`. A page's
`featured_image` set to `/img/splash/<name>.jpg` expects the generated
`<name>-{640,960,1440}.{webp,jpg}` files; other image paths fall back to the
original image without `srcset`. The script also regenerates
`static/img/body_bg.webp`.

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

- `build.rs` — build-time processing (minify/gzip) for embedded site assets.
- `src/apps/site/` — the site app: public routes, content queries, Markdown
  renderer/sanitizer, admin CRUD modules, and CLI commands.
- `src/apps/site/admin/` — bilingual post/page/tag/talk admin modules.
- `src/cli.rs` — CLI entry point and production server wrapper.
- `src/security.rs` — production Content Security Policy for Disqus and YouTube.
- `migrations/` — content schema.
- `templates/` — Askama templates using Pico CSS with the Solarized palette and
  Alef font.
- `assets/` — embedded site CSS/JS sources, processed by `build.rs` and served
  under `/static/site/`.
- `locales/` — Fluent UI translations.
- `static/` — legacy static media (`/img`, `/font`, `/talks`) served by nginx in
  production and by the app's development static routes. Reveal.js talks are
  each a single self-contained `index.html` under `static/talks/<slug>/`.
  Generated splash variants live in `static/img/splash/`.
- `scripts/bundle-talk.mjs` — bundles a reveal.js talk directory into that
  single HTML file (`npm run bundle-talk`).
- `scripts/optimize-images.sh` — generates responsive splash hero variants and
  `static/img/body_bg.webp` with ImageMagick 7.
- `scripts/build-release.sh` — builds the release binary in an older-glibc
  container for deployment.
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

Content lives in PostgreSQL in production. If you have content/admin changes
in your local database, copy the database with `pg_dump`.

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
   database/role, then restore a local dump:

   ```shell
   # Local machine
   pg_dump -h localhost -d meirkriheli --no-owner --no-privileges -f /tmp/meirkriheli.sql
   scp /tmp/meirkriheli.sql server:/tmp/

   # Server
   sudo -u postgres psql -c "CREATE ROLE meirkriheli LOGIN PASSWORD '...';"
   sudo -u postgres createdb -O meirkriheli meirkriheli
   sudo -u postgres psql -d meirkriheli -v ON_ERROR_STOP=1 -f /tmp/meirkriheli.sql
   ```

   Run `migrate` once to verify/apply any pending migrations. Migration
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
   `src/security.rs` in production.

### Updating an existing deployment

Code and template changes are delivered by replacing the binary, static media
changes are synced separately, and database migrations are run explicitly.
No database copy is needed for code-only updates; if you also changed content
locally, transfer the database as described above.

1. **Build and prepare locally:**

   ```shell
   ./scripts/build-release.sh
   ```

   If you added or replaced images under `static/img/splash/` or changed
   `static/img/body_bg.png`, regenerate the responsive variants:

   ```shell
   ./scripts/optimize-images.sh
   ```

   The generated files are part of `static/` and should be committed/deployed
   with the rest of the media.

2. **Copy the new binary and static media to the server:**

   ```shell
   rsync -a static/ server:/srv/meirkriheli.com/static/
   scp dist/meirkrihelicom server:/tmp/meirkrihelicom.new
   ```

   If your nginx serves exported embedded assets (via `collect-static`) rather
   than proxying `/static/site/...` to the app, rerun `collect-static` with the
   new binary and sync the exported files as well.

3. **Back up, install, migrate, and restart on the server:**

   ```shell
   # Back up the database and the currently running binary
   pg_dump -h localhost -U meirkriheli -d meirkriheli \
     --no-owner --no-privileges -f ~/meirkriheli-backup-$(date +%F).sql
   sudo cp /srv/meirkriheli.com/bin/meirkrihelicom \
     /srv/meirkriheli.com/bin/meirkrihelicom.prev
   sudo install -m 0755 /tmp/meirkrihelicom.new \
     /srv/meirkriheli.com/bin/meirkrihelicom

   # Stop the service, apply migrations, refresh cached content, restart
   sudo systemctl stop meirkriheli
   sudo /srv/meirkriheli.com/bin/meirkrihelicom \
     --config /etc/meirkriheli/lahak.toml migrate
   sudo /srv/meirkriheli.com/bin/meirkrihelicom \
     --config /etc/meirkriheli/lahak.toml render-content
   sudo systemctl start meirkriheli
   ```

   If the configuration keeps secrets only in
   `/etc/meirkriheli/meirkriheli.env`, export that environment before running
   the CLI commands manually. `render-content` is safe to run on every update
   and refreshes cached body/TOC HTML from the stored sources.

4. **Update nginx only if the vhost example changed:** compare
   `deploy/nginx/meirkriheli.conf.example` with the installed vhost, apply any
   changes (for example, the example now uses `expires 30d` for `/img/` and
   `/talks/`), then reload:

   ```shell
   sudo nginx -t && sudo systemctl reload nginx
   ```

5. **Verify the update:**

   ```shell
   curl -fsS http://127.0.0.1:8000/health-check
   sudo systemctl status meirkriheli
   sudo journalctl -u meirkriheli -n 50 --no-pager
   ```

   Check `/`, `/en`, a post, `/admin`, and that static assets load (for example
   `/static/site/css/site.min.css` returns gzip when requested with
   `Accept-Encoding: gzip`, and `/img/splash/welcome-960.webp` returns 200).

6. **Roll back if needed:** restore the previous binary and restart:

   ```shell
   sudo install -m 0755 /srv/meirkriheli.com/bin/meirkrihelicom.prev \
     /srv/meirkriheli.com/bin/meirkrihelicom
   sudo systemctl restart meirkriheli
   ```

   Restore the database dump only if the failed update applied an incompatible
   migration, and revert the nginx config followed by
   `sudo nginx -t && sudo systemctl reload nginx` if it was changed.
