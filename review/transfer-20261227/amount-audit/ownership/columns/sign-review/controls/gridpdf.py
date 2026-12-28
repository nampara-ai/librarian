"""Reader-independent truth for four open columns, their dense twin and genuine minus controls."""
import fitz

def sheet(mode,pitch,font='helv',size=14,target='64523'):
    doc=fitz.open()
    p=doc.new_page(width=max(325,90+pitch*3),height=345)
    ends=[60+pitch*i for i in range(4)]
    def put(x,y,s,f=font,fs=size):
        p.insert_text((x-fitz.get_text_length(s,fontname=f,fontsize=fs),y),s,fontname=f,fontsize=fs)
    truth=[]
    def row(y,values,sign=False):
        for ci,(x,val) in enumerate(zip(ends,values)):
            if val:
                put(x,y,val)
                if val!='-':
                    truth.append(dict(x=x,y=y,amount=('-' if sign and ci and values[ci-1]=='-' else '')+val))
    minus=mode in ('signed','separate')
    if minus:
        labels=['','Income','','Expense']
        note='A leading hyphen indicates a negative value.'
    else:
        labels=['Open','Credits','Debits','Close']
        note='Each hyphen marks an unavailable field. Amounts are positive.'
    p.insert_text((16,22),note,fontname='helv',fontsize=9)
    for x,v in zip(ends,labels):
        if v: put(x,48,v,'hebo',10)
    row(75,['-','24592','-','26456'],minus)
    row(100,['','64562','','22596'])
    row(125,['','95229','','69625'])
    if mode in ('sparse','dense'):
        row(150,['2546','529' if mode=='dense' else '','6256','952' if mode=='dense' else ''])
        row(175,['4529','546' if mode=='dense' else '','9265','654' if mode=='dense' else ''])
    row(205,['-',target,'-',target],minus)
    if mode in ('separate','carryover'):
        p.insert_text((16,260),'Separate inventory counts' if mode=='separate' else 'Same table continued',fontname='hebo',fontsize=10)
        row(285,['2546','','6256',''])
        row(310,['4529','','9265',''])
    payload=doc.tobytes(no_new_id=True)
    doc.close()
    return payload,truth
