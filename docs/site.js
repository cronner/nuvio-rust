// Nuvio-rust website: latest GitHub release info and screenshot lightbox.
// The page works without JavaScript; static fallback values stay in the HTML.
(() => {
  "use strict";

  const REPO = "cronner/nuvio-rust";

  function assetKind(name) {
    const lower = String(name || "").toLowerCase();
    if (lower.endsWith("-setup.exe")) return "setup";
    if (lower.endsWith(".exe")) return "exe";
    if (lower.endsWith(".zip")) return "zip";
    return null;
  }

  async function loadLatestRelease() {
    let rel;
    try {
      const res = await fetch(`https://api.github.com/repos/${REPO}/releases/latest`, {
        headers: { Accept: "application/vnd.github+json" },
      });
      if (!res.ok) return;
      rel = await res.json();
    } catch (_) {
      return;
    }
    if (!rel || !rel.tag_name || rel.draft || rel.prerelease) return;

    const version = String(rel.tag_name).replace(/^[vV]/, "");
    document.querySelectorAll("[data-release-version]").forEach((el) => {
      el.textContent = version;
    });

    if (rel.published_at) {
      const date = new Date(rel.published_at);
      if (!Number.isNaN(date.getTime())) {
        const formatted = new Intl.DateTimeFormat("da-DK", {
          day: "numeric",
          month: "long",
          year: "numeric",
        }).format(date);
        document.querySelectorAll("[data-release-date]").forEach((el) => {
          el.textContent = formatted;
        });
      }
    }

    if (rel.html_url) {
      document.querySelectorAll("[data-release-url]").forEach((el) => {
        el.href = rel.html_url;
      });
    }

    for (const asset of rel.assets || []) {
      const kind = assetKind(asset.name);
      if (!kind || !asset.browser_download_url) continue;
      document.querySelectorAll(`[data-asset="${kind}"]`).forEach((el) => {
        el.href = asset.browser_download_url;
      });
      if (typeof asset.size === "number" && asset.size > 0) {
        const size = `${(asset.size / 1e6).toLocaleString("da-DK", {
          minimumFractionDigits: 1,
          maximumFractionDigits: 1,
        })} MB`;
        document.querySelectorAll(`[data-asset-size="${kind}"]`).forEach((el) => {
          el.textContent = size;
        });
      }
    }
  }

  function setupLightbox() {
    const dialog = document.getElementById("lightbox");
    if (!dialog || typeof dialog.showModal !== "function") return;
    const img = dialog.querySelector("img");
    const caption = dialog.querySelector(".lb-caption");
    const closeBtn = dialog.querySelector(".lb-close");
    if (!img || !caption || !closeBtn) return;

    document.querySelectorAll("a.shot").forEach((link) => {
      link.addEventListener("click", (event) => {
        event.preventDefault();
        const thumb = link.querySelector("img");
        img.src = link.getAttribute("href") || "";
        img.alt = thumb ? thumb.alt : "";
        caption.textContent = link.getAttribute("data-caption") || "";
        dialog.showModal();
      });
    });

    closeBtn.addEventListener("click", () => dialog.close());
    dialog.addEventListener("click", (event) => {
      if (event.target === dialog) dialog.close();
    });
  }

  loadLatestRelease();
  setupLightbox();
})();
