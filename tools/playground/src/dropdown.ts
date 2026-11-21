// App-facing menus and selectors. Web Awesome owns positioning and keyboard
// navigation; the app owns actions, values, and when a pane's controls disappear.
import "@awesome.me/webawesome/dist/components/dropdown/dropdown.js";
import "@awesome.me/webawesome/dist/components/select/select.js";
import { registerIconLibrary } from "@awesome.me/webawesome/dist/components/icon/library.js";
import type WaDropdown from "@awesome.me/webawesome/dist/components/dropdown/dropdown.js";
import type WaSelect from "@awesome.me/webawesome/dist/components/select/select.js";
import type WaTooltip from "@awesome.me/webawesome/dist/components/tooltip/tooltip.js";
import type { WaSelectEvent } from "@awesome.me/webawesome/dist/events/select.js";
import icons from "./dropdown-icons.svg?url&no-inline";

// Keep internal checkmarks/carets local, in the same Lucide style as the toolbar.
// A sprite avoids icon fetches to a CDN or data: URLs under the app's CSP.
registerIconLibrary("system", {
  resolver: (name) => `${icons}#${name}`,
  spriteSheet: true,
  mutator: (svg) => svg.setAttribute("viewBox", "0 0 24 24"),
});

/** Close controls before their anchors are hidden, or on window deactivation. */
export function closeDropdowns(root: ParentNode = document) {
  for (const control of root.querySelectorAll<WaDropdown | WaSelect>("wa-dropdown, wa-select")) {
    control.open = false;
  }
}

export function closePopups(root: ParentNode = document) {
  closeDropdowns(root);
  for (const tooltip of root.querySelectorAll<WaTooltip>("wa-tooltip")) tooltip.open = false;
}

export function coordinate(control: WaDropdown | WaSelect, signal: AbortSignal) {
  control.addEventListener("wa-show", () => {
    for (const tooltip of document.querySelectorAll<WaTooltip>("wa-tooltip")) tooltip.open = false;
    for (const other of document.querySelectorAll<WaDropdown | WaSelect>("wa-dropdown, wa-select")) {
      if (other !== control) other.open = false;
    }
  }, { signal });
}

export function setupActionMenu(
  dropdown: WaDropdown,
  label: string,
  onSelect: (value: string) => void | Promise<void>,
) {
  const events = new AbortController();
  const { signal } = events;
  const trigger = dropdown.querySelector("button")!;
  void dropdown.updateComplete.then(() => {
    if (!signal.aborted) dropdown.shadowRoot?.querySelector('[role="menu"]')?.setAttribute("aria-label", label);
  });
  const setItemsInert = (inert: boolean) => {
    for (const item of dropdown.querySelectorAll("wa-dropdown-item")) item.inert = inert;
  };
  dropdown.addEventListener("wa-show", () => setItemsInert(false), { signal });
  dropdown.addEventListener("wa-hide", () => setItemsInert(true), { signal });
  const restoreFocus = async () => {
    // wa-after-hide precedes the child popup's top-layer update. Restore focus
    // after that update, without stealing it from another control or pane.
    await new Promise<void>((resolve) => requestAnimationFrame(() => resolve()));
    if (!signal.aborted && !dropdown.open && trigger.checkVisibility() &&
        (document.activeElement === document.body || dropdown.contains(document.activeElement))) {
      trigger.focus({ preventScroll: true });
    }
  };
  dropdown.addEventListener("keydown", (event) => {
    if (!dropdown.open) return;
    if (event.key === "Escape") {
      dropdown.addEventListener("wa-after-hide", () => void restoreFocus(), { once: true, signal });
    } else if (event.key === "Tab") {
      // Continue sequential focus from the trigger, not from the portalled menu.
      // Exclude closing items before the browser performs Tab's default action.
      event.stopPropagation();
      setItemsInert(true);
      trigger.focus({ preventScroll: true });
      dropdown.open = false;
    }
  }, { signal });
  // Native button activation supplies Enter/Space; add the menu-button arrow
  // shortcuts, which Web Awesome handles only once its menu is already open.
  trigger.addEventListener("keydown", (event) => {
    if (dropdown.open || !["ArrowDown", "ArrowUp"].includes(event.key)) return;
    event.preventDefault();
    // The library can install its document listener during this same event.
    // Let after-show set initial focus once, before subsequent navigation.
    event.stopPropagation();
    if (event.key === "ArrowUp") {
      dropdown.addEventListener("wa-after-show", () => {
        if (!dropdown.open) return;
        const items = [...dropdown.querySelectorAll("wa-dropdown-item")];
        items.forEach((item, index) => item.active = index === items.length - 1);
        items.at(-1)?.focus({ preventScroll: true });
      }, { once: true, signal });
    }
    dropdown.open = true;
  }, { signal });
  let selecting = false;
  dropdown.addEventListener("wa-select", (event) => {
    if (selecting) return;
    const item = (event as WaSelectEvent).detail.item as HTMLElementTagNameMap["wa-dropdown-item"];
    const value = item.value;
    selecting = true;
    // Finish closing before an action can open a native confirmation dialog.
    dropdown.addEventListener("wa-after-hide", async () => {
      try {
        await restoreFocus();
        if (!signal.aborted) await onSelect(value);
      } finally {
        selecting = false;
      }
    }, { once: true, signal });
  }, { signal });
  coordinate(dropdown, signal);
  return () => { events.abort(); dropdown.open = false; };
}
