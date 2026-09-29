from a import load


def read_config():
    return load("config.ini")


def describe():
    return "load() is called by read_config"
