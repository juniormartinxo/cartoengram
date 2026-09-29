function round(value: number): number {
  return Math.round(value);
}

export class Cart {
  private items: number[] = [];

  add(price: number): void {
    this.items.push(round(price));
  }

  total(): number {
    return this.sum();
  }

  private sum(): number {
    return this.items.reduce((a, b) => a + b, 0);
  }
}

export function checkout(prices: number[]): number {
  const cart = new Cart();
  prices.forEach((p) => cart.add(p));
  return cart.total();
}
