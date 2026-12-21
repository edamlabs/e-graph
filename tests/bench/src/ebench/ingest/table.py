"""Delimited text, plain or gzipped, streamed row by row."""

import csv
import gzip
from collections.abc import Generator, Iterator
from contextlib import closing
from itertools import islice
from pathlib import Path


class Table:
    """The rows of one delimited file; a quote is an ordinary character, as in every source here."""

    @staticmethod
    def rows(path: Path, delimiter: str) -> Generator[list[str], None, None]:
        """Every row, header included."""
        opener = gzip.open if path.suffix == ".gz" else open
        with opener(path, "rt", encoding="utf-8", newline="") as stream:
            yield from csv.reader(stream, delimiter=delimiter, quoting=csv.QUOTE_NONE)

    @staticmethod
    def header(path: Path, delimiter: str) -> list[str]:
        """The first row."""
        with closing(Table.rows(path, delimiter)) as rows:
            return next(rows)

    @staticmethod
    def body(path: Path, delimiter: str) -> Iterator[list[str]]:
        """Every row after the header."""
        return islice(Table.rows(path, delimiter), 1, None)
