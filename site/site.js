// Página do Ponte Messenger: idioma (português ↔ inglês), dados da versão mais recente lidos do GitHub (número,
// tamanho e link direto do instalador, e as notas) e o aparecer suave das seções ao rolar.
(function () {
  "use strict";
  document.documentElement.classList.add("js");
  var REPO = "WEG0N/Ponte-Messenger";
  var lang = /^pt/i.test(navigator.language) ? "pt" : "en";
  try {
    var saved = localStorage.getItem("ponte.site.idioma");
    if (saved === "pt" || saved === "en") lang = saved;
  } catch (e) {}
  var button = document.getElementById("idioma");
  var release = null;

  function apply() {
    document.documentElement.lang = lang === "pt" ? "pt-BR" : "en";
    document.querySelectorAll("[data-pt]").forEach(function (el) {
      el.textContent = el.getAttribute("data-" + lang);
    });
    document.querySelectorAll("img[data-alt-en]").forEach(function (img) {
      if (!img.hasAttribute("data-alt-pt")) img.setAttribute("data-alt-pt", img.alt);
      img.alt = img.getAttribute("data-alt-" + lang);
    });
    button.textContent = lang === "pt" ? "EN" : "PT";
    button.setAttribute("aria-label", lang === "pt" ? "English" : "Português");
    showRelease();
  }

  button.addEventListener("click", function () {
    lang = lang === "pt" ? "en" : "pt";
    try {
      localStorage.setItem("ponte.site.idioma", lang);
    } catch (e) {}
    apply();
  });

  // ---- versão mais recente

  function mb(bytes) {
    var v = (bytes / 1048576).toFixed(1);
    return (lang === "pt" ? v.replace(".", ",") : v) + " MB";
  }

  /** Texto com **negrito** em nós seguros (nada do GitHub vira HTML). */
  function inline(parent, text) {
    text.split(/(\*\*[^*]+\*\*)/).forEach(function (part) {
      if (!part) return;
      if (/^\*\*[^*]+\*\*$/.test(part)) {
        var b = document.createElement("strong");
        b.textContent = part.slice(2, -2);
        parent.appendChild(b);
      } else {
        parent.appendChild(document.createTextNode(part));
      }
    });
  }

  /** As notas (o trecho do idioma) em parágrafos e listas. */
  function renderNotes(body) {
    var parts = body.split("<!-- en -->");
    var text = (lang === "en" && parts[1] ? parts[1] : parts[0]).trim();
    var box = document.getElementById("notas");
    box.textContent = "";
    var list = null;
    var current = null;
    text.split(/\r?\n/).forEach(function (line) {
      if (/^\s*$/.test(line)) {
        list = null;
        current = null;
        return;
      }
      if (/^- /.test(line)) {
        if (!list) {
          list = document.createElement("ul");
          box.appendChild(list);
        }
        current = document.createElement("li");
        list.appendChild(current);
        inline(current, line.slice(2));
      } else if (current && /^\s+/.test(line)) {
        inline(current, " " + line.trim());
      } else {
        var p = document.createElement("p");
        inline(p, line.trim());
        box.appendChild(p);
        current = p;
        list = null;
      }
    });
  }

  function showRelease() {
    if (!release) return;
    var v = release.tag_name.replace(/^v/, "");
    var el = document.getElementById("versao");
    var size = release.exe ? " · " + mb(release.exe.size) : "";
    el.textContent = el.getAttribute("data-" + lang) + " · " + (lang === "pt" ? "versão " : "version ") + v + size;
    document.getElementById("novidades-versao").textContent = v;
    if (typeof release.body === "string") renderNotes(release.body);
  }

  fetch("https://api.github.com/repos/" + REPO + "/releases/latest")
    .then(function (r) {
      return r.ok ? r.json() : null;
    })
    .then(function (r) {
      if (!r || typeof r.tag_name !== "string" || !/^v?[\d.]+$/.test(r.tag_name)) return;
      r.exe = (r.assets || []).filter(function (a) {
        return /_x64-setup\.exe$/.test(a.name) && /^https:\/\/github\.com\//.test(a.browser_download_url);
      })[0];
      release = r;
      if (r.exe) document.getElementById("baixar").href = r.exe.browser_download_url;
      showRelease();
    })
    .catch(function () {});

  // ---- topo e movimento

  var topo = document.querySelector(".topo");
  function onScroll() {
    topo.classList.toggle("rolou", window.scrollY > 8);
  }
  window.addEventListener("scroll", onScroll, { passive: true });
  onScroll();

  var items = document.querySelectorAll(".aparece");
  if ("IntersectionObserver" in window) {
    var io = new IntersectionObserver(
      function (entries) {
        entries.forEach(function (e) {
          if (e.isIntersecting) {
            e.target.classList.add("visto");
            io.unobserve(e.target);
          }
        });
      },
      { rootMargin: "0px 0px -8% 0px" }
    );
    items.forEach(function (el, i) {
      el.style.transitionDelay = (i % 3) * 70 + "ms";
      io.observe(el);
    });
  } else {
    items.forEach(function (el) {
      el.classList.add("visto");
    });
  }

  apply();
})();
