"use strict";
const table = document.querySelector("table");
const body = table.tBodies[0];
const rows = Array.from(body.rows);
const search = document.querySelector("#search");
const provider = document.querySelector("#provider");
const dirty = document.querySelector("#dirty");
const collator = new Intl.Collator(undefined, { numeric: true, sensitivity: "base" });
let sortKey = "activity";
let direction = -1;
function value(row, key) {
  if (["activity", "created", "size"].includes(key)) return Number(row.dataset[key] || -Infinity);
  if (key === "messages") return Number(row.dataset.messages);
  if (key === "changes") return Number(row.dataset.changes);
  return row.querySelector(`[data-key="${key}"]`).textContent.trim();
}
function update() {
  const query = search.value.toLocaleLowerCase().trim();
  rows.sort((a, b) => {
    const av = value(a, sortKey), bv = value(b, sortKey);
    const result = typeof av === "number" ? (av === bv ? 0 : av < bv ? -1 : 1) : collator.compare(av, bv);
    return result * direction;
  });
  let visible = 0;
  for (const row of rows) {
    row.hidden = !(row.textContent.toLocaleLowerCase().includes(query) &&
      (!provider.value || row.dataset.provider === provider.value) &&
      (!dirty.checked || Number(row.dataset.changes) > 0));
    if (!row.hidden) visible++;
    body.append(row);
  }
  document.querySelector("#count").textContent = `${visible} of ${rows.length} sessions`;
  document.querySelector("#empty").hidden = visible !== 0;
}
for (const input of [search, provider, dirty]) input.addEventListener("input", update);
for (const command of document.querySelectorAll("input.resume")) {
  command.addEventListener("focus", () => command.select());
}
for (const button of table.querySelectorAll("button[data-sort]")) {
  button.addEventListener("click", () => {
    direction = sortKey === button.dataset.sort ? -direction : 1;
    sortKey = button.dataset.sort;
    for (const header of table.querySelectorAll("th")) header.setAttribute("aria-sort", "none");
    button.closest("th").setAttribute("aria-sort", direction === 1 ? "ascending" : "descending");
    update();
  });
}
for (const time of document.querySelectorAll("time[datetime]")) {
  const date = new Date(time.dateTime);
  if (!Number.isNaN(date.getTime())) time.textContent = date.toLocaleString();
}
update();
