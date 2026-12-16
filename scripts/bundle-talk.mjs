#!/usr/bin/env node
/**
 * Bundle a reveal.js talk directory into one self-contained HTML file.
 *
 * Usage:
 *   npm run bundle-talk -- <source-dir> <slug> [--out <file>] [--no-video] [--no-minify]
 *
 * The source directory is left untouched; by default the output is written to
 * static/talks/<slug>/index.html. Local CSS, JS, plugins, fonts/imports, and
 * media are inlined. Old speaker-notes plugins are adapted to keep working
 * from the single file, and larger animated GIFs are converted to inline MP4
 * videos when ffmpeg is available.
 */

import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import { fileURLToPath } from 'node:url';
import { spawnSync } from 'node:child_process';
import { transformSync } from 'esbuild';

const REPO_ROOT = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '..');
const GIF_VIDEO_THRESHOLD = 500 * 1024;

const SYSTEM_FONT_CSS = `
.reveal,
.reveal h1,
.reveal h2,
.reveal h3,
.reveal h4,
.reveal h5,
.reveal h6 {
  font-family: system-ui, -apple-system, BlinkMacSystemFont, "Segoe UI", Roboto, "Helvetica Neue", Arial, "Noto Sans", sans-serif !important;
}
.reveal code,
.reveal pre,
.reveal kbd,
.reveal samp,
.reveal .hljs {
  font-family: ui-monospace, SFMono-Regular, Menlo, Monaco, Consolas, "Liberation Mono", "Courier New", monospace !important;
}
.reveal video {
  max-width: 95%;
  max-height: 95%;
}
`.trim();

const MIME_TYPES = {
  '.css': 'text/css',
  '.gif': 'image/gif',
  '.ico': 'image/x-icon',
  '.jpeg': 'image/jpeg',
  '.jpg': 'image/jpeg',
  '.js': 'text/javascript',
  '.mp4': 'video/mp4',
  '.png': 'image/png',
  '.svg': 'image/svg+xml',
  '.webm': 'video/webm',
  '.webp': 'image/webp',
  '.woff': 'font/woff',
  '.woff2': 'font/woff2',
  '.ttf': 'font/ttf',
  '.otf': 'font/otf',
};

function usage() {
  console.log(
    `Usage: npm run bundle-talk -- <source-dir> <slug> [--out <file>] [--no-video] [--no-minify]`
  );
}

function parseArgs(argv) {
  const positional = [];
  const options = { out: null, video: true, minify: true, help: false };
  for (let index = 0; index < argv.length; index += 1) {
    const arg = argv[index];
    if (arg === '--help' || arg === '-h') {
      options.help = true;
    } else if (arg === '--no-video') {
      options.video = false;
    } else if (arg === '--no-minify') {
      options.minify = false;
    } else if (arg === '--out') {
      index += 1;
      if (index >= argv.length) {
        throw new Error('--out expects a file path');
      }
      options.out = argv[index];
    } else if (arg.startsWith('--')) {
      throw new Error(`unknown option: ${arg}`);
    } else {
      positional.push(arg);
    }
  }
  return { positional, options };
}

function mimeFor(file) {
  return MIME_TYPES[path.extname(file).toLowerCase()] || 'application/octet-stream';
}

function toDataUri(file) {
  return `data:${mimeFor(file)};base64,${fs.readFileSync(file).toString('base64')}`;
}

function isExternalRef(ref) {
  const value = ref.trim();
  return (
    value === '' ||
    value.startsWith('#') ||
    value.startsWith('data:') ||
    value.startsWith('mailto:') ||
    value.startsWith('javascript:') ||
    value.includes('{{') ||
    value.includes('{%') ||
    /^(?:[a-z][a-z0-9+.-]*:)?\/\//i.test(value)
  );
}

function stripRefSuffix(ref) {
  return ref.trim().split(/[?#]/, 1)[0];
}

function localFilePath(ref, baseDir) {
  if (isExternalRef(ref)) {
    return null;
  }
  let decoded = stripRefSuffix(ref);
  try {
    decoded = decodeURIComponent(decoded);
  } catch {
    // Keep the raw path if it contains a stray percent sign.
  }
  return path.resolve(baseDir, decoded);
}

function requireLocalFile(ref, baseDir, context) {
  const file = localFilePath(ref, baseDir);
  if (!file) {
    return null;
  }
  if (!fs.existsSync(file) || !fs.statSync(file).isFile()) {
    throw new Error(
      `${context}: local file not found: ${ref} (resolved to ${file})`
    );
  }
  return file;
}

function escapeInlineScript(code) {
  return code.replace(/<\/script/gi, '<\\/script');
}

function minifyJavaScript(code, options, context) {
  if (!options.minify) {
    return code;
  }
  try {
    return transformSync(code, {
      loader: 'js',
      minify: true,
      legalComments: 'inline',
    }).code;
  } catch (error) {
    throw new Error(`${context}: could not minify JavaScript: ${error.message}`);
  }
}

function minifyCss(code, options, context) {
  if (!options.minify) {
    return code;
  }
  try {
    return transformSync(code, {
      loader: 'css',
      minify: true,
      legalComments: 'inline',
    }).code;
  } catch (error) {
    throw new Error(`${context}: could not minify CSS: ${error.message}`);
  }
}

function getAttr(tag, name) {
  const escaped = name.replace(/[.*+?^${}()|[\]\\]/g, '\\$&');
  const match = tag.match(
    new RegExp(`\\b${escaped}\\s*=\\s*(?:"([^"]*)"|'([^']*)'|([^\\s"'=<>` + '`' + `]+))`, 'i')
  );
  if (!match) {
    return null;
  }
  return match[1] ?? match[2] ?? match[3] ?? '';
}

function parseAttributes(attrText) {
  const attrs = [];
  const regex = /([^\s"'<>/=]+)(?:\s*=\s*(?:"([^"]*)"|'([^']*)'|([^\s"'=<>`]+)))?/g;
  let match;
  while ((match = regex.exec(attrText)) !== null) {
    const name = match[1];
    const hasValue = match[2] !== undefined || match[3] !== undefined || match[4] !== undefined;
    const value = match[2] ?? match[3] ?? match[4] ?? '';
    const quote = match[2] !== undefined ? '"' : match[3] !== undefined ? "'" : '"';
    attrs.push({ name, value, hasValue, quote });
  }
  return attrs;
}

function serializeAttribute(attr) {
  if (!attr.hasValue) {
    return attr.name;
  }
  const quote = attr.quote === "'" ? '"' : '"';
  const escaped = attr.value.replaceAll('"', '&quot;').replaceAll('<', '&lt;').replaceAll('>', '&gt;');
  return `${attr.name}=${quote}${escaped}${quote}`;
}

function mapOutsideScriptsAndStyles(html, callback) {
  const parts = html.split(/(<script\b[^>]*>[\s\S]*?<\/script>|<style\b[^>]*>[\s\S]*?<\/style>)/gi);
  return parts
    .map((part, index) => (index % 2 === 1 ? part : callback(part)))
    .join('');
}

function processCssFile(cssPath, seenCss, options, extraCss) {
  const absPath = path.resolve(cssPath);
  if (seenCss.has(absPath)) {
    return '';
  }
  seenCss.add(absPath);
  let css = fs.readFileSync(absPath, 'utf8');
  const cssDir = path.dirname(absPath);

  css = css.replace(
    /@import\s+(?:url\(\s*(['"]?)([^)'"]+)\1\s*\)|(['"])([^'"]+)\3)([^;]*);/gi,
    (match, _q1, urlRef, _q2, stringRef) => {
      const target = (urlRef ?? stringRef ?? '').trim();
      if (isExternalRef(target) || /font/i.test(target)) {
        return '';
      }
      const imported = requireLocalFile(target, cssDir, `CSS @import in ${path.relative(REPO_ROOT, absPath)}`);
      if (imported && imported.toLowerCase().endsWith('.css')) {
        return processCssFile(imported, seenCss, options, extraCss);
      }
      return '';
    }
  );
  // Drop any remaining font imports that did not match the shape above.
  css = css.replace(/@import\s+[^;]+;/gi, (statement) => {
    if (/font/i.test(statement) || /googleapis/i.test(statement)) {
      return '';
    }
    return statement;
  });
  css = css.replace(/@font-face\s*\{[^}]*\}/gi, '');

  css = minifyCss(css, options, path.relative(REPO_ROOT, absPath));

  css = css.replace(/url\(\s*(['"]?)([^)'"]*)\1\s*\)/gi, (match, _quote, ref) => {
    const value = ref.trim();
    if (isExternalRef(value)) {
      return match;
    }
    const file = requireLocalFile(value, cssDir, `CSS url() in ${path.relative(REPO_ROOT, absPath)}`);
    if (!file) {
      return match;
    }
    return `url("${toDataUri(file)}")`;
  });

  if (/@import/i.test(css)) {
    throw new Error(
      `CSS ${path.relative(REPO_ROOT, absPath)} still contains an @import after bundling`
    );
  }
  return css;
}

function findMatchingBracket(text, openIndex, openChar, closeChar) {
  let depth = 0;
  let quote = null;
  let inLineComment = false;
  let inBlockComment = false;
  for (let index = openIndex; index < text.length; index += 1) {
    const ch = text[index];
    const next = text[index + 1];
    if (inLineComment) {
      if (ch === '\n') inLineComment = false;
      continue;
    }
    if (inBlockComment) {
      if (ch === '*' && next === '/') {
        inBlockComment = false;
        index += 1;
      }
      continue;
    }
    if (quote) {
      if (ch === '\\') {
        index += 1;
      } else if (ch === quote) {
        quote = null;
      }
      continue;
    }
    if (ch === '/' && next === '/') {
      inLineComment = true;
      index += 1;
      continue;
    }
    if (ch === '/' && next === '*') {
      inBlockComment = true;
      index += 1;
      continue;
    }
    if (ch === '"' || ch === "'" || ch === '`') {
      quote = ch;
      continue;
    }
    if (ch === openChar) {
      depth += 1;
    } else if (ch === closeChar) {
      depth -= 1;
      if (depth === 0) {
        return index;
      }
    }
  }
  return -1;
}

function findConfigArray(script, key) {
  const regex = new RegExp(`\\b${key}\\s*:\\s*\\[`, 'g');
  const match = regex.exec(script);
  if (!match) {
    return null;
  }
  const openIndex = match.index + match[0].length - 1;
  const closeIndex = findMatchingBracket(script, openIndex, '[', ']');
  if (closeIndex < 0) {
    return null;
  }
  return {
    openIndex,
    closeIndex,
    contentStart: openIndex + 1,
    contentEnd: closeIndex,
    content: script.slice(openIndex + 1, closeIndex),
  };
}

function splitTopLevelObjects(content) {
  const objects = [];
  let index = 0;
  while (index < content.length) {
    if (content[index] === '{') {
      const end = findMatchingBracket(content, index, '{', '}');
      if (end < 0) {
        break;
      }
      objects.push(content.slice(index + 1, end));
      index = end + 1;
    } else {
      index += 1;
    }
  }
  return objects;
}

function extractFunctionBody(depBlock, property) {
  const regex = new RegExp(`\\b${property}\\s*:\\s*function\\s*\\([^)]*\\)\\s*\\{`, 'g');
  const match = regex.exec(depBlock);
  if (!match) {
    return null;
  }
  const openIndex = match.index + match[0].length - 1;
  const closeIndex = findMatchingBracket(depBlock, openIndex, '{', '}');
  if (closeIndex < 0) {
    return null;
  }
  return depBlock.slice(openIndex + 1, closeIndex).trim();
}

function pluginGlobalFor(relPath) {
  const normalized = relPath.replace(/\\/g, '/');
  if (normalized.includes('/highlight/')) return 'RevealHighlight';
  if (normalized.includes('/markdown/')) return 'RevealMarkdown';
  if (normalized.includes('/notes/')) return 'RevealNotes';
  if (normalized.includes('/search/')) return 'RevealSearch';
  if (normalized.includes('/zoom')) return 'RevealZoom';
  if (normalized.includes('/math/')) return 'RevealMath';
  return null;
}

function transformNotesPlugin(filePath, source) {
  const base = path.basename(filePath);
  if (base !== 'notes.js' || !source.includes('jsFileLocation') || !source.includes('notes.html')) {
    return source;
  }
  const notesHtmlPath = path.join(path.dirname(filePath), 'notes.html');
  if (!fs.existsSync(notesHtmlPath)) {
    throw new Error(`speaker notes plugin at ${filePath} requires sibling notes.html`);
  }
  let notesHtml = fs.readFileSync(notesHtmlPath, 'utf8');
  notesHtml = notesHtml.replace(
    /<script\b[^>]*\bsrc\s*=\s*(?:"[^"]*"|'[^']*')[^>]*>\s*<\/script>/gi,
    ''
  );
  const base64 = Buffer.from(notesHtml, 'utf8').toString('base64');
  const pattern = /var jsFileLocation = document\.querySelector\([^;]+;[\s\S]*?var notesPopup = window\.open\(\s*jsFileLocation\s*\+\s*'notes\.html'\s*,\s*([^,]+),\s*([^)]+)\);/;
  const replaced = source.replace(pattern, (_match, name, features) => {
    return (
      `var notesHtmlBytes = Uint8Array.from(atob("${base64}"), function(ch) { return ch.charCodeAt(0); });\n` +
      `\t\tvar notesUrl = URL.createObjectURL(new Blob([notesHtmlBytes], { type: 'text/html' }));\n` +
      `\t\tvar notesPopup = window.open( notesUrl, ${name.trim()}, ${features.trim()} );`
    );
  });
  if (replaced === source) {
    throw new Error(`could not adapt old notes plugin at ${filePath} for single-file output`);
  }
  return replaced;
}

function transformLineNumbersPlugin(filePath, source, seenCss, options, extraCss) {
  if (path.basename(filePath) !== 'line-numbers.js') {
    return source;
  }
  const cssPath = path.join(path.dirname(filePath), 'line-numbers.css');
  if (!fs.existsSync(cssPath)) {
    return source;
  }
  extraCss.push(processCssFile(cssPath, seenCss, options, extraCss));
  const pattern = /\s*\/\/ Include css\.[\s\S]*?document\.getElementsByTagName\(\s*'head'\s*\)\[0\]\.appendChild\(\s*link\s*\);/;
  const replaced = source.replace(pattern, '');
  if (replaced === source && source.includes('line-numbers.css')) {
    throw new Error(`could not remove dynamic line-numbers.css loader from ${filePath}`);
  }
  return replaced;
}

function convertGifToVideo(filePath, temporaryDir) {
  const result = spawnSync('ffmpeg', ['-version'], { stdio: 'ignore' });
  if (result.error || result.status !== 0) {
    return null;
  }
  const outputPath = path.join(
    temporaryDir,
    `${path.basename(filePath, path.extname(filePath))}-${Date.now()}-${Math.random().toString(16).slice(2)}.mp4`
  );
  const conversion = spawnSync(
    'ffmpeg',
    [
      '-v',
      'error',
      '-y',
      '-i',
      filePath,
      '-vf',
      'scale=trunc(iw/2)*2:trunc(ih/2)*2:flags=lanczos',
      '-c:v',
      'libx264',
      '-crf',
      '25',
      '-preset',
      'medium',
      '-pix_fmt',
      'yuv420p',
      '-movflags',
      '+faststart',
      '-an',
      outputPath,
    ],
    { encoding: 'utf8' }
  );
  if (conversion.status !== 0 || !fs.existsSync(outputPath)) {
    console.warn(
      `warning: could not convert ${path.basename(filePath)} to MP4 (${conversion.stderr?.trim() || 'ffmpeg failed'}); embedding as GIF`
    );
    return null;
  }
  return outputPath;
}

function replacePrintCssRefs(script, sourceDir, seenCss, options, extraCss) {
  return script.replace(
    /(['"])((?:\.\/)?css\/print\/[^'"]+\.css)\1/g,
    (match, quote, rel) => {
      const file = requireLocalFile(rel, sourceDir, 'print stylesheet reference');
      if (!file) {
        return match;
      }
      const css = processCssFile(file, seenCss, options, extraCss);
      const dataUrl = `data:text/css;base64,${Buffer.from(css, 'utf8').toString('base64')}`;
      return `${quote}${dataUrl}${quote}`;
    }
  );
}

function main() {
  const { positional, options } = parseArgs(process.argv.slice(2));
  if (options.help) {
    usage();
    return;
  }
  if (positional.length !== 2) {
    usage();
    throw new Error('expected <source-dir> and <slug>');
  }
  const [sourceArg, slug] = positional;
  if (!/^[A-Za-z0-9._-]+$/.test(slug)) {
    throw new Error(`invalid talk slug: ${slug}`);
  }
  const sourceDir = path.resolve(sourceArg);
  const indexFile = path.join(sourceDir, 'index.html');
  if (!fs.existsSync(indexFile)) {
    throw new Error(`talk source is missing index.html: ${sourceDir}`);
  }
  const outFile = options.out
    ? path.resolve(options.out)
    : path.join(REPO_ROOT, 'static', 'talks', slug, 'index.html');

  const temporaryDir = fs.mkdtempSync(path.join(os.tmpdir(), 'bundle-talk-'));
  try {
    let html = fs.readFileSync(indexFile, 'utf8');
    const seenCss = new Set();
    const extraCss = [];
    const skipped = [];
    const skippedModernGlobals = new Set();
    const bodyMarkup = html
      .replace(/<script\b[^>]*>[\s\S]*?<\/script>/gi, '')
      .replace(/<style\b[^>]*>[\s\S]*?<\/style>/gi, '');
    const features = {
      hasNotes:
        /<aside\b[^>]*\bclass\s*=\s*["'][^"']*\bnotes\b/i.test(bodyMarkup) ||
        /\bdata-notes\s*=/i.test(bodyMarkup),
      hasMarkdown: /\bdata-markdown\b/i.test(bodyMarkup),
      hasCodeBlocks: /<pre\b/i.test(bodyMarkup),
    };

    // 1. Inline local stylesheets.
    html = html.replace(/<link\b[^>]*>/gi, (tag) => {
      if (!/\brel\s*=\s*["']?stylesheet\b/i.test(tag)) {
        return tag;
      }
      const href = getAttr(tag, 'href');
      if (!href) {
        return tag;
      }
      if (isExternalRef(href)) {
        throw new Error(`external stylesheet is not supported in a single-file talk: ${href}`);
      }
      const cssFile = requireLocalFile(href, sourceDir, 'stylesheet link');
      const css = processCssFile(cssFile, seenCss, options, extraCss);
      return `<style>\n${css}\n</style>`;
    });

    function skipReason(relPath, filePath) {
      const normalized = relPath.replace(/\\/g, '/').replace(/^\.\//, '');
      const base = path.basename(normalized);
      if (base === 'head.min.js' || base === 'head.js') {
        return 'dependency loader is not needed after inlining plugins';
      }
      if (base === 'html5shiv.js' || base === 'classList.js') {
        return 'legacy browser polyfill';
      }
      if (
        normalized.includes('plugin/notes-server/') ||
        normalized.includes('plugin/multiplex/')
      ) {
        return 'remote speaker/sync plugin is not supported in a single file';
      }
      if (normalized.includes('plugin/markdown/') && !features.hasMarkdown) {
        return 'talk has no markdown slides';
      }
      if (normalized.includes('plugin/notes/') && !features.hasNotes) {
        return 'talk has no speaker notes';
      }
      if (normalized.includes('plugin/highlight/') && !features.hasCodeBlocks) {
        return 'talk has no code blocks';
      }
      if (filePath && !fs.existsSync(filePath)) {
        if (normalized.includes('socket.io') || normalized.includes('notes-server')) {
          return 'missing optional remote/speaker plugin';
        }
        return null;
      }
      return null;
    }

    function preparePluginScript(filePath, relPath) {
      let source = fs.readFileSync(filePath, 'utf8');
      source = transformNotesPlugin(filePath, source);
      source = transformLineNumbersPlugin(filePath, source, seenCss, options, extraCss);
      return minifyJavaScript(source, options, relPath);
    }

    // 2. Inline local media (and convert large GIFs to MP4 when enabled).
    html = mapOutsideScriptsAndStyles(html, (markup) => {
      let chunk = markup.replace(/<img\b[^>]*>/gi, (tag) => {
        const attrs = parseAttributes(tag.replace(/^<img\b/i, '').replace(/\/?>$/i, ''));
        const srcAttr = attrs.find((attr) => ['src', 'data-src'].includes(attr.name.toLowerCase()));
        if (!srcAttr || isExternalRef(srcAttr.value)) {
          return tag;
        }
        const sourceFile = requireLocalFile(srcAttr.value, sourceDir, 'image tag');
        if (!sourceFile) {
          return tag;
        }
        const isGif = sourceFile.toLowerCase().endsWith('.gif');
        if (
          options.video &&
          isGif &&
          fs.statSync(sourceFile).size >= GIF_VIDEO_THRESHOLD
        ) {
          const videoFile = convertGifToVideo(sourceFile, temporaryDir);
          if (videoFile) {
            const altAttr = attrs.find((attr) => attr.name.toLowerCase() === 'alt');
            const alt = altAttr ? altAttr.value : '';
            const preserved = attrs
              .filter(
                (attr) =>
                  ![
                    'src',
                    'data-src',
                    'alt',
                    'autoplay',
                    'loop',
                    'muted',
                    'playsinline',
                    'role',
                    'aria-label',
                  ].includes(attr.name.toLowerCase())
              )
              .map(serializeAttribute);
            const videoAttrs = [
              ...preserved,
              'autoplay',
              'loop',
              'muted',
              'playsinline',
              'preload="auto"',
              'role="img"',
            ];
            if (alt) {
              videoAttrs.push(`aria-label="${alt.replaceAll('"', '&quot;')}"`);
            }
            videoAttrs.push(`src="${toDataUri(videoFile)}"`);
            return `<video ${videoAttrs.join(' ')}></video>`;
          }
        }
        srcAttr.value = toDataUri(sourceFile);
        return `<img ${attrs.map(serializeAttribute).join(' ')}>`;
      });

      chunk = chunk.replace(
        /(\b(?:src|data-src|poster|data-background-image)\s*=\s*)(["'])([^"']+)\2/gi,
        (match, prefix, quote, ref) => {
          if (isExternalRef(ref)) {
            return match;
          }
          const file = requireLocalFile(ref, sourceDir, 'media attribute');
          if (!file) {
            return match;
          }
          return `${prefix}${quote}${toDataUri(file)}${quote}`;
        }
      );
      return chunk;
    });

    // 3. Inline scripts, filtering plugins that the talk does not use.
    html = html.replace(/<script\b([^>]*)>([\s\S]*?)<\/script>/gi, (tag, attrText, content) => {
      const src = getAttr(`<script${attrText}>`, 'src');
      if (src) {
        if (isExternalRef(src)) {
          throw new Error(`external script is not supported in a single-file talk: ${src}`);
        }
        const file = localFilePath(src, sourceDir);
        if (!file) {
          throw new Error(`script src is not a local file: ${src}`);
        }
        const relPath = path.relative(sourceDir, file).replace(/\\/g, '/');
        const reason = skipReason(relPath, file);
        if (reason) {
          const globalName = pluginGlobalFor(relPath);
          if (globalName) {
            skippedModernGlobals.add(globalName);
          }
          skipped.push(`${relPath} (${reason})`);
          return '';
        }
        if (!fs.existsSync(file)) {
          throw new Error(`script src not found: ${src}`);
        }
        const code = preparePluginScript(file, relPath);
        return `<script>\n${escapeInlineScript(code)}\n</script>`;
      }

      let code = content;
      code = replacePrintCssRefs(code, sourceDir, seenCss, options, extraCss);
      let prefixHtml = '';

      const deps = findConfigArray(code, 'dependencies');
      if (deps) {
        const dependencyBlocks = splitTopLevelObjects(deps.content);
        const inlineScripts = [];
        for (const block of dependencyBlocks) {
          const srcMatch = block.match(/\bsrc\s*:\s*(['"])([^'"]+)\1/);
          if (!srcMatch) {
            continue;
          }
          const rel = srcMatch[2];
          if (isExternalRef(rel)) {
            throw new Error(`external dependency is not supported: ${rel}`);
          }
          const file = localFilePath(rel, sourceDir);
          if (!file) {
            throw new Error(`Reveal dependency is not a local file: ${rel}`);
          }
          const relPath = path.relative(sourceDir, file).replace(/\\/g, '/');
          const reason = skipReason(relPath, file);
          if (reason) {
            skipped.push(`${relPath} (${reason})`);
            continue;
          }
          if (!fs.existsSync(file)) {
            throw new Error(`Reveal dependency not found: ${rel}`);
          }
          const pluginCode = preparePluginScript(file, relPath);
          inlineScripts.push(`<script>\n${escapeInlineScript(pluginCode)}\n</script>`);
          const callbackCode = extractFunctionBody(block, 'callback');
          if (callbackCode) {
            const minifiedCallback = minifyJavaScript(
              callbackCode,
              options,
              `callback for ${relPath}`
            );
            inlineScripts.push(`<script>\n${escapeInlineScript(minifiedCallback)}\n</script>`);
          }
        }
        code = code.slice(0, deps.contentStart) + code.slice(deps.contentEnd);
        prefixHtml = `${inlineScripts.join('\n')}\n`;
      }

      if (skippedModernGlobals.size > 0) {
        code = code.replace(/\bplugins\s*:\s*\[([^\]]*)\]/g, (match, list) => {
          const remaining = list
            .split(',')
            .map((item) => item.trim())
            .filter((item) => item && !skippedModernGlobals.has(item));
          return `plugins: [ ${remaining.join(', ')} ]`;
        });
      }

      code = minifyJavaScript(code, options, 'inline script');
      return `${prefixHtml}<script>\n${escapeInlineScript(code)}\n</script>`;
    });

    // 4. Append system-font overrides and any plugin CSS we extracted.
    const injectedCss = [...extraCss, SYSTEM_FONT_CSS].filter(Boolean).join('\n');
    if (!/<\/head>/i.test(html)) {
      throw new Error('source index.html has no </head> tag');
    }
    html = html.replace(/<\/head>/i, `<style>\n${injectedCss}\n</style>\n</head>`);

    // 5. Validate that nothing local or font-remote was left behind.
    if (/fonts\.googleapis\.com|fonts\.gstatic\.com/i.test(html)) {
      throw new Error('remote font reference remains in bundled output');
    }
    const styleBlocks = html.match(/<style\b[^>]*>[\s\S]*?<\/style>/gi) || [];
    for (const styleBlock of styleBlocks) {
      if (/@import/i.test(styleBlock)) {
        throw new Error('@import remains in bundled CSS');
      }
      if (/@font-face/i.test(styleBlock)) {
        throw new Error('@font-face remains in bundled CSS');
      }
      const urlRegex = /url\(\s*(['"]?)([^)'"]*)\1\s*\)/gi;
      let urlMatch;
      while ((urlMatch = urlRegex.exec(styleBlock)) !== null) {
        const value = urlMatch[2].trim();
        if (!isExternalRef(value)) {
          throw new Error(`local CSS url remains in bundled output: ${value}`);
        }
      }
    }
    const markupForValidation = html.replace(
      /(<script\b[^>]*>[\s\S]*?<\/script>|<style\b[^>]*>[\s\S]*?<\/style>)/gi,
      ''
    );
    const tagRefRegex =
      /<(?:script|link|img|source|video|audio|iframe)\b[^>]*\b(?:src|href)\s*=\s*(?:"([^"]*)"|'([^']*)')/gi;
    let tagMatch;
    while ((tagMatch = tagRefRegex.exec(markupForValidation)) !== null) {
      const ref = tagMatch[1] ?? tagMatch[2] ?? '';
      if (!isExternalRef(ref)) {
        throw new Error(`local file reference remains in bundled HTML: ${ref}`);
      }
    }

    fs.mkdirSync(path.dirname(outFile), { recursive: true });
    fs.writeFileSync(outFile, html);
    const sizeMiB = (fs.statSync(outFile).size / (1024 * 1024)).toFixed(2);
    console.log(`Bundled talk "${slug}" -> ${path.relative(REPO_ROOT, outFile)} (${sizeMiB} MiB)`);
    for (const entry of [...new Set(skipped)]) {
      console.log(`  skipped ${entry}`);
    }
  } finally {
    fs.rmSync(temporaryDir, { recursive: true, force: true });
  }
}

try {
  main();
} catch (error) {
  console.error(`bundle-talk: ${error.message}`);
  process.exitCode = 1;
}
