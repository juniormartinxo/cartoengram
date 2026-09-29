from .util import slugify
from . import util as u


def page_id(title):
    return slugify(title)


def banner(title):
    return u.shout(title)
