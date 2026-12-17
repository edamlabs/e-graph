"""The SDK's failures: one root, a typed branch per action."""


class SdkError(Exception):
    """Root of everything the SDK raises on its own."""


class DefinitionError(SdkError, TypeError):
    """A class that breaks the annotator contract, refused when the class is created, never at its first call."""


class ValuesError(SdkError, ValueError):
    """Values that do not hold what their fields declare."""


class RunError(SdkError):
    """An annotator call that cannot be answered: a wrong scope, an input that is not one, a value of the wrong type."""


class JobsError(SdkError):
    """The job API refused or failed; carries what `egraph` said."""

    def __init__(self, message: str, *, status: int | None = None) -> None:
        super().__init__(message)
        self.status = status


class DoorError(SdkError):
    """The serve door refused (its `code` and HTTP status) or could not be reached (`unreachable`)."""

    def __init__(self, code: str, message: str, *, status: int | None = None) -> None:
        super().__init__(f"{code}: {message}")
        self.code = code
        self.status = status
