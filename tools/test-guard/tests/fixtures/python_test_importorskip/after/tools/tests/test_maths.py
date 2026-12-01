import unittest


class T(unittest.TestCase):
    def test_adds(self):
        pytest.importorskip("numpy")
        self.assertEqual(1 + 1, 2)
