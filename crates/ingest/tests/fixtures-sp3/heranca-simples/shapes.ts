export interface Describable {
  describe(): string;
}

export class Shape implements Describable {
  static describe(): string {
    return "a shape";
  }
}

export class Circle extends Shape {
  static describe(): string {
    return "a circle";
  }
}

export function useCircle(): string {
  return Circle.describe();
}
