import { now } from '@core/clock';

export function elapsed(start: number): number {
  return now() - start;
}
