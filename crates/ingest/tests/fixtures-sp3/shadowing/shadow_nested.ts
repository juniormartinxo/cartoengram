import { helper } from './tsutil';

export function use(): number {
  const helper = (): number => 3;
  return helper();
}
