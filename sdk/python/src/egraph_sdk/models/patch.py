"""What an annotator answers: the values it puts, and the wire messages around them."""

import msgspec

from egraph_sdk.models.graph import Json


class Put(msgspec.Struct, frozen=True):
    """One value put under the annotator's own namespace: at a node id, `graph`, or `source:<uri>`."""

    target: str
    key: str
    value: Json


class Patches(msgspec.Struct, frozen=True):
    """The answer to a `run` message."""

    patches: list[Put]


class Failed(msgspec.Struct, frozen=True):
    """The answer to a message that could not be served."""

    error: str
