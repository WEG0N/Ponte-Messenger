// Troca de idioma (português ↔ inglês) e a versão mais recente, lida da página de versões do GitHub.
(function () {
  var lang = /^pt/i.test(navigator.language) ? "pt" : "en";
  try {
    var saved = localStorage.getItem("ponte.site.idioma");
    if (saved === "pt" || saved === "en") lang = saved;
  } catch (e) {}
  var button = document.getElementById("idioma");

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
    version();
  }

  var latest = null;
  function version() {
    if (!latest) return;
    var el = document.getElementById("versao");
    el.textContent = el.getAttribute("data-" + lang) + " · " + (lang === "pt" ? "versão " : "version ") + latest;
  }

  button.addEventListener("click", function () {
    lang = lang === "pt" ? "en" : "pt";
    try {
      localStorage.setItem("ponte.site.idioma", lang);
    } catch (e) {}
    apply();
  });

  fetch("https://api.github.com/repos/WEG0N/Ponte-Messenger/releases/latest")
    .then(function (r) {
      return r.ok ? r.json() : null;
    })
    .then(function (r) {
      if (r && typeof r.tag_name === "string" && /^v?[\d.]+$/.test(r.tag_name)) {
        latest = r.tag_name.replace(/^v/, "");
        version();
      }
    })
    .catch(function () {});

  apply();
})();
