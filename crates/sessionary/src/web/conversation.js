"use strict";
function conversationPanel(item) {
  const panel = node("section", null, "conversation");
  panel.setAttribute("aria-label", "Conversation preview");
  panel.append(node("h3", "Conversation"));
  const controls = node("div", null, "conversation-controls");
  const label = node("label", "Recent messages ");
  const count = node("input");
  count.type = "number";
  count.min = "1";
  count.max = "100";
  count.step = "1";
  const requested = Number(new URL(location.href).searchParams.get("messages"));
  count.value = Number.isInteger(requested) && requested >= 1 && requested <= 100 ? requested : 10;
  label.append(count);
  const show = button("Show messages", () => load());
  count.addEventListener("keydown", event => {
    if (event.key === "Enter") { event.preventDefault(); load(); }
  });
  const status = node("p", "", "conversation-status meta");
  status.setAttribute("aria-live", "polite");
  const messages = node("ol", null, "conversation-messages");
  messages.setAttribute("aria-label", "Recent conversation messages");
  controls.append(label, show);
  panel.append(controls, status, messages);
  let sequence = 0;
  function pending(active) {
    panel.setAttribute("aria-busy", String(active));
    show.disabled = active;
    count.disabled = active;
  }
  async function load() {
    const limit = Number(count.value);
    if (!Number.isInteger(limit) || limit < 1 || limit > 100) {
      status.textContent = "Choose a message count between 1 and 100.";
      return;
    }
    const request = ++sequence;
    const url = new URL(location.href);
    if (url.searchParams.get("session") === item.key) {
      url.searchParams.set("messages", limit);
      history.replaceState(null, "", url);
    }
    pending(true);
    messages.replaceChildren();
    status.textContent = "Loading recent messages…";
    try {
      const preview = await api("conversation", { keys: [item.key], limit });
      if (!panel.isConnected || request !== sequence) return;
      for (const message of preview.messages) {
        const row = node("li", null, `conversation-message ${message.role}`);
        const speaker = message.role === "user" ? "You" : "Assistant";
        row.append(node("div", `${speaker}${message.timestamp ? ` · ${date(message.timestamp)}` : ""}`, "conversation-speaker"), node("pre", message.text));
        if (message.truncated) row.append(node("p", "Message shortened to 8,000 characters.", "meta"));
        messages.append(row);
      }
      status.textContent = (preview.messages.length ? `Showing ${preview.messages.length} recent messages · Tool output omitted.` : "No user or assistant messages found.") + (preview.warnings.length ? ` ${preview.warnings.join(" ")}` : "");
    } catch (error) {
      if (panel.isConnected && request === sequence) status.textContent = error.message;
    } finally {
      if (request === sequence) pending(false);
    }
  }
  queueMicrotask(() => { if (panel.isConnected) load(); });
  return panel;
}
