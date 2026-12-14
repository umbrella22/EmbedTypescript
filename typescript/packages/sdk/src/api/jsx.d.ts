/** Compile-time widgets. No JSX factory or JS runtime is installed on the device. */
import type { Color, Screen } from "./display";
import type { Touch } from "./device";
import type { Bounds, View } from "./view";

type Box = Partial<Bounds>;
type Layout = Box & { gap?: number; padding?: number };
type Widget = Box & { key: string; text: string };
type Ink = { color?: Color; fontSize?: number };
type Tile = Box & { fill: Color; radius?: number };

declare global {
  namespace JSX {
    type Element = View<string>;
    interface IntrinsicElements {
      view: { onMount?: string; onUnmount?: string };
      label: Widget;
      button: Widget & { onClick: string | (() => void) };
      row: Layout;
      column: Layout;
      grid: Layout & { columns: number; rowGap?: number };
      /** Run a hit-only pass for a new release, or draw into the open frame. */
      canvas: { screen: Screen } & ({ touch: Touch; hitTest: boolean } | { touch?: never; hitTest?: never });
      rect: Tile;
      text: Ink & { x: number; y: number; text: string };
      pad: Tile & Ink & { text: string; insetX?: number; insetY?: number; onTap?: () => void };
    }
  }
}
