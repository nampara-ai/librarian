from score import *
assert sequence("35,641  1 223 234   - 0.25",["35,641","1 223 234","-0.25"],False)
for s in ("200", "-20","(20)","20.1","1,200","- 20","( 20 )","20,231","20%"):
    assert not matches(s,"20",False),s
assert sequence("57.4 (99.1%)",["57.4","99.1%"],True)
assert not sequence("35 14 24",["35","35"],False)
assert not sequence("35 14 24",["14","35"],False)
assert not labelrx("Cat").search("category")
assert not sequence("24 26",["-24","26"],False)
assert matches("(1,233)", "-1233",False)
assert matches("− 123.01","(123.01)",False)
assert matches("1,022.4", "1022.4",False)
def tab(a,b):
    return list(rows([[dict(row=i,col=j,text=c) for i,l in enumerate([["Item",a,b],["ABC","90","10"]]) for j,c in enumerate(l)]]))
def run(t):
    return rowcheck(dict(headers=['2020','2021']),'ABC',['90','10'],['abc 90','10'],t,False)
assert run(tab('2020','2021'))==dict(line=0,label_cell=1,grid=1,period=1)
assert run(tab('2021','2020'))['period']==0
