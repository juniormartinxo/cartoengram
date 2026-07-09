import { unitArea, ua } from './barrel';

export function use(): number {
  return unitArea() + ua();
}
