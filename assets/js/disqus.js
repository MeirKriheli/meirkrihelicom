// SPDX-License-Identifier: MIT OR Apache-2.0
(function () {
  "use strict";

  var script = document.currentScript;
  if (!script) {
    return;
  }

  var shortname = script.getAttribute("data-shortname");
  var language = script.getAttribute("data-language") || "en";
  var container = document.getElementById("disqus_thread");
  if (!shortname || !container) {
    return;
  }

  if (window.location.hostname === "localhost" || window.location.hostname === "127.0.0.1") {
    container.textContent = "Disqus comments are not available on local previews.";
    return;
  }

  window.disqus_config = function () {
    this.language = language;
  };

  var doc = document;
  var embed = doc.createElement("script");
  embed.async = true;
  embed.src = "https://" + shortname + ".disqus.com/embed.js";
  embed.setAttribute("data-timestamp", String(Date.now()));
  (doc.head || doc.body).appendChild(embed);
})();
