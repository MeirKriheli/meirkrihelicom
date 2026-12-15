// SPDX-License-Identifier: MIT OR Apache-2.0
(function () {
  "use strict";

  var script =
    document.currentScript || document.querySelector("script[data-copy-code]");
  var labels = {
    copy: (script && script.getAttribute("data-copy-label")) || "Copy code",
    copied: (script && script.getAttribute("data-copied-label")) || "Copied",
    failed: (script && script.getAttribute("data-copy-failed-label")) || "Copy failed",
  };
  var resetDelay = 2000;

  var icons =
    '<svg class="icon-copy" viewBox="0 0 24 24" fill="none" stroke="currentColor" ' +
    'stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round" ' +
    'aria-hidden="true" focusable="false">' +
    '<rect x="9" y="9" width="10" height="10" rx="2"/>' +
    '<path d="M5 15V5a2 2 0 0 1 2-2h10"/>' +
    "</svg>" +
    '<svg class="icon-check" viewBox="0 0 24 24" fill="none" stroke="currentColor" ' +
    'stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round" ' +
    'aria-hidden="true" focusable="false">' +
    '<path d="M5 12.5l4.5 4.5L19 7.5"/>' +
    "</svg>" +
    '<svg class="icon-error" viewBox="0 0 24 24" fill="none" stroke="currentColor" ' +
    'stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round" ' +
    'aria-hidden="true" focusable="false">' +
    '<path d="M7 7l10 10M17 7L7 17"/>' +
    "</svg>";

  function copyText(text) {
    if (navigator.clipboard && window.isSecureContext) {
      return navigator.clipboard.writeText(text);
    }
    return new Promise(function (resolve, reject) {
      var textarea = document.createElement("textarea");
      textarea.value = text;
      textarea.setAttribute("readonly", "");
      textarea.style.position = "fixed";
      textarea.style.top = "-1000px";
      textarea.style.opacity = "0";
      document.body.appendChild(textarea);
      textarea.select();
      var copied = false;
      try {
        copied = document.execCommand("copy");
      } catch (_) {
        copied = false;
      }
      document.body.removeChild(textarea);
      if (copied) {
        resolve();
      } else {
        reject(new Error("copy failed"));
      }
    });
  }

  function updateButton(button, status, state, label) {
    button.dataset.state = state;
    button.setAttribute("aria-label", label);
    button.title = label;
    status.textContent = label;
  }

  function scheduleReset(button, status) {
    if (button._copyResetTimer) {
      window.clearTimeout(button._copyResetTimer);
    }
    button._copyResetTimer = window.setTimeout(function () {
      updateButton(button, status, "idle", labels.copy);
      status.textContent = "";
      button._copyResetTimer = null;
    }, resetDelay);
  }

  function enhance(highlight) {
    if (!highlight.parentNode) {
      return;
    }
    var code = highlight.querySelector("pre code") || highlight.querySelector("pre");
    if (!code) {
      return;
    }

    var wrapper = document.createElement("div");
    wrapper.className = "code-block";
    highlight.parentNode.insertBefore(wrapper, highlight);
    wrapper.appendChild(highlight);

    var button = document.createElement("button");
    button.type = "button";
    button.className = "copy-code-button";
    button.dataset.state = "idle";
    button.setAttribute("aria-label", labels.copy);
    button.title = labels.copy;
    button.innerHTML = icons;

    var status = document.createElement("span");
    status.className = "visually-hidden";
    status.setAttribute("role", "status");
    status.setAttribute("aria-live", "polite");

    button.addEventListener("click", function () {
      copyText(code.textContent || "")
        .then(function () {
          updateButton(button, status, "copied", labels.copied);
        })
        .catch(function () {
          updateButton(button, status, "error", labels.failed);
        })
        .then(function () {
          scheduleReset(button, status);
        });
    });

    wrapper.appendChild(button);
    wrapper.appendChild(status);
  }

  function init() {
    var blocks = document.querySelectorAll(
      ".post-body .highlight, .page-body .highlight"
    );
    blocks.forEach(enhance);
  }

  if (document.readyState === "loading") {
    document.addEventListener("DOMContentLoaded", init, { once: true });
  } else {
    init();
  }
})();
