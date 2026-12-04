from tumblepipe.pipe.houdini.nodes import button
"""th::lpe_tags: name light groups for light-path-expression AOVs.

The node reads its stage in three places, and only one of them may cook:

- the cook itself: the render var loop (``update_lpe_aovs/loop_tags_end``)
  asks :func:`cooked_lpe_tags` for the tags on its input stage;
- Status (``validate/message``) asks :func:`status_warning`, which reads
  the same cached answer and never cooks: the parameter pane evaluates
  Status whenever it draws the node, on selection and on scene open, and
  cooking the whole shot from there is what made the node "evaluate on
  every interaction" and nearly hang scene open (Remy, 2026-12-02);
- Generate LPEs from scene (:func:`generate`), the one explicit action,
  which cooks the input once.
"""

# (node session id) -> (cook count, tags): one stage scan per cook, however
# often the loop and Status ask.
_COOKED_TAGS = dict()


def _cook_count(lop_node):
    cook_count = getattr(lop_node, 'cookCount', None)
    return cook_count() if cook_count is not None else None


def cooked_lpe_tags(lop_node) -> list:
    """The LPE tags carried in ``lop_node``'s stage (cooking it if needed),
    scanned once per cook of the node."""
    from tumblepipe.pipe.houdini import prim_queries
    stage = lop_node.stage()
    if stage is None: return []
    key = lop_node.sessionId()
    count = _cook_count(lop_node)
    cached = _COOKED_TAGS.get(key)
    if count is not None and cached is not None and cached[0] == count:
        return list(cached[1])
    tag_names = prim_queries.list_lpe_tags(stage.GetPseudoRoot())
    _COOKED_TAGS[key] = (count, tag_names)
    return list(tag_names)


def enabled_tag_names(hda) -> list:
    """The LPE Tag of every enabled row, in row order."""
    return [
        hda.parm(f"lpetag{i}").eval()
        for i in range(hda.parm("tags").eval())
        if hda.parm(f"enable{i}").eval()
    ]


def missing_tags_warning(missing) -> str:
    """Status for tags no light carries; empty when every tag is carried."""
    if not missing: return ""
    return (
        "No light carries: %s. Check the Lights pattern - no beauty_<tag> "
        "AOV is built for a tag nothing carries." % ", ".join(missing)
    )


def status_warning(hda) -> str:
    """Status' warning for ``hda``: the tags no light carries, read off the
    stage the node's last cook built. Never cooks: a node that has not
    cooked (not displayed yet, just opened) says nothing until it does."""
    from tumblepipe.pipe.houdini import prim_queries
    try:
        stage_node = hda.node("update_lpe_aovs/IN_stage")
        if stage_node is None: return ""
        if stage_node.needsToCook(): return ""
        missing = prim_queries.missing_lpe_tags(
            enabled_tag_names(hda), cooked_lpe_tags(stage_node)
        )
        return missing_tags_warning(missing)
    except Exception:
        # Status is a convenience: a failed parm expression is a node
        # error, and errors propagate out of the HDA.
        return ""


def generate_report(proposals, source_path: str) -> str:
    """What Generate LPEs from scene did, for the node's Status (#42).

    ``proposals`` is ``prim_queries.propose_lpe_tags``'s (tag, [prim paths])
    list; empty means the stage had no lights and the rows were left alone.
    The report is saved with the scene, so it names the press it reports:
    read on a later open it is not a fresh scan of the stage.
    """
    if not proposals:
        return (
            f"Last Generate found no lights in {source_path}'s stage; "
            "the tags are unchanged."
        )
    tag_count = len(proposals)
    light_count = sum(len(prim_paths) for _, prim_paths in proposals)
    tags = 'tag' if tag_count == 1 else 'tags'
    lights = 'light' if light_count == 1 else 'lights'
    return f"Last Generate made {tag_count} {tags} from {light_count} {lights}."


@button('Lpe Tags')
def generate(kwargs):
    """Fill the tag rows from how the lights in the stage are named.

    Only ever a starting point: an LPE tag is a lighting decision, and
    plenty of setups group lights whose names say nothing about the
    grouping. Rows written here are meant to be edited. Status says what it
    did (it used to stay empty).

    Cooks the input once and walks its stage once; the rows are written in
    one change, so the node recooks once after, not once per row.
    """
    import hou
    from tumblepipe.pipe.houdini import prim_queries
    node = kwargs['node']
    # The input's stage: this node's own output carries the tags its rows
    # authored, which would feed the current rows back in.
    source = node.inputs()[0] if node.inputs() and node.inputs()[0] is not None else node
    stage = source.stage()
    proposals = prim_queries.propose_lpe_tags(stage.GetPseudoRoot()) if stage else []
    with hou.undos.group("Generate LPEs from scene"):
        # Leave the rows as they are when nothing was found: clearing them
        # threw away the tags someone set up.
        if proposals:
            node.parm("tags").set(len(proposals))
            rows = dict()
            for i, (tag_name, prim_paths) in enumerate(proposals):
                rows[f"lpetag{i}"] = tag_name
                rows[f"primpattern{i}"] = " ".join(prim_paths)
            node.setParms(rows)
        node.parm("generate_report").set(generate_report(proposals, source.path()))
