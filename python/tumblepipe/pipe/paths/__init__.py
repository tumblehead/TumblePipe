"""Path resolution for pipeline entities.

Organized by concern into cohesive submodules; this package re-exports the
full public surface so callers keep importing from ``tumblepipe.pipe.paths``:

- ``version``   — version-name/version-path primitives (shared core)
- ``naming``    — the ``<entity>_<part>_<version>`` file-name convention
- ``render``    — render frame paths and the Render/Layer/AOV model
- ``review``    — playblast and daily paths, and what a playblast shows
- ``farm_jobs`` — the farm jobs that wrote a version
- ``workspace`` — hip workfile paths and workfile context
- ``export``    — department + shared export paths and layer file names
- ``staged``    — staged entity paths and scene-staged paths
"""

from tumblepipe.pipe.paths.version import (
    get_next_version_name,
    version_name_from_path,
    list_version_paths,
    cached_version_listings,
    is_finished_version,
    get_latest_version_path,
    latest_finished_version_path,
    get_next_version_path,
)
from tumblepipe.pipe.paths.render import (
    AOV,
    Layer,
    Render,
    RenderContext,
    get_frame_path,
    get_next_frame_path,
    get_aov_frame_path,
    get_render,
    get_render_context,
)
from tumblepipe.pipe.paths.review import (
    get_layer_playblast_path,
    get_layer_playblast_movie_path,
    list_layer_playblast_movies,
    get_playblast_path,
    get_next_playblast_path,
    get_latest_playblast_path,
    playblast_version_of,
    release_playblast,
    reserve_playblast,
    playblast_record_path,
    read_playblast_record,
    playblast_source,
    get_layer_daily_path,
    get_daily_path,
)
from tumblepipe.pipe.paths.farm_jobs import (
    read_farm_jobs,
    deadline_job_ids,
)
from tumblepipe.pipe.paths.workspace import (
    HIP_EXTENSIONS,
    Context,
    get_hip_file_path,
    latest_hip_file_path,
    latest_hip_file_path_with_context,
    newer_saved_version,
    latest_complete_hip_file_path,
    next_hip_file_path,
    reserve_next_hip_file_path,
    release_reserved_version,
    release_new_workfile,
    load_entity_context,
    get_workfile_context,
    get_workspace_relpath,
    resolve_workfile_uri,
    department_workspace,
    entity_root_path,
)
from tumblepipe.pipe.paths.export import (
    get_export_path,
    latest_export_path,
    next_export_path,
    get_export_uri,
    get_staged_uri,
    get_rig_export_path,
    get_layer_file_name,
    get_root_layer_file_name,
    get_root_export_path,
    latest_root_version_path,
    SHARED_CHANNEL,
    get_shared_layer_file_name,
)
from tumblepipe.pipe.paths.staged import (
    get_staged_path,
    get_staged_file_path,
    next_staged_path,
    next_staged_file_path,
    get_staged_base_path,
    get_latest_staged_path,
    get_latest_staged_file_path,
    get_scene_staged_path,
    next_scene_staged_path,
    get_current_scene_staged_file_path,
    get_scene_layer_file_name,
)

__all__ = [
    # version
    'get_next_version_name',
    'version_name_from_path',
    'list_version_paths',
    'cached_version_listings',
    'is_finished_version',
    'get_latest_version_path',
    'latest_finished_version_path',
    'get_next_version_path',
    # render
    'AOV',
    'Layer',
    'Render',
    'RenderContext',
    'get_frame_path',
    'get_next_frame_path',
    'get_aov_frame_path',
    'get_render',
    'get_render_context',
    # review
    'get_layer_playblast_path',
    'get_layer_playblast_movie_path',
    'list_layer_playblast_movies',
    'get_playblast_path',
    'get_next_playblast_path',
    'get_latest_playblast_path',
    'playblast_version_of',
    'release_playblast',
    'reserve_playblast',
    'playblast_record_path',
    'read_playblast_record',
    'playblast_source',
    'get_layer_daily_path',
    'get_daily_path',
    # farm_jobs
    'read_farm_jobs',
    'deadline_job_ids',
    # workspace
    'HIP_EXTENSIONS',
    'Context',
    'get_hip_file_path',
    'latest_hip_file_path',
    'latest_hip_file_path_with_context',
    'newer_saved_version',
    'latest_complete_hip_file_path',
    'next_hip_file_path',
    'reserve_next_hip_file_path',
    'release_reserved_version',
    'release_new_workfile',
    'load_entity_context',
    'get_workfile_context',
    'get_workspace_relpath',
    'resolve_workfile_uri',
    'department_workspace',
    'entity_root_path',
    # export
    'get_export_path',
    'latest_export_path',
    'next_export_path',
    'get_export_uri',
    'get_staged_uri',
    'get_rig_export_path',
    'get_layer_file_name',
    'get_root_layer_file_name',
    'get_root_export_path',
    'latest_root_version_path',
    'SHARED_CHANNEL',
    'get_shared_layer_file_name',
    # staged
    'get_staged_path',
    'get_staged_file_path',
    'next_staged_path',
    'next_staged_file_path',
    'get_staged_base_path',
    'get_latest_staged_path',
    'get_latest_staged_file_path',
    'get_scene_staged_path',
    'next_scene_staged_path',
    'get_current_scene_staged_file_path',
    'get_scene_layer_file_name',
]
