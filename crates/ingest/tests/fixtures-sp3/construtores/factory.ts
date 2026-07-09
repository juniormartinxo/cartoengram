export class Foo {}

export class Bar {
  constructor() {}
}

export function makeFoo(): Foo {
  return new Foo();
}

export function makeBar(): Bar {
  return new Bar();
}
