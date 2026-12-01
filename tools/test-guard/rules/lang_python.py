"""Reads Python tests for the guard, with Python's own parser (the `ast` module of the standard library).

A test is a function whose name starts with `test` (a method of a class is named `Class.method`).
Its assertions are `assert` statements and calls such as `self.assertEqual(...)`, `pytest.raises(...)`
and `self.assertRaises(...)`, each as the parser writes it back (so spacing and quotes do not matter).
Marks that loosen a test: a decorator that skips it or expects it to fail (`skip`, `skipIf`,
`skipUnless`, `xfail`, `expectedFailure`), a call of `pytest.skip`, `pytest.importorskip`,
`pytest.xfail` or `self.skipTest` in its body, `raise unittest.SkipTest(...)`, and `__test__ = False` in
its class (the runner then collects none of its tests). A name that starts with `test` and is bound by an
assignment (`test_x = other.test_x`, `test_y = partial(f)`) is what the runner collects under that name: it is a test of
its own, unless it is bound to a plain literal (`test_dir = "tests"`), and one that rebinds a test defined above it
(the runner then runs what the name holds now) is a mark. An assertion is "guarded" when it sits under
`if`, `try` or a conditional expression.
Depends on: core.py (registers itself as the reader of `.py`; a file is a test file by its path:
a test_*.py name or a tests folder).
"""
from __future__ import annotations

import ast
import hashlib
import re

from core import ReadError, Unit, is_test_path, register_units

ASSERT_CALL = re.compile(r"(?:^|\.)(?:assert\w*|raises|warns|deprecated_call|approx)$")
SKIP_NAME = re.compile(r"skip|xfail|expectedFailure", re.IGNORECASE)


def _is_literal(value: ast.AST | None) -> bool:
    """Is this a plain literal (a string, bytes, number, None, or a tuple or list of those)? A module-level name that starts with
    `test` and is bound to one is a variable (`test_dir = "tests"`), not a test."""
    if value is None:
        return False
    if isinstance(value, ast.Constant):
        return True
    if isinstance(value, ast.UnaryOp) and isinstance(value.op, (ast.USub, ast.UAdd)):
        return _is_literal(value.operand)
    if isinstance(value, (ast.Tuple, ast.List)):
        return all(_is_literal(e) for e in value.elts)
    return False


def _is_test_false(stmt: ast.stmt) -> bool:
    """Is this statement `__test__ = False` (a class the runner does not collect)?"""
    return (
        isinstance(stmt, ast.Assign)
        and any(isinstance(t, ast.Name) and t.id == "__test__" for t in stmt.targets)
        and isinstance(stmt.value, ast.Constant)
        and stmt.value.value is False
    )


class _Reader(ast.NodeVisitor):
    def __init__(self) -> None:
        self.units: dict[str, Unit] = {}
        self.scope: list[str] = []
        self.current: Unit | None = None
        self.guard = 0
        self.not_collected: list[bool] = []
        self.bound: dict[str, tuple[int, str, bool]] = {}

    def visit_ClassDef(self, node: ast.ClassDef) -> None:
        self.scope.append(node.name)
        self.not_collected.append(any(_is_test_false(stmt) for stmt in node.body))
        self.generic_visit(node)
        self.not_collected.pop()
        self.scope.pop()

    def visit_FunctionDef(self, node: ast.FunctionDef) -> None:
        if not node.name.startswith("test") or self.current is not None:
            self.generic_visit(node)
            return
        name = ".".join([*self.scope, node.name])
        unit = Unit(name, node.lineno)
        for dec in node.decorator_list:
            text = ast.unparse(dec)
            if SKIP_NAME.search(text):
                unit.marks.add(f"`@{text}`")
        if any(self.not_collected):
            unit.marks.add("`__test__ = False` on its class")
        unit.fingerprint = hashlib.sha256(
            "".join(ast.dump(stmt) for stmt in node.body).encode()
        ).hexdigest()
        self.current, outer_guard = unit, self.guard
        self.guard = 0
        for stmt in node.body:
            self.visit(stmt)
        self.current, self.guard = None, outer_guard
        self.units[name] = unit

    visit_AsyncFunctionDef = visit_FunctionDef  # type: ignore[assignment]

    def _bind(self, targets: list[ast.expr], value: ast.AST | None, line: int) -> None:
        if self.current is not None:
            return
        for target in targets:
            if isinstance(target, ast.Name) and target.id.startswith("test"):
                name = ".".join([*self.scope, target.id])
                self.bound[name] = (line, ast.unparse(value) if value is not None else "", not _is_literal(value))

    def visit_Assign(self, node: ast.Assign) -> None:
        self._bind(node.targets, node.value, node.lineno)
        self.generic_visit(node)

    def visit_AnnAssign(self, node: ast.AnnAssign) -> None:
        self._bind([node.target], node.value, node.lineno)
        self.generic_visit(node)

    def _guarded(self, node: ast.AST) -> None:
        self.guard += 1
        self.generic_visit(node)
        self.guard -= 1

    visit_If = visit_Try = visit_IfExp = _guarded  # type: ignore[assignment]

    def _record(self, text: str) -> None:
        if self.current is None:
            return
        self.current.assertions.append(text)
        if self.guard:
            self.current.guarded.add(text)

    def visit_Assert(self, node: ast.Assert) -> None:
        self._record(ast.unparse(node))
        self.generic_visit(node)

    def visit_Call(self, node: ast.Call) -> None:
        func = ast.unparse(node.func)
        if ASSERT_CALL.search(func):
            self._record(ast.unparse(node))
        elif self.current is not None and re.search(r"(?:^|\.)(?:skip|skipTest|importorskip|xfail)$", func):
            self.current.marks.add(f"a call of `{func}`")
        self.generic_visit(node)

    def visit_Raise(self, node: ast.Raise) -> None:
        text = ast.unparse(node.exc) if node.exc is not None else ""
        if self.current is not None and re.match(r"(?:\w+\.)*SkipTest\b", text):
            self.current.marks.add(f"`raise {text.split('(')[0]}`")
        self.generic_visit(node)


def read(text: str) -> dict[str, Unit]:
    try:
        tree = ast.parse(text)
    except SyntaxError as why:
        raise ReadError(f"Python syntax error at line {why.lineno}") from why
    reader = _Reader()
    reader.visit(tree)
    for name, (line, value, collected) in reader.bound.items():
        if name in reader.units:
            reader.units[name].marks.add(f"`{name} = {value[:40]}` (the name is rebound after its definition)")
        elif collected:  # `test_x = other.test_x`, `partial(f)`, `make(1)`: collected under that name; a plain literal is not
            reader.units[name] = Unit(name, line, fingerprint=hashlib.sha256(value.encode()).hexdigest())
    return reader.units


def applies(path: str) -> bool:
    return is_test_path(path)


register_units(["py"], read, applies)
