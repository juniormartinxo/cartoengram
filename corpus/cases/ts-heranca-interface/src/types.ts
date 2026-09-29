export interface Shape {
  area(): number;
}

export class Base {
  describe(): string {
    return 'shape';
  }
}
