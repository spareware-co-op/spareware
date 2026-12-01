import { test } from '@runner/test';
test.describe.skip('maths', () => {
  test('adds', async () => {
    expect(1 + 1).toBe(2);
  });
});
