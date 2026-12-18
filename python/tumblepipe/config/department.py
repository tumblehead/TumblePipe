import copy
import logging
from dataclasses import dataclass

from tumblepipe.api import api
from tumblepipe.config.store import JsonConfigStore
from tumblepipe.config.department_off import (  # noqa: F401  (re-exported)
    DISABLED_DEPARTMENTS,
    applied_departments,
    read_disabled_departments,
    toggled_disabled_departments,
)
from tumblepipe.naming import WINDOWS_RESERVED
from tumblepipe.util.uri import Uri

logger = logging.getLogger(__name__)

DEPARTMENTS_URI = Uri.parse('departments:/')

# Names the pipeline already uses for pseudo-departments that are never
# registered in the pool: 'root' is the scene-build root layer (and the Rust
# resolver's ROOT_DEPARTMENT), 'staged' the build task's synthetic department,
# 'none' import_shot's "exclude nothing" sentinel. A pool entry under one of
# these names would collide with that plumbing, so creation rejects them.
RESERVED_NAMES = frozenset({'root', 'staged', 'none'})


@dataclass(frozen=True)
class Department:
    name: str
    independent: bool
    publishable: bool
    renderable: bool
    generated: bool = False  # True for Python-generated departments (not Houdini-exportable)
    enabled: bool = True  # False means retired/hidden from normal use
    short: str | None = None  # Optional abbreviated label (e.g. "mdl" for "model"); UIs may show this when there isn't room for the full name

def validate_name(name: str):
    """Raise ValueError unless ``name`` is usable as a department name.

    A department name is a path segment (it is joined onto workspace, export
    and staged URIs), so it must survive that unchanged.
    """
    if not name or name.strip() != name:
        raise ValueError('Department name must be non-empty and unpadded')
    if '/' in name or '\\' in name:
        raise ValueError('Department name may not contain a path separator')
    if name in RESERVED_NAMES:
        raise ValueError(
            f"'{name}' is reserved for a pipeline pseudo-department "
            f"({', '.join(sorted(RESERVED_NAMES))})"
        )
    if name.lower() in WINDOWS_RESERVED:
        # A department is a folder in every workspace and export path.
        raise ValueError(
            f"'{name}' is a device name Windows reserves "
            "(CON, PRN, AUX, NUL, COM0-9, LPT0-9)"
        )


def list_department_names_in(store: JsonConfigStore, context: str, include_disabled: bool = True) -> list[str]:
    """Department names for a context, in pool order.

    Pool order is the pipeline order — it decides USD sublayer strength and
    every "downstream" computation — so callers that need to place, index or
    reorder departments read it from here rather than sorting names.
    """
    return [
        d.name for d in
        list_departments_in(store, context, include_disabled=include_disabled)
    ]


def department_names_up_to(
    department_names: list[str],
    department_name: str,
    ) -> list[str]:
    """The pool-order prefix ending at (and including) ``department_name``.

    The inclusive counterpart of the ``names[index + 1:]`` "downstream"
    slice: this is "everything this department composes on top of, plus
    itself". Used by the publish task graph and by the render stage, which
    must agree on what "render up to lighting" means.

    Raises ValueError when the department is not in the list. Callers pass
    a list that is already filtered (renderable-only, or an entity's own
    assignment), so a miss means the caller and the pool disagree — and
    silently composing the whole pool instead is exactly the
    renders-too-much bug this slice exists to prevent.
    """
    if department_name not in department_names:
        raise ValueError(
            f"Department '{department_name}' is not in "
            f"[{', '.join(department_names)}]"
        )
    return department_names[:department_names.index(department_name) + 1]


def add_department_in(
    store: JsonConfigStore,
    context: str,
    name: str,
    independent: bool = False,
    publishable: bool = True,
    renderable: bool = False,
    generated: bool = False,
    enabled: bool = True,
    short: str | None = None,
    index: int | None = None,
    ):
    """Add a department to the pool.

    ``index`` places it at that position in the pool order; the default
    (None) appends. Position is load-bearing — see ``reorder_departments``.
    """
    validate_name(name)
    department_uri = DEPARTMENTS_URI / context / name
    properties = store.get_properties(department_uri)
    if properties is not None: raise ValueError('Department already exists')
    store.set_own_properties(department_uri, dict(
        independent = independent,
        publishable = publishable,
        renderable = renderable,
        generated = generated,
        enabled = enabled,
        short = short,
    ))
    if index is None: return
    names = list_department_names_in(store, context)
    names.remove(name)
    names.insert(max(0, min(index, len(names))), name)
    reorder_departments_in(store, context, names)


def reorder_departments_in(store: JsonConfigStore, context: str, names: list[str]):
    """Set the pool order for a context.

    This is not cosmetic. Pool order is the pipeline order:

    * the staged build sublayers departments in ``reversed()`` pool order, so
      **later in the pool = stronger USD layer**;
    * "downstream" is ``names[index + 1:]`` — it drives the Downstream Exports
      menu, import_shot's layer/asset exclusion, and the publish task graph;
    * AOV precedence ranks by pool index.

    So reordering an established pool restages composition for every existing
    entity. ``names`` must be a permutation of the context's departments,
    disabled ones included.
    """
    store.reorder_children(DEPARTMENTS_URI / context, list(names))

def remove_department_in(store: JsonConfigStore, context: str, name: str):
    department_uri = DEPARTMENTS_URI / context / name
    store.remove_entity(department_uri)


#: The entity and Multi properties that list department names: an entity's
#: assignment and the ones it turns off, a Multi's coverage.
_ENTITY_LISTS = ('departments', DISABLED_DEPARTMENTS)
_GROUP_LISTS = ('departments',)


def _rename_in_lists(node: dict, keys: tuple[str, ...], old: str, new: str) -> int:
    """Replace ``old`` with ``new`` in the ``keys`` lists of ``node``'s own
    properties and every descendant's; how many lists changed."""
    changed = 0
    properties = node.get('properties') or {}
    for key in keys:
        value = properties.get(key)
        if isinstance(value, list) and old in value:
            properties[key] = [new if name == old else name for name in value]
            changed += 1
    for child in (node.get('children') or {}).values():
        changed += _rename_in_lists(child, keys, old, new)
    return changed


def _context_node(data: dict | None, context: str) -> dict | None:
    if data is None:
        return None
    return (data.get('children') or {}).get(context)


def rename_department_in(store: JsonConfigStore, context: str, old: str, new: str):
    """Rename department ``old`` of ``context``'s pool to ``new``, in its place.

    Every list in the context that names it follows: an entity's
    assignment (``departments``), the departments it turns off, and a
    Multi's coverage. Only the config: workfiles and exports sit in folders
    named after the department, and scenes name it inside, so renaming one
    that has files is the caller's to refuse
    (``pipe.entity_files.rename_department`` does).

    Refused with ValueError: a name ``validate_name`` refuses, an ``old``
    the pool lacks, a ``new`` it has, or one differing only by case from a
    department (a department is a folder, and on Windows ``FX`` and ``fx``
    are one). All or nothing: when a later write fails, the earlier ones
    are put back before the error propagates.
    """
    validate_name(new)
    names = list_department_names_in(store, context)
    if old not in names:
        raise ValueError(f"Department '{old}' does not exist in {context}")
    if new in names:
        raise ValueError(f"Department '{new}' already exists in {context}")
    twin = next((n for n in names if n.casefold() == new.casefold()), None)
    if twin is not None:
        raise ValueError(f"'{new}' differs only by case from '{twin}'")
    old_uri = DEPARTMENTS_URI / context / old
    new_uri = DEPARTMENTS_URI / context / new  # a bad URI segment raises here

    before = {purpose: store.snapshot(purpose) for purpose in ('entity', 'groups')}
    after = {}
    for purpose, keys in (('entity', _ENTITY_LISTS), ('groups', _GROUP_LISTS)):
        data = copy.deepcopy(before[purpose])
        node = _context_node(data, context)
        if node is not None and _rename_in_lists(node, keys, old, new):
            after[purpose] = data

    store.rename_entity(old_uri, new)
    written = []
    try:
        for purpose, data in after.items():
            store.write_root(purpose, data)
            written.append(purpose)
    except BaseException:
        for purpose in reversed(written):
            try:
                store.write_root(purpose, before[purpose])
            except Exception:
                logger.exception('Putting %s back after a failed rename failed', purpose)
        try:
            store.rename_entity(new_uri, old)
        except Exception:
            logger.exception('Renaming department %s back to %s failed', new_uri, old)
        raise

# The flags a department carries besides its name, in the order the pool
# editor's form shows them; :func:`set_flag_in` writes one.
FLAGS = ("independent", "publishable", "renderable", "generated", "enabled", "short")


def flag_changes(live, wanted) -> dict:
    """The flags *wanted* changes on *live* (any objects with :data:`FLAGS`).

    The pool editor's Apply writes only these (#35): writing every flag of
    every department pinned each schema default onto every department node
    (``generated: false``, ``enabled: true``, ``short: null``), which made
    the pool's diffs noisy though the data was right. An empty short and no
    short are the same.
    """
    changes = {}
    for flag in FLAGS:
        value = getattr(wanted, flag)
        current = getattr(live, flag)
        if flag == "short":
            value, current = value or None, current or None
        if value != current:
            changes[flag] = value
    return changes


def set_flag_in(store: JsonConfigStore, context: str, name: str, flag: str, value):
    """Pin one of :data:`FLAGS` on a department; nothing for a department
    not in the pool."""
    if flag not in FLAGS:
        raise ValueError(f'Not a department flag: {flag!r}')
    department_uri = DEPARTMENTS_URI / context / name
    # Pin only this flag: reading the resolved dict and writing it back
    # would pin every schema default onto the department node.
    if store.get_properties(department_uri) is None: return
    own = store.get_own_properties(department_uri) or {}
    own[flag] = value
    store.set_own_properties(department_uri, own)


def is_renderable_in(store: JsonConfigStore, context: str, name: str) -> bool:
    """Check if a department is renderable."""
    department_uri = DEPARTMENTS_URI / context / name
    properties = store.get_properties(department_uri)
    if properties is None:
        raise KeyError(f'Department not found: {department_uri}')
    return properties['renderable']


def is_enabled_in(store: JsonConfigStore, context: str, name: str) -> bool:
    """Check if a department is enabled."""
    department_uri = DEPARTMENTS_URI / context / name
    properties = store.get_properties(department_uri)
    if properties is None:
        raise KeyError(f'Department not found: {department_uri}')
    return properties.get('enabled', True)


def list_departments_in(
    store: JsonConfigStore,
    context: str,
    include_generated: bool = True,
    include_disabled: bool = False,
    ) -> list[Department]:
    """
    List departments for a context (shots or assets).

    Args:
        context: 'shots' or 'assets'
        include_generated: If False, excludes Python-generated departments
                          (useful for Houdini export menus)
        include_disabled: If True, includes disabled/retired departments
    """
    departments_data = store.root('departments') or {}
    root_children = departments_data.get('children', {})
    context_data = root_children.get(context, {}).get('children', {})
    departments = []
    for dept_name in context_data:
        # Resolve through get_properties so schema defaults fill in — the
        # raw cache node stores only sparse overrides, so default-valued
        # fields (independent/publishable/renderable) may be absent there.
        props = store.get_properties(DEPARTMENTS_URI / context / dept_name)
        # independent/publishable/renderable come from the department
        # schema, so a config missing one is a broken config and raises.
        # generated/enabled/short are not in the schema: they are optional
        # flags only some departments pin, and absent means the default.
        departments.append(Department(
            name = dept_name,
            independent = props['independent'],
            publishable = props['publishable'],
            renderable = props['renderable'],
            generated = props.get('generated', False),
            enabled = props.get('enabled', True),
            short = props.get('short'),
        ))
    if not include_generated:
        departments = [d for d in departments if not d.generated]
    if not include_disabled:
        departments = [d for d in departments if d.enabled]
    return departments


# --------------------------------------------------------------------------- #
# Per-entity assignment
# --------------------------------------------------------------------------- #
# A shot or asset may scope itself to a subset of its context's pool — a shot
# that only carries tracking work should not advertise eight departments it
# will never have. The assignment is a plain list property on the entity node,
# shaped exactly like ``variants``: an empty list means "inherit the whole
# enabled pool", so every entity that predates the feature keeps behaving as it
# always did, and the property inherits down entity:/shots -> sequence -> shot
# through the store's normal deep merge.
#
# The assignment is a *set*, never an order. Pool order stays the single source
# of truth for pipeline order, so resolution always filters the pool rather
# than iterating what the entity stored.


def entity_context(entity_uri: Uri) -> str:
    """The department context ('shots' / 'assets') an entity draws from."""
    if entity_uri.purpose != 'entity' or not entity_uri.segments:
        raise ValueError(f'Not an entity URI: {entity_uri}')
    context = entity_uri.segments[0]
    if context not in ('shots', 'assets'):
        raise ValueError(f'Entity has no department context: {entity_uri}')
    return context


def get_entity_departments_in(store: JsonConfigStore, entity_uri: Uri) -> list[str]:
    """The entity's raw department assignment ([] means "inherit the pool").

    This is the stored intent, resolved through the entity hierarchy — use
    ``list_entity_departments`` for the departments the entity actually has.
    """
    properties = store.get_properties(entity_uri) or {}
    return list(properties.get('departments') or [])


def entity_departments_source_in(store: JsonConfigStore, entity_uri: Uri) -> Uri | None:
    """Where the entity's department assignment comes from.

    The entity itself or the nearest ancestor (a category, a sequence, the
    context root) whose own properties hold the list
    ``get_entity_departments_in`` resolves to; None when it resolves to no
    list, i.e. the context's whole pool. An empty list stored nearer the
    entity than a scoped ancestor means "the whole pool" and hides it, as
    the merge does.
    """
    if not get_entity_departments_in(store, entity_uri):
        return None
    segments = list(entity_uri.segments)
    while True:
        uri = Uri(entity_uri.purpose, segments)
        own = store.get_own_properties(uri) or {}
        if 'departments' in own:
            return uri if own['departments'] else None
        if not segments:
            return None
        segments.pop()


def entity_kind(entity_uri: Uri) -> str:
    """'asset' or 'shot' for an entity URI (the context, singular)."""
    context = entity_uri.segments[0] if entity_uri.segments else ''
    return {'assets': 'asset', 'shots': 'shot'}.get(context, 'entity')


def departments_source_text(entity_uri: Uri, source: Uri | None) -> str:
    """The departments dialog's line saying where its ticks come from.

    ``source`` is ``config.department.entity_departments_source_in``: None
    for the context's whole pool, the entity for its own choice, or the
    ancestor (a category, a sequence) it inherits from, named by its path.
    """
    kind = entity_kind(entity_uri)
    context = entity_uri.segments[0] if entity_uri.segments else 'project'
    if source is None:
        return (f"This {kind} uses the project's whole {context} pool "
                "(Settings > Projects), including departments added later.")
    if tuple(source.segments) == tuple(entity_uri.segments):
        return f"Chosen on this {kind}."
    where = '/'.join(source.segments[1:]) or f'all {context}'
    return (f"Inherited from {where}. Changing the ticks sets them on this "
            f"{kind} itself.")


def departments_value(pool, names, kept=()) -> list[str]:
    """An assignment as it is stored: ``[]`` when ``names`` cover the whole
    ``pool`` (the entity follows the pool, departments added to it later
    included), else the pool's departments ``names`` lists, in pool order,
    then those of ``kept`` it lists (names the pool no longer has, kept as
    stored rather than lost on the next edit)."""
    pool = list(pool)
    wanted = list(dict.fromkeys(names or ()))
    if set(pool) <= set(wanted):
        return []
    extra = set(kept or ())
    return [n for n in pool if n in set(wanted)] + [
        n for n in wanted if n not in pool and n in extra]


def same_departments(pool, a, b) -> bool:
    """Whether assignments ``a`` and ``b`` scope an entity alike. None and
    ``[]`` both mean the whole pool; order does not count."""
    def norm(names):
        return departments_value(pool, names or pool, names or ())
    return norm(a) == norm(b)


def departments_to_write(pool, ticked, inherited, own) -> list[str] | None:
    """What the departments dialog's Apply stores on an entity: the list to
    write, or None to write nothing.

    ``ticked`` are the departments ticked, ``inherited`` what the entity
    inherits from its category or sequence (None or ``[]``: the whole
    pool), ``own`` its own stored list (None: it stores none). An entity
    storing none and ticked as it inherits writes nothing, so it keeps
    following its category: a copy pinned on it would stop doing so. Every
    department ticked otherwise stores ``[]``, the whole pool, which is how
    an asset uses every department although its category leaves some out.
    """
    value = departments_value(pool, ticked, own or ())
    if own is None and same_departments(pool, value, inherited):
        return None
    return value


def own_entity_departments_in(store: JsonConfigStore, entity_uri: Uri) -> list[str] | None:
    """The assignment stored on the entity itself; None when it stores
    none and so inherits its category's or sequence's."""
    own = store.get_own_properties(entity_uri) or {}
    if 'departments' not in own:
        return None
    return list(own['departments'] or [])


def inherited_entity_departments_in(store: JsonConfigStore, entity_uri: Uri) -> list[str]:
    """What the entity's department assignment would be without its own:
    its category's, sequence's or the context's ([] : the whole pool)."""
    properties = store.get_inherited_properties(entity_uri) or {}
    return list(properties.get('departments') or [])


def clear_entity_departments_in(store: JsonConfigStore, entity_uri: Uri) -> bool:
    """Drop the entity's own assignment, so it inherits its category's or
    sequence's again (Inherit); False when it stored none."""
    own = store.get_own_properties(entity_uri)
    if own is None:
        raise ValueError(f'Entity not found: {entity_uri}')
    if 'departments' not in own:
        return False
    del own['departments']
    store.set_own_properties(entity_uri, own)
    return True


def list_entity_departments_in(
    store: JsonConfigStore,
    entity_uri: Uri,
    include_generated: bool = True,
    include_disabled: bool = False,
    ) -> list[Department]:
    """The departments assigned to an entity, in pool order.

    An entity with no assignment (the default) gets its context's whole pool.
    Names the entity carries that are no longer in the pool are dropped with a
    warning rather than raising: removing a department from the pool must not
    brick the entities that referenced it.
    """
    context = entity_context(entity_uri)
    pool = list_departments_in(store, context, include_generated, include_disabled)
    assigned = get_entity_departments_in(store, entity_uri)
    if not assigned:
        return pool
    known = {d.name for d in list_departments_in(store, context, True, True)}
    for name in assigned:
        if name not in known:
            logger.warning(
                'Entity %s is assigned department %r, which is not in the '
                '%s pool — ignoring it', entity_uri, name, context
            )
    wanted = set(assigned)
    return [d for d in pool if d.name in wanted]


def list_entity_department_names_in(
    store: JsonConfigStore,
    entity_uri: Uri,
    include_generated: bool = True,
    include_disabled: bool = False,
    ) -> list[str]:
    return [
        d.name for d in
        list_entity_departments_in(store, entity_uri, include_generated, include_disabled)
    ]


def set_entity_departments_in(store: JsonConfigStore, entity_uri: Uri, names: list[str]):
    """Scope an entity to ``names``; an empty list is the whole pool.

    The list is pinned on the entity, ``[]`` included: an asset storing
    ``[]`` uses the whole pool even when its category scopes it. To have it
    follow its category again, drop its own list
    (:func:`clear_entity_departments_in`).

    Stored in pool order so the JSON reads like the pipeline, and rejected if
    it names a department the pool doesn't have.
    """
    context = entity_context(entity_uri)
    properties = store.get_properties(entity_uri)
    if properties is None:
        raise ValueError(f'Entity not found: {entity_uri}')
    pool = list_department_names_in(store, context)
    unknown = [name for name in names if name not in pool]
    if unknown:
        raise ValueError(
            f'Not departments of the {context} pool: {", ".join(unknown)}'
        )
    # Pin only the assignment; the resolved dict carries the whole schema.
    own = store.get_own_properties(entity_uri) or {}
    own['departments'] = [name for name in pool if name in set(names)]
    store.set_own_properties(entity_uri, own)


# --------------------------------------------------------------------------- #
# Departments turned off on an entity (#64)
# --------------------------------------------------------------------------- #
# Scoping (``departments`` above) states what an entity is *expected* to
# have and never touches composition. Turning a department off is the
# stronger, reversible switch an artist reaches for when a shot does not
# need it at all: the department's layers stay out of the shot's staged
# build, no new workfile is made for it, and Farm Submit and the publish
# leave it alone for that shot. Its workfiles and exports stay on disk, so
# turning it back on brings everything back.
#
# The decisions are pure and live in ``config.department_off``; these are
# the store reads and writes.


def get_disabled_departments_in(store: JsonConfigStore, entity_uri: Uri) -> list[str]:
    """The departments turned off on ``entity_uri`` (resolved, so a
    sequence's list reaches its shots); [] for an unknown entity."""
    return read_disabled_departments(store.get_properties(entity_uri))


def is_department_disabled_in(store: JsonConfigStore, entity_uri: Uri, name: str) -> bool:
    return name in get_disabled_departments_in(store, entity_uri)


def set_department_disabled_in(store: JsonConfigStore, entity_uri: Uri, name: str, off: bool) -> bool:
    """Turn department ``name`` off (``off``) or back on for ``entity_uri``.

    Returns False when nothing changed. Only the entity's own
    ``disabled_departments`` is written, so nothing else it inherits gets
    pinned. Turning off a department the pool does not have is refused.
    """
    context = entity_context(entity_uri)
    properties = store.get_properties(entity_uri)
    if properties is None:
        raise ValueError(f'Entity not found: {entity_uri}')
    pool = list_department_names_in(store, context)
    if off and name not in pool:
        raise ValueError(f"'{name}' is not a department of the {context} pool")
    current = read_disabled_departments(properties)
    wanted = toggled_disabled_departments(pool, current, name, off)
    if wanted == current:
        return False
    own = store.get_own_properties(entity_uri) or {}
    own[DISABLED_DEPARTMENTS] = wanted
    store.set_own_properties(entity_uri, own)
    return True


def disabled_message(entity_uri: Uri, name: str) -> str:
    """Why an action on department ``name`` of ``entity_uri`` is refused."""
    label = '/'.join(entity_uri.segments[1:]) or str(entity_uri)
    return (
        f"{name} is turned off on {label}. Its workfiles and exports are "
        f"kept, but nothing new is made for it. Turn it back on with "
        f"Enable department (right-click the department in the browser) "
        f"or in the Entity Editor's Departments off column."
    )


# --------------------------------------------------------------------------- #
# The active project
# --------------------------------------------------------------------------- #
# The pipeline, the HDAs' menus and the project templates work in the active
# project and call these; the Asset Browser, which works on any project,
# calls the ``_in`` cores with that project's store.


def list_department_names(context: str, include_disabled: bool = True) -> list[str]:
    return list_department_names_in(api.config, context, include_disabled)


def add_department(
    context: str,
    name: str,
    independent: bool = False,
    publishable: bool = True,
    renderable: bool = False,
    generated: bool = False,
    enabled: bool = True,
    short: str | None = None,
    index: int | None = None,
    ):
    add_department_in(
        api.config, context, name, independent, publishable, renderable,
        generated, enabled, short, index,
    )


def reorder_departments(context: str, names: list[str]):
    reorder_departments_in(api.config, context, names)


def remove_department(context: str, name: str):
    remove_department_in(api.config, context, name)


def rename_department(context: str, old: str, new: str):
    rename_department_in(api.config, context, old, new)


def set_independent(context: str, name: str, independent: bool):
    set_flag_in(api.config, context, name, 'independent', independent)


def set_publishable(context: str, name: str, publishable: bool):
    set_flag_in(api.config, context, name, 'publishable', publishable)


def set_renderable(context: str, name: str, renderable: bool):
    set_flag_in(api.config, context, name, 'renderable', renderable)


def set_generated(context: str, name: str, generated: bool):
    set_flag_in(api.config, context, name, 'generated', generated)


def set_enabled(context: str, name: str, enabled: bool):
    set_flag_in(api.config, context, name, 'enabled', enabled)


def set_short(context: str, name: str, short: str | None):
    set_flag_in(api.config, context, name, 'short', short)


def is_renderable(context: str, name: str) -> bool:
    return is_renderable_in(api.config, context, name)


def is_enabled(context: str, name: str) -> bool:
    return is_enabled_in(api.config, context, name)


def list_departments(
    context: str, include_generated: bool = True, include_disabled: bool = False,
    ) -> list[Department]:
    return list_departments_in(api.config, context, include_generated, include_disabled)


def get_entity_departments(entity_uri: Uri) -> list[str]:
    return get_entity_departments_in(api.config, entity_uri)


def list_entity_departments(
    entity_uri: Uri, include_generated: bool = True, include_disabled: bool = False,
    ) -> list[Department]:
    return list_entity_departments_in(
        api.config, entity_uri, include_generated, include_disabled,
    )


def list_entity_department_names(
    entity_uri: Uri, include_generated: bool = True, include_disabled: bool = False,
    ) -> list[str]:
    return list_entity_department_names_in(
        api.config, entity_uri, include_generated, include_disabled,
    )


def set_entity_departments(entity_uri: Uri, names: list[str]):
    set_entity_departments_in(api.config, entity_uri, names)


def get_disabled_departments(entity_uri: Uri) -> list[str]:
    return get_disabled_departments_in(api.config, entity_uri)


def is_department_disabled(entity_uri: Uri, name: str) -> bool:
    return is_department_disabled_in(api.config, entity_uri, name)


def set_department_disabled(entity_uri: Uri, name: str, off: bool) -> bool:
    return set_department_disabled_in(api.config, entity_uri, name, off)
