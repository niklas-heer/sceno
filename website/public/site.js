const toggle = document.getElementById("toggle");
const menu = document.getElementById("menu");
toggle.hidden = false;
function expand(open) {
  toggle.setAttribute("aria-expanded", String(open));
  menu.classList.toggle("open", open);
}
toggle.onclick = () => expand(toggle.getAttribute("aria-expanded") !== "true");
document.addEventListener("click", (event) => {
  if (!toggle.contains(event.target)) expand(false);
});
document.addEventListener("keydown", (event) => {
  if (event.key === "Escape" && menu.classList.contains("open")) {
    expand(false);
    toggle.focus();
  }
});
for (const button of document.querySelectorAll(".copy")) {
  button.onclick = async () => {
    const pre = button.closest("figure").querySelector("pre");
    const status = document.getElementById("copied");
    try {
      await navigator.clipboard.writeText(pre.textContent);
      button.querySelector("span").textContent = "Copied";
      status.textContent = "Copied to clipboard.";
      setTimeout(() => (button.querySelector("span").textContent = "Copy"), 2000);
    } catch {
      getSelection().selectAllChildren(pre);
      status.textContent = "Selected the text. Copy it with your keyboard.";
    }
  };
}
