"""Rebuild inputs and references using the locked selection. Start in a fresh extracted directory."""
from fetch import get,sha
from prepare import generate
from pathlib import Path
import concurrent.futures,json
def fetch(r):
 get(r)
 assert sha(Path('source')/r['name'])==r['sha256']
if __name__=='__main__':
 with concurrent.futures.ThreadPoolExecutor(4)as ex:list(ex.map(fetch,json.load(open('sources.json'))))
 generate()
 from score import verify
 print(len(verify()),'verified cases')
