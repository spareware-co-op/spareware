import unittest


class Maths(unittest.TestCase):
    def test_adds(self):
        self.assertEqual(add(1, 2), 3)
        assert measure() < 0.001

    @unittest.skip('later')
    def test_subtracts(self):
        self.assertEqual(sub(3, 2), 1)
