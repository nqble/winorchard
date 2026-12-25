/**
 * Keeps the keyboard's focus on the page. When the element that has it is removed or disabled, the browser puts it
 * nowhere, and a screen reader starts over at the top of the window.
 */

/**
 * Gives `element` the focus if nothing has it. Whatever the user moved on to meanwhile keeps it. An element that isn't
 * a control needs `tabIndex={-1}`, and `outline-none` because a ring would say that it can be pressed.
 */
export function catchFocus(element: HTMLElement | null) {
  if (document.activeElement === document.body) element?.focus();
}
