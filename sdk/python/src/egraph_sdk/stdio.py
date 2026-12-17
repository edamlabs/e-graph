"""The stdio binding: JSON lines in, JSON lines out, the batch of a message run concurrently and bounded.

`{"op":"manifest"}` answers the manifest; `{"op":"run","scope":…,"inputs":[…]}` answers `{"patches":[…]}` or
`{"error":…}`. A failure never ends the loop: it is the answer to the message that met it.
"""

import asyncio
import os
import sys
from io import BufferedIOBase
from types import GenericAlias
from typing import BinaryIO

import msgspec
from beartype import beartype

from egraph_sdk.annotator import INPUTS, Annotator
from egraph_sdk.errors import RunError
from egraph_sdk.models.manifest import Scope
from egraph_sdk.models.patch import Failed, Patches, Put


class ManifestOp(msgspec.Struct, tag_field="op", tag="manifest"):
    """Ask what the annotator declares."""


class RunOp(msgspec.Struct, tag_field="op", tag="run"):
    """Run a batch; the inputs stay raw until the annotator's scope says what they are."""

    scope: Scope
    inputs: msgspec.Raw


type Op = ManifestOp | RunOp


class StdioLines:
    """The lines of a binary stream as an async iterator: the blocking read happens off the loop."""

    def __init__(self, source: BinaryIO | BufferedIOBase) -> None:
        self._source = source

    def __aiter__(self) -> "StdioLines":
        return self

    async def __anext__(self) -> bytes:
        if line := await asyncio.to_thread(self._source.readline):
            return line
        raise StopAsyncIteration


@beartype
class StdioServer:
    """Serves one annotator over the stdio protocol."""

    def __init__(self, annotator: Annotator) -> None:
        self._annotator = annotator

    async def _answer_run(self, op: RunOp) -> Patches:
        annotator = self._annotator
        if op.scope is not annotator.scope:
            raise RunError(f"scope mismatch: a {op.scope} message reached a {annotator.scope} annotator")
        try:
            inputs = msgspec.json.decode(op.inputs, type=GenericAlias(list, (INPUTS[annotator.scope],)))  # ty: ignore[invalid-type-form]
        except msgspec.DecodeError as error:
            raise RunError(f"inputs are not {annotator.scope} inputs: {error}") from error
        gate = asyncio.Semaphore(annotator.concurrency)

        async def guarded(input: object) -> list[Put]:
            async with gate:
                return await annotator.patch(input)

        ### Every call finishes; the first failure by input is the answer, so a run never depends on timing.
        outcomes = await asyncio.gather(*(guarded(i) for i in inputs), return_exceptions=True)
        failure = next((o for o in outcomes if isinstance(o, BaseException)), None)
        if failure is not None:
            raise failure
        return Patches([put for patch in outcomes if not isinstance(patch, BaseException) for put in patch])

    ############################################################

    ##### PUBLIC #####

    async def answer(self, line: bytes) -> bytes:
        """The reply to one message line, as one JSON document."""
        try:
            try:
                op = msgspec.json.decode(line, type=Op)
            except msgspec.DecodeError as error:
                raise RunError(f"unreadable message: {error}") from error
            match op:
                case ManifestOp():
                    return msgspec.json.encode(self._annotator.manifest)
                case RunOp():
                    return msgspec.json.encode(await self._answer_run(op))
        except Exception as error:  # noqa: BLE001
            ### The boundary: whatever the annotator raised becomes the answer; the process must outlive the message.
            return msgspec.json.encode(Failed(f"{type(error).__name__}: {error}"))

    async def run(self, source: BinaryIO | BufferedIOBase, sink: BinaryIO | BufferedIOBase) -> None:
        """Answer each line of `source` on `sink` until `source` closes."""
        async for line in StdioLines(source):
            sink.write(await self.answer(line) + b"\n")
            sink.flush()


def serve(annotator: Annotator) -> None:
    """Run an annotator as an e-graph stdio process: the whole of `if __name__ == "__main__"`.

    The protocol owns the real stdout; what the annotator prints lands on stderr, never in the protocol.
    """
    protocol = os.fdopen(os.dup(sys.stdout.fileno()), "wb")
    os.dup2(sys.stderr.fileno(), sys.stdout.fileno())
    asyncio.run(StdioServer(annotator).run(sys.stdin.buffer, protocol))
