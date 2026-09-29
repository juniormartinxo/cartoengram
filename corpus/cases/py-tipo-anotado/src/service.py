from repo import UserRepo


def lookup(repo: UserRepo, key):
    return repo.find(key)
