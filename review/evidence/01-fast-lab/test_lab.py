import unittest
import numpy as np
from vision import dimensions,split_candidate
from ablate import paired

def grid(img,x0,y0,w,h):
    for i in range(4):
        img[y0+i*h,x0:x0+3*w+1]=25
        img[y0:y0+3*h+1,x0+i*w]=25

def words():
    return [(p*9+i*3+j,60+j*80,45+i*30+p*130) for p in range(2) for i in range(3) for j in range(3)]
class Tests(unittest.TestCase):
    def setUp(self):
        self.image=np.full((350,300),255,np.uint8)
        for y in (30,160):grid(self.image,20,y,80,30)
        self.boxes=dimensions(self.image)
    def test_pair(self):
        self.assertEqual(split_candidate(self.boxes,words()),[list(range(9)),list(range(9,18))])
    def test_stranded_caption(self):
        self.assertIsNone(split_candidate(self.boxes,words()+[(21,30,140)]))
    def test_duplicate_id(self):
        w=words();w[-1]=(0,220,235)
        self.assertIsNone(split_candidate(self.boxes,w))
    def test_one_grid_with_subtotal(self):
        self.image[140,20:261]=25
        self.image[120:161,20:261:80]=25
        self.assertIsNone(split_candidate(dimensions(self.image),words()))
    def test_form_with_no_native_words(self):
        self.assertIsNone(split_candidate(self.boxes,[]))
    def test_one_occupied_column(self):
        self.assertIsNone(split_candidate(self.boxes,[w for w in words() if w[1]==60]))
    def test_ablations(self):
        arms={k:{'id':{'x':v},'missing':{}} for k,v in zip(['fast','ocr','structure','both'],[.1,.3,.4,.7])}
        score=paired(arms,['id','missing'],'x')
        self.assertEqual(score['n'],1)
        self.assertAlmostEqual(score['interaction'],.1)
        self.assertAlmostEqual(score['structure_after_ocr'],.4)
if __name__=='__main__':unittest.main()
