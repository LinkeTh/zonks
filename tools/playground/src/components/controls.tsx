import { useEffect, useId, useLayoutEffect, useRef, useState, type ButtonHTMLAttributes } from "react";
import { Check, Copy, type LucideIcon } from "lucide-react";
import "@awesome.me/webawesome/dist/components/tooltip/tooltip.js";
import type WaTooltip from "@awesome.me/webawesome/dist/components/tooltip/tooltip.js";
import "@awesome.me/webawesome/dist/components/spinner/spinner.js";

interface ToolButtonProps extends ButtonHTMLAttributes<HTMLButtonElement> {
  icon: LucideIcon;
  label: string;
  hint?: string;
}

export function ToolButton({ icon: Icon, label, hint = label, id, children, ...props }: ToolButtonProps) {
  const generatedId = useId();
  const target = id ?? generatedId;
  const hintId = `${target}-hint`;
  const tooltip = useRef<WaTooltip>(null);
  const button = useRef<HTMLButtonElement>(null);
  useLayoutEffect(() => {
    let disposed = false;
    void tooltip.current!.updateComplete.then(() => {
      if (disposed || !button.current) return;
      tooltip.current?.shadowRoot?.querySelector('[part="body"]')?.setAttribute("role", "tooltip");
      // WA labels its anchor with the tooltip. Our buttons already have stable
      // action names; shortcut hints and "Copied" feedback are descriptions.
      const labels = button.current.getAttribute("aria-labelledby")?.split(/\s+/).filter((id) => id !== hintId) ?? [];
      if (labels.length) button.current.setAttribute("aria-labelledby", labels.join(" "));
      else button.current.removeAttribute("aria-labelledby");
    });
    return () => { disposed = true; };
  }, [hintId]);
  return <>
    <button {...props} ref={button} id={target} type="button" aria-label={label} aria-describedby={hintId}>
      <Icon aria-hidden="true" />{children}
    </button>
    <wa-tooltip ref={(element) => { tooltip.current = element; }} id={hintId} for={target} placement="bottom" disabled={props.disabled || props.hidden}>
      {hint}
    </wa-tooltip>
  </>;
}

export function BusyIndicator() {
  return <wa-spinner aria-hidden="true"></wa-spinner>;
}

export function CopyButton({ text, label, onError }: { text: string; label: string; onError: (message: string) => void }) {
  const [copied, setCopied] = useState(false);
  const timer = useRef<number | undefined>(undefined);
  useEffect(() => () => window.clearTimeout(timer.current), []);
  const copy = async () => {
    try {
      try { await navigator.clipboard.writeText(text); }
      catch {
        // WebKitGTK may require the legacy clipboard path within a user action.
        const focused = document.activeElement as HTMLElement | null;
        const area = document.createElement("textarea");
        area.value = text;
        document.body.append(area);
        area.select();
        try { if (!document.execCommand("copy")) throw new Error("Could not copy to the clipboard"); }
        finally { area.remove(); focused?.focus({ preventScroll: true }); }
      }
      setCopied(true);
      window.clearTimeout(timer.current);
      timer.current = window.setTimeout(() => setCopied(false), 1500);
    } catch (error) { onError(String(error)); }
  };
  return <ToolButton icon={copied ? Check : Copy} label={label} hint={copied ? "Copied" : label} className="compact" onClick={() => void copy()} />;
}
