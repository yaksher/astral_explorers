"""Outward fixed-point intervals, with no host transcendental calls."""
from fractions import Fraction
from math import isqrt

BITS = 128
ONE = 1 << BITS


class Open(Exception):
    pass


def need(ok, reason):
    if not ok:
        raise Open(reason)


class I:
    __slots__ = ('l','h')

    def __init__(self, l, h):
        self.l, self.h = l,h

    def __neg__(self):
        return I(-self.h,-self.l)

    def __abs__(self):
        return I(max(0,self.l,-self.h),max(-self.l,self.h))

    def __add__(self,b):
        if type(b) is int:
            b = b << BITS
            return I(self.l+b,self.h+b)
        return I(self.l+b.l,self.h+b.h)

    __radd__ = __add__

    def __sub__(self,b):
        if type(b) is int:
            return self + (-b)
        return I(self.l-b.h,self.h-b.l)

    def __rsub__(self,b):
        return -self+b

    def __mul__(self,b):
        if type(b) is int:
            if b>=0:
                return I(self.l*b,self.h*b)
            return I(self.h*b,self.l*b)
        p,q,r,s = self.l*b.l,self.h*b.l,self.l*b.h,self.h*b.h
        return I(min(p,q,r,s)>>BITS,-(-max(p,q,r,s)>>BITS))

    __rmul__ = __mul__

    def __truediv__(self,b):
        if type(b) is int:
            need(b>0,'divisor')
            return I(self.l//b,-(-self.h//b))
        need(b.l>0,'divisor')
        return self*I((ONE*ONE)//b.h,-((-ONE*ONE)//b.l))

    def sq(self):
        a = abs(self)
        return I(a.l*a.l>>BITS,-(-a.h*a.h>>BITS))

    def sqrt(self):
        need(self.l>=0,'root')
        return I(isqrt(self.l<<BITS),isqrt(self.h<<BITS)+1)

    def cell(self):
        need(self.l//ONE==self.h//ONE,'cell-edge')
        return self.l//ONE

    def mid(self):
        return (self.l+self.h)/(2*ONE)

    def width(self):
        return (self.h-self.l)/ONE


def rat(a,b=1):
    return I(a*ONE//b,-((-a*ONE)//b))


def stored(x):
    # Enclose both the decimal token and the exact parsed binary64.
    a = rat(*Fraction(str(x)).as_integer_ratio())
    b = rat(*float(x).as_integer_ratio())
    return I(min(a.l,b.l),max(a.h,b.h))


def atan(x):
    # Alternating expansion through x^61. |x|^63/63 < one 128-bit unit.
    need(abs(x).h<=rat(21,100).h,'atan-domain')
    y = -x.sq()
    p = rat(1,61)
    for n in range(59,0,-2):
        p = p*y+rat(1,n)
    return x*p+I(-1,1)


TAU = atan(rat(1,5))*32-atan(rat(1,239))*8


def trig(x):
    # Taylor through degrees 72,73. Error ≤ 7^73/73! < 2^-128.
    need(abs(x).h<=7*ONE,'trig-domain')
    n = 36 if abs(x).h>ONE//100 else 8
    y = -x.sq()
    s = c = rat(1)
    for k in range(2*n,0,-2):
        s = 1+y*s/(k*(k+1))
        c = 1+y*c/(k*(k-1))
    pad = I(-1,1)
    return x*s+pad,c+pad


def add(a,b):
    return tuple(x+y for x,y in zip(a,b))


def sub(a,b):
    return tuple(x-y for x,y in zip(a,b))


def mul(a,s):
    return tuple(x*s for x in a)


def dot(a,b):
    return sum(x*y for x,y in zip(a,b))


def norm(a):
    return sum(x.sq() for x in a).sqrt()


def unit(a):
    return mul(a,rat(1)/norm(a))


def cross(a,b):
    x,y,z = a
    p,q,r = b
    return y*r-z*q,z*p-x*r,x*q-y*p
