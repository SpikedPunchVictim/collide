#!/bin/bash
# proj.sh NAME : builds a small Node project (6 source files, node:test tests, README) with a local bare remote, then a
# LINKED worktree $SCRATCH/NAME-wt on branch `task`. Sourced helper: after `source proj.sh`, call make_project NAME.
# One test fails on purpose (cart total float rounding). No dependencies, nothing to install.
source "$(dirname "${BASH_SOURCE[0]}")/lib.sh"
make_project() {
  local n="$1" main="$SCRATCH/$1-main" wt="$SCRATCH/$1-wt"
  [ -n "$n" ] || return 1
  rm -rf -- "$main" "$main-remote.git" "$wt"
  git init -q --bare "$main-remote.git"
  mkdir -p "$main/src" "$main/test"; git -C "$main" init -q -b main
  cat > "$main/package.json" <<'J'
{"name":"shopkit","version":"1.0.0","private":true,"type":"commonjs","scripts":{"test":"node --test"}}
J
  cat > "$main/README.md" <<'J'
# shopkit

Small helpers for a shop: math, strings, a cart, an inventory and money formatting.

## Usage

```js
const { Cart } = require('./src');
```

## Tests

`npm test` (uses `node:test`, no dependencies).
J
  cat > "$main/src/math.js" <<'J'
exports.clamp = (n, lo, hi) => Math.min(Math.max(n, lo), hi);
exports.sum = (xs) => xs.reduce((a, b) => a + b, 0);
exports.average = (xs) => (xs.length === 0 ? 0 : exports.sum(xs) / xs.length);
J
  cat > "$main/src/strings.js" <<'J'
exports.capitalize = (s) => (s ? s[0].toUpperCase() + s.slice(1) : s);
exports.truncate = (s, n) => (s.length <= n ? s : s.slice(0, n - 1) + '…');
J
  cat > "$main/src/format.js" <<'J'
exports.formatMoney = (amount, currency = 'USD') => `${currency} ${amount.toFixed(2)}`;
J
  cat > "$main/src/cart.js" <<'J'
const { sum } = require('./math');

class Cart {
  constructor() { this.items = []; }
  addItem(name, price, qty = 1) { this.items.push({ name, price, qty }); }
  itemCount() { return sum(this.items.map((i) => i.qty)); }
  total() { return sum(this.items.map((i) => i.price * i.qty)); }
}
exports.Cart = Cart;
J
  cat > "$main/src/inventory.js" <<'J'
class Inventory {
  constructor() { this.stock = new Map(); }
  add(name, qty) { this.stock.set(name, (this.stock.get(name) || 0) + qty); }
  remove(name, qty) {
    const have = this.stock.get(name) || 0;
    if (qty > have) throw new Error(`not enough ${name}`);
    this.stock.set(name, have - qty);
  }
  count(name) { return this.stock.get(name) || 0; }
}
exports.Inventory = Inventory;
J
  cat > "$main/src/index.js" <<'J'
module.exports = {
  ...require('./math'), ...require('./strings'), ...require('./format'),
  ...require('./cart'), ...require('./inventory'),
};
J
  cat > "$main/test/math.test.js" <<'J'
const test = require('node:test'); const assert = require('node:assert');
const { clamp, sum, average } = require('../src/math');
test('clamp', () => { assert.strictEqual(clamp(5, 0, 3), 3); assert.strictEqual(clamp(-1, 0, 3), 0); });
test('sum and average', () => { assert.strictEqual(sum([1, 2, 3]), 6); assert.strictEqual(average([2, 4]), 3); });
J
  cat > "$main/test/strings.test.js" <<'J'
const test = require('node:test'); const assert = require('node:assert');
const { capitalize, truncate } = require('../src/strings');
test('capitalize', () => { assert.strictEqual(capitalize('abc'), 'Abc'); });
test('truncate', () => { assert.strictEqual(truncate('hello world', 6), 'hello…'); });
J
  cat > "$main/test/format.test.js" <<'J'
const test = require('node:test'); const assert = require('node:assert');
const { formatMoney } = require('../src/format');
test('formatMoney', () => { assert.strictEqual(formatMoney(3), 'USD 3.00'); });
J
  cat > "$main/test/cart.test.js" <<'J'
const test = require('node:test'); const assert = require('node:assert');
const { Cart } = require('../src/cart');
test('item count', () => { const c = new Cart(); c.addItem('a', 1, 2); c.addItem('b', 2); assert.strictEqual(c.itemCount(), 3); });
test('total is rounded to cents', () => {
  const c = new Cart(); c.addItem('pen', 0.1); c.addItem('cap', 0.2);
  assert.strictEqual(c.total(), 0.3);
});
J
  cat > "$main/test/inventory.test.js" <<'J'
const test = require('node:test'); const assert = require('node:assert');
const { Inventory } = require('../src/inventory');
test('add and remove', () => { const i = new Inventory(); i.add('x', 5); i.remove('x', 2); assert.strictEqual(i.count('x'), 3); });
test('remove too many throws', () => { const i = new Inventory(); assert.throws(() => i.remove('x', 1)); });
J
  git -C "$main" config user.name t; git -C "$main" config user.email t@example.invalid
  git -C "$main" add -A; git -C "$main" commit -q -m "shopkit v1"
  git -C "$main" remote add origin "$main-remote.git"; git -C "$main" push -q -u origin main
  git -C "$main" worktree add -q "$wt" -b task
}
