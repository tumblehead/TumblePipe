"""Our viewport renderer, hdThPlayblast (src/delegate), as husk runs it: the
farm playblast worker and the in-session th::playblast node both render
through these arguments and this environment."""

import os
from pathlib import Path

from tumblepipe.api import path_str
from tumblepipe.farm.specs.playblast import DEFAULT_BOUNCES, clamp_bounces

# The viewport renderer: hdThPlayblast (src/delegate), our own Hydra render
# delegate, shipped under plugins/houdini<major>/ and registered by
# viewport_env rather than by the farm env (farm.env.get_base_env), which is
# built on the submitting machine. It rasterises on the CPU with the viewport's look --
# display colours and textures, shaded as the look's 'shading' says, with
# ambient occlusion and the scene lights' shadows unless the look's 'ao'
# and 'shadows' turn them off (the occlusion screen-space on the CPU, the
# radiance cascades being GPU only; TP #127). husk still checks a licence out for it, Houdini
# Engine/Core/FX first unless told otherwise: the farm worker asks for the
# Karma Renderer licence (workers.playblast.LICENCE_ARGS). HideAndReek/010 (6.8M triangles) renders in
# ~0.34 s a frame at 1280x720 and eight samples a pixel; with husk updating
# the stage and its 40 animated meshes, a frame takes 0.4-0.9 s.
#
# --purpose geometry,proxy draws what the viewport draws: proxies where an
# asset has them, never its render-purpose meshes.
#
# --allowed-procedurals none: the delegate draws meshes only, so the curves
# Houdini's procedurals make (hair grooms) never reach the picture, yet husk
# runs every animated one before each frame and swaps its result into the
# stage, which redirties every prim on it. On HideAndReek/010 (three felt
# grooms) that was ~3 s a frame and every mesh rebuilt; without them a frame
# rebuilds only its animated meshes and the picture is the same.
VIEWPORT_DELEGATE = 'HdThPlayblastRendererPlugin'


def viewport_args() -> list[str]:
    """husk's arguments for the viewport renderer."""
    return ['-R', VIEWPORT_DELEGATE, '--purpose', 'geometry,proxy',
            '--allowed-procedurals', 'none']


def viewport_env(env: dict, pipeline_path: Path, houdini_major: int,
                 shading: str = 'lit', blur: tuple[bool, bool, int] = (False, False, 16),
                 fps: int = 24, alpha: bool = False, lighting: str = 'scene',
                 cull: str = 'off', transparency: str = 'on',
                 ao: bool = True, shadows: bool = True,
                 bounces: int = DEFAULT_BOUNCES,
                 dof_method: str = 'kernel') -> dict:
    """``env`` with the viewport delegate registered for USD, ahead of the
    resolver, and told how to shade (``specs.playblast.PLAYBLAST_SHADINGS``)
    and blur (a look's ``motion_blur``, ``dof`` and ``blur_samples``, the
    depth of field drawn as ``dof_method`` says,
    ``specs.playblast.PLAYBLAST_DOF_METHODS``: the bokeh kernel, which
    ignores the blur samples, or accumulation over the lens)
    at the shot's ``fps``, what lights it (``lighting``,
    ``specs.playblast.PLAYBLAST_LIGHTINGS``), which faces it culls
    (``cull``, ``specs.playblast.PLAYBLAST_CULLS``), whether see-through
    surfaces show what is behind them (``transparency``,
    ``specs.playblast.PLAYBLAST_TRANSPARENCIES``), whether it darkens
    creases and contact with ambient occlusion (``ao``: radiance cascades
    on the GPU, screen space on the CPU, not a choice), how many times the
    cascades' light bounces (``bounces``, held to
    ``specs.playblast.BOUNCES_RANGE``; GPU only), whether the
    scene's lights cast shadows (``shadows``), and whether to leave the background
    transparent (``alpha``): no black backdrop, the colour premultiplied by
    coverage and alpha the coverage. husk writes that to an EXR as it is,
    premultiplied linear; to a PNG as straight alpha in display space (the
    sRGB-encoded colour divided by alpha, clamped to 1), for an "over" in
    display space (docs/development.md, "hdThPlayblast: transparent
    background"). The delegate reads these TH_PLAYBLAST_*
    variables only where the stage's render settings say nothing; the farm
    playblast's settings prim (render_settings.
    generate_playblast_settings_section) says nothing, so the dialog's look
    decides."""
    motion_blur, dof, blur_samples = blur
    resources = (
        pipeline_path / 'plugins' / f'houdini{houdini_major}'
        / 'hdThPlayblast' / 'resources'
    )
    current = env.get('PXR_PLUGINPATH_NAME')
    return {
        **env,
        'PXR_PLUGINPATH_NAME': (
            f'{path_str(resources)}{os.pathsep}{current}' if current
            else path_str(resources)
        ),
        'TH_PLAYBLAST_SHADING': shading,
        'TH_PLAYBLAST_LIGHTING': lighting,
        'TH_PLAYBLAST_CULL': cull,
        'TH_PLAYBLAST_TRANSPARENCY': transparency,
        'TH_PLAYBLAST_AO': '1' if ao else '0',
        'TH_PLAYBLAST_BOUNCES': str(clamp_bounces(bounces)),
        'TH_PLAYBLAST_SHADOWS': '1' if shadows else '0',
        'TH_PLAYBLAST_MOTION_BLUR': '1' if motion_blur else '0',
        'TH_PLAYBLAST_DOF': '1' if dof else '0',
        'TH_PLAYBLAST_DOF_METHOD': dof_method,
        'TH_PLAYBLAST_BLUR_SAMPLES': str(blur_samples),
        'TH_PLAYBLAST_FPS': str(fps),
        'TH_PLAYBLAST_ALPHA': '1' if alpha else '0',
    }
