"""List a task's export versions with what goes with each.

    python -m tumblepipe.versions <entity> <dept> [--channel NAME] [--json]

For one entity and department, every export version of every channel
(oldest first, unfinished ones too), each with the farm jobs that wrote it
(``<version>/farm_jobs.json``) and the playblasts that show it (the
``source`` of each playblast's ``<movie>.json``). Playblasts that show no
listed export (a workfile's, or one made before the record existed) are
listed apart. Needs no Houdini: a plain Python with the package on its path.
"""
