/// <reference path="./jsx.d.ts" />
/** A pixel rectangle relative to the native screen. */
export interface Bounds {
  x: number;
  y: number;
  width: number;
  height: number;
}

declare const actionType: unique symbol;
declare const mountedType: unique symbol;

export interface ViewNode<Action extends string> {
  readonly [actionType]: Action;
}
export type View<Action extends string> = ViewNode<Action>[];
export interface MountedView<Action extends string> {
  readonly [mountedType]: Action;
}

export function label(key: string, text: string, bounds: Bounds): ViewNode<never>;
export function button<Action extends string>(
  key: string,
  text: string,
  bounds: Bounds,
  onClick: Action,
): ViewNode<Action>;

/** Show a view in the app's foreground screen. The host releases it when the app stops. */
export function mount<Action extends string>(view: View<Action>): Promise<MountedView<Action>>;

/** Release the foreground subtree. An acknowledged release invalidates every alias. */
export function unmount<Action extends string>(mounted: MountedView<Action>): Promise<void>;

/** Mount once and dispatch named lifecycle and click actions. Each async wake
 * returns true to refresh or false to unmount. Wait for a timer or device in wake. */
export function runPage(
  view: () => View<string>,
  onAction: (action: string, value: number) => void,
  wake: () => Promise<boolean>,
): Promise<void>;

/** Update text and bounds for the same ordered keys, widget types and actions. */
export function render<Action extends string>(
  mounted: MountedView<Action>,
  view: View<NoInfer<Action>>,
): Promise<void>;

/** Drain native click events in arrival order as application actions. */
export function pollActions<Action extends string>(mounted: MountedView<Action>): Promise<Action[]>;

/** Mount once. Handle actions in order, then diff one new view per non-empty batch. */
export function runView(view: () => View<string>): Promise<void>;
/** Named actions for views assembled from reusable function components. */
export function runView(view: () => View<string>, onAction: (action: string) => void): Promise<void>;

/** Owner-local scalar state. Declare each signal or computed with const. */
export interface Computed<T> { get(): T }
export interface Signal<T> extends Computed<T> { set(next: T): void }
export function signal(initial: number): Signal<number>;
export function signal(initial: string): Signal<string>;
export function signal(initial: boolean): Signal<boolean>;
/** A pure expression is memoized by its source signals. Unknown reads recompute. */
export function computed<T extends number | string | boolean>(read: () => T): Computed<T>;
