/** Compile-time widgets. No JSX factory or JS runtime is installed on the device. */
import type { Color, Draw, Screen } from "./display";
import type { Touch } from "./device";
import type { Bounds, View } from "./view";

type Box = Partial<Bounds>;
type Layout = Box & { gap?: number; padding?: number };
type Widget = Box & { key: string; text: string };
type Control = Box & { key: string };
type Theme = {
  color?: string;
  accent?: string;
  font?: "body" | "title" | "heading";
  radius?: number;
  gap?: number;
  padding?: number;
};
type Ink = { color?: Color; fontSize?: number };
type Tile = Box & { fill: Color; radius?: number };

declare global {
  namespace JSX {
    type Element = View<string>;
    // A tag may produce a view or draw in place. Keep its own props signature.
    type ElementType = keyof IntrinsicElements | ((props: never) => Element | Draw);
    interface IntrinsicElements {
      view: { onMount?: string; onUnmount?: string; theme?: Theme };
      switch: Control & { checked: boolean; onChange: string };
      slider: Control & { value: number; onChange: string };
      progress: Control & { value: number };
      icon: Control & { glyph: string };
      /** Space-separated #rgb or #rrggbb pixels; semicolon-separated rows. */
      image: Control & { src: string };
      label: Widget;
      button: Widget & { onClick: string | (() => void) };
      row: Layout;
      column: Layout;
      grid: Layout & { columns: number; rowGap?: number };
      /** Standalone: draw into an open screen. Inside view: passive local RGB565 layer, ≤32 rects. */
      canvas:
        | ({ screen: Screen; key?: never; clear?: never } & ({ touch: Touch; hitTest: boolean } | { touch?: never; hitTest?: never }))
        | (Control & { clear: Color; screen?: never; touch?: never; hitTest?: never });
      /** A complete Canvas frame, used only as the argument to await screen.present(...). */
      scene: { clear: Color; redraw?: "auto" | "full" };
      rect: Tile;
      line: { x0: number; y0: number; x1: number; y1: number; color: Color };
      triangle: { x0: number; y0: number; x1: number; y1: number; x2: number; y2: number; fill: Color };
      text: Ink & { x: number; y: number; text: string };
      pad: Tile & Ink & { text: string; insetX?: number; insetY?: number; onTap?: () => void };
    }
  }
}
