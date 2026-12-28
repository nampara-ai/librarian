from collections import Counter, defaultdict
from pathlib import Path
from score import measure,read


def test():
    counts, errors = defaultdict(Counter),defaultdict(Counter)
    for d in read(Path('corpus')).values():
        flags = []
        for c in d['cells']:
            for j,x in enumerate(c['text']):
                if x.isdigit():
                    old = d['digits'][int(x)]
                    if old!=x or x=='1':
                        flags.append(dict(page=1,x=sum(c['edges'][j:j+2])/2,y=c['base']-3,
                                          original=old, proposed=x if x!='1' else '7',index=len(flags)))
        p = dict(page=1,skipped=None,flagged=len(flags),native_digits=180,sampled=180,decisive=180)
        measure(d,dict(pages=[p],findings=flags),counts,errors)
    assert counts['swap']['correct_suggestions']==864
    assert counts['swap']['affected']==324
    for key in ['clean','swap']:
        assert counts[key]['good_digits_flagged']==216
        assert counts[key]['printed_digits']==2160
        assert counts[key]['outside']==0
    assert len(errors)==72
    assert counts['clean/Courier-BoldOblique/12']['good_digits_flagged']==6


if __name__=='__main__':
    test()
    print('OK')
