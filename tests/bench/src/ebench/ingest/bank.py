"""The bank of `ingest.toml`, read once: what each source's words mean in the bench layout."""

import tomllib
from pathlib import Path
from typing import Final

BANK_FILE: Final = Path(__file__).resolve().parents[3] / "ingest.toml"
BANK: Final = tomllib.loads(BANK_FILE.read_text())
