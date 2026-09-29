import { send } from './notify.js';

export function withTransport(send) {
  return send('ping');
}
