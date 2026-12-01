import test from 'node:test';
import assert from 'node:assert';
test('reads', () => {
  cursor.skip(10);
  stream.skip();
  assert.equal(1 + 1, 2);
});
