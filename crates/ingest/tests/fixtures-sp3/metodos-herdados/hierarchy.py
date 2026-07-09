class Base:
    def greet(self):
        return "Hi"


class Middle(Base):
    pass


class Leaf(Middle):
    pass


def use_leaf():
    return Leaf.greet()
