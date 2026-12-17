"""An async client of `egraph serve`: the projection, the layers a view left out, and the text of a node.

Stdlib only: `urllib` runs in a worker thread, because a local door answers in milliseconds and a client library
would be the SDK's one heavy dependency for four GETs.
"""

import asyncio
import urllib.error
import urllib.parse
import urllib.request
from collections.abc import Sequence

import msgspec
from beartype import beartype

from egraph_sdk.errors import DoorError
from egraph_sdk.models.door import Content, Depth, Gone, Slice, Span
from egraph_sdk.models.graph import Json


class Refusal(msgspec.Struct, frozen=True):
    """How the door says no: a code and a message."""

    code: str
    message: str


class ContentReply(msgspec.Struct, frozen=True):
    """`/content` as it travels: each node's entry is a span or a reason, told apart by its keys."""

    node: str
    content: dict[str, dict[str, object]]


@beartype
class DoorClient:
    """Reads one `egraph serve` door."""

    def __init__(self, url: str, *, timeout: float | int = 30.0) -> None:
        self._url = url.rstrip("/")
        self._timeout = timeout

    def _common_fetch(self, target: str) -> bytes:
        """The body of a GET, on the calling thread; a refusal or a dead door is a `DoorError`."""
        try:
            with urllib.request.urlopen(f"{self._url}{target}", timeout=self._timeout) as answer:
                return answer.read()
        except urllib.error.HTTPError as error:
            try:
                refusal = msgspec.json.decode(error.read(), type=Refusal)
            except msgspec.DecodeError:
                refusal = Refusal(code="http", message=str(error))
            raise DoorError(refusal.code, refusal.message, status=error.code) from error
        except (urllib.error.URLError, TimeoutError, ConnectionError) as error:
            raise DoorError("unreachable", f"{self._url}: {error}") from error

    async def _common_get(self, path: str, **query: str) -> bytes:
        target = f"{path}?{urllib.parse.urlencode(query, safe=',')}" if query else path
        return await asyncio.to_thread(self._common_fetch, target)

    ############################################################

    ##### PUBLIC #####

    async def projection(self) -> Json:
        """The projection, as the JSON `egraph project` writes."""
        return msgspec.json.decode(await self._common_get("/projection"))

    async def annotations(self, node: str, *, depth: Depth = Depth.NODE, ns: Sequence[str] = ()) -> Slice:
        """The layers of `node` (or of its subtree) and its roll-up, for the namespaces `ns` (every one when empty)."""
        query = {"node": node, "depth": depth.value, **({"ns": ",".join(ns)} if ns else {})}
        return msgspec.json.decode(await self._common_get("/annotations", **query), type=Slice)

    async def content(self, node: str, *, depth: Depth = Depth.NODE) -> Content:
        """The source text of `node` (or of its subtree): a span, or why it is not there."""
        reply = msgspec.json.decode(await self._common_get("/content", node=node, depth=depth.value), type=ContentReply)
        return Content(
            node=reply.node,
            content={
                id_: msgspec.convert(entry, Gone if "state" in entry else Span) for id_, entry in reply.content.items()
            },
        )
