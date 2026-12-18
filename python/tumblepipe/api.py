from contextlib import contextmanager
from pathlib import Path
from tempfile import TemporaryDirectory
from typing import Iterator
import os
import threading

from tumblepipe.config.layout import require_current_layout
from tumblepipe.config.store import shared_store
from tumblepipe.storage import Storage
from tumblepipe.util.uri import Uri

def path_str(path: Path):
    return str(path).replace('\\', '/')

class Client:
    """One project's pipeline: its paths, storage table and config database.

    Everything comes from the arguments, never from ``TH_*``: the asset
    browser builds a Client per project it lists, and those must not read
    whichever project happens to be active.
    """

    def __init__(self, project_path, pipeline_path, config_path):

        # Set project path
        self.PROJECT_PATH = project_path
        assert self.PROJECT_PATH.exists(), (
            'Invalid project path: '
            f'"{self.PROJECT_PATH}"'
        )

        # Set pipeline path
        self.PIPELINE_PATH = pipeline_path
        assert self.PIPELINE_PATH.exists(), (
            'Invalid pipeline path: '
            f'"{self.PIPELINE_PATH}"'
        )

        # Set config path
        self.CONFIG_PATH = config_path
        assert self.CONFIG_PATH.exists(), (
            'Invalid config path: '
            f'"{self.CONFIG_PATH}"'
        )

        require_current_layout(self.CONFIG_PATH)
        self.storage = Storage(self.PROJECT_PATH, self.PIPELINE_PATH, self.CONFIG_PATH)
        # Shared with every other Client of this config folder (the
        # browser's per-project Clients and the active project's): see
        # config.store.shared_store.
        self.config = shared_store(self.CONFIG_PATH)

def _env(key):
    assert key in os.environ, f'{key} environment variable not set'
    return Path(os.environ[key])

def is_dev():
    return os.environ.get('TH_DEV', '0') == '1'

def get_project_name():
    project_path = _env('TH_PROJECT_PATH')
    return project_path.name

def get_user_name():
    # Deliberately no OS-username fallback — the OS account name must not
    # leak into sidecars/farm metadata. Unset or empty (the manifest wires
    # TH_USER to a launcher variable that expands to "" outside a Desktop
    # launch) resolves to "".
    return os.environ.get('TH_USER') or ''

def get_project_path():
    return _env('TH_PROJECT_PATH')

def get_pipeline_path():
    return _env('TH_PIPELINE_PATH')

def _config_env() -> Path:
    """``TH_CONFIG_PATH``, else ``<TH_PROJECT_PATH>/_config`` (docs/configuration.md)."""
    value = os.environ.get('TH_CONFIG_PATH', '').strip()
    return Path(value) if value else _env('TH_PROJECT_PATH') / '_config'

def get_config_path():
    return _config_env()

# Module-level singleton instance with thread safety.
#
# A plain, non-reentrant lock is correct: constructing the Client reads the
# project's storage table and opens its config store, neither of which calls
# default_client(), so the first caller never reenters while holding the
# lock.
_default_client_instance = None
_default_client_lock = threading.Lock()

def default_client():
    """Return the global shared API client instance.

    Implements thread-safe lazy singleton pattern using double-checked locking.
    First call creates instance, subsequent calls return the same instance.
    This ensures all modules share the same cached data.

    To reset the client (e.g., when switching projects), call reset_default_client().
    """
    global _default_client_instance
    if _default_client_instance is None:
        with _default_client_lock:
            # Double-check after acquiring lock
            if _default_client_instance is None:
                project_path = _env('TH_PROJECT_PATH')
                pipeline_path = _env('TH_PIPELINE_PATH')
                config_path = _config_env()
                _default_client_instance = Client(project_path, pipeline_path, config_path)
    return _default_client_instance

class _LazyClient:
    """Attribute-forwarding proxy to the global client (``default_client()``).

    Modules across the package bind this once with::

        from tumblepipe.api import api

    and reference ``api.config`` / ``api.storage`` /
    ``api.PROJECT_PATH`` etc. in their functions exactly as before. Each access
    is forwarded to the *current* ``default_client()``.

    The point is that *importing* such a module must construct nothing. Binding
    ``api = default_client()`` at module load forced ``TH_*`` to be set just to
    import the package, drove the import-time recursion that the default_client
    lock had to be reentrant for, and pinned the module to the first client so
    ``reset_default_client()`` (project switch) left it stale. The proxy is
    inert at import and resolves the cached singleton at the moment of use, so
    it always reflects the live client.

    A bare module-global proxy (not a PEP 562 module ``__getattr__``) is
    required because in-function references compile to a ``LOAD_GLOBAL`` on
    ``api``, which never consults a module ``__getattr__`` — it needs a real
    attribute to find.
    """
    __slots__ = ()

    def __getattr__(self, name):
        return getattr(default_client(), name)


# Inert lazy handle to the global client; safe to import without TH_* set.
api = _LazyClient()

@contextmanager
def project_temp_dir() -> Iterator[Path]:
    """A fresh folder under the project's ``temp:/``, removed on exit."""
    root = api.storage.resolve(Uri.parse('temp:/'))
    root.mkdir(parents=True, exist_ok=True)
    with TemporaryDirectory(dir=path_str(root)) as path:
        yield Path(path)

def reset_default_client():
    """Reset the global client instance.

    Call this when environment variables change (e.g., switching projects)
    to force creation of a new Client instance on the next default_client() call.
    """
    global _default_client_instance
    with _default_client_lock:
        _default_client_instance = None

def refresh_global_cache(purpose: str | None = None):
    """Drop the global client's in-memory config cache.

    Args:
        purpose: Specific cache purpose to drop (e.g. 'entity', 'schemas').
                 If None, drops every purpose.

    Reads are coherent — the store reloads any ``db/*.json`` whose stamp
    changed on the next access — so this is no longer required for
    correctness. It is kept as an explicit "discard what you have"; the
    underlying ``refresh_cache`` enumerates the actual cached purposes
    rather than a hardcoded guessed list, so there is nothing to swallow.
    """
    default_client().config.refresh_cache(purpose)