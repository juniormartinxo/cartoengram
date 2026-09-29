class Handlers:
    def on_start(self):
        return "start"

    def on_stop(self):
        return "stop"


def dispatch(event):
    handlers = Handlers()
    method = getattr(handlers, "on_" + event)
    return method()
