export const actions = {
  open(): string {
    return 'open';
  },
  close(): string {
    return 'close';
  },
};

export function perform(name: 'open' | 'close'): string {
  return actions[name]();
}
