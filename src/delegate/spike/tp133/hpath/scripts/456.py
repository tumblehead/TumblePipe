import os

if os.environ.get("TH_SPIKE_OUT"):
    import spike133

    spike133.start()
