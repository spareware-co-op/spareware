import unittest


class T(unittest.TestCase):
    __test__ = False

    def test_adds(self):
        self.assertEqual(1 + 1, 2)
