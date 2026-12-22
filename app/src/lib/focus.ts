// Keeps the keyboard where the user is. When the focused button goes away or is disabled
// (Find becomes Cancel, a dialog closes on a list that changed), browsers drop the focus on
// the page body and Tab starts again from the top. This moves it to the closest thing left.

const FOCUSABLE = "button:not(:disabled), input:not(:disabled), select:not(:disabled), a[href], [tabindex='0']";

const visible = (el: Element) => el.getClientRects().length > 0;

function focusables(region: Element): HTMLElement[] {
  return [...region.querySelectorAll<HTMLElement>(FOCUSABLE)].filter(visible);
}

export function keepFocus(): () => void {
  let last: HTMLElement | null = null;
  let ancestors: Element[] = [];

  function onFocusIn(e: FocusEvent) {
    if (!(e.target instanceof HTMLElement)) return;
    last = e.target;
    ancestors = [];
    for (let el = last.parentElement; el; el = el.parentElement) ancestors.push(el);
  }

  /** A click on empty space gives up the focus on purpose. */
  function onPointerDown() {
    last = null;
  }

  /** Holding Enter must not press the button that takes the place of the first one. */
  function onKeyDown(e: KeyboardEvent) {
    if (e.repeat && e.key === "Enter" && e.target instanceof HTMLButtonElement) e.preventDefault();
  }

  function moveOn(from: HTMLElement) {
    const root = [...document.querySelectorAll<HTMLElement>("dialog[open]")].at(-1) ?? document.querySelector<HTMLElement>("main");
    if (!root) return;
    for (const region of ancestors) {
      if (region === root || !root.contains(region)) continue;
      const all = focusables(region);
      const after = from.isConnected ? all.find((el) => from.compareDocumentPosition(el) & Node.DOCUMENT_POSITION_FOLLOWING) : undefined;
      const target = after ?? all[0];
      if (target) return target.focus();
    }
    const start = root.tabIndex === -1 && root.hasAttribute("tabindex") ? root : (root.querySelector<HTMLElement>("[tabindex='-1']") ?? focusables(root)[0]);
    start?.focus({ preventScroll: true });
  }

  const observer = new MutationObserver(() => {
    if (!last || (last.isConnected && !last.matches(":disabled"))) return;
    const active = document.activeElement;
    if (active && active !== document.body && active !== last) return;
    moveOn(last);
  });

  document.addEventListener("focusin", onFocusIn);
  document.addEventListener("pointerdown", onPointerDown, true);
  document.addEventListener("keydown", onKeyDown, true);
  observer.observe(document.body, { subtree: true, childList: true, attributes: true, attributeFilter: ["disabled"] });
  return () => {
    observer.disconnect();
    document.removeEventListener("focusin", onFocusIn);
    document.removeEventListener("pointerdown", onPointerDown, true);
    document.removeEventListener("keydown", onKeyDown, true);
  };
}
