// Nuvio-rust website: latest GitHub release info, screenshot lightbox and
// the scroll hint for the mobile navigation. The page works without
// JavaScript; static fallback values stay in the HTML.
(() => {
  "use strict";

  const REPO = "cronner/nuvio-rust";

  // Only the three release assets the download links point at. Other .exe
  // files in a future release (another architecture, a tool) are ignored.
  function assetKind(name) {
    const lower = String(name || "").toLowerCase();
    if (!lower.endsWith(".exe") && !lower.endsWith(".zip")) return null;
    if (lower.endsWith("-setup.exe")) return "setup";
    if (lower.startsWith("nuvio-rust-") && lower.includes("-windows-x64")) {
      if (lower.endsWith(".exe")) return "exe";
      if (lower.endsWith(".zip")) return "zip";
    }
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
        const cap = link.querySelector(".shot-cap");
        const title = cap ? cap.querySelector("strong") : null;
        img.src = link.getAttribute("href") || "";
        img.alt = thumb ? thumb.alt : "";
        caption.textContent = cap
          ? title
            ? `${title.textContent}: ${cap.textContent.slice(title.textContent.length)}`
            : cap.textContent
          : "";
        dialog.showModal();
      });
    });

    closeBtn.addEventListener("click", () => dialog.close());
    dialog.addEventListener("click", (event) => {
      if (event.target === dialog) dialog.close();
    });
  }

  // Fades the right edge of the mobile nav while more links are off-screen.
  function setupNavFade() {
    const wrap = document.getElementById("nav-wrap");
    const nav = wrap ? wrap.querySelector(".main-nav") : null;
    if (!wrap || !nav) return;
    const update = () => {
      const more = nav.scrollWidth - nav.clientWidth - nav.scrollLeft > 4;
      wrap.classList.toggle("can-scroll-right", more);
    };
    nav.addEventListener("scroll", update, { passive: true });
    window.addEventListener("resize", update);
    window.addEventListener("load", update);
    update();
  }

  loadLatestRelease();
  setupLightbox();
  setupNavFade();
})();
