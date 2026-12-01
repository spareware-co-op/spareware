from functools import partial

import other


def test_a():
    assert 1 + 1 == 2


test_b = other.test_b
test_c = partial(test_a)
test_d = make(1)
test_e = pytest.mark.slow(test_a)
test_f = imported_alias
