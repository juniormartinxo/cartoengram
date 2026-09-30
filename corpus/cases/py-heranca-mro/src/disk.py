from base import Storage


class DiskStorage(Storage):
    def write(self, item):
        return str(item)

    def flush(self, item):
        return self.save(item)
