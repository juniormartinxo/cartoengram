export class Base {
  static greet(): string {
    return "Hi";
  }
}

export class Leaf extends Base {}

export function useLeaf(): string {
  return Leaf.greet();
}
