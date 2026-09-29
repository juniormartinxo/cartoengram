from pkg.util import slugify as make_slug
import pkg.views


def run(title):
    return make_slug(title) + pkg.views.page_id(title)
