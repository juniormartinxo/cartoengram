def normalize(text):
    return text.strip()


class Report:
    def __init__(self, title):
        self.title = normalize(title)

    def render(self):
        return self.header() + "\n"

    def header(self):
        return self.title.upper()


def build(title):
    report = Report(title)
    return report.render()
