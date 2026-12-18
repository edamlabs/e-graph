"""An async client of `egraph serve`: the projection, a slice's structure, its layers and text, and the work the door
runs on demand (annotators and content, inline or as jobs).

Stdlib only: `urllib` runs in a worker thread, because a local door answers in milliseconds and a client library
would be the SDK's one heavy dependency for a handful of requests.
"""

import asyncio
import urllib.error
import urllib.parse
import urllib.request
from collections.abc import Awaitable, Callable, Sequence
from typing import Final, Literal, overload

import msgspec
from beartype import beartype

from egraph_sdk.errors import DoorError
from egraph_sdk.models.door import Content, Cut, Depth, Gone, Load, Slice, Span, Submitted
from egraph_sdk.models.graph import Json
from egraph_sdk.models.job import Document, JobStatus

TOO_LARGE: Final = "too-large"
POLL_CEILING: Final = 2.0


class Refusal(msgspec.Struct, frozen=True):
    """How the door says no: a code and a message."""

    code: str
    message: str


class ContentReply(msgspec.Struct, frozen=True):
    """`/content` as it travels: each node's entry is a span or a reason, told apart by its keys."""

    node: str
    content: dict[str, dict[str, object]]

    def read(self) -> Content:
        """The typed content: a `Gone` where the entry says why, a `Span` where it carries the text."""
        return Content(
            node=self.node,
            content={
                id_: msgspec.convert(entry, Gone if "state" in entry else Span) for id_, entry in self.content.items()
            },
        )


@beartype
class Job[T]:
    """An async ask the door keeps as a job: follow it, read what it left, or stop it."""

    def __init__(self, id: str, *, door: "DoorClient", read: Callable[[str], Awaitable[T]]) -> None:
        self.id = id
        self._door = door
        self._read = read

    async def status(self) -> JobStatus:
        """Where the job is."""
        return await self._door.status(self.id)

    async def wait(self, timeout: float | int | None = None, poll: float | int = 0.05) -> JobStatus:
        """Poll until the job ended, first after `poll` seconds and then backing off to a ceiling; `TimeoutError`
        after `timeout` seconds."""
        async with asyncio.timeout(timeout):
            status, pause = await self.status(), poll
            while not status.state.ended:
                await asyncio.sleep(pause)
                status, pause = await self.status(), min(pause * 2, POLL_CEILING)
            return status

    async def result(self) -> T:
        """What the job left: a refusal `not-ready` while it has not ended (or ended with nothing)."""
        return await self._read(self.id)

    async def cancel(self) -> JobStatus:
        """Stop the job; the status it ends with."""
        return await self._door.cancel(self.id)


@beartype
class DoorClient:
    """Reads, and asks work of, one `egraph serve` door."""

    def __init__(self, url: str, *, timeout: float | int = 30.0) -> None:
        self._url = url.rstrip("/")
        self._timeout = timeout

    def _common_fetch(self, verb: str, target: str) -> bytes:
        """The body of a request, on the calling thread; a refusal or a dead door is a `DoorError`."""
        request = urllib.request.Request(f"{self._url}{target}", method=verb, data=b"" if verb == "POST" else None)
        try:
            with urllib.request.urlopen(request, timeout=self._timeout) as answer:
                return answer.read()
        except urllib.error.HTTPError as error:
            try:
                refusal = msgspec.json.decode(error.read(), type=Refusal)
            except msgspec.DecodeError:
                refusal = Refusal(code="http", message=str(error))
            raise DoorError(refusal.code, refusal.message, status=error.code) from error
        except (urllib.error.URLError, TimeoutError, ConnectionError) as error:
            raise DoorError("unreachable", f"{self._url}: {error}") from error

    async def _common_get(self, path: str, *, verb: str = "GET", **query: str) -> bytes:
        target = f"{path}?{urllib.parse.urlencode(query, safe=',')}" if query else path
        return await asyncio.to_thread(self._common_fetch, verb, target)

    async def _annotate_ask(self, node: str, ns: str, depth: Depth, *, asynchronous: bool) -> bytes:
        query = {"node": node, "depth": depth.value, "ns": ns, **({"async": "true"} if asynchronous else {})}
        return await self._common_get("/annotate", verb="POST", **query)

    async def _annotate_job(self, node: str, ns: str, depth: Depth) -> Job[Document]:
        submitted = msgspec.json.decode(await self._annotate_ask(node, ns, depth, asynchronous=True), type=Submitted)
        return self.job(submitted.job)

    async def _annotate_run(self, node: str, ns: str, depth: Depth) -> Document:
        try:
            return msgspec.json.decode(await self._annotate_ask(node, ns, depth, asynchronous=False), type=Document)
        except DoorError as refusal:
            ### Past the door's inline limit the load is a job the caller waits for: the same document, later.
            match refusal.code:
                case "too-large":
                    job = await self._annotate_job(node, ns, depth)
                    await job.wait()
                    return await job.result()
                case _:
                    raise

    ############################################################

    ##### PUBLIC #####

    async def projection(self) -> Json:
        """The projection, as the JSON `egraph project` writes."""
        return msgspec.json.decode(await self._common_get("/projection"))

    async def load(self, node: str, *, depth: Depth = Depth.NODE) -> Load:
        """What `node` (or its subtree) weighs: the size of the work, known before it runs."""
        return msgspec.json.decode(await self._common_get("/load", node=node, depth=depth.value), type=Load)

    async def cut(self, node: str, *, depth: Depth = Depth.NODE) -> Cut:
        """The nodes of the slice and the edges between them."""
        return msgspec.json.decode(await self._common_get("/slice", node=node, depth=depth.value), type=Cut)

    async def annotations(self, node: str, *, depth: Depth = Depth.NODE, ns: Sequence[str] = ()) -> Slice:
        """The layers of `node` (or of its subtree) and its roll-up, for the namespaces `ns` (every one when empty)."""
        query = {"node": node, "depth": depth.value, **({"ns": ",".join(ns)} if ns else {})}
        return msgspec.json.decode(await self._common_get("/annotations", **query), type=Slice)

    @overload
    async def annotate(self, node: str, ns: str, *, depth: Depth = ..., wait: Literal[False]) -> Job[Document]: ...
    @overload
    async def annotate(self, node: str, ns: str, *, depth: Depth = ..., wait: bool | float | int = ...) -> Document: ...
    async def annotate(
        self, node: str, ns: str, *, depth: Depth = Depth.NODE, wait: bool | float | int = True
    ) -> Document | Job[Document]:
        """Run the annotator `ns` over `node` (or its subtree).

        `wait=False` is a job at once (`async=true`): follow it with the handle. Otherwise the document comes back:
        inline when the load is within the door's limit, else through a job awaited here — at most `wait` seconds
        when it is a number (`TimeoutError`), without limit when it is `True`.
        """
        match wait:
            case False:
                return await self._annotate_job(node, ns, depth)
            case True:
                return await self._annotate_run(node, ns, depth)
            case _:
                async with asyncio.timeout(wait):
                    return await self._annotate_run(node, ns, depth)

    @overload
    async def content(self, node: str, *, depth: Depth = ..., async_: Literal[True]) -> Job[Content]: ...
    @overload
    async def content(self, node: str, *, depth: Depth = ..., async_: bool = ...) -> Content: ...
    async def content(self, node: str, *, depth: Depth = Depth.NODE, async_: bool = False) -> Content | Job[Content]:
        """The source text of `node` (or of its subtree): a span, or why it is not there; a job with `async_`."""
        match async_:
            case True:
                body = await self._common_get("/content", node=node, depth=depth.value, **{"async": "true"})
                return Job(msgspec.json.decode(body, type=Submitted).job, door=self, read=self.contents)
            case False:
                body = await self._common_get("/content", node=node, depth=depth.value)
                return msgspec.json.decode(body, type=ContentReply).read()

    def job(self, id: str) -> Job[Document]:
        """The handle of an annotator job the door already keeps."""
        return Job(id, door=self, read=self.document)

    async def status(self, id: str) -> JobStatus:
        """Where a job is."""
        return msgspec.json.decode(await self._common_get(f"/jobs/{id}"), type=JobStatus)

    async def document(self, id: str) -> Document:
        """The `annotation/0.1` document of an annotator job that ended."""
        return msgspec.json.decode(await self._common_get(f"/jobs/{id}/result"), type=Document)

    async def contents(self, id: str) -> Content:
        """What a content job read."""
        return msgspec.json.decode(await self._common_get(f"/jobs/{id}/result"), type=ContentReply).read()

    async def cancel(self, id: str) -> JobStatus:
        """Stop a job; the status it ends with."""
        return msgspec.json.decode(await self._common_get(f"/jobs/{id}", verb="DELETE"), type=JobStatus)
