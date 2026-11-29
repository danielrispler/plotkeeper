// The install command's copy buttons: <button command="--copy" commandfor="<id>">,
// with the role="status" bubble beside each button as its feedback and live region.

const timers = new WeakMap();
let lastMessage = "";

function report(button, ok) {
  const tip = button.nextElementSibling;
  clearTimeout(timers.get(button));
  button.removeAttribute("data-copied");
  tip.textContent = "";
  let message = ok ? "Copied" : "Copy failed: select the command and copy it";
  // VoiceOver skips a message identical to the last one from the same region.
  if (message === lastMessage) message += " ";
  lastMessage = message;
  if (ok) button.setAttribute("data-copied", "");
  requestAnimationFrame(() => {
    tip.textContent = message;
  });
  timers.set(
    button,
    setTimeout(() => {
      button.removeAttribute("data-copied");
      tip.textContent = "";
    }, 2000),
  );
}

async function copy(button, target) {
  const text = target.textContent.trim();
  if (!text) return;
  try {
    await navigator.clipboard.writeText(text);
    report(button, true);
  } catch {
    report(button, false);
  }
}

if ("CommandEvent" in window) {
  // Command events do not bubble: listen in the capture phase.
  document.addEventListener(
    "command",
    (event) => {
      if (event.command === "--copy") copy(event.source, event.target).catch(() => {});
    },
    true,
  );
} else {
  document.addEventListener("click", (event) => {
    if (event.defaultPrevented) return;
    const button = event.target.closest('button[command="--copy"]');
    if (!button) return;
    const target = document.getElementById(button.getAttribute("commandfor"));
    if (target) copy(button, target).catch(() => {});
  });
}
