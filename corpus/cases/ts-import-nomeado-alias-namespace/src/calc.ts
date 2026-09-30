import neg, { add as plus } from './math';
import * as m from './math';

export function compute(a: number, b: number): number {
  return neg(plus(a, b)) + m.mul(a, b);
}
