const chapters = document.querySelector(".chapters details");
const small = matchMedia("(max-width: 54rem)");
chapters.open = !small.matches;
small.onchange = () => {
  chapters.open = !small.matches;
};

const search = document.getElementById("search");
const find = document.getElementById("find");
const input = search.querySelector("input");
const results = document.getElementById("results");
let index;
find.hidden = false;
find.onclick = async () => {
  search.showModal();
  input.select();
  if (!index) {
    results.textContent = "Loading the index…";
    try {
      const response = await fetch("/docs/search.json");
      if (!response.ok) throw Error();
      index = await response.json();
    } catch {
      results.textContent = "Couldn’t load search. Use the chapter links or reopen search to retry.";
      return;
    }
  }
  showResults();
};

function showResults() {
  if (!index) return;
  const query = input.value.toLowerCase().trim();
  const terms = query.split(/\s+/);
  const links = index.flatMap(({ title, heading, href, text }) => {
    const name = (title + " " + heading).toLowerCase();
    const full = name + " " + text.toLowerCase();
    if (!terms.every((term) => full.includes(term))) return [];
    const score =
      heading.toLowerCase() === query
        ? 3
        : name.includes(query)
          ? 2
          : terms.some((term) => name.includes(term))
            ? 1
            : 0;
    const link = document.createElement("a");
    link.href = href;
    link.textContent = heading;
    const breadcrumb = document.createElement("small");
    breadcrumb.textContent = title;
    link.prepend(breadcrumb);
    if (query && !name.includes(query)) {
      const match = terms.find((term) => text.toLowerCase().includes(term));
      if (match) {
        const pos = text.toLowerCase().indexOf(match);
        const excerpt = document.createElement("span");
        const start = pos > 40 ? text.lastIndexOf(" ", pos - 28) + 1 : 0;
        excerpt.textContent = (start ? "…" : "") + text.slice(start, pos);
        const mark = document.createElement("mark");
        mark.textContent = text.slice(pos, pos + match.length);
        const end = pos + match.length + 62;
        excerpt.append(mark, text.slice(pos + match.length, end) + (text.length > end ? "…" : ""));
        link.append(excerpt);
      }
    }
    link.onclick = () => search.close();
    return [{ link, score }];
  });
  links.sort((a, b) => b.score - a.score);
  results.replaceChildren(...links.map((item) => item.link));
  if (!links.length) results.textContent = "No matches. Try a shape name, property or error code.";
  results.scrollTop = 0;
}
input.addEventListener("input", showResults);
search.addEventListener("keydown", (event) => {
  const active = document.activeElement;
  if (event.key === "Enter" && active === input) {
    event.preventDefault();
    results.firstElementChild?.click();
  }
  if (event.key === "ArrowDown" || event.key === "ArrowUp") {
    event.preventDefault();
    const options = [input, ...results.querySelectorAll("a")];
    const step = event.key === "ArrowDown" ? 1 : -1;
    options[(options.indexOf(active) + step + options.length) % options.length].focus();
  }
});
document.addEventListener("keydown", (event) => {
  if (event.key === "/" && !search.open && !event.ctrlKey && !event.metaKey && !event.altKey) {
    event.preventDefault();
    find.click();
  }
});
