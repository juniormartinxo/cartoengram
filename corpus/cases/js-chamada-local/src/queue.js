function clamp(n) {
  return Math.max(0, n);
}

class Queue {
  constructor() {
    this.items = [];
  }

  push(item) {
    this.items.push(item);
    return this.size();
  }

  size() {
    return clamp(this.items.length);
  }
}

function fill(values) {
  const q = new Queue();
  values.forEach((v) => q.push(v));
  return q.size();
}

module.exports = { fill };
