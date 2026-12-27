from advisor import *
def positive(pack):
 return {k:dict(words=7,strong=5,letters=31,fraction=1.,mean=.9 if k==pack else .3)for k in PACKS}
a,b=positive('ben'),positive('sin')
assert choose([a])is None
assert choose([a,a])=='ben'
assert choose([a,{},a])=='ben'
assert choose([a,{},a,{}])is None
assert choose([a,b,a,a])is None
assert choose([{},b,b,b])=='sin'
assert choose([{},{}])is None
assert sample(range(101))==[0,20,40,60,80,100]
assert strip(Image.new('L',(300,500),255))is None
print('All voting, sample and blank-control checks passed.')
