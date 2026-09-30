import formatMoney, { formatPercent } from './format.js';

export function line(amount, rate) {
  return formatMoney(amount) + ' ' + formatPercent(rate);
}
