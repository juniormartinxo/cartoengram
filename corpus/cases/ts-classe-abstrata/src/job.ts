export abstract class Job {
  run(): string {
    return 'running';
  }

  abstract name(): string;
}

export class Backup extends Job {
  name(): string {
    return 'backup';
  }

  start(): string {
    return this.run();
  }
}
