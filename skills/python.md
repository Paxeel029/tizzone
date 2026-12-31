# python
when: python, .py, script, pytest, pandas

- Read the existing files and tests before writing. Use only the standard library unless the project already has more: there is no network to install anything.
- Turn every sentence of the request into a test case: limits, empty, wrong values, order, repetition. Write `test_<name>.py` and run it with `python3 -m pytest -q`.
- Money with `Decimal`, never `float`. Dates with `datetime`, not strings. Files with `encoding="utf-8"`; CSV with the `csv` module and `newline=""`.
- Never mutable values as defaults (`def f(x=[])`) or as shared class attributes (`lots = {}`).
- Do not change a list while walking it. Validate BEFORE changing: if you then raise an error, the state must be intact.
- Raise exactly the exception that was asked for. Never a silent `except:`.
- Command line: `argparse`, errors on stderr with a non-zero exit code.
