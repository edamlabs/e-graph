"""A door that answers canned JSON by path: what the clients are tested against."""

import json
import threading
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer


class FakeDoor:
    """A door that answers canned JSON by path, and remembers each request it was asked (`asked`: targets, `verbs`).

    `answers[path]` is the one answer; `sequences[path]` answers in order and repeats its last, for a job that moves.
    """

    def __init__(self) -> None:
        self.answers: dict[str, tuple[int, object]] = {}
        self.sequences: dict[str, list[tuple[int, object]]] = {}
        self.asked: list[str] = []
        self.verbs: list[str] = []
        self.server = ThreadingHTTPServer(("127.0.0.1", 0), self._handler())
        self.thread = threading.Thread(target=self.server.serve_forever, daemon=True)

    def _answer(self, path: str) -> tuple[int, object]:
        queue = self.sequences.get(path)
        return (
            (queue.pop(0) if len(queue) > 1 else queue[0])
            if queue
            else self.answers.get(path, (404, {"code": "not-found", "message": path}))
        )

    def _handler(self) -> type[BaseHTTPRequestHandler]:
        door = self

        class Handler(BaseHTTPRequestHandler):
            def _serve(self) -> None:
                door.asked.append(self.path)
                door.verbs.append(self.command)
                status, body = door._answer(self.path.split("?")[0])
                payload = json.dumps(body).encode()
                self.send_response(status)
                self.send_header("content-type", "application/json")
                self.send_header("content-length", str(len(payload)))
                self.end_headers()
                self.wfile.write(payload)

            do_GET = do_POST = do_DELETE = _serve

            def log_message(self, format: str, *args: object) -> None:
                return None

        return Handler

    @property
    def url(self) -> str:
        host, port = self.server.server_address[:2]
        return f"http://{host!s}:{port}"

    def close(self) -> None:
        self.server.shutdown()
        self.server.server_close()
        self.thread.join()
