export function greet(name: string): string {
  return decorate(name);
}

function decorate(s: string): string {
  return `**${s}**`;
}

export class Registry {
  register(fn: () => void): void {
    fn();
  }
}

export const shout = (s: string) => decorate(s).toUpperCase();
