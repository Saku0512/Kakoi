"use strict";
function searchEntries(entries, query, limit = 8) {
  const terms = query.toLocaleLowerCase().trim().split(/\s+/).filter(Boolean);
  if (!terms.length) return [];
  return entries.filter((entry) => {
    const haystack = entry.text.toLocaleLowerCase();
    return terms.every((term) => haystack.includes(term));
  }).slice(0, limit);
}

async function searchEntriesWhenCurrent(index, query, currentQuery, limit = 8) {
  const entries = await index;
  if (currentQuery() !== query) return null;
  return searchEntries(entries, query, limit);
}

function setMenuState(button, header, open) {
  button.setAttribute("aria-expanded", String(open));
  if (open) header.setAttribute("data-menu-open", "");
  else header.removeAttribute("data-menu-open");
}

function closeMenuOnEscape(event, button, header) {
  if (event.key !== "Escape") return false;
  setMenuState(button, header, false);
  button.focus();
  return true;
}

if (typeof module !== "undefined") {
  module.exports = {
    closeMenuOnEscape,
    searchEntries,
    searchEntriesWhenCurrent,
    setMenuState,
  };
}

if (typeof document !== "undefined") {
  const header = document.querySelector(".site-header");
  const menuButton = document.querySelector(".menu-button");
  if (header && menuButton) {
    header.setAttribute("data-menu-enhanced", "");
    setMenuState(menuButton, header, false);
    menuButton.addEventListener("click", () => {
      setMenuState(menuButton, header, menuButton.getAttribute("aria-expanded") !== "true");
    });
    header.addEventListener("keydown", (event) => {
      closeMenuOnEscape(event, menuButton, header);
    });
  }

  const labels = JSON.parse(document.getElementById("copy-labels").textContent);
  for (const block of document.querySelectorAll("pre")) {
    const code = block.querySelector("code");
    if (!code) continue;
    const button = document.createElement("button");
    button.type = "button";
    button.className = "copy";
    button.textContent = labels.copy;
    button.setAttribute("aria-label", labels.copy);
    button.addEventListener("click", async () => {
      try {
        await navigator.clipboard.writeText(code.textContent);
        button.textContent = labels.copied;
        button.setAttribute("aria-label", labels.copied);
        setTimeout(() => { button.textContent = labels.copy; button.setAttribute("aria-label", labels.copy); }, 1800);
      } catch (_) {
        button.textContent = labels.copy;
      }
    });
    block.prepend(button);
  }

  const form = document.querySelector("form.search");
  if (form) {
    const input = form.querySelector('input[type="search"]');
    const results = form.querySelector(".search-results");
    const index = fetch(document.body.dataset.searchIndex).then((response) => {
      if (!response.ok) throw new Error(`search index: ${response.status}`);
      return response.json();
    });
    input.addEventListener("input", async () => {
      const query = input.value;
      if (!query.trim()) {
        results.replaceChildren();
        results.hidden = true;
        return;
      }
      try {
        const matches = await searchEntriesWhenCurrent(index, query, () => input.value);
        if (matches === null) return;
        const list = document.createElement("ul");
        for (const entry of matches) {
          const item = document.createElement("li");
          const link = document.createElement("a");
          link.href = entry.url;
          link.textContent = entry.title;
          item.append(link);
          list.append(item);
        }
        results.replaceChildren(list);
        results.hidden = false;
      } catch (_) {
        results.replaceChildren();
        results.hidden = true;
      }
    });
  }
}
