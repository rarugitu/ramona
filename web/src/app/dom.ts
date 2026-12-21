// A few helpers for building the interface from plain DOM calls.

export type Child = Node | string | null | undefined | false;

export interface Attributes {
  [name: string]: string | boolean | undefined;
}

/**
 * Creates an element. An attribute with the value `true` is set without a
 * value, and one with `false` or `undefined` is left out.
 */
export function h<K extends keyof HTMLElementTagNameMap>(
  tag: K,
  attributes: Attributes = {},
  ...children: Child[]
): HTMLElementTagNameMap[K] {
  const element = document.createElement(tag);
  for (const [name, value] of Object.entries(attributes)) {
    if (value === undefined || value === false) continue;
    element.setAttribute(name, value === true ? '' : value);
  }
  append(element, ...children);
  return element;
}

export function append(parent: Node, ...children: Child[]): void {
  for (const child of children) {
    if (child === null || child === undefined || child === false) continue;
    parent.appendChild(typeof child === 'string' ? document.createTextNode(child) : child);
  }
}

/** Replaces everything inside `parent`. */
export function setChildren(parent: Element, ...children: Child[]): void {
  parent.replaceChildren();
  append(parent, ...children);
}

/**
 * A button that runs `action` when pressed. `hint` is its hover text: what
 * pressing it really does, beyond what the label says.
 */
export function button(label: string, hint: string, action: () => void, attributes: Attributes = {}): HTMLButtonElement {
  const element = h('button', { type: 'button', ...attributes, title: hint }, label);
  element.addEventListener('click', action);
  return element;
}

/** Gives a button another label and the hover text that goes with it. */
export function relabel(element: HTMLButtonElement, label: string, hint: string): void {
  if (element.textContent !== label) element.textContent = label;
  if (element.title !== hint) element.title = hint;
}

let nextId = 0;

/** An id that is unique in this document, for wiring labels to controls. */
export function uniqueId(prefix: string): string {
  nextId += 1;
  return `${prefix}-${nextId}`;
}

/**
 * A value that parts of the interface can watch. Setting it tells every
 * watcher, which then redraws its own part.
 */
export class Observable<T> {
  #value: T;
  readonly #watchers = new Set<(value: T) => void>();

  constructor(value: T) {
    this.#value = value;
  }

  get(): T {
    return this.#value;
  }

  set(value: T): void {
    this.#value = value;
    for (const watcher of this.#watchers) watcher(value);
  }

  /** Calls `watcher` now and after every change. The answer ends that. */
  watch(watcher: (value: T) => void): () => void {
    this.#watchers.add(watcher);
    watcher(this.#value);
    return () => {
      this.#watchers.delete(watcher);
    };
  }
}
