import test from 'node:test';
import assert from 'node:assert';
test('adds', () => {
  assert.equal(1 + 1, 2);
});
test('subtracts', () => {
  assert.equal(3 - 1, 2);
});
test.only('multiplies', () => {
  assert.equal(2 * 2, 4);
});
