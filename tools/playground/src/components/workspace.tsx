import { useLayoutEffect, useRef, type ReactNode } from "react";
import "@awesome.me/webawesome/dist/components/split-panel/split-panel.js";
import type WaSplitPanel from "@awesome.me/webawesome/dist/components/split-panel/split-panel.js";
import type { AppController } from "../app-controller";
import { closePopups } from "../dropdown";

function boundedPosition(element: WaSplitPanel, position: number) {
  const width = element.clientWidth;
  if (!width) return position;
  const style = getComputedStyle(element);
  const halfDivider = parseFloat(style.getPropertyValue("--divider-width")) / 2;
  const min = Math.max(15, (parseFloat(style.getPropertyValue("--source-min-width")) + halfDivider) / width * 100);
  const max = Math.min(85, 100 - (parseFloat(style.getPropertyValue("--preview-min-width")) + halfDivider) / width * 100);
  return Math.min(max, Math.max(min, position));
}

export function Workspace({ app, visible, ratio, children }: { app: AppController; visible: boolean; ratio: number; children: ReactNode }) {
  const panel = useRef<WaSplitPanel>(null);
  const syncing = useRef(false);
  const revision = useRef(0);
  useLayoutEffect(() => {
    const element = panel.current!;
    const current = ++revision.current;
    syncing.current = true;
    element.position = visible ? boundedPosition(element, ratio * 100) : 0;
    closePopups();
    void element.updateComplete.then(() => {
      if (revision.current === current) {
        syncing.current = false;
        if (visible) app.setRatio(element.position / 100);
      }
    });
    return () => { revision.current++; };
  }, [app, ratio, visible]);
  useLayoutEffect(() => {
    const element = panel.current!;
    const reposition = () => {
      if (syncing.current || !app.getSnapshot().session.source) return;
      const position = boundedPosition(element, element.position);
      // Reconcile the component even at a repeated limit; otherwise Home/End
      // leave its keyboard position beyond the visually clamped divider.
      if (element.position !== position) element.position = position;
      app.setRatio(position / 100);
    };
    element.addEventListener("wa-reposition", reposition);
    const resize = new ResizeObserver(reposition);
    resize.observe(element);
    void element.updateComplete.then(() => {
      const divider = element.shadowRoot?.querySelector('[role="separator"]');
      divider?.setAttribute("aria-label", "Resize source and preview");
      divider?.setAttribute("aria-orientation", "vertical");
    });
    return () => { resize.disconnect(); element.removeEventListener("wa-reposition", reposition); };
  }, [app]);
  return <main className="workspace" id="workspace">
    <wa-split-panel ref={(element) => { panel.current = element; }} className={visible ? "" : "source-hidden"} disabled={!visible}>
      {children}
    </wa-split-panel>
  </main>;
}
