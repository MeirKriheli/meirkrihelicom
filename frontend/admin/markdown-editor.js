// SPDX-License-Identifier: MIT OR Apache-2.0
import { EditorSelection, EditorState } from "@codemirror/state";
import {
  EditorView,
  drawSelection,
  dropCursor,
  highlightActiveLine,
  highlightActiveLineGutter,
  highlightSpecialChars,
  keymap,
  lineNumbers,
} from "@codemirror/view";
import { defaultKeymap, history, historyKeymap } from "@codemirror/commands";
import { markdown, markdownKeymap } from "@codemirror/lang-markdown";
import {
  HighlightStyle,
  bidiIsolates,
  bracketMatching,
  indentOnInput,
  syntaxHighlighting,
} from "@codemirror/language";
import { highlightSelectionMatches, searchKeymap } from "@codemirror/search";
import { tags } from "@lezer/highlight";
import { marked } from "marked";
import DOMPurify from "dompurify";

(function () {
  "use strict";

  if (window.__siteMarkdownEditorInit) {
    window.__siteMarkdownEditorInit();
    return;
  }

  const STYLE_ID = "admin-markdown-editor-styles";
  const STYLE_URL = "/static/site/css/admin-markdown-editor.min.css";

  const highlightStyle = HighlightStyle.define([
    { tag: tags.heading, color: "var(--md-syntax-heading)", fontWeight: "700" },
    { tag: tags.strong, fontWeight: "700" },
    { tag: tags.emphasis, fontStyle: "italic" },
    { tag: tags.strikethrough, textDecoration: "line-through" },
    { tag: [tags.link, tags.url], color: "var(--md-syntax-link)" },
    {
      tag: tags.monospace,
      color: "var(--md-syntax-code)",
      fontFamily:
        'ui-monospace, SFMono-Regular, Menlo, Consolas, "Liberation Mono", monospace',
    },
    { tag: tags.quote, color: "var(--md-syntax-quote)" },
    {
      tag: [tags.meta, tags.processingInstruction, tags.contentSeparator],
      color: "var(--md-syntax-meta)",
    },
    { tag: tags.list, color: "var(--md-syntax-list)" },
    { tag: tags.escape, color: "var(--md-syntax-meta)" },
  ]);

  const toolbarButtons = [
    { action: "bold", label: "B", title: "Bold", className: "is-bold" },
    { action: "italic", label: "I", title: "Italic", className: "is-italic" },
    { action: "heading", label: "H2", title: "Heading" },
    { action: "quote", label: "Quote", title: "Blockquote" },
    { action: "bullet-list", label: "• List", title: "Bullet list" },
    { action: "ordered-list", label: "1. List", title: "Numbered list" },
    { action: "link", label: "Link", title: "Link" },
    { action: "code", label: "Code", title: "Inline code" },
    {
      action: "preview",
      label: "Preview",
      title: "Preview",
      className: "markdown-editor-preview-toggle",
    },
  ];

  function ensureStyles() {
    if (document.getElementById(STYLE_ID)) {
      return;
    }
    const link = document.createElement("link");
    link.id = STYLE_ID;
    link.rel = "stylesheet";
    link.href = STYLE_URL;
    document.head.appendChild(link);
  }

  function wrapSelection(view, before, after = before) {
    const changes = view.state.changeByRange((range) => {
      const selected = view.state.sliceDoc(range.from, range.to);
      const insert = before + selected + after;
      const from = range.from + before.length;
      const to = from + selected.length;
      return {
        changes: { from: range.from, to: range.to, insert },
        range: EditorSelection.range(from, to),
      };
    });
    view.dispatch(
      view.state.update(changes, { scrollIntoView: true, userEvent: "input" }),
    );
    view.focus();
  }

  function insertLink(view) {
    const changes = view.state.changeByRange((range) => {
      const selected = view.state.sliceDoc(range.from, range.to);
      const label = selected || "text";
      const url = "https://";
      const insert = `[${label}](${url})`;
      const urlFrom = range.from + label.length + 3;
      return {
        changes: { from: range.from, to: range.to, insert },
        range: EditorSelection.range(urlFrom, urlFrom + url.length),
      };
    });
    view.dispatch(
      view.state.update(changes, { scrollIntoView: true, userEvent: "input" }),
    );
    view.focus();
  }

  function toggleLinePrefix(view, prefix) {
    const changes = view.state.changeByRange((range) => {
      const first = view.state.doc.lineAt(range.from);
      const last = view.state.doc.lineAt(range.to);
      const oldText = view.state.sliceDoc(first.from, last.to);
      const lines = oldText.split("\n");
      const allPrefixed = lines.every((line) => line.startsWith(prefix));
      const newText = lines
        .map((line) =>
          allPrefixed ? line.slice(prefix.length) : prefix + line,
        )
        .join("\n");

      const mapOffset = (pos) => {
        if (pos < first.from) {
          return pos;
        }
        if (pos > last.to) {
          return pos + (newText.length - oldText.length);
        }
        const offset = pos - first.from;
        let oldLineStart = 0;
        let newLineStart = 0;
        for (let index = 0; index < lines.length; index++) {
          const oldLine = lines[index];
          const newLine = allPrefixed
            ? oldLine.slice(prefix.length)
            : prefix + oldLine;
          const oldLineEnd = oldLineStart + oldLine.length;
          if (offset <= oldLineEnd) {
            const withinLine = Math.max(0, offset - oldLineStart);
            if (allPrefixed) {
              return (
                first.from +
                newLineStart +
                Math.max(0, withinLine - prefix.length)
              );
            }
            return first.from + newLineStart + prefix.length + withinLine;
          }
          oldLineStart = oldLineEnd + 1;
          newLineStart += newLine.length + 1;
        }
        return first.from + newText.length;
      };

      return {
        changes: { from: first.from, to: last.to, insert: newText },
        range: EditorSelection.range(
          mapOffset(range.anchor),
          mapOffset(range.head),
        ),
      };
    });
    view.dispatch(
      view.state.update(changes, { scrollIntoView: true, userEvent: "input" }),
    );
    view.focus();
  }

  function runAction(view, action) {
    switch (action) {
      case "bold":
        wrapSelection(view, "**");
        break;
      case "italic":
        wrapSelection(view, "*");
        break;
      case "heading":
        toggleLinePrefix(view, "## ");
        break;
      case "quote":
        toggleLinePrefix(view, "> ");
        break;
      case "bullet-list":
        toggleLinePrefix(view, "- ");
        break;
      case "ordered-list":
        toggleLinePrefix(view, "1. ");
        break;
      case "link":
        insertLink(view);
        break;
      case "code":
        wrapSelection(view, "`");
        break;
      default:
        break;
    }
  }

  function previewFormat(wrapper) {
    const form = wrapper.closest("form");
    const formatSelect = form && form.querySelector('select[name="body_format"]');
    return formatSelect && formatSelect.value === "html" ? "html" : "markdown";
  }

  function renderPreview(wrapper, source) {
    const target = wrapper.querySelector(".markdown-editor-preview-content");
    if (!target) {
      return;
    }
    try {
      const format = previewFormat(wrapper);
      const html =
        format === "html"
          ? source
          : marked.parse(source, { gfm: true, breaks: false, async: false });
      target.innerHTML = DOMPurify.sanitize(html);
    } catch (_error) {
      target.textContent = source;
    }
  }

  function createToolbar(wrapper, view, preview, mount) {
    const toolbar = document.createElement("div");
    toolbar.className = "markdown-editor-toolbar";
    toolbar.setAttribute("role", "toolbar");
    toolbar.setAttribute("aria-label", "Markdown formatting");

    let previewOpen = false;
    let previewTimer = 0;
    const schedulePreview = () => {
      if (!previewOpen) {
        return;
      }
      window.clearTimeout(previewTimer);
      previewTimer = window.setTimeout(() => {
        renderPreview(wrapper, view.state.doc.toString());
      }, 100);
    };

    for (const item of toolbarButtons) {
      const button = document.createElement("button");
      button.type = "button";
      button.className = "markdown-editor-button" + (item.className ? ` ${item.className}` : "");
      button.textContent = item.label;
      button.title = item.title;
      button.setAttribute("aria-label", item.title);
      button.addEventListener("mousedown", (event) => event.preventDefault());

      if (item.action === "preview") {
        button.setAttribute("aria-pressed", "false");
        button.addEventListener("click", () => {
          previewOpen = !previewOpen;
          preview.hidden = !previewOpen;
          mount.hidden = previewOpen;
          button.setAttribute("aria-pressed", String(previewOpen));
          button.textContent = previewOpen ? "Edit" : "Preview";
          button.title = previewOpen ? "Back to editor" : "Preview";
          button.setAttribute("aria-label", button.title);
          if (previewOpen) {
            renderPreview(wrapper, view.state.doc.toString());
          } else {
            view.focus();
          }
        });
      } else {
        button.addEventListener("click", () => runAction(view, item.action));
      }
      toolbar.appendChild(button);
    }

    return { toolbar, schedulePreview };
  }

  function initWrapper(wrapper) {
    if (wrapper.dataset.markdownEditorReady === "true") {
      return;
    }
    const textarea = wrapper.querySelector("textarea");
    if (!textarea || textarea.disabled || textarea.readOnly) {
      return;
    }

    const direction =
      wrapper.dataset.direction ||
      wrapper.getAttribute("dir") ||
      getComputedStyle(wrapper).direction ||
      "ltr";
    const lang = wrapper.dataset.lang || textarea.getAttribute("lang") || "";

    wrapper.dataset.markdownEditorReady = "true";
    wrapper.classList.add("markdown-editor-enhanced");

    const mount = document.createElement("div");
    mount.className = "markdown-editor-mount";
    const rows = Number(textarea.getAttribute("rows")) || 18;
    mount.style.setProperty(
      "--markdown-editor-min-height",
      `${Math.max(rows, 6) * 1.65}em`,
    );

    const preview = document.createElement("div");
    preview.className = "markdown-editor-preview";
    preview.hidden = true;
    const previewContent = document.createElement("div");
    previewContent.className = "markdown-editor-preview-content";
    preview.appendChild(previewContent);

    const contentAttrs = {
      dir: direction,
      spellcheck: "true",
    };
    if (lang) {
      contentAttrs.lang = lang;
    }

    const updateListener = EditorView.updateListener.of((update) => {
      if (update.docChanged) {
        textarea.value = update.state.doc.toString();
        if (wrapper._markdownEditorSchedulePreview) {
          wrapper._markdownEditorSchedulePreview();
        }
      }
    });

    const view = new EditorView({
      state: EditorState.create({
        doc: textarea.value,
        extensions: [
          lineNumbers(),
          highlightActiveLineGutter(),
          highlightSpecialChars(),
          history(),
          drawSelection(),
          dropCursor(),
          EditorState.allowMultipleSelections.of(true),
          EditorState.tabSize.of(2),
          indentOnInput(),
          bracketMatching(),
          syntaxHighlighting(highlightStyle),
          highlightActiveLine(),
          highlightSelectionMatches(),
          EditorView.lineWrapping,
          markdown(),
          bidiIsolates(),
          keymap.of([
            ...markdownKeymap,
            ...defaultKeymap,
            ...historyKeymap,
            ...searchKeymap,
          ]),
          EditorView.contentAttributes.of(contentAttrs),
          updateListener,
        ],
      }),
      parent: mount,
    });

    const { toolbar, schedulePreview } = createToolbar(wrapper, view, preview, mount);
    wrapper._markdownEditorSchedulePreview = schedulePreview;
    wrapper._markdownEditorView = view;
    wrapper._markdownEditorTextarea = textarea;

    wrapper.insertBefore(toolbar, textarea.nextSibling);
    wrapper.insertBefore(mount, toolbar.nextSibling);
    wrapper.insertBefore(preview, mount.nextSibling);

    const form = wrapper.closest("form");
    const formatSelect =
      form && form.querySelector('select[name="body_format"]');
    if (formatSelect) {
      formatSelect.addEventListener("change", () => {
        if (!preview.hidden) {
          renderPreview(wrapper, view.state.doc.toString());
        }
      });
    }
  }

  function initAll() {
    ensureStyles();
    for (const wrapper of document.querySelectorAll("[data-markdown-editor]")) {
      initWrapper(wrapper);
    }
  }

  function syncAll() {
    for (const wrapper of document.querySelectorAll(
      '[data-markdown-editor][data-markdown-editor-ready="true"]',
    )) {
      const view = wrapper._markdownEditorView;
      const textarea = wrapper._markdownEditorTextarea;
      if (view && textarea) {
        textarea.value = view.state.doc.toString();
      }
    }
  }

  document.addEventListener("submit", syncAll, true);
  document.addEventListener("htmx:configRequest", syncAll, true);
  document.addEventListener("htmx:afterSwap", initAll);
  document.addEventListener("htmx:afterSettle", initAll);

  window.__siteMarkdownEditorInit = initAll;
  if (document.readyState === "loading") {
    document.addEventListener("DOMContentLoaded", initAll, { once: true });
  } else {
    initAll();
  }
})();
