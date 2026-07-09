class A:
    def speak(self):
        return "A"


class B(A):
    def speak(self):
        return "B"


class C(A):
    def speak(self):
        return "C"


class D(B, C):
    pass


def use_d():
    return D.speak()
