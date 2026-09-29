import { formatDate, parseDate } from './lib';

export function roundTrip(s: string): string {
  return formatDate(parseDate(s));
}
