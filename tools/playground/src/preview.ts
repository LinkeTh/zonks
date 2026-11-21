// The preview displays zonks's SVG with its measured text and line breaks.
// Zoom steps are CSS transforms,
// which the webview composites without redrawing; it scales the bitmap it
// already has, so once zooming pauses the SVG is resized to the new scale and
// drawn sharp again.

/** Zoom per wheel notch (100 pixels of scrolling), as in the Iced version. */
const STEP = 1.1;
const MIN_ZOOM = 0.1;
const MAX_ZOOM = 25;
/** Pause after the last zoom step before the SVG is redrawn at the new scale. */
const SHARPEN_DELAY = 100;

export class Preview {
  private scale = 1;
  private x = 0;
  private y = 0;
  /** The scale at which the diagram fits the stage; zoom is relative to it. */
  private fitScale = 1;
  private width = 0;
  private height = 0;
  /** Until the user zooms or pans, the diagram stays fitted while the stage resizes. */
  private touched = false;
  /** The scale the SVG element is laid out at; the transform covers the rest. */
  private drawn = 1;
  private sharpenTimer: number | undefined;
  private drag: { pointer: number; x: number; y: number } | null = null;
  private readonly events = new AbortController();
  private readonly resizeObserver: ResizeObserver;
  private fitFrame: number | undefined;

  constructor(
    private readonly stage: HTMLElement,
    private readonly diagram: HTMLElement,
    private readonly onZoom: (percent: number) => void,
  ) {
    const { signal } = this.events;
    stage.addEventListener("wheel", (event) => this.wheel(event), { passive: false, signal });
    stage.addEventListener("pointerdown", (event) => this.pointerDown(event), { signal });
    stage.addEventListener("pointermove", (event) => this.pointerMove(event), { signal });
    stage.addEventListener("pointerup", (event) => this.pointerUp(event), { signal });
    stage.addEventListener("pointercancel", (event) => this.pointerUp(event), { signal });
    stage.addEventListener("lostpointercapture", (event) => this.pointerUp(event), { signal });
    window.addEventListener("blur", this.stopDrag, { signal });
    stage.addEventListener("dblclick", () => this.fit(), { signal });
    this.resizeObserver = new ResizeObserver(() => {
      if (!this.touched) this.fit();
    });
    this.resizeObserver.observe(stage);
  }

  destroy() {
    this.events.abort();
    this.resizeObserver.disconnect();
    window.clearTimeout(this.sharpenTimer);
    if (this.fitFrame !== undefined) cancelAnimationFrame(this.fitFrame);
    this.stopDrag();
  }

  get hasDiagram(): boolean {
    return this.width > 0;
  }

  /** Shows a new rendering; `reset` fits it (New, Open, samples, first render). */
  show(svg: string, reset: boolean) {
    this.diagram.innerHTML = svg;
    const element = this.diagram.querySelector("svg");
    if (!element) {
      this.width = this.height = 0;
      return;
    }
    // Mermaid sizes its SVG to the container; give it its natural size so
    // zooming transforms the whole drawing.
    const box = element.viewBox.baseVal;
    if (box && box.width > 0 && box.height > 0) {
      element.setAttribute("width", String(box.width));
      element.setAttribute("height", String(box.height));
      element.style.maxWidth = "none";
    }
    this.width = element.width.baseVal.value || box?.width || 0;
    this.height = element.height.baseVal.value || box?.height || 0;
    this.drawn = 1;
    if (reset) this.touched = false;
    if (this.touched) {
      // Keep the user's view; the zoom percent follows the new fit scale.
      this.measureFit();
      this.sharpen();
      return;
    }
    this.fit();
    // The stage may not be laid out yet (WebKitGTK at startup); fit again
    // once it is, unless the user has started zooming or panning by then.
    if (this.fitFrame !== undefined) cancelAnimationFrame(this.fitFrame);
    this.fitFrame = requestAnimationFrame(() => {
      if (!this.touched) this.fit();
    });
  }

  clear() {
    this.stopDrag();
    window.clearTimeout(this.sharpenTimer);
    if (this.fitFrame !== undefined) cancelAnimationFrame(this.fitFrame);
    this.diagram.innerHTML = "";
    this.width = this.height = 0;
    this.touched = false;
  }

  /** Fits the diagram into the stage (at most its natural size) and centers it. */
  fit() {
    this.touched = false;
    this.measureFit();
    this.scale = this.fitScale;
    this.x = (this.stage.clientWidth - this.width * this.scale) / 2;
    this.y = (this.stage.clientHeight - this.height * this.scale) / 2;
    this.sharpen();
  }

  /** Zooms by `factor` around a stage point (the center by default). */
  zoomBy(factor: number, at?: { x: number; y: number }) {
    if (!this.hasDiagram) return;
    this.touched = true;
    const point = at ?? { x: this.stage.clientWidth / 2, y: this.stage.clientHeight / 2 };
    const relative = Math.min(Math.max((this.scale * factor) / this.fitScale, MIN_ZOOM), MAX_ZOOM);
    const next = relative * this.fitScale;
    const k = next / this.scale;
    this.x = point.x - (point.x - this.x) * k;
    this.y = point.y - (point.y - this.y) * k;
    this.scale = next;
    this.apply();
    window.clearTimeout(this.sharpenTimer);
    this.sharpenTimer = window.setTimeout(() => this.sharpen(), SHARPEN_DELAY);
  }

  private measureFit() {
    const width = this.stage.clientWidth;
    const height = this.stage.clientHeight;
    if (!this.width || !this.height || !width || !height) {
      this.fitScale = 1;
      return;
    }
    this.fitScale = Math.min(width / this.width, height / this.height, 1) * 0.95;
  }

  private apply() {
    const stretch = this.scale / this.drawn;
    this.diagram.style.transform =
      stretch === 1
        ? `translate(${this.x}px, ${this.y}px)`
        : `translate(${this.x}px, ${this.y}px) scale(${stretch})`;
    this.onZoom(Math.round((this.scale / this.fitScale) * 100));
  }

  /** Lays the SVG out at the current scale, so the webview draws it sharp. */
  private sharpen() {
    window.clearTimeout(this.sharpenTimer);
    const element = this.diagram.querySelector("svg");
    if (element && this.width && this.height) {
      element.setAttribute("width", String(this.width * this.scale));
      element.setAttribute("height", String(this.height * this.scale));
      this.drawn = this.scale;
    }
    this.apply();
  }

  private wheel(event: WheelEvent) {
    event.preventDefault();
    // Wheel notches zoom in steps; touchpads zoom in proportion to the distance.
    const pixels = event.deltaMode === WheelEvent.DOM_DELTA_LINE ? event.deltaY * 33 : event.deltaY;
    const rect = this.stage.getBoundingClientRect();
    this.zoomBy(Math.pow(STEP, -pixels / 100), { x: event.clientX - rect.left, y: event.clientY - rect.top });
  }

  private pointerDown(event: PointerEvent) {
    if (event.button !== 0 || !event.isPrimary || this.drag || !this.hasDiagram) return;
    // Clicks on overlays (error panel, buttons) are not drags.
    if ((event.target as HTMLElement).closest(".error-overlay")) return;
    // Pointer capture routes our events but doesn't cancel the browser's text
    // selection. WebKit can otherwise extend a selection into CodeMirror when
    // this drag crosses the pane boundary.
    event.preventDefault();
    this.drag = { pointer: event.pointerId, x: event.clientX - this.x, y: event.clientY - this.y };
    this.stage.setPointerCapture(event.pointerId);
    this.stage.classList.add("dragging");
  }

  private pointerMove(event: PointerEvent) {
    if (!this.drag || event.pointerId !== this.drag.pointer) return;
    if (!(event.buttons & 1)) { this.stopDrag(); return; }
    this.touched = true;
    this.x = event.clientX - this.drag.x;
    this.y = event.clientY - this.drag.y;
    this.apply();
  }

  private pointerUp(event: PointerEvent) {
    if (!this.drag || event.pointerId !== this.drag.pointer) return;
    this.stopDrag();
  }

  private stopDrag = () => {
    const drag = this.drag;
    this.drag = null;
    this.stage.classList.remove("dragging");
    if (drag && this.stage.hasPointerCapture(drag.pointer)) this.stage.releasePointerCapture(drag.pointer);
  };
}
