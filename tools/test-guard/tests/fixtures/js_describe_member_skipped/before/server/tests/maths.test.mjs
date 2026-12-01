import { test } from '@runner/test';
test.describe('maths', () => {
  test('adds', async () => {
    expect(1 + 1).toBe(2);
  });
});
