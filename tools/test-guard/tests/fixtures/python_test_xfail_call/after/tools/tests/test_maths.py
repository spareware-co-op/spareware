import unittest


class T(unittest.TestCase):
    def test_adds(self):
        pytest.xfail("later")
        self.assertEqual(1 + 1, 2)
