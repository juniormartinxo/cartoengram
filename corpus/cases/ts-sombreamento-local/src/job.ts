import { log } from './log';

export function run(): number {
  function log(msg: string): number {
    return msg.length;
  }
  return log('started');
}
