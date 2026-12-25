"use strict";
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
