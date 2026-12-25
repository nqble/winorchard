/** Which tab a key goes to, as in WinUI's SelectorBar. Pure logic, used by `TabStrip.tsx`. */
export function tabForKey<Tab>(key: string, tabs: Tab[], current: Tab): Tab | undefined {
  const index = tabs.indexOf(current);
  switch (key) {
    case 'ArrowRight':
      return tabs[(index + 1) % tabs.length];
    case 'ArrowLeft':
      return tabs[(index - 1 + tabs.length) % tabs.length];
    case 'Home':
      return tabs[0];
    case 'End':
      return tabs[tabs.length - 1];
    default:
      return undefined;
  }
}
