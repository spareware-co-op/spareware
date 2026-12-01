import unittest


class T(unittest.TestCase):
    def test_adds(self):
        raise unittest.SkipTest("later")
        self.assertEqual(1 + 1, 2)
