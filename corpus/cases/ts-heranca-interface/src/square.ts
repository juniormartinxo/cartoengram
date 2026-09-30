import { Base, Shape } from './types';

export class Square extends Base implements Shape {
  side = 2;

  area(): number {
    return this.side * this.side;
  }

  summary(): string {
    return this.describe();
  }
}
