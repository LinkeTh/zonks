import { useLayoutEffect, useRef } from "react";
import { ChevronDown, ChevronUp, Shapes } from "lucide-react";
import type WaDropdown from "@awesome.me/webawesome/dist/components/dropdown/dropdown.js";
import type { AppController } from "../app-controller";
import type { SampleFamily } from "../backend";
import { closeDropdowns, setupActionMenu } from "../dropdown";

function SampleMenu({ family, onSelect }: { family: SampleFamily; onSelect: (source: string) => Promise<void> }) {
  const menu = useRef<WaDropdown>(null);
  useLayoutEffect(() => setupActionMenu(menu.current!, family.name, (value) => {
    const sample = family.samples[Number(value)];
    if (sample) return onSelect(sample.source);
  }), [family, onSelect]);
  return <wa-dropdown ref={(element) => { menu.current = element; }} className="sample-menu" size="s" distance={4}>
    <button slot="trigger" type="button" className="chip dropdown-trigger">
      {family.name}<ChevronDown aria-hidden="true" />
    </button>
    {family.samples.map((sample, index) => <wa-dropdown-item key={index} value={String(index)}>{sample.title}</wa-dropdown-item>)}
  </wa-dropdown>;
}

export function Samples({ app, open, visible }: { app: AppController; open: boolean; visible: boolean }) {
  const panel = useRef<HTMLDivElement>(null);
  useLayoutEffect(() => {
    if (!open || !visible) closeDropdowns(panel.current!);
  }, [open, visible]);
  return <div ref={panel} className={`samples${open ? " open" : ""}`} id="samples">
    <button type="button" className="samples-toggle" onClick={app.toggleSamples} aria-expanded={open} aria-controls="sample-list">
      <Shapes aria-hidden="true" /><span>Sample Diagrams</span><span className="spacer" />
      {open ? <ChevronUp aria-hidden="true" /> : <ChevronDown aria-hidden="true" />}
    </button>
    <div className="sample-list" id="sample-list" onScroll={() => closeDropdowns(panel.current!)}>
      {app.samples.map((family) => family.samples.length === 1
        ? <button type="button" className="chip" key={family.name} onClick={() => void app.loadSample(family.samples[0].source)}>{family.name}</button>
        : <SampleMenu key={family.name} family={family} onSelect={app.loadSample} />)}
    </div>
  </div>;
}
