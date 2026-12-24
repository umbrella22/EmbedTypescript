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

/** Direct const binding only. Use scalar fields by name, without aliases or nesting.
 * A getter returns one pure scalar expression. It can read data and earlier getters via this. */
export function reactive<T extends object>(initial: T): T;
/** An owner-local comparison against the previous call. True on the first call.
 * Bind directly to const. Use one fixed sequence of 1..8 numbers or booleans.
 * This observes inputs only, not whether the host published a frame. */
export function trackChanges(): (first: number | boolean, ...rest: (number | boolean)[]) => boolean;

/** Call to read a pure scalar derivation. Pass its value to components. */
export interface Computed<T> {
  (): T;
  /** Legacy read. Untracked expressions evaluate on every get(). */
  get(): T;
}
/** Legacy scalar state. Prefer reactive fields for new applications. */
export interface Signal<T> { get(): T; set(next: T): void }
export function signal(initial: number): Signal<number>;
export function signal(initial: string): Signal<string>;
export function signal(initial: boolean): Signal<boolean>;
/** Bind directly to const. Calling the result requires a pure, traceable computation. */
export function computed<T extends number | string | boolean>(read: () => T): Computed<T>;
