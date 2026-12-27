interface SearchEntry {
  readonly title: string;
  readonly url: string;
  readonly text: string;
}

function searchEntries(
  entries: readonly SearchEntry[],
  query: string,
  limit = 8,
): SearchEntry[] {
  const terms = query.toLocaleLowerCase().trim().split(/\s+/).filter(Boolean);
  if (!terms.length) return [];
  return entries.filter((entry) => {
    const haystack = entry.text.toLocaleLowerCase();
    return terms.every((term) => haystack.includes(term));
  }).slice(0, limit);
}

function setMenuState(
  button: HTMLButtonElement,
  header: HTMLElement,
  open: boolean,
): void {
  button.setAttribute("aria-expanded", String(open));
  header.toggleAttribute("data-menu-open", open);
}

const header = document.querySelector<HTMLElement>(".site-header");
const menuButton = document.querySelector<HTMLButtonElement>(".menu-button");
if (header && menuButton) {
  header.setAttribute("data-menu-enhanced", "");
  setMenuState(menuButton, header, false);
  menuButton.addEventListener("click", () => {
    setMenuState(menuButton, header, menuButton.getAttribute("aria-expanded") !== "true");
  });
  header.addEventListener("keydown", (event) => {
    if (event.key !== "Escape" || menuButton.getAttribute("aria-expanded") !== "true") {
      return;
    }
    setMenuState(menuButton, header, false);
    menuButton.focus();
  });
}

const copyLabels = document.querySelector<HTMLScriptElement>("#copy-labels");
if (copyLabels?.textContent) {
  const labels = JSON.parse(copyLabels.textContent) as { copy: string; copied: string };
  for (const block of document.querySelectorAll<HTMLPreElement>("pre")) {
    if (block.hasAttribute("data-no-copy")) continue;
    const code = block.querySelector<HTMLElement>("code");
    if (!code) continue;
    const button = document.createElement("button");
    button.type = "button";
    button.className = "copy";
    button.textContent = labels.copy;
    button.setAttribute("aria-label", labels.copy);
    button.addEventListener("click", async () => {
      try {
        await navigator.clipboard.writeText(code.textContent ?? "");
        button.textContent = labels.copied;
        button.setAttribute("aria-label", labels.copied);
        window.setTimeout(() => {
          button.textContent = labels.copy;
          button.setAttribute("aria-label", labels.copy);
        }, 1800);
      } catch {
        button.textContent = labels.copy;
      }
    });
    block.prepend(button);
  }
}

const searchForm = document.querySelector<HTMLFormElement>("form.search");
const searchInput = searchForm?.querySelector<HTMLInputElement>('input[type="search"]');
const searchResults = searchForm?.querySelector<HTMLElement>(".search-results");
const indexUrl = document.body.dataset.searchIndex;
if (searchInput && searchResults && indexUrl) {
  searchResults.setAttribute("role", "status");
  searchResults.setAttribute("aria-live", "polite");
  const index = fetch(indexUrl).then(async (response): Promise<SearchEntry[]> => {
    if (!response.ok) throw new Error(`search index: ${response.status}`);
    return await response.json() as SearchEntry[];
  });

  searchInput.addEventListener("input", async () => {
    const query = searchInput.value;
    if (!query.trim()) {
      searchResults.replaceChildren();
      searchResults.hidden = true;
      return;
    }
    try {
      const entries = await index;
      if (searchInput.value !== query) return;
      const list = document.createElement("ul");
      for (const entry of searchEntries(entries, query)) {
        const item = document.createElement("li");
        const link = document.createElement("a");
        link.href = entry.url;
        link.textContent = entry.title;
        item.append(link);
        list.append(item);
      }
      searchResults.replaceChildren(list);
      searchResults.hidden = false;
    } catch {
      searchResults.replaceChildren();
      searchResults.hidden = true;
    }
  });
}
