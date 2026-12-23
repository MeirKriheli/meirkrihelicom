# Changelog

All notable changes to meirkriheli.com are documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [0.2.4] - 2026-12-23

### Changed

- Updated Lahak to 0.9.0.
- Switched to Lahak's re-exported supporting crates, removing duplicate direct
  dependencies.
- Tuned debug and release build profiles for faster local iteration and better
  release performance.
- Replaced the post tags checkbox list with Lahak's searchable two-pane
  `FilteredSelectMultiple` widget.
- Admin model forms now include "Save and continue editing" and "Save and add
  another" actions.
- Admin edit pages for posts, pages, tags, and talks now include a localized
  "View on site" link in the page heading.
- Centered the tag cloud on the tags page.
- Capped the talks grid at three columns on large widths.
- Added cache-busting query strings to public site CSS and JS URLs.

## [0.2.3] - 2026-12-20

### Changed

- Isolated the page title and site name directions in HTML document titles so
  mixed RTL/LTR titles render correctly in browser tabs and tooltips.
- Hardened `scripts/update-site.sh`: upload static media to a staging directory
  and install it with normalized permissions (optional `REMOTE_STATIC_OWNER`),
  support interactive `sudo` prompts over `ssh -t`, read root-only env files
  for database backups, retry the health check, and support
  `HEALTH_CHECK_HOST`.

## [0.2.2] - 2026-12-20

### Added

- Added `scripts/update-site.sh` to build, sync, upload, and apply updates to
  an existing deployment over SSH.
- Documented the image optimization and embedded asset build pipeline, and the
  process for updating an existing deployment.

### Changed

- Made deployment scripts, documentation, and examples environment-driven with
  placeholders instead of storing production users, paths, service names, and
  database names.
- Updated Lahak to 0.4.0.

## [0.2.1] - 2026-12-19

### Added

- Responsive WebP/JPEG variants for splash hero images, with JPEG fallback,
  high fetch priority on hero images, and `scripts/optimize-images.sh` to
  regenerate them.
- Build-time minification and gzip sidecars for embedded site CSS/JS assets.

### Changed

- Converted the body background pattern to WebP.
- Loaded the syntax highlighting stylesheet only on post and page views.
- Extended static media cache lifetime to 30 days in the nginx example.

### Fixed

- Fixed inline code contrast in the light theme.

## [0.2.0] - 2026-12-19

### Removed

- Removed the remaining legacy Hugo material: the `content/` tree, the
  `import-hugo` command and importer module, the old `sync.sh` build/deploy
  script, generated `public/`/`resources/` outputs, and the unused
  `serde_yaml_ng` dependency.

### Changed

- Development `staticfiles` output now defaults to `dist/staticfiles`.

## [0.1.7] - 2026-12-19

### Added

- Splash images for the Toolbox, Talks, Links, About, and Image credits pages.

## [0.1.6] - 2026-12-19

### Changed

- Displayed posts on tag pages in the same responsive card grid as other post
  listing pages.

## [0.1.5] - 2026-12-19

### Added

- Appended a localized "read more" link to each RSS feed item.

### Changed

- Limited RSS feeds to the 20 most recent posts.

## [0.1.4] - 2026-12-19

### Fixed

- Redirect legacy `/tags/<slug>/tag.rss` URLs without an intermediate 308 so
  feed readers that only understand older redirect status codes can follow
  them.

## [0.1.3] - 2026-12-19

### Fixed

- Redirect legacy `/tags/<slug>/tag.rss/` feeds to `/tags/<slug>/feed.rss`.
- Return a normal 404 for non-numeric post date paths instead of an Axum URL
  parsing error.

## [0.1.2] - 2026-12-19

### Fixed

- Fixed the invisible text cursor in RTL Markdown editor fields on the dark
  admin theme.

## [0.1.1] - 2026-12-19

### Changed

- Adopted the named-field `AdminMeta::builder` API for the posts, pages,
  tags, and talks admin modules.
- Constrained prose on posts and standalone pages to a comfortable reading
  measure on wide screens, with improved paragraph and list spacing,
  underlined inline links, and lighter dark-theme body text.
- Bounded the tag cloud width and softened tag size differences.
- Improved tag-page hero contrast and made tag counts larger and easier to
  read.

### Fixed

- Removed the stray full-width border under standalone page titles.

## [0.1.0] - 2026-12-19

Initial Lahak release.

### Added

- PostgreSQL-backed bilingual (Hebrew/English) site built with Lahak, Askama,
  and Pico CSS, preserving historical URLs, feeds, Disqus comments, and static
  talks assets from the Hugo site.
- Localized admin for posts, pages, tags, and talks, including a CodeMirror
  Markdown editor, HTML sanitization, drafts, tag filtering, RTL language
  fields, and combined site/admin translations.
- RSS feeds, sitemap, canonical and `hreflang` metadata, Open Graph/Twitter
  metadata, JSON-LD structured data, social images, localized 404 page, and
  legacy Hugo taxonomy feed redirects.
- Talks content model with consolidated reveal.js talks and a talk-bundling
  script for generating self-contained presentation files.
- Middleware and template smoke tests, production CSP/security headers,
  nginx/systemd/TLS deployment examples, and a containerized release build
  script targeting older glibc servers.
- Project license files and SPDX headers.

### Changed

- Ported the public site from Hugo to Lahak templates and routes.
- Improved responsive layouts with card grids, mobile header/footer behavior,
  and a sticky footer.
- Updated light/dark theme handling for Pico and Solarized palettes.
- Improved accessibility, color contrast, reduced-motion support, heading
  structure, figure captions, and icon-based sharing links.
- Added a copy button to code blocks and adopted the official CC BY-SA badge.
- Stopped advertising internal admin and health-check paths in `robots.txt`.
- Updated to Lahak 0.3.1 and adopted its built-in admin no-index middleware.

### Removed

- Removed legacy Hugo configuration, themes, layouts, and build tooling.
- Removed unused legacy images and talk assets.
- Removed the site-local admin no-index middleware and unused `tower`
  development dependency.

### Fixed

- Normalized font file permissions.
- Sorted admin tags case-insensitively.

[0.2.0]: https://github.com/MeirKriheli/meirkrihelicom/releases/tag/v0.2.0
[0.1.6]: https://github.com/MeirKriheli/meirkrihelicom/releases/tag/v0.1.6
[0.1.5]: https://github.com/MeirKriheli/meirkrihelicom/releases/tag/v0.1.5
[0.1.4]: https://github.com/MeirKriheli/meirkrihelicom/releases/tag/v0.1.4
[0.1.3]: https://github.com/MeirKriheli/meirkrihelicom/releases/tag/v0.1.3
[0.1.2]: https://github.com/MeirKriheli/meirkrihelicom/releases/tag/v0.1.2
[0.1.1]: https://github.com/MeirKriheli/meirkrihelicom/releases/tag/v0.1.1
[0.1.0]: https://github.com/MeirKriheli/meirkrihelicom/releases/tag/v0.1.0
