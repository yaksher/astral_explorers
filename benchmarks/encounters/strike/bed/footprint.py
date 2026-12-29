"""Cross-section of a site before any later cuts. Unit height = crater depth."""
import csv
import sys
from ledger import smooth

# Hemisphere area ring measured in spherical chord radius xR: dA=2*pi R^2 x dx.
def radial_area(b):
    return .32*(.68*.5 + .32*.35) + b*(.5+.15*b)

def weight(x,b):
    return (.28*radial_area(.5)/radial_area(b)
            *smooth(.68,1.,x)*(1.-smooth(1.,1.+b,x)))

def bowl(x):
    return max(0.,1.-x*x)**2

def check():
    for b in (.5,1.5):
        n=100000
        dx=(1.+b)/n
        lifts=[weight((i+.5)*dx,b)*(i+.5)*dx*dx for i in range(n)]
        assert abs(sum(lifts) - .28*radial_area(.5)) < 1e-10
        print('width',b,'positive',sum(lifts),'first moment',sum((i+.5)*dx*y for i,y in enumerate(lifts)),file=sys.stderr)
    w=csv.writer(sys.stdout,lineterminator='\n')
    w.writerow(['x_over_r','bowl','stock_rim','blanket_rim','stock_change','blanket_change','diff'])
    for x in [0.,.5,.68,.8,.9,1.,1.1,1.25,1.49,1.5,1.51,1.75,2.,2.25,2.5,2.51]:
        a,b=weight(x,.5),weight(x,1.5)
        w.writerow([x,bowl(x),a,b,a-bowl(x),b-bowl(x),b-a])
if __name__=='__main__':
    check()
