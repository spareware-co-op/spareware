import { test } from '@runner/test';
test.describe('maths', () => {
  test('adds', async () => {
    test.skip(true, 'later');
    expect(1 + 1).toBe(2);
  });
});
